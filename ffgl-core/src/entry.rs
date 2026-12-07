//! Primary entry point of the FFGL plugin. This is the function that is called by the host.
//! You can use [crate::plugin_main] to automate calling this entry function from the FFGL ABI.

use std::any::Any;
use std::ffi::{c_char, CString};
use std::sync::OnceLock;

use anyhow::{Context, Error};
use tracing::{debug, debug_span, info, trace, trace_span};

use crate::conversions::*;
use crate::ffi::ffgl2::*;
use crate::ffi::util::copy_str_to_host_buffer;
use crate::handler::{self, FFGLHandler, FFGLInstance};
use crate::info;
use crate::log::try_init_default_subscriber;
use crate::parameters::{sanitize_cstring, ParamInfo};
use crate::{FFGLData, GLInput};

static INFO: OnceLock<info::PluginInfo> = OnceLock::new();
static INFO_STRUCT: OnceLock<PluginInfoStruct> = OnceLock::new();
static ABOUT: OnceLock<CString> = OnceLock::new();
static DESCRIPTION: OnceLock<CString> = OnceLock::new();
static INFO_STRUCT_EXTENDED: OnceLock<info::SyncExtendedInfo> = OnceLock::new();
static INITIALIZED: OnceLock<()> = OnceLock::new();
static HANDLER: OnceLock<Box<dyn Any + Send + Sync>> = OnceLock::new();

macro_rules! e {
    ($($arg:tt)*) => {{
        format!("{orig}\nSOURCE {file}:{line}:{column}", orig=format!($($arg)*),
        file = file!(),
        line = line!(),
        column = column!(),)
    }}
}

fn checked_param_info<H: FFGLHandler>(
    handler: &'static H,
    index: usize,
) -> Option<&'static dyn ParamInfo> {
    if index < handler.num_params() {
        Some(handler.param_info(index))
    } else {
        None
    }
}

/// Validates and borrows a non-null, aligned instance pointer (rejecting `(void*)FF_FAIL`).
///
/// # Safety
/// If `instance_ptr` is non-null, aligned, and not `FF_FAIL`, it must point to a live
/// `handler::Instance<I>` allocated by `Op::InstantiateGL` with exclusive access for this call.
unsafe fn borrow_instance_mut<'a, I>(
    instance_ptr: *mut handler::Instance<I>,
) -> Option<&'a mut handler::Instance<I>> {
    let addr = instance_ptr as usize;
    if instance_ptr.is_null()
        || addr == (FF_FAIL as usize)
        || !addr.is_multiple_of(std::mem::align_of::<handler::Instance<I>>())
    {
        None
    } else {
        // SAFETY: Validated non-null, not FF_FAIL sentinel, and aligned; caller guarantees liveness.
        Some(unsafe { &mut *instance_ptr })
    }
}

/// Safe wrapper taking an already-validated `Option<&mut handler::Instance<H::Instance>>`.
/// Note: prefer [`default_ffgl_entry_raw`] for `Op::DeinstantiateGL` so `Box::from_raw` does not
/// alias an active `&mut` parameter reference.
pub fn default_ffgl_entry<H: FFGLHandler + 'static>(
    function: Op,
    input_value: FFGLVal,
    instance: Option<&mut handler::Instance<H::Instance>>,
) -> Result<FFGLVal, Error> {
    let ptr = match instance {
        Some(r) => std::ptr::from_mut(r),
        None => std::ptr::null_mut(),
    };
    // SAFETY: `ptr` comes from a valid `Option<&mut Instance>` reference when non-null; note that
    // `Op::DeinstantiateGL` is rejected in this safe wrapper to prevent double-free of a borrowed ref.
    if function == Op::DeinstantiateGL {
        return Ok(SuccessVal::Fail.into());
    }
    // SAFETY: Non-deinstantiate opcodes only borrow `ptr` for the duration of this call.
    unsafe { default_ffgl_entry_raw::<H>(function, input_value, ptr) }
}

