//! Push API for asynchronous input sources.
//!
//! Async sources hand decoded frames to OBS from their own thread (e.g. a
//! network receiver, a capture device worker). They register without a
//! `video_render` callback and instead call [`AsyncVideoSource::output_video`]
//! / [`AsyncAudioSource::output_audio`].
//!
//! Get a handle from [`SourceRef::as_async_video`] /
//! [`SourceRef::as_async_audio`] inside [`Sourceable::create`]; both check
//! the source's `output_flags` at runtime and return `None` if the source
//! wasn't registered with the matching `enable_async_*` builder method.
//! Both handles are `Send + Sync` and hold a *weak* reference to the
//! source, so they can be cloned and moved into worker threads without
//! keeping the source alive: once OBS destroys the source, pushes return
//! an error and the worker should stop.
//!
//! [`Sourceable::create`]: super::Sourceable::create

use obs_sys_rs::{
    OBS_SOURCE_ASYNC_VIDEO, OBS_SOURCE_AUDIO, audio_format, audio_format_AUDIO_FORMAT_16BIT,
    audio_format_AUDIO_FORMAT_16BIT_PLANAR, audio_format_AUDIO_FORMAT_32BIT,
    audio_format_AUDIO_FORMAT_32BIT_PLANAR, audio_format_AUDIO_FORMAT_FLOAT,
    audio_format_AUDIO_FORMAT_FLOAT_PLANAR, audio_format_AUDIO_FORMAT_U8BIT,
    audio_format_AUDIO_FORMAT_U8BIT_PLANAR, obs_source_audio, obs_source_frame,
    obs_source_get_output_flags, obs_source_get_weak_source, obs_source_output_audio,
    obs_source_output_video, obs_source_release, obs_source_t, obs_weak_source_addref,
    obs_weak_source_get_source, obs_weak_source_release, obs_weak_source_t, speaker_layout,
    speaker_layout_SPEAKERS_2POINT1, speaker_layout_SPEAKERS_4POINT0,
    speaker_layout_SPEAKERS_4POINT1, speaker_layout_SPEAKERS_5POINT1,
    speaker_layout_SPEAKERS_7POINT1, speaker_layout_SPEAKERS_MONO, speaker_layout_SPEAKERS_STEREO,
    speaker_layout_SPEAKERS_UNKNOWN,
};

use crate::media::video::VideoFormat;
use crate::native_enum;
use crate::wrapper::PtrWrapper;
use crate::{Error, Result};

use super::SourceRef;

native_enum!(AudioFormat, audio_format {
    U8Bit => AUDIO_FORMAT_U8BIT,
    Bit16 => AUDIO_FORMAT_16BIT,
    Bit32 => AUDIO_FORMAT_32BIT,
    Float => AUDIO_FORMAT_FLOAT,
    U8BitPlanar => AUDIO_FORMAT_U8BIT_PLANAR,
    Bit16Planar => AUDIO_FORMAT_16BIT_PLANAR,
    Bit32Planar => AUDIO_FORMAT_32BIT_PLANAR,
    FloatPlanar => AUDIO_FORMAT_FLOAT_PLANAR,
});

native_enum!(Speakers, speaker_layout {
    Unknown => SPEAKERS_UNKNOWN,
    Mono => SPEAKERS_MONO,
    Stereo => SPEAKERS_STEREO,
    TwoPoint1 => SPEAKERS_2POINT1,
    FourPoint0 => SPEAKERS_4POINT0,
    FourPoint1 => SPEAKERS_4POINT1,
    FivePoint1 => SPEAKERS_5POINT1,
    SevenPoint1 => SPEAKERS_7POINT1,
});

/// One plane of a video frame: a buffer plus its row stride in bytes.
///
/// For multi-plane formats (e.g. NV12, I420), each plane describes a separate
/// image-component buffer (Y, UV, or Y/U/V respectively).
#[derive(Clone, Copy, Default)]
pub struct Plane<'a> {
    pub data: &'a [u8],
    pub linesize: u32,
}

