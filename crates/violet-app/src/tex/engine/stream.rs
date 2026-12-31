//! Read the renderer pipe with cooperative cancellation. Each child gets its own
//! process group, so an abandoned high-resolution crop can release its worker.
use anyhow::{Result, ensure};
use std::{
    io::{self, Read},
    os::unix::io::AsRawFd,
    process::{ChildStdout, Command},
};
use violet_workspace::Cancel;

struct Input<'a> {
    pipe: ChildStdout,
    stop: &'a Cancel,
}
impl Read for Input<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut fd = libc::pollfd {
            fd: self.pipe.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        loop {
            if self.stop.stopped() {
                return Err(io::Error::other("Cancelled"));
            }
            // SAFETY: one initialized pollfd; pipe is borrowed exclusively and open.
            let n = unsafe { libc::poll(&mut fd, 1, 20) };
            if n > 0 {
                return self.pipe.read(buf);
            }
            if n < 0 {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
}

pub(super) fn pipe<T>(
    cmd: &mut Command,
    stop: &Cancel,
    read: impl FnOnce(&mut dyn Read) -> Result<T>,
) -> Result<T> {
    ensure!(!stop.stopped(), "Cancelled");
    read_child(super::launch(cmd)?, stop, read)
}

pub(super) fn read_child<T>(
    mut child: std::process::Child,
    stop: &Cancel,
    read: impl FnOnce(&mut dyn Read) -> Result<T>,
) -> Result<T> {
    let mut input = Input {
        pipe: child.stdout.take().unwrap(),
        stop,
    };
    let result = read(&mut input);
    drop(input);
    // A bounded reader may fail while the child is still producing output.
    if result.is_err() || stop.stopped() {
        // SAFETY: only the unreaped child leader created above can own this positive PGID.
        let id = child.id() as i32;
        if id > 1 {
            unsafe {
                libc::kill(-id, libc::SIGTERM);
            }
        }
        for _ in 0..5 {
            if child.try_wait()?.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        if child.try_wait()?.is_none() && id > 1 {
            // SAFETY: the leader is still our unreaped child. Escalate only in its group.
            unsafe {
                libc::kill(-id, libc::SIGKILL);
            }
        }
        let _ = child.wait();
        anyhow::bail!(if stop.stopped() {
            "Cancelled"
        } else {
            "Invalid page data"
        });
    }
    ensure!(child.wait()?.success(), "Cannot render PDF page");
    result
}

#[test]
fn cancels_a_renderer_that_has_not_written_the_header() {
    use std::time::{Duration, Instant};
    let stop = Cancel::default();
    let token = stop.clone();
    let start = Instant::now();
    let thread = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(35));
        token.stop()
    });
    let result = pipe(Command::new("sleep").arg("4"), &stop, |stream| {
        let mut b = [0];
        stream.read_exact(&mut b)?;
        Ok(())
    });
    thread.join().unwrap();
    assert!(result.is_err() && start.elapsed() < Duration::from_secs(2));
}
