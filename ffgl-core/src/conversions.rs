//! This module contains the basic conversion functions for the FFGL2 API
//! Consumers of this library should not have to use this module directly.
//! If you run your plugin with RUST_LOG=trace, you should see what functions are being called.

#![allow(non_camel_case_types)]

use std::ffi::{c_void, CStr};

use num_derive::{FromPrimitive, ToPrimitive};

use crate::ffi::ffgl1;
use crate::ffi::ffgl2::*;

#[repr(u32)]
#[derive(FromPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    GetInfo = FF_GET_INFO,
    Initialise,
    Deinitialise,
    ProcessFrame,
    GetNumParameters,
    GetParameterName,
    GetParameterDefault,
    GetParameterDisplay,
    SetParameter,
    GetParameter,
    GetPluginCaps,
    Instantiate,
    Deinstantiate,
    GetExtendedInfo,
    ProcessFrameCopy,
    GetParameterType,
    GetInputStatus,

    ProcessOpenGL,
    InstantiateGL,
    DeinstantiateGL,
    SetTime,
    Connect,
    Disconnect,
    Resize,
    InitialiseV2 = FF_INITIALISE_V2,

    GetNumParameterElements = FF_GET_NUM_PARAMETER_ELEMENTS,
    GetParameterElementName = FF_GET_PARAMETER_ELEMENT_NAME,
    GetParameterElementValue = FF_GET_PARAMETER_ELEMENT_VALUE,
    SetParameterElementValue = FF_SET_PARAMETER_ELEMENT_VALUE,

    GetPluginShortName = FF_GET_PLUGIN_SHORT_NAME,

    SetBeatInfo = FF_SET_BEATINFO,
    SetHostInfo,
    SetSampleRate,

    GetThumbnail = FF_GET_THUMBNAIL,

    GetParameterEvents = FF_GET_PARAMETER_EVENTS,
    GetNumElementSeparators = FF_GET_NUM_ELEMENT_SEPARATORS,

    GetParameterRange = FF_GET_RANGE,
    GetParameterVisibility = FF_GET_PRAMETER_VISIBILITY,
    GetParameterGroup = FF_GET_PARAM_GROUP,
    GetParameterDisplayName = FF_GET_PARAM_DISPLAY_NAME,

    EnablePluginCap = FF_ENABLE_PLUGIN_CAP,
}

impl Op {
    pub fn is_noisy(&self) -> bool {
        matches!(
            self,
            Op::ProcessOpenGL
                | Op::SetBeatInfo
                | Op::SetTime
                | Op::GetParameterEvents
                | Op::SetParameter
                | Op::GetParameterDisplay
                | Op::GetParameterType
        )
    }
}

impl TryFrom<u32> for Op {
    type Error = ();

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        num::FromPrimitive::from_u32(value).ok_or(())
    }
}

#[repr(u32)]
#[derive(FromPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginCapacity {
    ///old
    Video16b = ffgl1::FF_CAP_16BITVIDEO,
    Video24 = ffgl1::FF_CAP_24BITVIDEO,
    Video32 = ffgl1::FF_CAP_32BITVIDEO,
    ProcessFrameCopy = ffgl1::FF_CAP_PROCESSFRAMECOPY,

    ProcessOpenGl = ffgl1::FF_CAP_PROCESSOPENGL,

    SetTime = FF_CAP_SET_TIME,

    MinInputFrames = FF_CAP_MINIMUM_INPUT_FRAMES,
    MaxInputFrames = FF_CAP_MAXIMUM_INPUT_FRAMES,

    TopLeftTextureOrientation = FF_CAP_TOP_LEFT_TEXTURE_ORIENTATION,
}

#[repr(u32)]
#[derive(FromPrimitive, ToPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportVal {
    Supported = FF_SUPPORTED,
    Unsupported = FF_UNSUPPORTED,
}

#[repr(u32)]
#[derive(FromPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuccessVal {
    Success = FF_SUCCESS,
    Fail = FF_FAIL,
}

#[repr(u32)]
#[derive(FromPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolVal {
    True = FF_TRUE,
    False = FF_FALSE,
}

/// FFGL C-ABI `FFMixed` union (`uint32_t` or `void*`).
///
/// Numeric values must always be constructed via [`FFGLVal::from_u32`] (or `From<u32>` / `From<f32>`)
/// so that the full pointer-width union is zero-extended and never leaves uninitialized high bits
/// on 64-bit platforms.
#[repr(C)]
#[derive(Clone, Copy)]
pub union FFGLVal {
    pub num: u32,
    pub ptr: *const c_void,
}

