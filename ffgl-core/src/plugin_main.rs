use crate::{
    conversions::FFGLVal,
    entry::default_ffgl_entry_raw,
    handler::{self, FFGLHandler},
};

/// Generate the `extern "system" fn plugMain(op, input, instance)` and `SetLogCallback` FFI exports.
///
/// Uses `extern "system"` (`__stdcall` on 32-bit Windows, C ABI on 64-bit Windows/macOS/Linux)
/// as specified by `FFGL.h`.
#[macro_export]
macro_rules! plugin_main {
    ($handler:ty) => {
        #[no_mangle]
        #[allow(non_snake_case)]
        #[allow(unused_variables)]
        pub unsafe extern "system" fn plugMain(
            functionCode: u32,
            inputValue: $crate::conversions::FFGLVal,
            instanceID: *mut $crate::handler::Instance<
                <$handler as $crate::handler::FFGLHandler>::Instance,
            >,
        ) -> $crate::conversions::FFGLVal {
            // SAFETY: Forwarded directly from the FFGL host C ABI entry point.
            unsafe {
                $crate::plugin_main::handle_plugin_main::<$handler>(
                    functionCode,
                    inputValue,
                    instanceID,
                )
            }
        }

        #[no_mangle]
        #[allow(non_snake_case)]
        pub extern "system" fn SetLogCallback(
            logCallback: Option<$crate::log::FFGLLogger>,
        ) {
            $crate::log::init_logger(logCallback);
        }
    };
}

/// Core FFI dispatcher invoked by [`plugin_main!`]. Wraps execution in `catch_unwind` so no
/// Rust panic can ever unwind across the C ABI boundary into the FFGL host.
///
/// # Safety
/// `input_value` and `instance_id` must obey the FFGL 2.x ABI contract for `function_code`:
/// pointer-carrying opcodes must pass either null or a valid host struct pointer for the call
/// duration, and instance-carrying opcodes must pass either null or a live pointer previously
/// returned by `Op::InstantiateGL`.
pub unsafe fn handle_plugin_main<H: FFGLHandler + 'static>(
    function_code: u32,
    input_value: FFGLVal,
    instance_id: *mut handler::Instance<H::Instance>,
) -> FFGLVal {
    use crate::conversions::*;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _span = tracing::span!(tracing::Level::TRACE, "plug", "fn" = function_code).entered();
        match Op::try_from(function_code) {
            Ok(function) => {
                tracing::trace!("Op::{function:?}");
                // SAFETY: Caller upholds the FFGL ABI contract for `input_value` and `instance_id`.
                match unsafe { default_ffgl_entry_raw::<H>(function, input_value, instance_id) } {
                    Ok(val) => val,
                    Err(err) => {
                        tracing::error!(
                            target: "plugin_main",
                            "ERROR in {function:?}: {:?}",
                            err,
                        );
                        SuccessVal::Fail.into()
                    }
                }
            }
            Err(_) => {
                tracing::warn!(target: "plugin_main", "ERR: UNKNOWN OPCODE {function_code}");
                SuccessVal::Fail.into()
            }
        }
    }));

    match result {
        Ok(val) => val,
        Err(err) => {
            // Best-effort log; guard against a secondary panic inside a custom subscriber.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                tracing::error!(target: "plugin_main", "PANIC AT FFGL C BOUNDARY: {:?}", err);
            }));
            SuccessVal::Fail.into()
        }
    }
}