/// Raw FFI entry handler used by [`crate::plugin_main::handle_plugin_main`].
///
/// Only dereferences `instance_ptr` on instance-scoped opcodes, avoiding UB if a host passes
/// uninitialized `instanceID` bytes on global opcodes (`GetInfo`, `GetPluginCaps`, etc.).
///
/// # Safety
/// Pointer-carrying opcodes in `input_value` must pass either null or a valid host struct pointer,
/// and instance-scoped opcodes must pass either null/`FF_FAIL` or a live `Op::InstantiateGL` pointer.
pub unsafe fn default_ffgl_entry_raw<H: FFGLHandler + 'static>(
    function: Op,
    mut input_value: FFGLVal,
    instance_ptr: *mut handler::Instance<H::Instance>,
) -> Result<FFGLVal, Error> {
    INITIALIZED.get_or_init(|| {
        let _ = try_init_default_subscriber();
    });

    let handler = HANDLER
        .get_or_init(|| Box::new(H::init()))
        .downcast_ref::<H>()
        .context(e!("Handler type mismatch"))?;

    let info = INFO.get_or_init(|| handler.plugin_info());
    let name = info.name_str();

    let in_num = input_value.as_u32();
    let _span = if !function.is_noisy() {
        debug_span!("entry", "fn" = ?function, name, "in" = in_num)
    } else {
        trace_span!("entry", "fn" = ?function, name, "in" = in_num)
    }
    .entered();

    let about = ABOUT.get_or_init(|| sanitize_cstring(&info.about));
    let description = DESCRIPTION.get_or_init(|| sanitize_cstring(&info.description));

    let info_struct = INFO_STRUCT
        .get_or_init(|| info::plugin_info_from_bytes(&info.unique_id, &info.name, info.ty));
    let info_extended = INFO_STRUCT_EXTENDED
        .get_or_init(|| info::SyncExtendedInfo(info::plugin_info_extended(about, description)));

    let resp: FFGLVal = match function {
        Op::GetPluginCaps => {
            let cap_num = input_value.as_u32();
            let result: FFGLVal = match num::FromPrimitive::from_u32(cap_num) {
                Some(PluginCapacity::MinInputFrames) => FFGLVal::from_u32(0),
                Some(PluginCapacity::MaxInputFrames) => FFGLVal::from_u32(1),
                Some(PluginCapacity::ProcessOpenGl)
                | Some(PluginCapacity::SetTime)
                | Some(PluginCapacity::TopLeftTextureOrientation) => SupportVal::Supported.into(),
                Some(_) | None => SupportVal::Unsupported.into(),
            };

            debug!(r = result.as_u32(), cap = cap_num);
            result
        }

        Op::EnablePluginCap => {
            let cap_num = input_value.as_u32();
            let result: FFGLVal = match num::FromPrimitive::from_u32(cap_num) {
                Some(PluginCapacity::TopLeftTextureOrientation) => SuccessVal::Success.into(),
                Some(_) | None => SuccessVal::Fail.into(),
            };

            debug!(r = result.as_u32(), cap = cap_num);
            result
        }

        Op::GetNumParameters => FFGLVal::from_u32(handler.num_params() as u32),

        Op::GetParameterDefault => {
            let idx = input_value.as_u32() as usize;
            match checked_param_info(handler, idx) {
                Some(p) => p.default_val().into(),
                None => SuccessVal::Fail.into(),
            }
        }

        Op::GetParameterGroup => {
            // SAFETY: For `Op::GetParameterGroup`, the host passes `*const GetStringStruct` in `input_value`.
            let Some(input) = (unsafe { input_value.try_as_ref::<GetStringStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            let buffer = input.stringBuffer;
            if buffer.address.is_null() || buffer.maxToWrite == 0 {
                return Ok(SuccessVal::Fail.into());
            }
            let Some(param) = checked_param_info(handler, input.parameterNumber as usize) else {
                return Ok(SuccessVal::Fail.into());
            };
            let group = param.group();

            // SAFETY: `buffer.address` and `buffer.maxToWrite` are provided by the host `StringBufferStruct`.
            unsafe {
                copy_str_to_host_buffer(
                    buffer.address as *mut u8,
                    buffer.maxToWrite as usize,
                    group,
                );
            }

            debug!(g = group);
            SuccessVal::Success.into()
        }

        Op::GetParameterDisplayName => {
            // SAFETY: For `Op::GetParameterDisplayName`, the host passes `*const GetStringStruct`.
            let Some(input) = (unsafe { input_value.try_as_ref::<GetStringStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            let buffer = input.stringBuffer;
            if buffer.address.is_null() || buffer.maxToWrite == 0 {
                return Ok(SuccessVal::Fail.into());
            }
            let Some(param) = checked_param_info(handler, input.parameterNumber as usize) else {
                return Ok(SuccessVal::Fail.into());
            };
            let display_name = param.display_name();

            // SAFETY: `buffer.address` and `buffer.maxToWrite` are provided by the host `StringBufferStruct`.
            unsafe {
                copy_str_to_host_buffer(
                    buffer.address as *mut u8,
                    buffer.maxToWrite as usize,
                    display_name,
                );
            }

            debug!(d = display_name);
            SuccessVal::Success.into()
        }

        Op::GetParameterName => {
            let idx = input_value.as_u32() as usize;
            match checked_param_info(handler, idx) {
                Some(p) => p.name().into(),
                None => std::ptr::null::<c_char>().into(),
            }
        }

        Op::GetParameterType => {
            let idx = input_value.as_u32() as usize;
            match checked_param_info(handler, idx) {
                Some(p) => p.param_type().into(),
                None => SuccessVal::Fail.into(),
            }
        }

        Op::GetParameter => {
            let idx = input_value.as_u32() as usize;
            if idx >= handler.num_params() {
                return Ok(SuccessVal::Fail.into());
            }
            // SAFETY: `Op::GetParameter` is an instance opcode; validated by `borrow_instance_mut`.
            let Some(inst) = (unsafe { borrow_instance_mut(instance_ptr) }) else {
                return Ok(SuccessVal::Fail.into());
            };
            inst.renderer.get_param(idx).into()
        }

        Op::SetParameter => {
            // SAFETY: For `Op::SetParameter`, the host passes `*const SetParameterStruct`.
            let Some(input) = (unsafe { input_value.try_as_ref::<SetParameterStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            let index_usize = input.ParameterNumber as usize;
            if index_usize >= handler.num_params() {
                return Ok(SuccessVal::Fail.into());
            }
            // SAFETY: `Op::SetParameter` is an instance opcode; validated by `borrow_instance_mut`.
            let Some(inst) = (unsafe { borrow_instance_mut(instance_ptr) }) else {
                return Ok(SuccessVal::Fail.into());
            };

            // SAFETY: Numeric FFGL parameters pass IEEE-754 float bits in `UIntValue`.
            let new_value = f32::from_bits(unsafe { input.NewParameterValue.UIntValue });
            if !new_value.is_finite() {
                return Ok(SuccessVal::Fail.into());
            }

            inst.renderer.set_param(index_usize, new_value);
            SuccessVal::Success.into()
        }

        Op::GetParameterRange => {
            // SAFETY: For `Op::GetParameterRange`, the host passes `*mut GetRangeStruct`.
            let Some(input) = (unsafe { input_value.try_as_mut::<GetRangeStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            let Some(param) = checked_param_info(handler, input.parameterNumber as usize) else {
                return Ok(SuccessVal::Fail.into());
            };

            input.range = RangeStruct {
                min: param.min(),
                max: param.max(),
            };

            SuccessVal::Success.into()
        }

        Op::GetNumParameterElements => {
            let idx = input_value.as_u32() as usize;
            match checked_param_info(handler, idx) {
                Some(p) => (p.num_elements() as u32).into(),
                None => SuccessVal::Fail.into(),
            }
        }

        Op::GetParameterElementName => {
            // SAFETY: For `Op::GetParameterElementName`, the host passes `*const GetParameterElementNameStruct`.
            let Some(input) =
                (unsafe { input_value.try_as_ref::<GetParameterElementNameStruct>() })
            else {
                return Ok(std::ptr::null::<c_char>().into());
            };
            let param_idx = input.ParameterNumber as usize;
            let elm_idx = input.ElementNumber as usize;
            let Some(param) = checked_param_info(handler, param_idx) else {
                return Ok(std::ptr::null::<c_char>().into());
            };
            if elm_idx >= param.num_elements() {
                return Ok(std::ptr::null::<c_char>().into());
            }
            param.element_name(elm_idx).into()
        }

        Op::GetParameterElementValue => {
            // SAFETY: For `Op::GetParameterElementValue`, the host passes `*const GetParameterElementValueStruct`.
            let Some(input) =
                (unsafe { input_value.try_as_ref::<GetParameterElementValueStruct>() })
            else {
                return Ok(SuccessVal::Fail.into());
            };
            let param_idx = input.ParameterNumber as usize;
            let elm_idx = input.ElementNumber as usize;
            let Some(param) = checked_param_info(handler, param_idx) else {
                return Ok(SuccessVal::Fail.into());
            };
            if elm_idx >= param.num_elements() {
                return Ok(SuccessVal::Fail.into());
            }
            param.element_value(elm_idx).into()
        }

        Op::GetNumElementSeparators => 0u32.into(),

        Op::GetInfo => info_struct.into(),

        Op::GetExtendedInfo => (&info_extended.0).into(),

        Op::InstantiateGL => {
            // SAFETY: For `Op::InstantiateGL`, the host passes `*const FFGLViewportStruct`.
            let Some(viewport) = (unsafe { input_value.try_as_ref::<FFGLViewportStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };

            let data = FFGLData::new(viewport);
            let renderer = H::new_instance(handler, &data)
                .context("Failed to instantiate renderer")
                .with_context(|| format!("For {}", info.name_str()))?;

            let instance = handler::Instance { data, renderer };

            info!(
                id = ?info.unique_id,
                "Created INSTANCE:\n{instance:#?}",
            );

            FFGLVal::from_static(Box::leak(Box::<handler::Instance<H::Instance>>::new(
                instance,
            )))
        }

        Op::DeinstantiateGL => {
            let addr = instance_ptr as usize;
            if instance_ptr.is_null()
                || addr == (FF_FAIL as usize)
                || !addr.is_multiple_of(std::mem::align_of::<handler::Instance<H::Instance>>())
            {
                return Ok(SuccessVal::Fail.into());
            }

            debug!(ptr = ?instance_ptr, "DEINSTGL");
            // SAFETY: `instance_ptr` was allocated via `Box::leak` in `Op::InstantiateGL` and
            // validated non-null, aligned, and not `FF_FAIL`. No `&mut` alias exists on the stack.
            unsafe {
                drop(Box::from_raw(instance_ptr));
            }

            SuccessVal::Success.into()
        }

        Op::ProcessOpenGL => {
            // SAFETY: For `Op::ProcessOpenGL`, the host passes `*const ProcessOpenGLStruct`.
            let Some(gl_process_info) =
                (unsafe { input_value.try_as_ref::<ProcessOpenGLStruct>() })
            else {
                return Ok(SuccessVal::Fail.into());
            };
            // SAFETY: `Op::ProcessOpenGL` is an instance opcode; validated by `borrow_instance_mut`.
            let Some(handler::Instance { data, renderer }) =
                (unsafe { borrow_instance_mut(instance_ptr) })
            else {
                return Ok(SuccessVal::Fail.into());
            };
            let gl_input = GLInput::from(gl_process_info);

            renderer.draw(data, gl_input);

            SuccessVal::Success.into()
        }

        Op::SetTime => {
            // SAFETY: For `Op::SetTime`, the host passes `*const f64` (`double*`).
            let Some(&seconds) = (unsafe { input_value.try_as_ref::<f64>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            // SAFETY: `Op::SetTime` is an instance opcode; validated by `borrow_instance_mut`.
            let Some(inst) = (unsafe { borrow_instance_mut(instance_ptr) }) else {
                return Ok(SuccessVal::Fail.into());
            };
            inst.data.set_time(seconds);
            SuccessVal::Success.into()
        }

        Op::SetBeatInfo => {
            // SAFETY: For `Op::SetBeatInfo`, the host passes `*const SetBeatinfoStruct`.
            let Some(beat_info) = (unsafe { input_value.try_as_ref::<SetBeatinfoStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            // SAFETY: `Op::SetBeatInfo` may be called before `InstantiateGL` (null instance); validated.
            if let Some(inst) = unsafe { borrow_instance_mut(instance_ptr) } {
                inst.data.set_beat(*beat_info);
                SuccessVal::Success.into()
            } else {
                SuccessVal::Fail.into()
            }
        }

        Op::Resize => {
            // SAFETY: For `Op::Resize`, the host passes `*const FFGLViewportStruct`.
            let Some(viewport) = (unsafe { input_value.try_as_ref::<FFGLViewportStruct>() }) else {
                return Ok(SuccessVal::Fail.into());
            };
            // SAFETY: `Op::Resize` is an instance opcode; validated by `borrow_instance_mut`.
            let Some(handler::Instance { data, .. }) =
                (unsafe { borrow_instance_mut(instance_ptr) })
            else {
                return Ok(SuccessVal::Fail.into());
            };
            data.viewport = *viewport;

            debug!(v = ?viewport, "RESIZE");
            SuccessVal::Success.into()
        }

        Op::Connect | Op::Disconnect => SuccessVal::Success.into(),

        Op::Instantiate | Op::Deinstantiate | Op::ProcessFrame | Op::ProcessFrameCopy => {
            SuccessVal::Fail.into()
        }

        Op::InitialiseV2 | Op::Initialise | Op::Deinitialise => SuccessVal::Success.into(),

        _ => SuccessVal::Fail.into(),
    };

    if !function.is_noisy() {
        debug!(r = resp.as_u32(), "DONE");
    } else {
        trace!(r = resp.as_u32(), "DONE");
    }

    Ok(resp)
}
