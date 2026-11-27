use obs_sys_rs::{
    audio_data, audio_output_get_channels, audio_output_get_sample_rate, audio_t, obs_audio_data,
    obs_audio_info, obs_get_audio, obs_get_audio_info,
};

/// A mutable view of an audio buffer flowing through a filter callback.
///
/// `AudioDataContext` wraps the `obs_audio_data` libobs hands to filter
/// callbacks such as
/// [`FilterAudioSource::filter_audio`](crate::source::traits::FilterAudioSource::filter_audio).
/// The buffer is laid out as a fixed number of planar channels with a
/// shared frame count.
pub struct AudioDataContext {
    pointer: *mut obs_audio_data,
}

impl AudioDataContext {
    /// Wraps a raw `obs_audio_data*`.
    ///
    /// # Safety
    ///
    /// `pointer` must be null or point to a valid `obs_audio_data` buffer that stays
    /// valid, and is not accessed elsewhere, while the context is used.
    pub unsafe fn from_raw(pointer: *mut obs_audio_data) -> Self {
        Self { pointer }
    }

    /// Returns the number of audio frames in the buffer (0 for a null pointer).
    #[must_use]
    pub fn frames(&self) -> usize {
        // SAFETY: the caller of `from_raw` guaranteed null or a valid buffer.
        unsafe { self.pointer.as_ref() }.map_or(0, |data| data.frames as usize)
    }

    /// Returns the number of channels in the buffer: the planes libobs
    /// filled, which are the leading non-null ones (0 for a null pointer).
    #[must_use]
    pub fn channels(&self) -> usize {
        // SAFETY: the caller of `from_raw` guaranteed null or a valid buffer.
        unsafe { self.pointer.as_ref() }.map_or(0, |data| {
            data.data
                .iter()
                .take_while(|plane| !plane.is_null())
                .count()
        })
    }

    /// Returns a mutable `f32` slice over the named channel.
    ///
    /// Returns `None` if `channel` is out of range (including planes the
    /// buffer does not use). Mutations to the slice are visible to
    /// downstream filters and outputs.
    pub fn get_channel_as_mut_slice(&mut self, channel: usize) -> Option<&'_ mut [f32]> {
        // SAFETY: the caller of `from_raw` guaranteed null or a valid, unaliased buffer;
        // non-null planes hold `frames` f32 samples each.
        unsafe {
            let audio = self.pointer.as_ref()?;
            // Planes past the buffer's channel count are null.
            let plane = *audio.data.get(channel)?;
            if plane.is_null() {
                return None;
            }
            // libobs allocates float planes with its 16-byte-aligned allocator.
            #[allow(clippy::cast_ptr_alignment)]
            let plane = plane.cast::<f32>();
            Some(core::slice::from_raw_parts_mut(
                plane,
                audio.frames as usize,
            ))
        }
    }
}

/// A view of the audio buffer libobs delivers to an output's
/// [`RawAudioOutput::raw_audio`] callback.
///
/// Format and sample rate are determined by the [`AudioRef`] this output
/// is bound to.
///
/// [`RawAudioOutput::raw_audio`]: crate::output::traits::RawAudioOutput::raw_audio
pub struct AudioDataOutputContext {
    pointer: *mut audio_data,
}

impl AudioDataOutputContext {
    /// Wraps a raw `audio_data*`.
    ///
    /// # Safety
    ///
    /// `pointer` must point to a valid `audio_data` buffer (not null) that stays
    /// valid, and is not accessed elsewhere, while the context is used.
    pub unsafe fn from_raw(pointer: *mut audio_data) -> Self {
        Self { pointer }
    }

    /// Returns a raw pointer to plane `idx`.
    #[must_use]
    pub fn data_buffer(&self, idx: usize) -> *mut u8 {
        // SAFETY: the caller of `from_raw` guaranteed a valid, non-null pointer for the
        // context's lifetime; the index is bounds-checked.
        unsafe { (*self.pointer).data[idx] }
    }

