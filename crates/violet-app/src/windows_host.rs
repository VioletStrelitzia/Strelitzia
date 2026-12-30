//! Windows-only integration for the graphical executable and its renderer.
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::{JobObjects::*, Threading::GetCurrentProcess},
        UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
    },
    core::{HSTRING, PCWSTR, w},
};

pub(super) fn set_formula_rendering() {
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteRenderingParams1,
    };
    use windows::core::Interface as _;
    // SAFETY: GPUI initialized DirectWrite for this window. Read only the
    // same process-wide parameters used by the D3D11 text shader. No COM
    // object crosses threads or outlives this call.
    unsafe {
        let Ok(factory) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else {
            return;
        };
        let Ok(params) = factory
            .CreateRenderingParams()
            .and_then(|p| p.cast::<IDWriteRenderingParams1>())
        else {
            return;
        };
        violet_editor::set_text_transfer(params.GetGamma(), params.GetGrayscaleEnhancedContrast());
    }
}

pub(super) fn startup_error(error: &str) {
    let text = HSTRING::from(format!("Strelitzia could not open a window.\n\n{error}"));
    // SAFETY: no parent is needed when window creation failed. Both strings
    // remain valid while the synchronous dialog is on screen.
    unsafe {
        MessageBoxW(None, &text, w!("Strelitzia"), MB_OK | MB_ICONERROR);
    }
}

/// Called before reading any diagram input, only inside the short-lived child.
pub(super) fn limit_renderer() -> anyhow::Result<()> {
    use std::time::Duration;
    let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_PROCESS_TIME,
            PerProcessUserTimeLimit: 30_000_000, // 3 seconds in 100 ns units
            ..Default::default()
        },
        ProcessMemoryLimit: 384 << 20,
        ..Default::default()
    };
    // SAFETY: the limits structure has the Win32 ABI and the job handle is
    // closed exactly once. Membership lasts until this child terminates.
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        let result = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            size_of_val(&limits) as u32,
        )
        .and_then(|()| AssignProcessToJobObject(job, GetCurrentProcess()));
        CloseHandle(job)?;
        result?;
    }
    std::thread::Builder::new()
        .name("diagram timeout".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(1);
        })?;
    Ok(())
}
