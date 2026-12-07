//! Inputs from the host to your plugin

use std::{
    ops::{Deref, Index},
    slice::SliceIndex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::ffi::ffgl2::*;

/// Upper bound on input textures accepted from a host `ProcessOpenGLStruct` to prevent
/// pathological allocation if a malformed struct passes a corrupt `numInputTextures`.
const MAX_FFGL_INPUT_TEXTURES: usize = 64;

/// Max seconds accepted from `Op::SetTime` (~10,000 years) so `Duration` and `SystemTime`
/// arithmetic can never overflow.
const MAX_HOST_SECONDS: f64 = 315_360_000_000.0;

/// Zero-alloc-for-0/1-texture slice wrapper over `FFGLTextureStruct**`.
#[derive(Debug, Clone)]
pub enum TextureSlice<'a> {
    Borrowed(&'a [FFGLTextureStruct]),
    Owned(Vec<FFGLTextureStruct>),
}

impl<'a> TextureSlice<'a> {
    #[inline]
    pub fn as_slice(&self) -> &[FFGLTextureStruct] {
        match self {
            Self::Borrowed(s) => s,
            Self::Owned(v) => v.as_slice(),
        }
    }
}

impl<'a> Deref for TextureSlice<'a> {
    type Target = [FFGLTextureStruct];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl<'a> AsRef<[FFGLTextureStruct]> for TextureSlice<'a> {
    #[inline]
    fn as_ref(&self) -> &[FFGLTextureStruct] {
        self.as_slice()
    }
}

impl<'a, I> Index<I> for TextureSlice<'a>
where
    I: SliceIndex<[FFGLTextureStruct]>,
{
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        &self.as_slice()[index]
    }
}

impl<'a, 'b> IntoIterator for &'b TextureSlice<'a> {
    type Item = &'b FFGLTextureStruct;
    type IntoIter = std::slice::Iter<'b, FFGLTextureStruct>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

/// Texture inputs for a single `ProcessOpenGL` frame.
#[derive(Debug)]
pub struct GLInput<'a> {
    pub textures: TextureSlice<'a>,
    pub host: u32,
}

impl<'a> From<&'a ProcessOpenGLStruct> for GLInput<'a> {
    fn from(process: &'a ProcessOpenGLStruct) -> Self {
        let count = (process.numInputTextures as usize).min(MAX_FFGL_INPUT_TEXTURES);
        let textures = if count == 0 || process.inputTextures.is_null() {
            TextureSlice::Borrowed(&[])
        } else if count == 1 {
            // SAFETY: `inputTextures` was checked non-null and `numInputTextures >= 1`,
            // so reading the first `FFGLTextureStruct*` element is within the host array.
            let first_ptr = unsafe { *process.inputTextures };
            if first_ptr.is_null() {
                TextureSlice::Borrowed(&[])
            } else {
                // SAFETY: `first_ptr` is non-null and provided by the host for this frame.
                TextureSlice::Borrowed(std::slice::from_ref(unsafe { &*first_ptr }))
            }
        } else {
            // SAFETY: `inputTextures` is non-null and holds `count` `FFGLTextureStruct*` entries.
            let ptrs = unsafe { std::slice::from_raw_parts(process.inputTextures, count) };
            let mut vec = Vec::with_capacity(count);
            for &ptr in ptrs {
                if !ptr.is_null() {
                    // SAFETY: Non-null element pointer provided by the host for this frame.
                    vec.push(unsafe { *ptr });
                }
            }
            TextureSlice::Owned(vec)
        };

        GLInput {
            textures,
            host: process.HostFBO,
        }
    }
}

/// Standard data that hosts provide to all programs.
#[derive(Debug)]
pub struct FFGLData {
    pub created_at: Instant,
    pub viewport: FFGLViewportStruct,
    pub host_time: SystemTime,
    pub host_beat: SetBeatinfoStruct,
}

impl FFGLData {
    pub fn new(viewport: &FFGLViewportStruct) -> FFGLData {
        Self {
            created_at: Instant::now(),
            viewport: *viewport,
            host_time: SystemTime::now(),
            host_beat: SetBeatinfoStruct {
                bpm: 120.0,
                barPhase: 0.0,
            },
        }
    }

    pub fn set_beat(&mut self, beat: SetBeatinfoStruct) {
        let bpm = if beat.bpm.is_finite() && beat.bpm > 0.0 {
            beat.bpm
        } else {
            self.host_beat.bpm
        };
        let bar_phase = if beat.barPhase.is_finite() {
            beat.barPhase
        } else {
            self.host_beat.barPhase
        };
        self.host_beat = SetBeatinfoStruct {
            bpm,
            barPhase: bar_phase,
        };
    }

    pub fn set_time(&mut self, host_seconds: f64) {
        let secs = if host_seconds.is_finite() && host_seconds >= 0.0 {
            (host_seconds / 1000.0).min(MAX_HOST_SECONDS)
        } else {
            0.0
        };
        let dur = Duration::try_from_secs_f64(secs).unwrap_or(Duration::ZERO);
        self.host_time = UNIX_EPOCH.checked_add(dur).unwrap_or(UNIX_EPOCH);
    }

    pub fn get_dimensions(&self) -> (u32, u32) {
        (self.viewport.width, self.viewport.height)
    }
}