impl std::fmt::Debug for FFGLVal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FFGLVal")
            .field("num", &self.as_u32())
            .field("ptr", &self.as_ptr())
            .finish()
    }
}

impl From<&'static CStr> for FFGLVal {
    fn from(a: &'static CStr) -> Self {
        Self {
            ptr: a.as_ptr() as *const c_void,
        }
    }
}

impl<T> From<&'static T> for FFGLVal {
    fn from(a: &'static T) -> Self {
        Self::from_static(a)
    }
}

impl From<f32> for FFGLVal {
    fn from(a: f32) -> Self {
        Self::from_u32(a.to_bits())
    }
}

impl From<u32> for FFGLVal {
    fn from(a: u32) -> Self {
        Self::from_u32(a)
    }
}

impl<T> From<&'static mut T> for FFGLVal {
    fn from(a: &'static mut T) -> Self {
        Self::from_static(a)
    }
}

impl<T> From<*const T> for FFGLVal {
    fn from(a: *const T) -> Self {
        Self {
            ptr: a as *const c_void,
        }
    }
}

impl<T> From<*mut T> for FFGLVal {
    fn from(a: *mut T) -> Self {
        Self {
            ptr: a as *const c_void,
        }
    }
}

impl FFGLVal {
    /// Zero-extends a 32-bit FFGL return/input value across the full pointer-width union so the
    /// upper 32 bits are deterministically zero on 64-bit targets (matching C `(void*)(uintptr_t)val`).
    #[inline]
    pub const fn from_u32(val: u32) -> Self {
        Self {
            ptr: (val as usize) as *const c_void,
        }
    }

    /// Reads the low 32-bit integer representation of this union.
    #[inline]
    pub fn as_u32(&self) -> u32 {
        // SAFETY: Reading the `u32` field is valid when `FFGLVal` was initialized via `ptr` or `num`.
        // On all supported little-endian FFGL targets (x86, x86_64, aarch64), `num` aliases the low 32 bits.
        unsafe { self.num }
    }

    /// Reads the pointer representation of this union.
    #[inline]
    pub fn as_ptr(&self) -> *const c_void {
        // SAFETY: `FFGLVal` instances produced by `ffgl-core` or passed across the C ABI carry a
        // full pointer-width register value (`FFMixed`).
        unsafe { self.ptr }
    }

    /// Only use for `'static` references whose backing storage lives for the life of the module.
    pub fn from_static<T: ?Sized>(a: &'static T) -> Self {
        Self {
            ptr: a as *const T as *const c_void,
        }
    }

    /// Attempts to borrow `self.ptr` as `&T`, returning `None` if null or misaligned.
    ///
    /// # Safety
    /// When `self.ptr` is non-null and aligned for `T`, the caller must guarantee it points to a
    /// valid initialized `T` that outlives the returned borrow and has no active mutable aliases.
    pub unsafe fn try_as_ref<T>(&self) -> Option<&T> {
        let p = self.ptr as *const T;
        if p.is_null() || !(p as usize).is_multiple_of(std::mem::align_of::<T>()) {
            None
        } else {
            // SAFETY: Checked non-null and properly aligned; caller upholds pointee validity.
            Some(unsafe { &*p })
        }
    }

    /// Attempts to mutably borrow `self.ptr` as `&mut T`, returning `None` if null or misaligned.
    ///
    /// # Safety
    /// When `self.ptr` is non-null and aligned for `T`, the caller must guarantee it points to a
    /// valid initialized `T` with exclusive access for the lifetime of the returned borrow.
    pub unsafe fn try_as_mut<T>(&mut self) -> Option<&mut T> {
        let p = self.ptr as *mut T;
        if p.is_null() || !(p as usize).is_multiple_of(std::mem::align_of::<T>()) {
            None
        } else {
            // SAFETY: Checked non-null and properly aligned; caller upholds pointee exclusivity.
            Some(unsafe { &mut *p })
        }
    }
}

impl From<SuccessVal> for FFGLVal {
    fn from(val: SuccessVal) -> Self {
        Self::from_u32(val as u32)
    }
}

impl From<BoolVal> for FFGLVal {
    fn from(val: BoolVal) -> Self {
        Self::from_u32(val as u32)
    }
}

impl From<SupportVal> for FFGLVal {
    fn from(val: SupportVal) -> Self {
        Self::from_u32(val as u32)
    }
}
