//! An iPhone or an iPad. Since iOS 16 an app is told only "iPhone" or "iPad"
//! for the device's name, whatever its owner called it, so the kind is all
//! there is to say. Read from the hardware's model identifier ("iPad13,4"),
//! which needs no main thread; the simulator says which device it is
//! pretending to be.

pub(super) fn device_name() -> String {
    let model = std::env::var("SIMULATOR_MODEL_IDENTIFIER").ok().or_else(hardware_model);
    if model.is_some_and(|m| m.starts_with("iPad")) {
        "An iPad".to_string()
    } else {
        "An iPhone".to_string()
    }
}

/// `hw.machine`, as `sysctl` gives it.
fn hardware_model() -> Option<String> {
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const std::ffi::c_char,
            old: *mut std::ffi::c_void,
            old_len: *mut usize,
            new: *mut std::ffi::c_void,
            new_len: usize,
        ) -> std::ffi::c_int;
    }
    let mut buffer = [0u8; 64];
    let mut len = buffer.len();
    // SAFETY: a NUL-terminated name, and a buffer whose length is passed in
    // and written back; nothing is set.
    let status = unsafe {
        sysctlbyname(
            c"hw.machine".as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let text = &buffer[..len.min(buffer.len())];
    let text = text.split(|b| *b == 0).next().unwrap_or_default();
    Some(String::from_utf8_lossy(text).into_owned())
}
