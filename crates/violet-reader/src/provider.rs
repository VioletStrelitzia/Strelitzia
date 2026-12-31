//! Bounded output contract for the isolated provider experiment. No runtime plugin discovery.
//! ABI v1: dimensions are pixels in displayed orientation. Tiles are packed, top down.
use crate::pixels::MAX_EDGE;

pub const VERSION: u32 = 1;
pub const GRAY8: u32 = 1;
pub const BGRA8: u32 = 4;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct PageRequest {
    pub page: u32,
    pub page_size: [u32; 2],
    pub origin: [u32; 2],
    pub size: [u32; 2],
    pub format: u32,
}
impl PageRequest {
    pub fn bytes(self) -> Option<usize> {
        if self.page == 0 || !matches!(self.format, GRAY8 | BGRA8) {
            return None;
        }
        for i in 0..2 {
            if !(1..=8192).contains(&self.page_size[i])
                || !(1..=MAX_EDGE).contains(&self.size[i])
                || self.origin[i].checked_add(self.size[i])? > self.page_size[i]
            {
                return None;
            }
        }
        Some((self.size[0] * self.size[1] * self.format) as usize)
    }
}

/// An engine is always called serially. The host owns both input and output.
/// No pointer may be retained past render except the document handle returned by open.
#[repr(C)]
pub struct PdfProviderV1 {
    pub version: u32,
    pub struct_size: u32,
    pub open: unsafe extern "C" fn(*const u8, usize) -> *mut std::ffi::c_void,
    pub render: unsafe extern "C" fn(
        *mut std::ffi::c_void,
        PageRequest,
        *mut u8,
        usize,
        extern "C" fn(usize) -> u8,
        usize,
    ) -> i32,
    pub close: unsafe extern "C" fn(*mut std::ffi::c_void),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_overflow_invalid_format_or_missing_pixel() {
        let mut request = PageRequest {
            page: 1,
            page_size: [8192, 8192],
            origin: [6144, 6144],
            size: [2048, 2048],
            format: BGRA8,
        };
        assert_eq!(request.bytes(), Some(16 << 20));
        request.format = GRAY8;
        assert_eq!(request.bytes(), Some(4 << 20));
        request.format = 3;
        assert_eq!(request.bytes(), None);
        request.format = BGRA8;
        request.origin[0] = u32::MAX;
        assert_eq!(request.bytes(), None);
        request.origin[0] = 6145;
        assert_eq!(request.bytes(), None);
    }
}
