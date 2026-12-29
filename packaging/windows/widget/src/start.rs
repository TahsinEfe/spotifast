//! Startup for a build linked on a Mac by build-on-mac.sh, which has no
//! Windows C runtime to link. A build on Windows leaves this out.
use std::ffi::c_int;

std::arch::global_asm!(
    ".globl start",
    "start:",
    "sub rsp, 40",
    "xor ecx, ecx",
    "xor edx, edx",
    "call main",
    "mov ecx, eax",
    "call ExitProcess",
);

#[unsafe(no_mangle)]
extern "C" fn __main() {}

#[unsafe(no_mangle)]
extern "C" fn atexit(_handler: *const ()) -> c_int {
    0
}

// Panics abort, so nothing ever unwinds into these.
macro_rules! never_called {
    ($($name:ident)*) => {$(
        #[unsafe(no_mangle)]
        extern "C" fn $name() -> ! {
            std::process::abort()
        }
    )*};
}
never_called!(_GCC_specific_handler _Unwind_GetDataRelBase _Unwind_GetIPInfo
    _Unwind_GetLanguageSpecificData _Unwind_GetRegionStart _Unwind_GetTextRelBase
    _Unwind_Resume _Unwind_SetGR _Unwind_SetIP);

unsafe extern "C" {
    fn sin(x: f64) -> f64;
}

/// A GNU function Windows lacks. The cosine is a shifted sine, since the
/// compiler would turn a sine and cosine pair back into a call to this.
#[unsafe(no_mangle)]
unsafe extern "C" fn sincos(x: f64, sine: *mut f64, cosine: *mut f64) {
    unsafe {
        *sine = sin(x);
        *cosine = sin(x + std::f64::consts::FRAC_PI_2);
    }
}
