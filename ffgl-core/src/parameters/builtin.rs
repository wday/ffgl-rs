use std::ffi::CStr;

use super::info::{ParamInfo, ParameterTypes};

#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub enum OverlayParams {
    Scale,
}

impl ParamInfo for OverlayParams {
    fn name(&self) -> &CStr {
        match self {
            Self::Scale => c"Resize",
        }
    }

    fn param_type(&self) -> ParameterTypes {
        ParameterTypes::Standard
    }

    fn min(&self) -> f32 {
        0.0
    }

    fn max(&self) -> f32 {
        1.0
    }

    fn default_val(&self) -> f32 {
        1.0
    }

    fn group(&self) -> &str {
        "opts"
    }
}
