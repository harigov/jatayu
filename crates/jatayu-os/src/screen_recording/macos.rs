//! macOS's Screen Recording permission, through CoreGraphics (10.15).

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub fn allowed() -> bool {
    // SAFETY: takes nothing, answers a `bool`, callable from any thread.
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn request() -> bool {
    // SAFETY: as above.
    unsafe { CGRequestScreenCaptureAccess() }
}