    /// Returns the number of audio frames in the buffer.
    #[must_use]
    pub fn frames(&self) -> u32 {
        // SAFETY: the caller of `from_raw` guaranteed a valid, non-null pointer for the
        // context's lifetime.
        unsafe { (*self.pointer).frames }
    }

    /// Returns the buffer's presentation timestamp, in nanoseconds.
    #[must_use]
    pub fn timestamp(&self) -> u64 {
        // SAFETY: the caller of `from_raw` guaranteed a valid, non-null pointer for the
        // context's lifetime.
        unsafe { (*self.pointer).timestamp }
    }
}

/// Owned snapshot of an audio output's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInfo {
    /// Sample rate, in Hz.
    pub sample_rate: usize,
    /// Number of audio channels.
    pub channels: usize,
}

/// A handle to an OBS audio output (`audio_t`).
///
/// `AudioRef` exposes read-only inspection of the audio output's
/// sample rate and channel count. It is not reference-counted; libobs
/// owns the underlying object.
pub struct AudioRef {
    /// Pointer to the underlying `audio_t`.
    pub(crate) pointer: *mut audio_t,
}

impl AudioRef {
    /// Wraps a raw `audio_t*`.
    ///
    /// # Safety
    ///
    /// `pointer` must be a non-null `audio_t` owned by libobs that outlives the
    /// wrapper (libobs's outputs live until `obs_shutdown`).
    pub unsafe fn from_raw(pointer: *mut audio_t) -> Self {
        Self { pointer }
    }

    /// Returns libobs's main audio output (`obs_get_audio`), or `None`
    /// before audio is initialized.
    ///
    /// The handle is borrowed from libobs and is invalidated by an audio
    /// reset or shutdown; it must not be used after either.
    #[must_use]
    pub fn main() -> Option<Self> {
        // SAFETY: no arguments; returns null before audio is initialised.
        let pointer = unsafe { obs_get_audio() };
        (!pointer.is_null()).then_some(Self { pointer })
    }

    /// Returns the core audio settings (`obs_get_audio_info`), or `None`
    /// if audio is not initialized.
    #[must_use]
    pub fn main_info() -> Option<obs_audio_info> {
        let mut info = obs_audio_info::default();
        // SAFETY: `info` is a local out-pointer.
        unsafe { obs_get_audio_info(&raw mut info) }.then_some(info)
    }

    /// Returns a snapshot of the audio output's configuration.
    #[must_use]
    pub fn info(&self) -> AudioInfo {
        AudioInfo {
            sample_rate: self.sample_rate(),
            channels: self.channels(),
        }
    }

    /// Returns the sample rate, in Hz.
    #[must_use]
    pub fn sample_rate(&self) -> usize {
        // SAFETY: the caller of `from_raw` guaranteed a non-null, live audio output.
        unsafe { audio_output_get_sample_rate(self.pointer) as usize }
    }

    /// Returns the number of audio channels.
    #[must_use]
    pub fn channels(&self) -> usize {
        // SAFETY: the caller of `from_raw` guaranteed a non-null, live audio output.
        unsafe { audio_output_get_channels(self.pointer) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unused_planes_are_not_channels() {
        let mut left = [0.0_f32; 4];
        let mut raw = obs_audio_data::default();
        raw.data[0] = left.as_mut_ptr().cast();
        raw.frames = 4;
        // SAFETY: `raw` and `left` outlive the context and are not otherwise used.
        let mut context = unsafe { AudioDataContext::from_raw(&raw mut raw) };

        assert_eq!(context.channels(), 1);
        assert_eq!(
            context.get_channel_as_mut_slice(0).map(|s| s.len()),
            Some(4)
        );
        assert!(context.get_channel_as_mut_slice(1).is_none());
        assert!(context.get_channel_as_mut_slice(8).is_none());
    }
}