/// A video frame ready to be pushed into OBS.
///
/// Construct with [`SourceVideoFrame::new`] and add planes with
/// [`SourceVideoFrame::with_plane`]. OBS copies the buffers internally, so the
/// borrow only needs to outlive the [`AsyncVideoSource::output_video`] call.
pub struct SourceVideoFrame<'a> {
    /// Pixel format. Must match the layout of `planes`.
    pub format: VideoFormat,
    pub width: u32,
    pub height: u32,
    /// Presentation timestamp in OBS's nanosecond domain (`os_gettime_ns`).
    pub timestamp_ns: u64,
    /// Up to 8 planes. Index 0 carries the primary plane for single-plane
    /// formats; multi-plane layouts use 0..N as the codec dictates (NV12: 0=Y,
    /// 1=UV; I420: 0=Y, 1=U, 2=V).
    pub planes: [Plane<'a>; 8],
    /// Flip vertically when rendering.
    pub flip: bool,
    /// `true` for full-range YUV, `false` for studio/limited range. Ignored
    /// for RGB formats.
    pub full_range: bool,
}

impl<'a> SourceVideoFrame<'a> {
    #[must_use]
    pub fn new(format: VideoFormat, width: u32, height: u32, timestamp_ns: u64) -> Self {
        Self {
            format,
            width,
            height,
            timestamp_ns,
            planes: Default::default(),
            flip: false,
            full_range: false,
        }
    }

    /// Set plane `idx`. Panics if `idx >= 8`.
    #[must_use]
    pub fn with_plane(mut self, idx: usize, data: &'a [u8], linesize: u32) -> Self {
        self.planes[idx] = Plane { data, linesize };
        self
    }

    #[must_use]
    pub fn with_flip(mut self, flip: bool) -> Self {
        self.flip = flip;
        self
    }

    #[must_use]
    pub fn with_full_range(mut self, full_range: bool) -> Self {
        self.full_range = full_range;
        self
    }
}

/// An audio buffer ready to be pushed into OBS.
///
/// For interleaved formats fill `planes[0]`. For planar formats fill
/// `planes[0..channel_count]`. Each plane must contain exactly
/// `frames * bytes_per_sample` bytes (per channel for planar; total for
/// interleaved). OBS copies internally.
pub struct SourceAudio<'a> {
    pub format: AudioFormat,
    pub speakers: Speakers,
    pub samples_per_sec: u32,
    pub frames: u32,
    /// Presentation timestamp in OBS's nanosecond domain (`os_gettime_ns`).
    pub timestamp_ns: u64,
    pub planes: [&'a [u8]; 8],
}

impl<'a> SourceAudio<'a> {
    #[must_use]
    pub fn new(
        format: AudioFormat,
        speakers: Speakers,
        samples_per_sec: u32,
        frames: u32,
        timestamp_ns: u64,
    ) -> Self {
        Self {
            format,
            speakers,
            samples_per_sec,
            frames,
            timestamp_ns,
            planes: [&[]; 8],
        }
    }

    /// Set plane `idx`. Panics if `idx >= 8`.
    #[must_use]
    pub fn with_plane(mut self, idx: usize, data: &'a [u8]) -> Self {
        self.planes[idx] = data;
        self
    }
}

/// Lines libobs copies from each plane of an async frame of `format`;
/// mirrors `copy_frame_data` in libobs/obs-source.c (0 = plane unused).
fn video_plane_heights(format: VideoFormat, height: u32) -> [u32; 4] {
    let half = height.div_ceil(2);
    match format {
        VideoFormat::I420 | VideoFormat::I010 => [height, half, half, 0],
        VideoFormat::NV12 | VideoFormat::P010 => [height, half, 0, 0],
        VideoFormat::I444 | VideoFormat::I422 | VideoFormat::I210 | VideoFormat::I412 => {
            [height, height, height, 0]
        }
        VideoFormat::I40A => [height, half, half, height],
        VideoFormat::I42A | VideoFormat::YUVA | VideoFormat::YA2L => [height; 4],
        VideoFormat::None
        | VideoFormat::YVYU
        | VideoFormat::YUY2
        | VideoFormat::UYVY
        | VideoFormat::RGBA
        | VideoFormat::BGRA
        | VideoFormat::BGRX
        | VideoFormat::Y800
        | VideoFormat::BGR3
        | VideoFormat::AYUV => [height, 0, 0, 0],
    }
}

