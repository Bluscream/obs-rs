//! "Kitchen Sink Async Source": pushes a moving test pattern and a sine tone
//! from a worker thread through the SDK's async push API.

use std::f32::consts::TAU;
use std::ffi::CStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use obs_rs::media::VideoFormat;
use obs_rs::platform::monotonic_ns;
use obs_rs::source::context::CreatableSourceContext;
use obs_rs::source::push::{
    AsyncAudioSource, AsyncVideoSource, AudioFormat, SourceAudio, SourceVideoFrame, Speakers,
};
use obs_rs::source::traits::{CreateError, GetNameSource, Sourceable};
use obs_rs::source::{SourceRef, SourceType};

use crate::LOG_PREFIX;

/// Registered source id.
pub const ID: &CStr = c"kitchen_sink_async_source";
const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
const FPS: u64 = 30;
const SAMPLE_RATE: u32 = 48_000;
const SAMPLE_RATE_F32: f32 = 48_000.0;
const TONE_HZ: f32 = 440.0;

/// Owns the worker thread; dropping the source stops and joins it.
pub struct KitchenSinkAsyncSource {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for KitchenSinkAsyncSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            log::error!("{LOG_PREFIX} async worker panicked");
        }
    }
}

impl Sourceable for KitchenSinkAsyncSource {
    fn get_id() -> &'static CStr {
        ID
    }

    fn get_type() -> SourceType {
        SourceType::Input
    }

    fn create(
        _context: &mut CreatableSourceContext<Self>,
        source: SourceRef,
    ) -> Result<Self, CreateError> {
        let video = source
            .as_async_video()
            .ok_or("source is not registered as async video")?;
        let audio = source
            .as_async_audio()
            .ok_or("source is not registered as async audio")?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = std::thread::Builder::new()
            .name("kitchen-sink-async".into())
            .spawn(move || run(&video, &audio, &worker_stop))?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}

impl GetNameSource for KitchenSinkAsyncSource {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Async Source (obs-rs)"
    }
}

/// Pushes one BGRA frame and one frame's worth of audio per tick until `stop`.
fn run(video: &AsyncVideoSource, audio: &AsyncAudioSource, stop: &AtomicBool) {
    let samples_per_frame = SAMPLE_RATE / u32::try_from(FPS).unwrap_or(30);
    let mut pixels = vec![0_u8; (WIDTH * HEIGHT * 4) as usize];
    let mut left = vec![0_u8; samples_per_frame as usize * 4];
    let mut right = left.clone();
    let mut phase = 0.0_f32;
    let mut frame_no = 0_u32;
    while !stop.load(Ordering::Relaxed) {
        let now = monotonic_ns();
        draw_bar(&mut pixels, frame_no);
        let frame = SourceVideoFrame::new(VideoFormat::BGRA, WIDTH, HEIGHT, now)
            .with_plane(0, &pixels, WIDTH * 4)
            .with_flip(false)
            .with_full_range(true);
        match video.output_video(&frame) {
            Ok(()) => {}
            // The handle is weak: the source was destroyed, so stop.
            Err(obs_rs::Error::NulPointer(_)) => break,
            Err(err) => log::warn!("{LOG_PREFIX} async video push rejected: {err}"),
        }
        phase = fill_tone(&mut left, &mut right, phase);
        let tone = SourceAudio::new(
            AudioFormat::FloatPlanar,
            Speakers::Stereo,
            SAMPLE_RATE,
            samples_per_frame,
            now,
        )
        .with_plane(0, &left)
        .with_plane(1, &right);
        match audio.output_audio(&tone) {
            Ok(()) => {}
            Err(obs_rs::Error::NulPointer(_)) => break,
            Err(err) => log::warn!("{LOG_PREFIX} async audio push rejected: {err}"),
        }
        frame_no = frame_no.wrapping_add(1);
        std::thread::sleep(Duration::from_nanos(1_000_000_000 / FPS));
    }
}

/// A dark frame with a bright vertical bar that sweeps left to right.
fn draw_bar(pixels: &mut [u8], frame_no: u32) {
    let bar = (frame_no * 4) % WIDTH;
    for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
        let x = u32::try_from(i).unwrap_or(0) % WIDTH;
        let lit = x.abs_diff(bar) < 8;
        px.copy_from_slice(if lit {
            &[255, 255, 255, 255]
        } else {
            &[64, 32, 16, 255]
        });
    }
}

/// Writes a quiet sine tone into both planes; returns the next phase.
fn fill_tone(left: &mut [u8], right: &mut [u8], mut phase: f32) -> f32 {
    let step = TAU * TONE_HZ / SAMPLE_RATE_F32;
    for (left, right) in left.chunks_exact_mut(4).zip(right.chunks_exact_mut(4)) {
        let sample = (phase.sin() * 0.05).to_le_bytes();
        left.copy_from_slice(&sample);
        right.copy_from_slice(&sample);
        phase = (phase + step) % TAU;
    }
    phase
}

/// Builds the async source registration.
pub fn info(load: &obs_rs::module::LoadContext) -> obs_rs::source::SourceInfo {
    load.create_source_builder::<KitchenSinkAsyncSource>()
        .enable_get_name()
        .enable_async_video()
        .enable_async_audio()
        .build()
}
