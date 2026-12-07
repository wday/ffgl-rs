//! Used to connect the internal FFGL logging system to your rust code.

use std::{
    borrow::Cow,
    ffi::{c_char, CString},
    io,
    sync::{Mutex, Once},
};

use tracing_subscriber::{filter::LevelFilter, util::SubscriberInitExt};

static LOADING_LOGGER: Mutex<Option<FFGLLogger>> = Mutex::new(None);
static PANIC_HOOK_INIT: Once = Once::new();

/// Type of the logging function the host provides to `SetLogCallback`.
/// Uses `extern "system"` (`__stdcall` on Win32, C ABI on x64/Unix) to match `FFGL.h` (`PFNLog`).
#[doc(hidden)]
pub type FFGLLogger = unsafe extern "system" fn(*const c_char);

struct FFGLWriter;

impl io::Write for FFGLWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut text = String::from_utf8_lossy(buf);

        if text.contains('\0') {
            text = Cow::Owned(text.replace('\0', "\\0"));
        }

        if text.ends_with('\n') {
            text = Cow::Owned(text.trim_end_matches('\n').to_string());
        }

        let logger = *LOADING_LOGGER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if let Some(logger_fn) = logger {
            if let Ok(cstr) = CString::new(text.as_bytes()) {
                // SAFETY: `cstr` is a valid NUL-terminated C string valid for the call duration,
                // and `logger_fn` is the callback registered by the FFGL host.
                unsafe { logger_fn(cstr.as_ptr()) };
            }
        } else {
            eprintln!("{text}");
        }

        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn try_init_default_subscriber() -> Result<(), tracing_subscriber::util::TryInitError> {
    let env_filter = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .from_env_lossy();

    tracing_subscriber::fmt()
        .compact()
        .with_writer(|| FFGLWriter)
        .without_time()
        .with_env_filter(env_filter)
        .finish()
        .try_init()
}

/// Initializes the default subscriber for the logger.
/// Automatically initialized after [`crate::handler::FFGLHandler::init`] is called.
pub fn init_default_subscriber() {
    if let Err(err) = try_init_default_subscriber() {
        tracing::debug!("Failed to initialize logger: {}", err);
    }
}

/// Called by the exported `SetLogCallback` FFI symbol. Passing `None` clears the callback.
#[doc(hidden)]
pub fn init_logger(logger: Option<FFGLLogger>) {
    {
        let mut slot = LOADING_LOGGER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = logger;
    }

    PANIC_HOOK_INIT.call_once(|| {
        std::panic::set_hook(Box::new(|cause| {
            tracing::error!("{}", cause);
        }));
    });
}