/// Checks that every plane holds the `linesize * lines` bytes libobs reads.
fn check_video_planes(frame: &SourceVideoFrame<'_>) -> Result<()> {
    let heights = video_plane_heights(frame.format, frame.height);
    for (plane, lines) in frame.planes.iter().zip(heights) {
        let needed = (plane.linesize as usize).saturating_mul(lines as usize);
        if plane.data.len() < needed {
            return Err(Error::BufferTooSmall {
                needed,
                actual: plane.data.len(),
            });
        }
    }
    Ok(())
}

/// Planes libobs reads and bytes per plane for `audio`; mirrors
/// `get_audio_planes` / `get_audio_size` in libobs/media-io/audio-io.h.
fn audio_plane_layout(audio: &SourceAudio<'_>) -> (usize, usize) {
    let channels: usize = match audio.speakers {
        Speakers::Unknown => 0,
        Speakers::Mono => 1,
        Speakers::Stereo => 2,
        Speakers::TwoPoint1 => 3,
        Speakers::FourPoint0 => 4,
        Speakers::FourPoint1 => 5,
        Speakers::FivePoint1 => 6,
        Speakers::SevenPoint1 => 8,
    };
    let (bytes_per_sample, planar) = match audio.format {
        AudioFormat::U8Bit => (1, false),
        AudioFormat::U8BitPlanar => (1, true),
        AudioFormat::Bit16 => (2, false),
        AudioFormat::Bit16Planar => (2, true),
        AudioFormat::Bit32 | AudioFormat::Float => (4, false),
        AudioFormat::Bit32Planar | AudioFormat::FloatPlanar => (4, true),
    };
    let frames = audio.frames as usize;
    if planar {
        (channels, bytes_per_sample * frames)
    } else {
        (1, channels * bytes_per_sample * frames)
    }
}

/// Checks that every plane libobs reads holds the bytes it reads.
fn check_audio_planes(audio: &SourceAudio<'_>) -> Result<()> {
    let (planes, needed) = audio_plane_layout(audio);
    for plane in audio.planes.iter().take(planes) {
        if plane.len() < needed {
            return Err(Error::BufferTooSmall {
                needed,
                actual: plane.len(),
            });
        }
    }
    Ok(())
}

/// A weak, thread-safe reference to a source, upgraded for each push.
struct WeakSource(*mut obs_weak_source_t);

// SAFETY: weak references are atomically refcounted, and upgrading one with
// `obs_weak_source_get_source` is thread-safe.
unsafe impl Send for WeakSource {}
// SAFETY: as for `Send`; `&self` only upgrades the reference.
unsafe impl Sync for WeakSource {}

impl WeakSource {
    fn new(source: &SourceRef) -> Self {
        // SAFETY: `source` is live; this returns a new weak reference to it.
        Self(unsafe { obs_source_get_weak_source(source.as_ptr_mut()) })
    }

    /// Runs `push` with a strong reference held for its duration, or
    /// returns `None` once the source has been destroyed.
    fn with_source<R>(&self, push: impl FnOnce(*mut obs_source_t) -> R) -> Option<R> {
        // SAFETY: `self.0` is our live weak reference; libobs returns null or a
        // new strong reference.
        let source = unsafe { obs_weak_source_get_source(self.0) };
        if source.is_null() {
            return None;
        }
        let result = push(source);
        // SAFETY: releases the strong reference taken above, exactly once.
        unsafe { obs_source_release(source) };
        Some(result)
    }
}

