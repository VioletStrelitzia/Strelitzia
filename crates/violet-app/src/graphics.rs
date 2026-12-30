//! Linux loader policy. Keep GPUI's full adapter discovery as a one-shot fallback.
use std::{env, fs, os::unix::process::CommandExt, path::Path, process::Command};

const EGL: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
const SELECT: &str = "VK_LOADER_DRIVERS_SELECT";
const MODE: &str = "VIOLET_GPU";
const INTEL: [&str; 2] = [
    "/usr/share/vulkan/icd.d/intel_icd.json",
    "/usr/share/vulkan/icd.d/intel_icd.x86_64.json",
];

fn integrated_display() -> bool {
    let Ok(nodes) = fs::read_dir("/sys/class/drm") else {
        return false;
    };
    nodes.flatten().any(|node| {
        let name = node.file_name();
        if !name.as_encoded_bytes().starts_with(b"renderD") {
            return false;
        }
        let Ok(pci) = node.path().join("device").canonicalize() else {
            return false;
        };
        // Intel integrated display controllers occupy device 02 on the root bus.
        let property = |key: &str| fs::read_to_string(pci.join(key)).unwrap_or_default();
        pci.ends_with("0000:00:02.0")
            && property("vendor").trim() == "0x8086"
            && property("boot_vga").trim() == "1"
            && fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(Path::new("/dev/dri").join(name))
                .is_ok()
    })
}

fn this_process() -> Command {
    let mut command = Command::new("/proc/self/exe");
    let mut args = env::args_os();
    if let Some(name) = args.next() {
        command.arg0(name);
    }
    command.args(args);
    command
}

// Called from main before tracing, GPUI, the async executors or any file
// workers. Keep the exec path for non-glibc systems, injected libraries and
// processes where libc cannot establish that we are the only thread.
#[cfg(target_env = "gnu")]
fn configure_at_startup(manifest: &std::ffi::OsStr) -> bool {
    if ["LD_PRELOAD", "LD_AUDIT", "VIOLET_GPU_REEXEC"]
        .iter()
        .any(|s| env::var_os(s).is_some())
    {
        return false;
    }
    // SAFETY: this is the char object from <sys/single_threaded.h>.
    // Resolve it optionally so a build on older glibc still works.
    let flag = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"__libc_single_threaded".as_ptr()) };
    if flag.is_null() || unsafe { *flag.cast::<libc::c_char>() } == 0 {
        return false;
    }
    // SAFETY: glibc guarantees a single-threaded process here. No other
    // thread can access environ, and nothing between the check and these
    // calls starts a thread. Only variables absent in the caller are added.
    unsafe {
        env::set_var(MODE, "intel-first");
        env::set_var(EGL, "");
        env::set_var(SELECT, manifest);
    }
    if env::var_os("VIOLET_TRACE").is_some() {
        eprintln!("violet: integrated loader configured in process");
    }
    true
}

pub(super) fn prepare() {
    // A supplied Wayland socket cannot be reused on a second connection.
    if [
        MODE,
        EGL,
        SELECT,
        "__EGL_VENDOR_LIBRARY_DIRS",
        "WAYLAND_SOCKET",
        "VK_LOADER_DRIVERS_ENABLE",
        "__NV_PRIME_RENDER_OFFLOAD_PROVIDER",
        "VK_LOADER_DRIVERS_DISABLE",
        "VK_ICD_FILENAMES",
        "VK_ADD_DRIVER_FILES",
        "GPUI_DEVICE_ID",
        "DRI_PRIME",
        "MESA_VK_DEVICE_SELECT",
        "__NV_PRIME_RENDER_OFFLOAD",
        "LIBGL_ALWAYS_SOFTWARE",
        "WGPU_BACKEND",
    ]
    .iter()
    .any(|key| env::var_os(key).is_some())
    {
        return;
    }
    if env::var_os("WAYLAND_DISPLAY").is_none() && env::var_os("DISPLAY").is_none() {
        return;
    }
    let requested = env::var_os("VK_DRIVER_FILES");
    let Some(manifest) = INTEL
        .into_iter()
        .map(Path::new)
        .find(|path| {
            requested
                .as_deref()
                .is_none_or(|file| file == path.as_os_str())
                && path.is_file()
        })
        .and_then(Path::file_name)
    else {
        return;
    };
    if !integrated_display() {
        return;
    }

    // GPUI 0.3 creates Vulkan and GL together. An empty EGL list avoids
    // initializing unused vendors.
    #[cfg(target_env = "gnu")]
    if configure_at_startup(manifest) {
        return;
    }
    let err = this_process()
        .env(MODE, "intel-first")
        .env(EGL, "")
        .env(SELECT, manifest)
        .exec();
    tracing::warn!("Could not select integrated graphics: {err}");
}

pub(super) fn active() -> bool {
    env::var(MODE).as_deref() == Ok("intel-first") && env::var(EGL).as_deref() == Ok("")
}

pub(super) fn restore(command: &mut Command) {
    if active() {
        command.env_remove(MODE).env_remove(SELECT).env_remove(EGL);
    }
}

// Desktop handlers must not inherit Violet's private loader policy.
pub(super) async fn open_url(url: &str) -> bool {
    for mut command in open::commands(url) {
        restore(&mut command);
        if async_process::Command::from(command)
            .status()
            .await
            .is_ok_and(|s| s.success())
        {
            return true;
        }
    }
    false
}

pub(super) fn retry() {
    if active() {
        let mut command = this_process();
        restore(&mut command);
        let err = command.env(MODE, "system").exec();
        tracing::error!("Could not restart with system graphics: {err}");
    }
}
