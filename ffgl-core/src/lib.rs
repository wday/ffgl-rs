//! # FFGL plugin
//!
//! This crate provides a set of tools to create FFGL plugins in Rust.
//!
//! FFGL Plugins require a plugMain function to be defined for the host to call.
//! the [plugin_main] macro will generate this function for you.
//!
//! The quickest way to get started is to implement the [handler::simplified::SimpleFFGLInstance] trait on a struct that represents your plugin instance.
//!
//! Then, call ```plugin_main!(SimpleFFGLHandler<YourSimpleFFGLInstanceStruct>)``` to generate the plugMain function.
//!
//! If you want to control the details of plugin instantiation, see [handler].
//!
//! # Building
//!
//! You must compile your library as a cdylib to be loaded by the host.
//! You can do this in your Cargo.toml:
//! ```toml
//! [lib]
//! crate-type = ["cdylib"]
//! ```
//!
//! # Running
//!
//! To actually run your plugin, you'll need to copy it to the FFGL plugin directory.
//! On macos, you will need to additionally package it as a bundle.
//! There are helper scripts in the repository that can assist you with this (./deploy_bundle.sh)
//!
//! ## Support
//!
//! If you have any questions, feel free to send me an email at [dev@edt.nz](mailto:dev@edt.nz)
//!
//! Feel free to get involved in the repo at [github.com/edeetee/ffgl-rs](github.com/edeetee/ffgl-rs)

pub mod conversions;
pub mod entry;
pub mod ffi;
pub mod info;
pub mod inputs;
pub mod log;

pub mod handler;
pub mod plugin_main;

pub mod parameters;

pub use inputs::*;

pub use tracing;

#[cfg(test)]
mod tests {
    use std::ffi::{c_char, CStr};
    use std::sync::OnceLock;
    use std::time::UNIX_EPOCH;

    use crate::conversions::{FFGLVal, Op, PluginCapacity, SuccessVal, SupportVal};
    use crate::ffi::ffgl2::*;
    use crate::ffi::util::copy_str_to_host_buffer;
    use crate::handler::simplified::{SimpleFFGLHandler, SimpleFFGLInstance};
    use crate::handler::Instance;
    use crate::info::{PluginInfo, PluginType};
    use crate::inputs::{FFGLData, GLInput};
    use crate::log::init_logger;
    use crate::parameters::{sanitize_cstring, ParamInfo, ParameterTypes, SimpleParamInfo};
    use crate::plugin_main::handle_plugin_main;

    struct TestPlugin {
        val: f32,
        last_tex_count: usize,
        panic_on_draw: bool,
    }

    static TEST_PARAM: OnceLock<SimpleParamInfo> = OnceLock::new();