impl Clone for WeakSource {
    fn clone(&self) -> Self {
        // SAFETY: `self.0` is a live weak reference; the clone owns another one.
        unsafe { obs_weak_source_addref(self.0) };
        Self(self.0)
    }
}

impl Drop for WeakSource {
    fn drop(&mut self) {
        // SAFETY: releases the weak reference this value owns, exactly once.
        unsafe { obs_weak_source_release(self.0) };
    }
}

/// The error a push returns once OBS has destroyed the source.
const SOURCE_GONE: Error = Error::NulPointer("async source was destroyed");

/// A `Send + Sync` handle to a source registered with `OBS_SOURCE_ASYNC_VIDEO`.
///
/// Obtain via [`SourceRef::as_async_video`]. The only operation is
/// [`AsyncVideoSource::output_video`], which OBS documents as thread-safe.
/// Holds a weak reference: cloning is cheap and the handle never keeps the
/// source alive.
#[derive(Clone)]
pub struct AsyncVideoSource {
    weak: WeakSource,
}

impl AsyncVideoSource {
    /// Push a frame to the source's async video queue. OBS copies the buffer
    /// data; planes only need to live for the duration of this call.
    ///
    /// # Errors
    ///
    /// Returns [`Error::BufferTooSmall`] if a plane is shorter than
    /// `linesize` times the number of lines OBS copies from it for
    /// `format`/`height`, or [`Error::NulPointer`] once OBS has destroyed the
    /// source; nothing is pushed then.
    pub fn output_video(&self, frame: &SourceVideoFrame<'_>) -> Result<()> {
        check_video_planes(frame)?;
        // SAFETY: the struct is plain C data for which all-zero is a valid value
        // (null pointers, zero sizes).
        let mut raw: obs_source_frame = unsafe { std::mem::zeroed() };
        for i in 0..8 {
            raw.data[i] = frame.planes[i].data.as_ptr().cast_mut();
            raw.linesize[i] = frame.planes[i].linesize;
        }
        raw.width = frame.width;
        raw.height = frame.height;
        raw.timestamp = frame.timestamp_ns;
        raw.format = frame.format.as_raw();
        raw.flip = frame.flip;
        raw.full_range = frame.full_range;
        self.weak
            .with_source(|source| {
                // SAFETY: `source` is held live by `with_source`; `raw` outlives the
                // call and its planes hold the bytes libobs copies (checked above).
                unsafe { obs_source_output_video(source, &raw const raw) };
            })
            .ok_or(SOURCE_GONE)
    }
}

/// A `Send + Sync` handle to a source registered with `OBS_SOURCE_AUDIO`.
///
/// Obtain via [`SourceRef::as_async_audio`]. The only operation is
/// [`AsyncAudioSource::output_audio`]; thread-safety and lifetime match
/// [`AsyncVideoSource`].
#[derive(Clone)]
pub struct AsyncAudioSource {
    weak: WeakSource,
}

impl AsyncAudioSource {
    /// Push an audio buffer to the source's audio queue. OBS copies internally.
    ///
    /// # Errors
    ///
    /// Returns [`Error::BufferTooSmall`] if a plane OBS reads is shorter than
    /// `frames` samples of `format` (times the channel count when
    /// interleaved), or [`Error::NulPointer`] once OBS has destroyed the
    /// source; nothing is pushed then.
    pub fn output_audio(&self, audio: &SourceAudio<'_>) -> Result<()> {
        check_audio_planes(audio)?;
        // SAFETY: the struct is plain C data for which all-zero is a valid value
        // (null pointers, zero sizes).
        let mut raw: obs_source_audio = unsafe { std::mem::zeroed() };
        for i in 0..8 {
            raw.data[i] = audio.planes[i].as_ptr();
        }
        raw.frames = audio.frames;
        raw.speakers = audio.speakers.as_raw();
        raw.format = audio.format.as_raw();
        raw.samples_per_sec = audio.samples_per_sec;
        raw.timestamp = audio.timestamp_ns;
        self.weak
            .with_source(|source| {
                // SAFETY: `source` is held live by `with_source`; `raw` outlives the
                // call and its planes hold the bytes libobs reads (checked above).
                unsafe { obs_source_output_audio(source, &raw const raw) };
            })
            .ok_or(SOURCE_GONE)
    }
}

