//! A new private channel for each interactive SSH launch. Only the address
//! and an ephemeral request ticket reach the child environment. Secret bytes
//! go to one OpenSSH invocation over its inherited answer pipe.
use super::*;
use std::{
    io::{self, Read, Write},
    process::Command,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
};
use zeroize::Zeroizing;
#[cfg(unix)]
#[path = "unix.rs"]
mod ipc;
#[cfg(windows)]
#[path = "windows.rs"]
mod ipc;
const CHANNEL: &str = "STRELITZIA_ASKPASS_CHANNEL";
const TICKET: &str = "STRELITZIA_ASKPASS_TICKET";
pub const LIMIT: usize = 1023;
const PROMPT: usize = 8192;
const POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question {
    Trust,
    Permission,
    Password,
    Passphrase,
    Challenge,
}
pub struct Prompt {
    pub id: u64,
    pub kind: Question,
    pub message: String,
    pub reply: mpsc::SyncSender<Zeroizing<String>>,
}
fn kind(prompt: &str, confirm: bool) -> Question {
    // OpenSSH 10.2 puts the SHA256 fingerprint on its own line. Older
    // clients put it after "is" on the same line. A trust decision is
    // never an invitation to enter a password.
    if prompt.contains("The authenticity of host ")
        && prompt.contains("key fingerprint is")
        && prompt.contains("SHA256:")
        && prompt.contains("continue connecting (yes/no")
    {
        Question::Trust
    } else if confirm {
        Question::Permission
    } else if prompt.starts_with("Enter passphrase for key ") {
        Question::Passphrase
    } else if prompt
        .trim_end()
        .to_ascii_lowercase()
        .ends_with("password:")
    {
        Question::Password
    } else {
        Question::Challenge
    }
}

fn random_ticket() -> io::Result<String> {
    let mut raw = [0; 24];
    getrandom::fill(&mut raw).map_err(|_| io::Error::other("Random source unavailable"))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}
fn send(stream: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}
fn receive(stream: &mut impl Read, limit: usize) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut n = [0; 4];
    stream.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n == 0 || n > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Zeroizing::new(vec![0; n]);
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Called before GUI, logging, argument parsing, modules and session restore.
pub(crate) fn helper() -> Option<bool> {
    let channel = std::env::var_os(CHANNEL)?;
    Some(answer(channel).is_ok())
}
fn answer(channel: std::ffi::OsString) -> io::Result<()> {
    let ticket = std::env::var(TICKET).map_err(|_| io::ErrorKind::InvalidData)?;
    if ticket.len() != 48 || !ticket.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let question = std::env::args_os()
        .nth(1)
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_string_lossy()
        .into_owned();
    let hint = std::env::var("SSH_ASKPASS_PROMPT").unwrap_or_default();
    if hint == "none" {
        return Ok(());
    }
    if question.len() > PROMPT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut stream = ipc::client(&channel)?;
    send(&mut stream, ticket.as_bytes())?;
    send(&mut stream, &[u8::from(hint == "confirm")])?;
    send(&mut stream, question.as_bytes())?;
    let value = receive(&mut stream, LIMIT)?;
    if value.iter().any(|b| matches!(b, b'\r' | b'\n' | 0)) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut out = io::stdout().lock();
    out.write_all(&value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    // Acknowledge consumption before Windows releases the named pipe.
    let _ = stream.write_all(&[1]);
    Ok(())
}

struct Listener {
    id: u64,
    events: async_channel::Sender<Event>,
    ticket: String,
    done: Cancel,
    cancel: Cancel,
}
impl Listener {
    fn stopped(&self) -> bool {
        self.done.stopped()
    }
    fn cancelled(&self) -> bool {
        if self.events.is_closed() {
            self.cancel.stop()
        }
        self.cancel.stopped()
    }
    fn handle(&self, mut stream: impl Read + Write) -> io::Result<()> {
        let ticket = receive(&mut stream, 48)?;
        if ticket.as_slice() != self.ticket.as_bytes() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let confirm = receive(&mut stream, 1)?[0] == 1;
        let raw = receive(&mut stream, PROMPT)?;
        let message = String::from_utf8_lossy(&raw)
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect::<String>();
        let (reply, answer) = mpsc::sync_channel(1);
        let request = Prompt {
            id: self.id,
            kind: kind(&message, confirm),
            message,
            reply,
        };
        if self.events.try_send(Event::Prompt(request)).is_err() {
            self.cancel.stop();
        }
        // If the dialog closes, keep the answer pipe open until the SSH
        // child's kill-on-drop has run. An early EOF can otherwise trigger
        // a second method with an empty answer on keyboard-interactive hosts.
        while !self.stopped() {
            if self.cancelled() {
                thread::sleep(POLL);
                continue;
            }
            match answer.recv_timeout(POLL) {
                Ok(value) => {
                    send(&mut stream, value.as_bytes())?;
                    let _ = stream.read_exact(&mut [0; 1]);
                    return Ok(());
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => self.cancel.stop(),
            }
        }
        Err(io::ErrorKind::Interrupted.into())
    }
}

/// The worker owns the listener only until SSH finishes authentication.
/// Never keep a helper, a sign-in agent, or a listener alive while idle.
pub(super) fn run<R>(
    id: u64,
    cancel: Cancel,
    events: &async_channel::Sender<Event>,
    start: impl FnOnce(&dyn Fn(&mut Command)) -> anyhow::Result<R>,
) -> anyhow::Result<R> {
    let exe = std::env::current_exe()?;
    let ticket = random_ticket()?;
    let mut channel = ipc::Channel::new(&random_ticket()?)?;
    let address = channel.address();
    let done = Cancel::default();
    let listener = Listener {
        id,
        events: events.clone(),
        ticket: ticket.clone(),
        done: done.clone(),
        cancel,
    };
    let worker = thread::Builder::new()
        .name("strelitzia-prompt".into())
        .spawn(move || {
            while !listener.stopped() {
                if listener.cancelled() {
                    thread::sleep(POLL);
                    continue;
                }
                match channel.accept() {
                    Ok(Some(stream)) => {
                        let _ = listener.handle(stream);
                    }
                    Ok(None) => thread::sleep(POLL),
                    Err(_) => break,
                }
            }
        })?;
    let guard = Guard(done, Some(worker));
    let result = start(&|cmd| {
        cmd.env("SSH_ASKPASS", &exe)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env(CHANNEL, &address)
            .env(TICKET, &ticket);
    });
    drop(guard);
    result
}
struct Guard(Cancel, Option<thread::JoinHandle<()>>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.stop();
        if let Some(w) = self.1.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_local_trust_question_and_arbitrary_server_text() {
        assert_eq!(
            kind(
                "The authenticity of host 'box' can't be established.\nED25519 key fingerprint is SHA256:test.\nAre you sure you want to continue connecting (yes/no/[fingerprint])?",
                false
            ),
            Question::Trust
        );
        assert_eq!(
            kind(
                "The authenticity of host 'lab' can't be established.\nED25519 key fingerprint is:\nSHA256:test\nAre you sure you want to continue connecting (yes/no/[fingerprint])?",
                false
            ),
            Question::Trust
        );
        assert_eq!(kind("Fingerprint password:", false), Question::Password);
        assert_eq!(kind("confirm?", false), Question::Challenge);
        assert!(receive(&mut &[0xffu8; 4][..], LIMIT).is_err());
    }
}
