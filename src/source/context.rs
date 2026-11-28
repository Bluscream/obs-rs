use std::ffi::CString;

use crate::hotkey::{Hotkey, HotkeyCallbacks};
use crate::media::audio::AudioRef;
use crate::prelude::DataObj;
use crate::source::SourceRef;
use crate::wrapper::PtrWrapper;

/// Process-global context provided to source callbacks.
///
/// Acts as a capability token: holding a `GlobalContext` indicates the
/// caller is running inside an OBS callback and can safely access
/// process-wide resources such as the global audio output.
#[derive(Debug)]
pub struct GlobalContext;

/// Per-call context for [`VideoRenderSource::video_render`]: proof that the
/// caller is inside OBS's render pass.
///
/// [`VideoRenderSource::video_render`]: super::traits::VideoRenderSource::video_render
#[derive(Debug)]
pub struct VideoRenderContext {
    // Only the SDK creates one, inside `video_render`.
    _private: (),
}

impl VideoRenderContext {
    pub(crate) fn new() -> Self {
        Self { _private: () }
    }

    /// Renders another source here (`obs_source_video_render`), e.g. a
    /// child created with [`SourceRef::create_private`]. Register the
    /// rendering source with
    /// [`enable_custom_draw`](super::SourceInfoBuilder::enable_custom_draw)
    /// so this does not run inside the default effect's pass.
    pub fn render_source(&mut self, source: &SourceRef) {
        // SAFETY: a `VideoRenderContext` only exists inside a `video_render` callback,
        // i.e. on the graphics thread with the graphics context entered; the wrapper
        // keeps `source` alive for the call.
        unsafe { obs_sys_rs::obs_source_video_render(source.as_ptr().cast_mut()) }
    }
}

/// Per-call context for [`AudioRenderSource::audio_render`]: the mix
/// buffers a composite source fills for one audio tick.
///
/// [`AudioRenderSource::audio_render`]: super::traits::AudioRenderSource::audio_render
#[derive(Debug)]
pub struct AudioRenderContext {
    ts_out: *mut u64,
    mix: *mut obs_sys_rs::obs_source_audio_mix,
    mixers: u32,
    channels: usize,
    produced: bool,
}

impl AudioRenderContext {
    /// # Safety
    ///
    /// The pointers must be the live arguments of the `audio_render`
    /// callback this context is created in, valid until it returns.
    pub(crate) unsafe fn new(
        ts_out: *mut u64,
        mix: *mut obs_sys_rs::obs_source_audio_mix,
        mixers: u32,
        channels: usize,
    ) -> Self {
        Self {
            ts_out,
            mix,
            mixers,
            channels,
            produced: false,
        }
    }

    /// Whether audio was written; what the callback returns to libobs.
    pub(crate) fn produced(&self) -> bool {
        self.produced
    }

    /// Copies `child`'s audio for this tick into the mix buffers, for a
    /// composite source that plays one child's sound (such as a wrapper
    /// around a media source). The child must be reported from
    /// `enum_active_sources` so libobs renders its audio first.
    ///
    /// Returns `false`, writing nothing, when the child has no audio for
    /// this tick.
    pub fn forward_child(&mut self, child: &SourceRef) -> bool {
        // SAFETY: the wrapper keeps `child` alive for these calls.
        let child_ptr = unsafe { child.as_ptr() };
        // SAFETY: `child_ptr` is a live source; both calls only read its audio state.
        let ts = unsafe { obs_sys_rs::obs_source_get_audio_timestamp(child_ptr) };
        // SAFETY: as above.
        if ts == 0 || unsafe { obs_sys_rs::obs_source_audio_pending(child_ptr) } {
            return false;
        }
        // SAFETY: an all-null mix is a valid value; libobs fills it below.
        let mut source_mix: obs_sys_rs::obs_source_audio_mix = unsafe { std::mem::zeroed() };
        // SAFETY: `child_ptr` is live and `source_mix` is a writable mix.
        unsafe { obs_sys_rs::obs_source_get_audio_mix(child_ptr, &raw mut source_mix) };
        // SAFETY: `mix` is the callback's output buffer, valid until it returns (see
        // `new`); libobs sizes every plane of both mixes to AUDIO_OUTPUT_FRAMES samples,
        // and they are distinct buffers.
        unsafe {
            copy_mix(
                &mut *self.mix,
                &source_mix,
                self.mixers,
                self.channels,
                obs_sys_rs::AUDIO_OUTPUT_FRAMES as usize,
            );
        }
        // SAFETY: `ts_out` is the callback's live out-parameter (see `new`).
        unsafe { *self.ts_out = ts };
        self.produced = true;
        true
    }
}

