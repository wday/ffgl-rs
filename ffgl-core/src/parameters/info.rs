#![allow(non_camel_case_types)]
use std::ffi::{CStr, CString};

use crate::{conversions::FFGLVal, ffi::ffgl2::*};
use num_derive::FromPrimitive;

/// Sanitizes a `&str` into a `CString` without panicking on interior NUL bytes.
pub fn sanitize_cstring(s: &str) -> CString {
    match CString::new(s) {
        Ok(c) => c,
        Err(_) => {
            let cleaned: Vec<u8> = s.bytes().filter(|&b| b != 0).collect();
            CString::new(cleaned).unwrap_or_default()
        }
    }
}

#[repr(u32)]
#[derive(Default, FromPrimitive, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterTypes {
    Boolean = FF_TYPE_BOOLEAN,
    Event = FF_TYPE_EVENT,
    Red = FF_TYPE_RED,
    Green = FF_TYPE_GREEN,
    Blue = FF_TYPE_BLUE,
    X = FF_TYPE_XPOS,
    Y = FF_TYPE_YPOS,
    #[default]
    Standard = FF_TYPE_STANDARD,
    Option = FF_TYPE_OPTION,
    Buffer = FF_TYPE_BUFFER,
    Integer = FF_TYPE_INTEGER,
    Hue = FF_TYPE_HUE,
    Saturation = FF_TYPE_SATURATION,
    Brightness = FF_TYPE_BRIGHTNESS,
    Alpha = FF_TYPE_ALPHA,
}

impl From<ParameterTypes> for FFGLVal {
    fn from(value: ParameterTypes) -> Self {
        FFGLVal::from_u32(value as u32)
    }
}

impl ParameterTypes {
    pub fn default_value(&self) -> f32 {
        0.0
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputStatus {
    NotInUse = FF_INPUT_NOTINUSE,
    InUse = FF_INPUT_INUSE,
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterUsages {
    Standard = FF_USAGE_STANDARD,
    FFT = FF_USAGE_FFT,
}

#[repr(u64)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterEventFlags {
    Visibility = FF_EVENT_FLAG_VISIBILITY,
    DisplayName = FF_EVENT_FLAG_DISPLAY_NAME,
    Value = FF_EVENT_FLAG_VALUE,
    Elements = FF_EVENT_FLAG_ELEMENTS,
}

/// Static no-op fallback `ParamInfo` returned if a caller implements `param_info` without
/// bounds-checking an out-of-range index. `entry.rs` also checks `index < num_params()` before
/// querying `param_info`, so this serves as defense-in-depth against panics.
pub struct FallbackParamInfo;

pub static FALLBACK_PARAM_INFO: FallbackParamInfo = FallbackParamInfo;

impl ParamInfo for FallbackParamInfo {
    fn name(&self) -> &CStr {
        c""
    }
}

pub trait ParamInfo {
    fn name(&self) -> &CStr;
    fn display_name(&self) -> &str {
        self.name().to_str().unwrap_or("")
    }

    fn usage(&self) -> ParameterUsages {
        ParameterUsages::Standard
    }

    fn min(&self) -> f32 {
        0.0
    }

    fn max(&self) -> f32 {
        1.0
    }

    fn param_type(&self) -> ParameterTypes {
        ParameterTypes::Standard
    }

    fn element_name(&self, _index: usize) -> &CStr {
        self.name()
    }

    fn element_value(&self, _index: usize) -> f32 {
        self.default_val()
    }

    fn num_elements(&self) -> usize {
        1
    }

    fn default_val(&self) -> f32 {
        self.param_type().default_value()
    }

    fn group(&self) -> &str {
        ""
    }
}

pub trait ParamValue {
    fn get(&self) -> f32;
    fn set(&mut self, value: f32);
}

impl ParamValue for f32 {
    fn get(&self) -> f32 {
        *self
    }

    fn set(&mut self, value: f32) {
        if value.is_finite() {
            *self = value;
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct SimpleParamInfo {
    pub name: CString,
    pub param_type: ParameterTypes,
    pub default: Option<f32>,
    pub min: Option<f32>,
    pub max: Option<f32>,
    pub group: Option<String>,
    pub display_name: Option<String>,
    pub elements: Option<Vec<(CString, f32)>>,
}

impl SimpleParamInfo {
    pub fn new(name: &str) -> Self {
        SimpleParamInfo {
            name: sanitize_cstring(name),
            ..Default::default()
        }
    }
}

impl ParamInfo for SimpleParamInfo {
    fn name(&self) -> &CStr {
        &self.name
    }

    fn display_name(&self) -> &str {
        self.display_name
            .as_deref()
            .unwrap_or_else(|| self.name.to_str().unwrap_or(""))
    }

    fn param_type(&self) -> ParameterTypes {
        self.param_type
    }

    fn min(&self) -> f32 {
        self.min.unwrap_or(0.0)
    }

    fn max(&self) -> f32 {
        self.max.unwrap_or(1.0)
    }

    fn default_val(&self) -> f32 {
        self.default.unwrap_or_else(|| self.param_type.default_value())
    }

    fn group(&self) -> &str {
        self.group.as_deref().unwrap_or("")
    }

    fn element_name(&self, index: usize) -> &CStr {
        if let Some(elements) = &self.elements {
            elements
                .get(index)
                .map(|(name, _)| name.as_c_str())
                .unwrap_or_else(|| self.name())
        } else {
            self.name()
        }
    }

    fn element_value(&self, index: usize) -> f32 {
        if let Some(elements) = &self.elements {
            elements
                .get(index)
                .map(|(_, val)| *val)
                .unwrap_or_else(|| self.default_val())
        } else {
            self.default_val()
        }
    }

    fn num_elements(&self) -> usize {
        self.elements.as_ref().map(|x| x.len()).unwrap_or(1)
    }
}
