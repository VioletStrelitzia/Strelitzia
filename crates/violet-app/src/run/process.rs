//! One short-lived worker per explicit run. A bounded channel batches output
//! independently of the file / parse queues, including when the UI is busy.
use super::*;
use anyhow::{Context as _, Result, bail, ensure};
use async_channel::{Receiver, Sender};
use std::{io::Write, process::Stdio, thread};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::{mpsc, oneshot},
};

const OUTPUT_BYTES: usize = 256 << 10;
const TIMEOUT: Duration = Duration::from_secs(120);
pub(super) const INPUT_BYTES: usize = 8192;

pub(super) struct Source {
    pub path: PathBuf,
    pub hash: Digest,
    pub snapshot: Option<Rope>,
    pub runner: &'static Runner,
    pub install: bool,
}

pub(super) enum Notice {
    Compiling,
    Executing,
    Output([Vec<u8>; 2]),
    End(Result<Option<i32>, String>),
}

pub(super) struct Process {
    stop: Option<oneshot::Sender<()>>,
    pub input: Option<mpsc::Sender<String>>,
    thread: Option<thread::JoinHandle<()>>,
    pub events: Receiver<Notice>,
}

impl Process {
    pub fn start(source: Source) -> Result<Self> {
        let (tx, events) = async_channel::bounded(4);
        let (stop, cancel) = oneshot::channel();
        let (input, lines) = mpsc::channel(8);
        let thread = thread::Builder::new()
            .name("local run".into())
            .spawn(move || {
                let result = (|| -> Result<_> {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    runtime.block_on(async {
                        tokio::select! {
                            biased;
                            _ = cancel => bail!("Stopped"),
                            _ = tokio::time::sleep(TIMEOUT) => bail!("Run timed out"),
                            result = execute(source, &tx, lines) => result,
                        }
                    })
                })();
                let _ = tx.send_blocking(Notice::End(result.map_err(|e| e.to_string())));
            })?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            events,
            input: Some(input),
        })
    }
    pub fn stop(&mut self) {
        self.input.take();
        if let Some(signal) = self.stop.take() {
            let _ = signal.send(());
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.events.close();
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn execute(
    source: Source,
    tx: &Sender<Notice>,
    lines: mpsc::Receiver<String>,
) -> Result<Option<i32>> {
    let Source {
        path,
        hash,
        snapshot,
        runner,
        install,
    } = source;
    if install {
        runner.install()?;
    }
    let recipe = runner.load()?;
    let tools = if cfg!(windows) && !recipe.windows.is_empty() {
        &recipe.windows
    } else {
        &recipe.tools
    };
    let exe = tools
        .iter()
        .find_map(|name| ws::utility::executable(name).ok())
        .context("Runtime or compiler not found on PATH")?;
    let temp = (snapshot.is_some() || recipe.compile)
        .then(|| tempfile::Builder::new().prefix("strelitzia-run-").tempdir())
        .transpose()?;
    let cwd = if path.is_absolute() {
        path.parent().context("Choose a local source file")?
    } else {
        ensure!(
            path.components().count() == 1 && snapshot.is_some(),
            "Choose a local source file"
        );
        temp.as_ref().unwrap().path()
    };
    let file = if let Some(text) = snapshot {
        let file = temp
            .as_ref()
            .unwrap()
            .path()
            .join(path.file_name().context("Missing source name")?);
        let mut writer = std::io::BufWriter::new(fs::File::create_new(&file)?);
        for chunk in text.chunks() {
            writer.write_all(chunk.as_bytes())?;
        }
        writer.flush()?;
        file
    } else {
        ensure!(
            path.symlink_metadata()?.is_file() && ws::fingerprint(&path)? == hash,
            "File changed on disk. Reopen it before running."
        );
        path.clone()
    };
    let output = temp.as_ref().map(|dir| {
        dir.path()
            .join(format!("program{}", std::env::consts::EXE_SUFFIX))
    });
    let mut command = Command::new(exe);
    for arg in recipe.arguments {
        match arg {
            "{source}" => command.arg(&file),
            "{output}" => command.arg(output.as_ref().context("Missing build directory")?),
            flag => command.arg(flag),
        };
    }
    let mut left = OUTPUT_BYTES;
    if recipe.compile {
        tx.send(Notice::Compiling).await?;
        let code = stage(command, cwd, None, tx, &mut left).await?;
        if code != Some(0) {
            return Ok(code);
        }
        command = Command::new(output.context("Missing build directory")?);
    }
    tx.send(Notice::Executing).await?;
    stage(command, cwd, Some(lines), tx, &mut left).await
}

async fn write_input(mut stdin: tokio::process::ChildStdin, mut lines: mpsc::Receiver<String>) {
    while let Some(mut line) = lines.recv().await {
        line.push('\n');
        if stdin.write_all(line.as_bytes()).await.is_err() {
            break;
        }
    }
}

async fn stage(
    mut cmd: Command,
    cwd: &Path,
    lines: Option<mpsc::Receiver<String>>,
    tx: &Sender<Notice>,
    left: &mut usize,
) -> Result<Option<i32>> {
    #[cfg(target_os = "linux")]
    graphics::restore(cmd.as_std_mut());
    #[cfg(unix)]
    cmd.process_group(0);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    let mut child = cmd
        .current_dir(cwd)
        .kill_on_drop(true)
        .env("NO_COLOR", "1")
        .stdin(if lines.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let group = Group::attach(&child)?;
    let mut stdout = child.stdout.take().context("Missing output pipe")?;
    let mut stderr = child.stderr.take().context("Missing error pipe")?;
    let input = child.stdin.take().zip(lines);
    let forward = async move {
        if let Some((pipe, lines)) = input {
            write_input(pipe, lines).await;
        }
        std::future::pending::<()>().await
    };
    tokio::pin!(forward);
    let mut group = Some(group);
    let mut out = [0; 4096];
    let mut err = [0; 4096];
    let mut open = [true; 2];
    let mut batch: [Vec<u8>; 2] = Default::default();
    let mut status = None;
    let mut tick = tokio::time::interval(Duration::from_millis(32));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    while open[0] || open[1] || status.is_none() {
        let chunk = tokio::select! {
            result = child.wait(), if status.is_none() => {
                status = Some(result?.code());
                // Descendants can keep the pipes open after the main program exits.
                group.take();
                None
            }
            n = stdout.read(&mut out), if open[0] => Some((0, &out[..n?])),
            n = stderr.read(&mut err), if open[1] => Some((1, &err[..n?])),
            _ = tick.tick(), if !batch[0].is_empty() || !batch[1].is_empty() => None,
            _ = &mut forward => unreachable!(),
        };
        if let Some((stream, data)) = chunk {
            open[stream] = !data.is_empty();
            let count = data.len().min(*left);
            batch[stream].extend_from_slice(&data[..count]);
            *left -= count;
            if count != data.len() {
                tx.send(Notice::Output(batch)).await?;
                bail!("Output limit reached. Program stopped.");
            }
            // The last pipe can reach EOF after wait() has already completed.
            // Flush on either EOF, even if the batching timer never fired.
            if !data.is_empty() && batch[0].len() + batch[1].len() < 8192 {
                continue;
            }
        }
        if batch.iter().any(|part| !part.is_empty()) {
            tx.send(Notice::Output(std::mem::take(&mut batch))).await?;
        }
    }
    Ok(status.flatten())
}

#[cfg(unix)]
struct Group(i32);
#[cfg(unix)]
impl Group {
    fn attach(child: &Child) -> Result<Self> {
        let id = child.id().context("No child process")?;
        ensure!(id > 1 && id <= i32::MAX as u32, "Invalid process id");
        Ok(Self(id as i32))
    }
}
#[cfg(unix)]
impl Drop for Group {
    fn drop(&mut self) {
        // SAFETY: process_group(0) made the spawned process its own group leader.
        unsafe {
            libc::killpg(self.0, libc::SIGKILL);
        }
    }
}

#[cfg(windows)]
struct Group {
    _job: std::os::windows::io::OwnedHandle,
}
#[cfg(windows)]
impl Group {
    fn attach(child: &Child) -> Result<Self> {
        use std::os::windows::io::FromRawHandle;
        use windows::{
            Win32::{Foundation::HANDLE, System::JobObjects::*},
            core::PCWSTR,
        };
        let process = HANDLE(child.raw_handle().context("No child handle")?);
        let flags = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
            BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a fresh job is uniquely owned here. The child handle is borrowed.
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null())?;
            let guard = Self {
                _job: std::os::windows::io::OwnedHandle::from_raw_handle(job.0),
            };
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&flags).cast(),
                size_of_val(&flags) as u32,
            )?;
            AssignProcessToJobObject(job, process)?;
            Ok(guard)
        }
    }
}