/// Copies the planes of `src` into `dst` for every mix set in `mixers`,
/// skipping null planes.
///
/// # Safety
///
/// Every non-null plane of the selected mixes and first `channels` channels
/// must hold `frames` samples, and no `dst` plane may overlap a `src` plane.
unsafe fn copy_mix(
    dst: &mut obs_sys_rs::obs_source_audio_mix,
    src: &obs_sys_rs::obs_source_audio_mix,
    mixers: u32,
    channels: usize,
    frames: usize,
) {
    for (index, (to_mix, from_mix)) in dst.output.iter_mut().zip(&src.output).enumerate() {
        if mixers & (1 << index) == 0 {
            continue;
        }
        for (&to, &from) in to_mix.data.iter().zip(&from_mix.data).take(channels) {
            if !to.is_null() && !from.is_null() {
                // SAFETY: guaranteed by the caller.
                unsafe { std::ptr::copy_nonoverlapping(from, to, frames) };
            }
        }
    }
}

impl GlobalContext {
    /// Invokes `func` with a borrowed reference to the global audio
    /// output, or returns `None` if audio is not initialised.
    pub fn with_audio<T, F: FnOnce(&AudioRef) -> T>(&self, func: F) -> Option<T> {
        AudioRef::main().map(|audio| func(&audio))
    }
}

impl Default for GlobalContext {
    fn default() -> Self {
        Self
    }
}

/// Construction-time context handed to [`Sourceable::create`].
///
/// Carries the initial [`DataObj`] settings supplied by OBS, a borrow of
/// the [`GlobalContext`], and lets the source register hotkeys that fire
/// callbacks with mutable access to its per-instance state.
///
/// [`Sourceable::create`]: super::traits::Sourceable::create
pub struct CreatableSourceContext<'a, D> {
    pub(crate) hotkey_callbacks: HotkeyCallbacks<D>,
    /// Initial source settings.
    pub settings: DataObj<'a>,
    /// Borrowed handle to the global OBS context.
    pub global: &'a mut GlobalContext,
}

impl<'a, D> CreatableSourceContext<'a, D> {
    pub(crate) unsafe fn from_raw(settings: DataObj<'a>, global: &'a mut GlobalContext) -> Self {
        Self {
            hotkey_callbacks: Vec::default(),
            settings,
            global,
        }
    }

    /// Registers a hotkey that invokes `func` while the source instance is
    /// alive. `name` is the persistent identifier and `description` is the
    /// localized label shown in the hotkey configuration UI.
    pub fn register_hotkey<F: FnMut(&mut Hotkey, &mut D) + 'static>(
        &mut self,
        name: impl Into<CString>,
        description: impl Into<CString>,
        func: F,
    ) {
        self.hotkey_callbacks
            .push((name.into(), description.into(), Box::new(func)));
    }

    /// Convenience forwarder to [`GlobalContext::with_audio`].
    pub fn with_audio<T, F: FnOnce(&AudioRef) -> T>(&self, func: F) -> Option<T> {
        self.global.with_audio(func)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mix whose planes point into `buffers` (one plane per mix and channel).
    fn mix(buffers: &mut [Vec<f32>]) -> obs_sys_rs::obs_source_audio_mix {
        // SAFETY: all-null planes are a valid mix.
        let mut mix: obs_sys_rs::obs_source_audio_mix = unsafe { std::mem::zeroed() };
        let mut planes = buffers.iter_mut();
        for output in &mut mix.output {
            for plane in output.data.iter_mut().take(2) {
                *plane = planes.next().map_or(std::ptr::null_mut(), Vec::as_mut_ptr);
            }
        }
        mix
    }

    #[test]
    fn copies_only_selected_mixes_and_channels() {
        const FRAMES: usize = 4;
        let mut source: Vec<Vec<f32>> = (0..12_u8).map(|i| vec![f32::from(i); FRAMES]).collect();
        let mut target: Vec<Vec<f32>> = (0..12).map(|_| vec![-1.0; FRAMES]).collect();
        let src = mix(&mut source);
        let mut dst = mix(&mut target);
        // Mixes 0 and 2, first channel only.
        // SAFETY: every plane holds FRAMES samples and the buffers are distinct.
        unsafe { copy_mix(&mut dst, &src, 0b101, 1, FRAMES) };
        assert_eq!(target[0], vec![0.0; FRAMES], "mix 0 channel 0");
        assert_eq!(
            target[1],
            vec![-1.0; FRAMES],
            "mix 0 channel 1 not selected"
        );
        assert_eq!(target[2], vec![-1.0; FRAMES], "mix 1 not selected");
        assert_eq!(target[4], vec![4.0; FRAMES], "mix 2 channel 0");
    }

    #[test]
    fn null_planes_are_skipped() {
        let mut target = vec![vec![-1.0_f32; 2]];
        let mut dst = mix(&mut target);
        // SAFETY: an all-null source has nothing to read.
        let src: obs_sys_rs::obs_source_audio_mix = unsafe { std::mem::zeroed() };
        // SAFETY: only non-null planes are touched, and the source has none.
        unsafe { copy_mix(&mut dst, &src, u32::MAX, 8, 2) };
        assert_eq!(target[0], vec![-1.0; 2]);
    }
}
