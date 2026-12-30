//! Native Windows smoke and startup sampler. Build separately with rustc.
//! Only creates synthetic files under a new directory and observes windows
//! belonging to the child process it launched. No simulated keyboard input.
#![cfg(windows)]
use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    os::windows::io::AsRawHandle,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    peak_paged: usize,
    paged: usize,
    peak_non_paged: usize,
    non_paged: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
}
type Hwnd = isize;
#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(Hwnd, isize) -> i32, data: isize) -> i32;
    fn GetWindowThreadProcessId(win: Hwnd, pid: *mut u32) -> u32;
    fn IsWindowVisible(win: Hwnd) -> i32;
    fn GetWindowTextW(win: Hwnd, buffer: *mut u16, capacity: i32) -> i32;
    fn GetDpiForWindow(win: Hwnd) -> u32;
    fn PostMessageW(win: Hwnd, msg: u32, w: usize, l: isize) -> i32;
}
#[link(name = "psapi")]
unsafe extern "system" {
    fn GetProcessMemoryInfo(process: isize, mem: *mut Counters, size: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> usize;
}
fn wine() -> bool {
    let module: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: query the already loaded module with terminated static names.
    unsafe {
        GetProcAddress(
            GetModuleHandleW(module.as_ptr()),
            c"wine_get_version".as_ptr().cast(),
        ) != 0
    }
}
struct OwnedWindow {
    pid: u32,
    win: Hwnd,
}
fn owns(pid: u32, win: Hwnd) -> bool {
    let mut actual = 0;
    // SAFETY: valid stack output for one integer. A stale handle yields zero.
    unsafe { GetWindowThreadProcessId(win, &mut actual) != 0 && actual == pid }
}
unsafe extern "system" fn visit(win: Hwnd, data: isize) -> i32 {
    // SAFETY: EnumWindows synchronously invokes this callback on our local state.
    let target = unsafe { &mut *(data as *mut OwnedWindow) };
    if owns(target.pid, win) && unsafe { IsWindowVisible(win) } != 0 {
        // Ignore any auxiliary HWND associated with the same process.
        // SAFETY: the window owner was checked before looking at its title.
        let mut title = [0u16; 32];
        let n = unsafe { GetWindowTextW(win, title.as_mut_ptr(), title.len() as i32) };
        if n <= 0
            || !title[..n as usize]
                .iter()
                .copied()
                .eq("Violet".encode_utf16())
        {
            return 1;
        }
        target.win = win;
        0
    } else {
        1
    }
}
fn window(pid: u32) -> Option<Hwnd> {
    let mut target = OwnedWindow { pid, win: 0 };
    // SAFETY: the reference and its storage outlive the synchronous enumeration.
    unsafe {
        EnumWindows(visit, (&mut target as *mut OwnedWindow) as isize);
    }
    (target.win != 0).then_some(target.win)
}
fn counters(process: &Child) -> io::Result<Counters> {
    let bytes = std::mem::size_of::<Counters>() as u32;
    let mut out = Counters {
        size: bytes,
        ..Default::default()
    };
    // SAFETY: the handle is borrowed from the live child and the size matches
    // the PROCESS_MEMORY_COUNTERS_EX layout above.
    if unsafe { GetProcessMemoryInfo(process.as_raw_handle() as isize, &mut out, bytes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(out)
}
struct Run(Child);
impl Drop for Run {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
fn launch(
    exe: &Path,
    root: &Path,
    task: &str,
    file: &Path,
    round: u32,
    staged: bool,
    compat: bool,
) -> io::Result<()> {
    let start = Instant::now();
    let mut run = Run(Command::new(exe)
        .arg(file)
        .current_dir(root)
        .env("APPDATA", root.join("config"))
        .env("LOCALAPPDATA", root.join("state"))
        .env("VIOLET_TRACE", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?);
    let p = &mut run.0;
    let stream = p.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            for (id, key) in [
                "window ready",
                "root entries painted",
                "first document paint",
                "editor ready",
            ]
            .iter()
            .enumerate()
            {
                if line.contains(*key) {
                    let _ = tx.send((id, start.elapsed().as_micros()));
                }
            }
        }
    });
    let mut markers = [0; 4];
    let mut visible = None;
    loop {
        if p.try_wait()?.is_some() || start.elapsed() > Duration::from_secs(25) {
            return Err(io::Error::other(format!(
                "startup failed: {task}, markers {markers:?}"
            )));
        }
        if visible.is_none()
            && let Some(win) = window(p.id())
        {
            visible = Some((win, start.elapsed().as_micros()));
        }
        for (id, t) in rx.try_iter() {
            if markers[id] == 0 {
                markers[id] = t
            }
        }
        if visible.is_some() && markers[if task == "empty" { 1 } else { 3 }] > 0 {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let (win, visible) = visible.unwrap();
    let ready = markers[if task == "empty" { 1 } else { 3 }];
    let paint = markers[if task == "empty" { 1 } else { 2 }];
    if paint == 0 {
        return Err(io::Error::other("No paint marker"));
    }
    for ms in if staged {
        &[600, 5000, 30000][..]
    } else {
        &[600][..]
    } {
        thread::sleep(
            (Duration::from_micros(ready as u64) + Duration::from_millis(*ms))
                .saturating_sub(start.elapsed()),
        );
        if p.try_wait()?.is_some() || !owns(p.id(), win) {
            return Err(io::Error::other("Window closed unexpectedly"));
        }
        let memory = counters(p)?;
        // SAFETY: the window is owned by this still-running process.
        let dpi = unsafe { GetDpiForWindow(win) };
        println!(
            "{},{task},{round},{},{paint},{ready},{visible},{dpi},{ms},{},{},{},{},{}",
            if compat { "wine" } else { "windows" },
            markers[0],
            start.elapsed().as_micros(),
            memory.working_set,
            memory.private,
            memory.peak_working_set,
            memory.faults
        );
    }
    // SAFETY: post WM_CLOSE only to the synthetic child's own window.
    if !owns(p.id(), win) || unsafe { PostMessageW(win, 0x0010, 0, 0) } == 0 {
        return Err(io::Error::other("Cannot close child"));
    }
    let closing = Instant::now();
    while p.try_wait()?.is_none() && closing.elapsed() < Duration::from_secs(8) {
        thread::sleep(Duration::from_millis(10));
    }
    match p.try_wait()? {
        None => {
            return Err(io::Error::other(format!(
                "Close timeout for {task} round {round}, pid {} window {win}",
                p.id()
            )));
        }
        Some(s) if !s.success() => {
            return Err(io::Error::other(format!(
                "Exit for {task} round {round}: {s}"
            )));
        }
        _ => {}
    }
    let _ = reader.join();
    Ok(())
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().collect();
    if !(2..=4).contains(&args.len()) {
        return Err(io::Error::other(
            "Usage: violet-probe.exe PATH_TO_VIOLET.EXE [1..50] [--stages]",
        ));
    }
    let count = if args.len() >= 3 {
        args[2].to_str().and_then(|s| s.parse().ok()).unwrap_or(0)
    } else {
        3
    };
    let staged = args.len() == 4;
    if !(1..=50).contains(&count) || (staged && args[3] != "--stages") {
        return Err(io::Error::other("Invalid arguments"));
    }
    let exe = env::current_dir()?.join(&args[1]);
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = env::temp_dir().join(format!("Violet-bench-{}-{seed}", std::process::id()));
    fs::create_dir(&root)?;
    let result = (|| {
        let empty = root.join("Empty");
        let note = root.join("测量.md");
        let large = root.join("10MiB.txt");
        fs::create_dir(&empty)?;
        fs::write(
            &note,
            "# 第一章\n\n- [ ] 坐标 $P(x,y)$ 与参数 $\\sigma$。\n\n".repeat(100),
        )?;
        fs::write(&large, "0123456789abcde\n".repeat(655360))?;
        let compat = wine();
        println!(
            "runtime,task,round,window_us,paint_us,ready_us,window_visible_us,dpi,stage_ms,sampled_us,working_set_bytes,private_bytes,peak_working_set_bytes,page_faults"
        );
        for round in 0..=count {
            for (task, path) in [("empty", &empty), ("markdown", &note), ("10MiB", &large)] {
                launch(&exe, &root, task, path, round, staged && round > 0, compat)?;
            }
        }
        Ok(())
    })();
    // This directory was created exclusively by the probe for its own data.
    fs::remove_dir_all(root)?;
    result
}
