//! The loader validates this module's complete digest before entering.
#[unsafe(no_mangle)]
pub extern "C" fn violet_module_v1() -> *const std::ffi::c_void {
    violet_records::abi::module_api()
}
