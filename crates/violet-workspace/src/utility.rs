//! Explicit, single-shot tools. Never discover executables or configuration
//! from the file being edited. Input is an unnamed temporary file, not argv.
use super::*;
use anyhow::Context;
use std::{
    io::{Seek, Write},
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncReadExt;

pub fn executable(name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty()
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+')),
        "Invalid tool"
    );
    #[cfg(windows)]
    let leaf = &format!("{name}.exe");
    #[cfg(not(windows))]
    let leaf = name;
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(leaf))
        .find(|p| {
            let Ok(m) = p.metadata() else { return false };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if m.permissions().mode() & 0o111 == 0 {
                    return false;
                }
            }
            m.is_file()
        })
        .with_context(|| format!("Install {name} and add it to PATH"))
}

pub fn run_tool(
    mut command: Command,
    input: Option<&[u8]>,
    limit: usize,
    token: &Cancel,
) -> Result<Vec<u8>> {
    ensure!(!token.stopped(), "Cancelled");
    let work = tempfile::tempdir()?;
    command.current_dir(work.path());
    #[cfg(windows)]
    platform::background(&mut command);
    if let Some(bytes) = input {
        let mut file = tempfile::tempfile_in(work.path())?;
        file.write_all(bytes)?;
        file.rewind()?;
        command.stdin(file);
    } else {
        command.stdin(Stdio::null());
    }
    command
        .env_remove("SYNCTEX_EDITOR")
        .env_remove("SYNCTEX_VIEWER")
        .env("LC_ALL", "C");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async{
        let mut child=tokio::process::Command::from(command).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn()?;
        let mut pipe=child.stdout.take().context("Missing utility output")?.take(limit as u64+1);
        let result=tokio::time::timeout(Duration::from_secs(15),async{
            tokio::select!{
                status=async{
                    let mut bytes=vec![];
                    pipe.read_to_end(&mut bytes).await?;
                    ensure!(bytes.len()<=limit,"Tool output exceeds the limit");
                    ensure!(child.wait().await?.success(),"Tool failed or input was invalid");
                    Ok(bytes)
                }=>status,
                _=async{while !token.stopped(){tokio::time::sleep(Duration::from_millis(45)).await}}=>anyhow::bail!("Cancelled")
            }
        }).await;
        if !matches!(result,Ok(Ok(_))){let _=child.kill().await;}
        result.context("Tool timed out")?
    })
}
