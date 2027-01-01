//! Optional cross-process markers. No user data or window titles.
pub fn enabled() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("VIOLET_INTERACTION_TRACE").is_some())
}

// A measurement switch, independent of documents, grammar and profiles.
pub fn paced() -> bool {
    static PACED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PACED.get_or_init(|| {
        !(enabled()
            && std::env::var_os("VIOLET_PACE").as_deref() == Some(std::ffi::OsStr::new("0")))
    })
}

#[inline]
pub fn mark(stage: &'static str, ticket: u32) {
    if enabled() {
        emit(stage, ticket);
    }
}

#[cold]
fn emit(stage: &str, ticket: u32) {
    if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        eprintln!(
            "violet-frame {stage} us={} ticket={ticket}",
            now.as_micros()
        );
    }
}