    fn test_param() -> &'static SimpleParamInfo {
        TEST_PARAM.get_or_init(|| SimpleParamInfo {
            name: sanitize_cstring("Mode"),
            param_type: ParameterTypes::Option,
            default: Some(0.25),
            min: Some(0.0),
            max: Some(1.0),
            group: Some("Main".to_string()),
            display_name: Some("Mode Select".to_string()),
            elements: Some(vec![
                (sanitize_cstring("Alpha"), 0.0),
                (sanitize_cstring("Beta"), 1.0),
            ]),
        })
    }

    impl SimpleFFGLInstance for TestPlugin {
        fn new(_inst_data: &FFGLData) -> Self {
            Self {
                val: 0.25,
                last_tex_count: 0,
                panic_on_draw: false,
            }
        }

        fn num_params() -> usize {
            1
        }

        fn param_info(_index: usize) -> &'static dyn ParamInfo {
            test_param()
        }

        fn plugin_info() -> PluginInfo {
            PluginInfo {
                unique_id: *b"TST1",
                name: *b"TestPlugin\0\0\0\0\0\0",
                ty: PluginType::Effect,
                about: "About TestPlugin".to_string(),
                description: "Description of TestPlugin".to_string(),
            }
        }

        fn get_param(&self, index: usize) -> f32 {
            if index == 0 {
                self.val
            } else {
                0.0
            }
        }

        fn set_param(&mut self, index: usize, value: f32) {
            if index == 0 && value.is_finite() {
                self.val = value.clamp(0.0, 1.0);
            }
        }

        fn draw(&mut self, _inst_data: &FFGLData, frame_data: GLInput) {
            assert!(!self.panic_on_draw, "intentional draw panic");
            self.last_tex_count = frame_data.textures.len();
        }
    }

    type TestHandler = SimpleFFGLHandler<TestPlugin>;

    #[test]
    fn ffgl_val_zero_extends_high_bits() {
        let fail: FFGLVal = SuccessVal::Fail.into();
        assert_eq!(fail.as_u32(), FF_FAIL);
        assert_eq!(fail.as_ptr() as usize, FF_FAIL as usize);

        let zero = FFGLVal::from_u32(0);
        assert_eq!(zero.as_ptr() as usize, 0);

        let float_val: FFGLVal = 0.5_f32.into();
        assert_eq!(float_val.as_u32(), 0.5_f32.to_bits());
        assert_eq!(float_val.as_ptr() as usize, 0.5_f32.to_bits() as usize);
    }

    #[test]
    fn gl_input_handles_zero_null_and_multi_pointer_textures() {
        let empty_null = ProcessOpenGLStruct {
            numInputTextures: 0,
            inputTextures: std::ptr::null_mut(),
            HostFBO: 7,
        };
        let gl_empty = GLInput::from(&empty_null);
        assert!(gl_empty.textures.is_empty());
        assert_eq!(gl_empty.host, 7);

        let mut null_elem: *mut FFGLTextureStruct = std::ptr::null_mut();
        let one_null = ProcessOpenGLStruct {
            numInputTextures: 1,
            inputTextures: &raw mut null_elem,
            HostFBO: 3,
        };
        let gl_one_null = GLInput::from(&one_null);
        assert!(gl_one_null.textures.is_empty());

        // Allocate two non-contiguous textures on heap and put a null slot between them.
        let mut tex_a = Box::new(FFGLTextureStruct {
            Width: 1920,
            Height: 1080,
            HardwareWidth: 1920,
            HardwareHeight: 1080,
            Handle: 11,
        });
        let mut tex_b = Box::new(FFGLTextureStruct {
            Width: 640,
            Height: 480,
            HardwareWidth: 1024,
            HardwareHeight: 512,
            Handle: 22,
        });
        let mut ptr_array: [*mut FFGLTextureStruct; 3] = [
            std::ptr::from_mut(&mut *tex_a),
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut *tex_b),
        ];
        let multi = ProcessOpenGLStruct {
            numInputTextures: 3,
            inputTextures: ptr_array.as_mut_ptr(),
            HostFBO: 9,
        };
        let gl_multi = GLInput::from(&multi);
        assert_eq!(gl_multi.textures.len(), 2);
        assert_eq!(gl_multi.textures[0].Handle, 11);
        assert_eq!(gl_multi.textures[1].Handle, 22);
        assert_eq!(gl_multi.textures[1].Width, 640);
    }

    #[test]
    fn get_extended_info_returns_direct_c_struct_with_correct_fields() {
        // Pass an intentionally bogus non-null instance pointer to verify global opcodes never deref it.
        let bogus_instance = std::ptr::without_provenance_mut::<Instance<TestPlugin>>(0xDEAD_BEEF);
        // SAFETY: `Op::GetExtendedInfo` ignores `input_value` and `instance_id`.
        let val = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetExtendedInfo as u32,
                FFGLVal::from_u32(0),
                bogus_instance,
            )
        };
        let ext_ptr = val.as_ptr() as *const PluginExtendedInfoStruct;
        assert!(!ext_ptr.is_null());
        assert_ne!(ext_ptr as usize, FF_FAIL as usize);

        // SAFETY: `Op::GetExtendedInfo` returns a `'static` `PluginExtendedInfoStruct` pointer.
        let ext = unsafe { &*ext_ptr };
        assert_eq!(ext.PluginMajorVersion, 0);
        assert_eq!(ext.PluginMinorVersion, 0);
        assert_eq!(ext.FreeFrameExtendedDataSize, 0);
        assert!(ext.FreeFrameExtendedDataBlock.is_null());
        assert!(!ext.Description.is_null());
        assert!(!ext.About.is_null());

        // SAFETY: Both pointers reference valid `'static` NUL-terminated CStrings.
        let desc = unsafe { CStr::from_ptr(ext.Description as *const c_char) }.to_str();
        // SAFETY: Both pointers reference valid `'static` NUL-terminated CStrings.
        let about = unsafe { CStr::from_ptr(ext.About as *const c_char) }.to_str();
        assert_eq!(desc, Ok("Description of TestPlugin"));
        assert_eq!(about, Ok("About TestPlugin"));
    }

    #[test]
    fn unknown_opcodes_caps_and_oob_params_do_not_panic() {
        let null_inst: *mut Instance<TestPlugin> = std::ptr::null_mut();

        // Unknown opcode -> zero-extended FF_FAIL
        // SAFETY: Unknown opcodes ignore arguments and return `FF_FAIL`.
        let unk = unsafe { handle_plugin_main::<TestHandler>(9999, FFGLVal::from_u32(0), null_inst) };
        assert_eq!(unk.as_ptr() as usize, FF_FAIL as usize);

        // Unknown capability query -> Unsupported (0), EnablePluginCap -> Fail
        // SAFETY: `GetPluginCaps` and `EnablePluginCap` read `input_value` as `u32`.
        let unk_cap = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetPluginCaps as u32,
                FFGLVal::from_u32(0xCAFE),
                null_inst,
            )
        };
        assert_eq!(unk_cap.as_u32(), SupportVal::Unsupported as u32);

        // Known capability sanity check
        // SAFETY: `GetPluginCaps` reads `input_value` as `u32`.
        let set_time_cap = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetPluginCaps as u32,
                FFGLVal::from_u32(PluginCapacity::SetTime as u32),
                null_inst,
            )
        };
        assert_eq!(set_time_cap.as_u32(), SupportVal::Supported as u32);

        // SAFETY: `EnablePluginCap` reads `input_value` as `u32`.
        let unk_enable = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::EnablePluginCap as u32,
                FFGLVal::from_u32(0xCAFE),
                null_inst,
            )
        };
        assert_eq!(unk_enable.as_u32(), FF_FAIL);

        // OOB parameter queries
        // SAFETY: `GetParameterName` reads `input_value` as `u32` and returns a C string pointer or NULL.
        let oob_name = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetParameterName as u32,
                FFGLVal::from_u32(99),
                null_inst,
            )
        };
        assert!(oob_name.as_ptr().is_null());

        // SAFETY: `GetParameterDefault` reads `input_value` as `u32`.
        let oob_default = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetParameterDefault as u32,
                FFGLVal::from_u32(99),
                null_inst,
            )
        };
        assert_eq!(oob_default.as_u32(), FF_FAIL);

        // OOB element queries on valid param 0
        let elem_req = GetParameterElementNameStruct {
            ParameterNumber: 0,
            ElementNumber: 50,
        };
        // SAFETY: `elem_req` is a valid stack struct for the duration of the call.
        let oob_elem_name = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetParameterElementName as u32,
                FFGLVal::from(&raw const elem_req),
                null_inst,
            )
        };
        assert!(oob_elem_name.as_ptr().is_null());

        let elem_val_req = GetParameterElementValueStruct {
            ParameterNumber: 0,
            ElementNumber: 50,
        };
        // SAFETY: `elem_val_req` is a valid stack struct for the duration of the call.
        let oob_elem_val = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetParameterElementValue as u32,
                FFGLVal::from(&raw const elem_val_req),
                null_inst,
            )
        };
        assert_eq!(oob_elem_val.as_u32(), FF_FAIL);
    }

    #[test]
    fn lifecycle_nan_guards_and_catch_unwind() {
        let null_inst: *mut Instance<TestPlugin> = std::ptr::null_mut();

        // Null viewport to InstantiateGL -> zero-extended FF_FAIL
        // SAFETY: Null pointer is explicitly tested as malformed host input.
        let bad_inst = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::InstantiateGL as u32,
                FFGLVal::from(std::ptr::null::<FFGLViewportStruct>()),
                null_inst,
            )
        };
        assert_eq!(bad_inst.as_ptr() as usize, FF_FAIL as usize);

        let vp = FFGLViewportStruct {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        // SAFETY: `vp` is a valid viewport struct on the stack.
        let inst_val = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::InstantiateGL as u32,
                FFGLVal::from(&raw const vp),
                null_inst,
            )
        };
        let inst_ptr = inst_val.as_ptr() as *mut Instance<TestPlugin>;
        assert!(!inst_ptr.is_null());
        assert_ne!(inst_ptr as usize, FF_FAIL as usize);

        // SetParameter with NaN must return FF_FAIL and preserve 0.25
        let nan_param = SetParameterStruct {
            ParameterNumber: 0,
            NewParameterValue: FFMixed {
                UIntValue: f32::NAN.to_bits(),
            },
        };
        // SAFETY: `nan_param` and `inst_ptr` are valid for this call.
        let nan_res = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::SetParameter as u32,
                FFGLVal::from(&raw const nan_param),
                inst_ptr,
            )
        };
        assert_eq!(nan_res.as_u32(), FF_FAIL);

        // SAFETY: `inst_ptr` is valid.
        let cur = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::GetParameter as u32,
                FFGLVal::from_u32(0),
                inst_ptr,
            )
        };
        assert_eq!(f32::from_bits(cur.as_u32()), 0.25);

        // SetTime with negative, NaN, and +Inf must not panic
        for bad_t in [-50.0_f64, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e40] {
            // SAFETY: `bad_t` and `inst_ptr` are valid for this call.
            let r = unsafe {
                handle_plugin_main::<TestHandler>(
                    Op::SetTime as u32,
                    FFGLVal::from(&raw const bad_t),
                    inst_ptr,
                )
            };
            assert_eq!(r.as_u32(), FF_SUCCESS);
        }
        // SAFETY: Exclusive access to `inst_ptr` in this single-threaded test.
        assert!(unsafe { (*inst_ptr).data.host_time } >= UNIX_EPOCH);

        // Trigger intentional panic inside draw() and verify catch_unwind returns FF_FAIL cleanly
        // SAFETY: Exclusive access to `inst_ptr` in this test.
        unsafe {
            (*inst_ptr).renderer.panic_on_draw = true;
        }
        let proc_info = ProcessOpenGLStruct {
            numInputTextures: 0,
            inputTextures: std::ptr::null_mut(),
            HostFBO: 0,
        };
        // SAFETY: `proc_info` and `inst_ptr` are valid; panic is caught at FFI boundary.
        let panic_res = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::ProcessOpenGL as u32,
                FFGLVal::from(&raw const proc_info),
                inst_ptr,
            )
        };
        assert_eq!(panic_res.as_u32(), FF_FAIL);

        // Deinstantiate cleanly
        // SAFETY: `inst_ptr` is live and freed once here.
        let deinst = unsafe {
            handle_plugin_main::<TestHandler>(
                Op::DeinstantiateGL as u32,
                FFGLVal::from_u32(0),
                inst_ptr,
            )
        };
        assert_eq!(deinst.as_u32(), FF_SUCCESS);
    }

    #[test]
    fn string_buffer_and_nullable_logger_are_safe() {
        init_logger(None);

        // Null and zero-len buffers must be no-ops
        // SAFETY: Null / zero-length inputs are explicitly handled as safe no-ops.
        unsafe {
            copy_str_to_host_buffer(std::ptr::null_mut(), 16, "abc");
        }
        let mut buf = [0xAAu8; 6];
        // SAFETY: `buf` is valid writable memory, `max_to_write == 0` is a no-op.
        unsafe {
            copy_str_to_host_buffer(buf.as_mut_ptr(), 0, "abc");
        }
        assert_eq!(buf, [0xAAu8; 6]);

        // Interior NUL stops early and writes trailing NUL when space permits
        // SAFETY: `buf` has 6 writable bytes.
        unsafe {
            copy_str_to_host_buffer(buf.as_mut_ptr(), buf.len(), "hi\0ignored");
        }
        assert_eq!(&buf[..3], b"hi\0");
    }
}