impl SourceRef {
    /// Returns a thread-safe push handle if this source was registered with
    /// `enable_async_video` (i.e. its `output_flags` set `OBS_SOURCE_ASYNC_VIDEO`).
    ///
    /// Returns `None` for non-async or render-callback sources — there is no
    /// `async_frames` consumer on the render side, so pushed frames would be
    /// silently dropped.
    #[must_use]
    pub fn as_async_video(&self) -> Option<AsyncVideoSource> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        let flags = unsafe { obs_source_get_output_flags(self.as_ptr()) };
        if (flags & OBS_SOURCE_ASYNC_VIDEO) != OBS_SOURCE_ASYNC_VIDEO {
            return None;
        }
        Some(AsyncVideoSource {
            weak: WeakSource::new(self),
        })
    }

    /// Returns a thread-safe push handle if this source was registered with
    /// `enable_async_audio` (i.e. its `output_flags` set `OBS_SOURCE_AUDIO`).
    #[must_use]
    pub fn as_async_audio(&self) -> Option<AsyncAudioSource> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        let flags = unsafe { obs_source_get_output_flags(self.as_ptr()) };
        if (flags & OBS_SOURCE_AUDIO) != OBS_SOURCE_AUDIO {
            return None;
        }
        Some(AsyncAudioSource {
            weak: WeakSource::new(self),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i420_needs_full_luma_and_half_height_chroma() {
        let (y, u, v) = (vec![0; 4 * 3], vec![0; 2 * 2], vec![0; 2 * 2]);
        let frame = SourceVideoFrame::new(VideoFormat::I420, 4, 3, 0)
            .with_plane(0, &y, 4)
            .with_plane(1, &u, 2)
            .with_plane(2, &v, 2);
        assert!(check_video_planes(&frame).is_ok());

        let short = SourceVideoFrame::new(VideoFormat::I420, 4, 3, 0)
            .with_plane(0, &y, 4)
            .with_plane(1, &u[..3], 2)
            .with_plane(2, &v, 2);
        assert!(matches!(
            check_video_planes(&short),
            Err(Error::BufferTooSmall {
                needed: 4,
                actual: 3
            })
        ));
    }

    #[test]
    fn packed_frame_taller_than_its_buffer_is_rejected() {
        let rgba = vec![0; 16 * 2];
        let frame = SourceVideoFrame::new(VideoFormat::RGBA, 4, 3, 0).with_plane(0, &rgba, 16);
        assert!(matches!(
            check_video_planes(&frame),
            Err(Error::BufferTooSmall {
                needed: 48,
                actual: 32
            })
        ));
    }

    #[test]
    fn audio_plane_sizes_follow_format_and_layout() {
        let interleaved = vec![0; 2 * 2 * 10];
        let stereo16 = SourceAudio::new(AudioFormat::Bit16, Speakers::Stereo, 48_000, 10, 0)
            .with_plane(0, &interleaved);
        assert_eq!(audio_plane_layout(&stereo16), (1, 40));
        assert!(check_audio_planes(&stereo16).is_ok());

        let left = vec![0; 4 * 10];
        let planar = SourceAudio::new(AudioFormat::FloatPlanar, Speakers::Stereo, 48_000, 10, 0)
            .with_plane(0, &left);
        assert_eq!(audio_plane_layout(&planar), (2, 40));
        // The right channel's plane is missing (empty).
        assert!(matches!(
            check_audio_planes(&planar),
            Err(Error::BufferTooSmall {
                needed: 40,
                actual: 0
            })
        ));
    }
}
