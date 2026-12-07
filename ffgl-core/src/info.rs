//! Use these to configure what the host expects from your plugin

use std::ffi::{c_char, CStr};

use num_derive::{FromPrimitive, ToPrimitive};

use crate::ffi::ffgl2::*;

#[repr(u32)]
#[derive(FromPrimitive, ToPrimitive, Debug, Clone, Copy, PartialEq, Default)]
pub enum PluginType {
    Effect = FF_EFFECT,
    #[default]
    Source = FF_SOURCE,
    Mixer = FF_MIXER,
}

#[derive(PartialEq)]
pub enum FFGLVersion {
    V2_1,
}

impl FFGLVersion {
    pub const fn major(&self) -> u32 {
        match self {
            FFGLVersion::V2_1 => 2,
        }
    }

    pub const fn minor(&self) -> u32 {
        match self {
            FFGLVersion::V2_1 => 1,
        }
    }
}

pub(crate) const FFGL_VERSION_RESOLUME: FFGLVersion = FFGLVersion::V2_1;

#[derive(Debug, Clone, Default)]
pub struct PluginInfo {
    pub unique_id: [u8; 4],
    pub name: [u8; 16],
    pub ty: PluginType,
    pub about: String,
    pub description: String,
}

impl PluginInfo {
    /// Converts `name` to `&str`, trimming trailing NUL bytes and falling back safely on non-UTF-8.
    pub fn name_str(&self) -> &str {
        let index_first_null = self
            .name
            .iter()
            .position(|&x| x == 0)
            .unwrap_or(self.name.len());

        let slice = &self.name[..index_first_null];

        match std::str::from_utf8(slice) {
            Ok(s) => s,
            Err(e) => std::str::from_utf8(&slice[..e.valid_up_to()]).unwrap_or(""),
        }
    }

    /// Converts `unique_id` to `&str`, falling back safely on non-UTF-8 bytes.
    pub fn id_hash_str(&self) -> &str {
        match std::str::from_utf8(&self.unique_id) {
            Ok(s) => s,
            Err(e) => std::str::from_utf8(&self.unique_id[..e.valid_up_to()]).unwrap_or(""),
        }
    }
}

pub fn plugin_info(
    unique_id: &[c_char; 4],
    name: &[c_char; 16],
    plugin_type: PluginType,
) -> PluginInfoStruct {
    PluginInfoStruct {
        APIMajorVersion: FFGL_VERSION_RESOLUME.major(),
        APIMinorVersion: FFGL_VERSION_RESOLUME.minor(),
        PluginUniqueID: *unique_id,
        PluginName: *name,
        PluginType: plugin_type as u32,
    }
}

pub fn plugin_info_from_bytes(
    unique_id: &[u8; 4],
    name: &[u8; 16],
    plugin_type: PluginType,
) -> PluginInfoStruct {
    let uid = unique_id.map(|b| b as c_char);
    let nm = name.map(|b| b as c_char);
    plugin_info(&uid, &nm, plugin_type)
}

/// Thread-safe transparent wrapper around `PluginExtendedInfoStruct` so `Op::GetExtendedInfo`
/// can return a direct `#[repr(C)]` pointer without any `Option` discriminant offset.
#[repr(transparent)]
pub struct SyncExtendedInfo(pub PluginExtendedInfoStruct);

// SAFETY: `Description` and `About` point exclusively to immutable `'static` `CStr` buffers
// stored in `OnceLock`, and `FreeFrameExtendedDataBlock` is null.
unsafe impl Send for SyncExtendedInfo {}
// SAFETY: See `Send` safety comment above; all fields are immutable after initialization.
unsafe impl Sync for SyncExtendedInfo {}

pub const fn plugin_info_extended(
    about: &'static CStr,
    description: &'static CStr,
) -> PluginExtendedInfoStruct {
    PluginExtendedInfoStruct {
        PluginMajorVersion: 0,
        PluginMinorVersion: 0,
        Description: description.as_ptr().cast_mut().cast(),
        About: about.as_ptr().cast_mut().cast(),
        FreeFrameExtendedDataSize: 0,
        FreeFrameExtendedDataBlock: std::ptr::null_mut(),
    }
}
