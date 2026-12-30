//! Optional hints for a page-cold, layout-profiled Linux executable. The
//! training tool selects blocks from the program itself, never a document.
use std::{fs::File, os::fd::AsRawFd};

const BLOCK: usize = 128 << 10;
const MAX_BLOCKS: usize = 112;
const PAGES_PER_BLOCK: usize = BLOCK / 4096;

fn mostly_cold(flags: &[u8]) -> bool {
    let resident: usize = flags.iter().map(|b| usize::from(b & 1)).sum();
    resident * 2 < flags.len()
}

// Loading the process can fault in any one of the ordered code blocks.
// Inspect the whole bounded range in one query, without reading its contents.
fn cold(file: &File, first: usize, last: usize) -> bool {
    let Some(span) = last.checked_sub(first).filter(|n| *n < MAX_BLOCKS) else {
        return false;
    };
    let blocks = span + 1;
    let length = blocks * BLOCK;
    let mut flags = [0u8; MAX_BLOCKS * PAGES_PER_BLOCK];
    let pages = &mut flags[..blocks * PAGES_PER_BLOCK];
    // SAFETY: no code dereferences this private mapping. mincore writes one
    // byte per 4 KiB page on Linux x86-64. Release the mapping on both paths.
    unsafe {
        let addr = libc::mmap(
            std::ptr::null_mut(),
            length,
            libc::PROT_NONE,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            (first * BLOCK) as libc::off_t,
        );
        if addr == libc::MAP_FAILED {
            return false;
        }
        let ok = libc::mincore(addr, length, pages.as_mut_ptr()) == 0;
        libc::munmap(addr, length);
        ok && mostly_cold(pages)
    }
}

#[cfg(violet_startup_plan)]
pub(super) fn run() {
    unsafe extern "C" {
        static violet_startup_plan: [u8; 512];
    }
    // SAFETY: tools/startup-pages.mjs links a 512-byte read-only array into
    // profiled and training binaries, even when the plan is empty.
    let Ok(plan) = std::str::from_utf8(unsafe { &violet_startup_plan }) else {
        return;
    };
    if std::env::var_os("VIOLET_READAHEAD").is_some_and(|v| v == "0") {
        return;
    }
    let (Some(first), Some(last)) = (plan.find('t'), plan.rfind('t')) else {
        return;
    };
    let Ok(file) = File::open("/proc/self/exe") else {
        return;
    };
    if !cold(&file, first, last) {
        return;
    }
    // A single large WILLNEED is commonly capped by the device read-ahead
    // window. Queue bounded requests, without faulting in or pinning pages.
    for (i, _) in plan
        .bytes()
        .enumerate()
        .filter(|(_, b)| matches!(b, b'r' | b't' | b'x'))
        .take(MAX_BLOCKS)
    {
        // SAFETY: valid descriptor owned here, offsets bounded by plan length.
        unsafe {
            libc::posix_fadvise(
                file.as_raw_fd(),
                (i * BLOCK) as libc::off_t,
                BLOCK as libc::off_t,
                libc::POSIX_FADV_WILLNEED,
            );
        }
    }
}

#[test]
fn startup_residency_does_not_depend_on_one_linked_block() {
    let mut pages = [0u8; 43 * PAGES_PER_BLOCK];
    let middle = 21 * PAGES_PER_BLOCK;
    pages[middle + 15..middle + PAGES_PER_BLOCK].fill(1);
    assert!(mostly_cold(&pages));
    pages[..middle].fill(1);
    assert!(!mostly_cold(&pages));
    pages.fill(1);
    pages[middle..middle + PAGES_PER_BLOCK].fill(0);
    assert!(!mostly_cold(&pages));
    assert!(!mostly_cold(&[0, 1]));
    assert!(mostly_cold(&[0x80, 0x80, 0x81]));
    let file = tempfile::tempfile().unwrap();
    assert!(!cold(&file, 2, 1));
    assert!(!cold(&file, 0, MAX_BLOCKS));
}
