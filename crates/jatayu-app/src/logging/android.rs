//! An app's standard output goes nowhere on Android, so the log goes to
//! logcat, under the tag `Jatayu`. See [`Logcat`].

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::SubscriberBuilder;
use tracing_subscriber::fmt::format::{DefaultFields, Format};

pub(super) fn init(log: SubscriberBuilder<DefaultFields, Format, EnvFilter>) {
    log.with_writer(Logcat).with_ansi(false).without_time().init();
}

/// Where this process's log goes on Android: logcat, under the tag
/// `Jatayu`. Without this `adb logcat` would show nothing of ours.
struct Logcat;

mod logcat {
    use std::ffi::{CString, c_char, c_int};
    use tracing::{Level, Metadata};
    use tracing_subscriber::fmt::MakeWriter;

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }

    /// One event's line, written to logcat when the formatter is done with
    /// it.
    pub struct Line {
        priority: c_int,
        bytes: Vec<u8>,
    }

    impl std::io::Write for Line {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Line {
        fn drop(&mut self) {
            let text = String::from_utf8_lossy(&self.bytes);
            let text = text.trim_end().replace('\0', " ");
            if text.is_empty() {
                return;
            }
            let Ok(text) = CString::new(text) else { return };
            // SAFETY: both are NUL-terminated strings that outlive the call,
            // which copies them.
            unsafe {
                __android_log_write(self.priority, c"Jatayu".as_ptr(), text.as_ptr());
            }
        }
    }

    /// Android's own priorities: `android/log.h`.
    fn priority(level: &Level) -> c_int {
        match *level {
            Level::ERROR => 6,
            Level::WARN => 5,
            Level::INFO => 4,
            Level::DEBUG => 3,
            Level::TRACE => 2,
        }
    }

    impl<'a> MakeWriter<'a> for super::Logcat {
        type Writer = Line;

        fn make_writer(&'a self) -> Line {
            Line { priority: priority(&Level::INFO), bytes: Vec::new() }
        }

        fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Line {
            Line { priority: priority(meta.level()), bytes: Vec::new() }
        }
    }
}
