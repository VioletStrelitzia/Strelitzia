//! A remote file key contains the original OpenSSH alias and explicit
//! overrides. Never interpolate user input into an SSH command line.
use super::*;
use anyhow::{Context, bail};
use std::net::Ipv6Addr;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Auth {
    #[default]
    Auto,
    Key,
    Password,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub name: String,
    pub user: String,
    pub port: Option<u16>,
    /// None asks SFTP to resolve ".". It is not the same as root.
    pub directory: Option<String>,
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-+.".contains(&c))
}
fn split_authority(s: &str) -> Result<(&str, &str, Option<u16>)> {
    let (user, host) = match s.split_once('@') {
        Some((u, h)) => {
            ensure!(safe_name(u), "Invalid SSH username");
            (u, h)
        }
        None => ("", s),
    };
    let (host, port) = if host.starts_with('[') {
        let (v6, after) = host.split_once(']').context("Invalid SSH host")?;
        ensure!(v6[1..].parse::<Ipv6Addr>().is_ok(), "Invalid SSH host");
        (
            &v6[1..],
            if after.is_empty() {
                None
            } else {
                Some(after.strip_prefix(':').context("Invalid SSH port")?)
            },
        )
    } else {
        let (name, port) = host
            .split_once(':')
            .map_or((host, None), |(n, p)| (n, Some(p)));
        ensure!(safe_name(name), "Invalid SSH host");
        (name, port)
    };
    let port = if let Some(p) = port {
        ensure!(p.bytes().all(|b| b.is_ascii_digit()), "Invalid SSH port");
        Some(
            p.parse::<u16>()
                .ok()
                .filter(|n| *n > 0)
                .context("Invalid SSH port")?,
        )
    } else {
        None
    };
    Ok((user, host, port))
}
pub(crate) fn valid_host(host: &str) -> bool {
    split_authority(host).is_ok()
}

impl Endpoint {
    pub fn parse(input: &str) -> Result<Self> {
        let s = input.trim();
        let s = s.strip_prefix("ssh://").unwrap_or(s);
        let auth = s.split_once('/').map_or(s, |(auth, _)| auth);
        let (user, name, port) = split_authority(auth)?;
        let directory = &s[auth.len()..];
        Self::new(name, user, port, directory)
    }
    pub fn from_fields(fields: [&str; 4]) -> Result<Self> {
        let [name, user, port, path] = fields;
        let name = name.trim();
        let name = name
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(name);
        let port = port.trim();
        let port = if port.is_empty() {
            None
        } else {
            ensure!(port.bytes().all(|b| b.is_ascii_digit()), "Invalid SSH port");
            Some(port.parse().context("Invalid SSH port")?)
        };
        Self::new(name, user.trim(), port, path)
    }
    fn new(name: &str, user: &str, port: Option<u16>, directory: &str) -> Result<Self> {
        ensure!(
            safe_name(name) || name.parse::<Ipv6Addr>().is_ok(),
            "Invalid SSH host"
        );
        ensure!(user.is_empty() || safe_name(user), "Invalid SSH username");
        ensure!(port != Some(0), "Invalid SSH port");
        ensure!(
            directory.is_empty() || directory.starts_with('/'),
            "Use an absolute remote directory"
        );
        if directory.chars().any(char::is_control)
            || directory.contains('\\')
            || directory.split('/').any(|p| p == "..")
        {
            bail!("Invalid remote path")
        }
        ensure!(
            user.len() + name.len() <= 512 && directory.len() <= 4096,
            "SSH address too long"
        );
        Ok(Self {
            name: name.into(),
            user: user.into(),
            port,
            directory: (!directory.is_empty()).then(|| directory.into()),
        })
    }
    pub fn authority(&self) -> String {
        let mut out = String::new();
        if !self.user.is_empty() {
            out.push_str(&self.user);
            out.push('@')
        }
        if self.name.contains(':') {
            out.push('[');
            out.push_str(&self.name);
            out.push(']')
        } else {
            out.push_str(&self.name)
        }
        if let Some(p) = self.port {
            out.push(':');
            out.push_str(&p.to_string())
        }
        out
    }
    pub fn uri(&self) -> String {
        format!(
            "ssh://{}{}",
            self.authority(),
            self.directory.as_deref().unwrap_or_default()
        )
    }
}

pub(crate) fn server_key(authority: &str) -> PathBuf {
    // Appending "a:2222" via Path::join could replace the prefix with
    // a Windows drive-relative path. Treat it as one virtual component.
    PathBuf::from(format!(
        "\0violet-ssh{}{authority}",
        std::path::MAIN_SEPARATOR
    ))
}

pub(crate) fn ssh_destination(
    cmd: &mut Command,
    authority: &str,
    auth: Option<Auth>,
    sftp: bool,
) -> Result<()> {
    let (user, host, port) = split_authority(authority)?;
    cmd.args([
        "-T",
        "-oConnectTimeout=10",
        "-oFingerprintHash=sha256",
        "-oClearAllForwardings=yes",
    ]);
    if let Some(auth) = auth {
        cmd.args([
            "-oBatchMode=no",
            "-oStrictHostKeyChecking=ask",
            "-oNumberOfPasswordPrompts=1",
        ]);
        match auth {
            Auth::Auto => {}
            Auth::Key => {
                cmd.arg("-oPreferredAuthentications=publickey");
            }
            Auth::Password => {
                cmd.args([
                    "-oPreferredAuthentications=password,keyboard-interactive",
                    "-oPasswordAuthentication=yes",
                ]);
            }
        }
    } else {
        cmd.args(["-oBatchMode=yes", "-oStrictHostKeyChecking=yes"]);
    }
    if !user.is_empty() {
        cmd.args(["-l", user]);
    }
    if let Some(port) = port {
        cmd.arg("-p").arg(port.to_string());
    }
    if sftp {
        cmd.arg("-s");
    }
    cmd.args(["--", host]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn port_is_part_of_identity_and_separate_from_command_arguments() {
        for uri in [
            "ssh://me@lab:2222/项目 1",
            "ssh://a:22/demo",
            "ssh://me@[::1]:2222/",
        ] {
            let spec = Endpoint::parse(uri).unwrap();
            assert_eq!(spec.uri(), uri);
            let p = remote_root(uri).unwrap();
            assert_eq!(display_path(&p), uri);
            let mut cmd = Command::new("ssh");
            ssh_destination(&mut cmd, host(&p).unwrap(), Some(Auth::Auto), true).unwrap();
            assert_eq!(cmd.get_args().last().unwrap(), spec.name.as_str());
        }
        assert_ne!(
            remote_root("ssh://lab:2222/x").unwrap(),
            remote_root("ssh://lab/x").unwrap()
        );
        for bad in [
            "u:pass@host",
            "x@h@foo",
            "-p22",
            "h:0",
            "h:99999",
            "h:22/../bad",
            "a\\b",
            "ssh://me@lab\nxyz/",
        ] {
            assert!(Endpoint::parse(bad).is_err(), "{bad}")
        }
        assert_eq!(Endpoint::parse("lab").unwrap().directory, None);
    }
}
