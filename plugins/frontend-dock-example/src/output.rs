//! Two output types: a raw output that counts the frames libobs hands it,
//! and an encoded audio output fed by the kitchen-sink encoder.

use std::ffi::CStr;

use obs_rs::data::DataObj;
use obs_rs::encoder::{EncodedPacketView, EncoderRef};
use obs_rs::hotkey::Hotkey;
use obs_rs::media::{AudioDataOutputContext, AudioRef, VideoDataOutputContext, VideoRef};
use obs_rs::obs_sys_rs::OBS_OUTPUT_AUDIO;
use obs_rs::output::traits::{
    EncodedPacketOutput, GetCongestionOutput, GetConnectTimeMsOutput, GetDefaultsOutput,
    GetDroppedFramesOutput, GetNameOutput, GetPropertiesOutput, GetTotalBytesOutput, Outputable,
    RawAudio2Output, RawAudioOutput, RawVideoOutput, UpdateOutput,
};
use obs_rs::output::{CreatableOutputContext, OutputRef, WeakOutputRef};
use obs_rs::properties::{NumberProp, Properties};
use obs_rs::source::traits::CreateError;

use crate::LOG_PREFIX;

/// Registered id of the raw output.
pub const RAW_ID: &CStr = c"kitchen_sink_raw_output";
/// Registered id of the encoded output.
pub const ENCODED_ID: &CStr = c"kitchen_sink_encoded_output";

/// Counters shared by both outputs.
#[derive(Default)]
struct Stats {
    video_frames: u64,
    audio_frames: u64,
    packets: u64,
    bytes: u64,
    log_every: u64,
    /// Whether data capture is running; libobs may call `stop` more than once.
    capturing: bool,
}

impl Stats {
    fn tick(count: &mut u64, every: u64, what: &str, ts: u64) {
        *count += 1;
        if *count % every.max(1) == 1 {
            log::info!("{LOG_PREFIX} {what} #{count} ts={ts}");
        }
    }
}

/// Begins/ends data capture on the output behind `weak`. Only encoded
/// outputs have encoders to initialise.
fn begin_capture(weak: &WeakOutputRef, encoded: bool) -> bool {
    let Some(mut output) = weak.upgrade() else {
        return false;
    };
    if !output.can_start_capture(0) {
        log::warn!("{LOG_PREFIX} output cannot begin data capture");
        return false;
    }
    if encoded && !output.init_encoders(0) {
        log::warn!("{LOG_PREFIX} output encoders failed to initialise");
    }
    output.start_capture(0)
}

fn end_capture(weak: &WeakOutputRef, stats: &mut Stats) {
    if !std::mem::take(&mut stats.capturing) {
        return;
    }
    if let Some(mut output) = weak.upgrade() {
        output.stop_capture();
    }
    log::info!(
        "{LOG_PREFIX} output stopped: {} video, {} audio frames, {} packets, {} bytes",
        stats.video_frames,
        stats.audio_frames,
        stats.packets,
        stats.bytes
    );
}

/// Raw output: receives every raw video and audio frame of the main mix.
pub struct RawOutput {
    /// Weak: a strong `OutputRef` here would keep the output alive forever.
    output: WeakOutputRef,
    stats: Stats,
}

impl RawOutput {
    const ENCODED: bool = false;
}

impl Outputable for RawOutput {
    fn get_id() -> &'static CStr {
        RAW_ID
    }

    fn create(
        context: &mut CreatableOutputContext<'_, Self>,
        output: OutputRef,
    ) -> Result<Self, CreateError> {
        context.register_hotkey(
            c"kitchen_sink.raw_output_stats",
            c"Kitchen sink: log raw output stats",
            |hotkey: &mut Hotkey, data: &mut Self| {
                if hotkey.pressed {
                    log::info!(
                        "{LOG_PREFIX} raw output: {} video frames",
                        data.stats.video_frames
                    );
                }
            },
        );
        let log_every = context.settings.get::<u64>(c"log_every").unwrap_or(300);
        Ok(Self {
            output: output.downgrade(),
            stats: Stats {
                log_every,
                ..Stats::default()
            },
        })
    }

    fn start(&mut self) -> bool {
        self.stats.capturing = begin_capture(&self.output, Self::ENCODED);
        self.stats.capturing
    }

    fn stop(&mut self, _ts: u64) {
        end_capture(&self.output, &mut self.stats);
    }
}

impl GetNameOutput for RawOutput {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Raw Output (obs-rs)"
    }
}

impl RawVideoOutput for RawOutput {
    fn raw_video(&mut self, frame: &mut VideoDataOutputContext) {
        self.stats.bytes += u64::from(frame.linesize(0));
        Stats::tick(
            &mut self.stats.video_frames,
            self.stats.log_every,
            "raw video",
            frame.timestamp(),
        );
    }
}

impl RawAudioOutput for RawOutput {
    fn raw_audio(&mut self, frame: &mut AudioDataOutputContext) {
        self.stats.bytes += u64::from(frame.frames()) * 4;
        Stats::tick(
            &mut self.stats.audio_frames,
            self.stats.log_every,
            "raw audio",
            frame.timestamp(),
        );
    }
}

impl UpdateOutput for RawOutput {
    fn update(&mut self, settings: &mut DataObj) {
        self.stats.log_every = settings.get::<u64>(c"log_every").unwrap_or(300);
    }
}

impl GetDefaultsOutput for RawOutput {
    fn get_defaults(settings: &mut DataObj) {
        settings.set_default::<i64>(c"log_every", 300);
    }
}

impl GetPropertiesOutput for RawOutput {
    fn get_properties(&self) -> Properties {
        let mut props = Properties::new();
        props.add(
            c"log_every",
            c"Log every N frames",
            NumberProp::<i32>::new_int().with_range(1..=10_000),
        );
        props
    }
}

impl GetTotalBytesOutput for RawOutput {
    fn get_total_bytes(&self) -> u64 {
        self.stats.bytes
    }
}

impl GetDroppedFramesOutput for RawOutput {
    fn get_dropped_frames(&self) -> i32 {
        0
    }
}

impl GetCongestionOutput for RawOutput {
    fn get_congestion(&self) -> f32 {
        0.0
    }
}

impl GetConnectTimeMsOutput for RawOutput {
    fn get_connect_time_ms(&self) -> i32 {
        0
    }
}

/// Encoded output: receives the packets of its audio encoder(s).
pub struct EncodedOutput {
    /// Weak: a strong `OutputRef` here would keep the output alive forever.
    output: WeakOutputRef,
    stats: Stats,
}

impl EncodedOutput {
    const ENCODED: bool = true;
}

impl Outputable for EncodedOutput {
    fn get_id() -> &'static CStr {
        ENCODED_ID
    }

    fn create(
        _context: &mut CreatableOutputContext<'_, Self>,
        output: OutputRef,
    ) -> Result<Self, CreateError> {
        Ok(Self {
            output: output.downgrade(),
            stats: Stats {
                log_every: 100,
                ..Stats::default()
            },
        })
    }

    fn start(&mut self) -> bool {
        self.stats.capturing = begin_capture(&self.output, Self::ENCODED);
        self.stats.capturing
    }

    fn stop(&mut self, _ts: u64) {
        end_capture(&self.output, &mut self.stats);
    }
}

impl GetNameOutput for EncodedOutput {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Encoded Output (obs-rs)"
    }
}

impl GetTotalBytesOutput for EncodedOutput {
    fn get_total_bytes(&self) -> u64 {
        self.stats.bytes
    }
}

impl EncodedPacketOutput for EncodedOutput {
    fn encoded_packet(&mut self, packet: &EncodedPacketView<'_>) {
        self.stats.bytes += packet.data().len() as u64;
        if self
            .stats
            .packets
            .is_multiple_of(self.stats.log_every.max(1))
        {
            log::info!(
                "{LOG_PREFIX} packet pts={} dts={} key={} track={} timebase={:?} type={:?} prio={}/{}",
                packet.pts(),
                packet.dts(),
                packet.keyframe(),
                packet.track_idx(),
                packet.timebase(),
                packet.packet_type(),
                packet.priority(),
                packet.drop_priority()
            );
        }
        self.stats.packets += 1;
    }
}

impl RawAudio2Output for EncodedOutput {
    fn raw_audio2(&mut self, idx: usize, frame: &mut AudioDataOutputContext) {
        Stats::tick(
            &mut self.stats.audio_frames,
            1000,
            &format!("raw audio track {idx}"),
            frame.timestamp(),
        );
    }
}

/// Registers both outputs.
pub fn register(load: &mut obs_rs::module::LoadContext) {
    let raw = load
        .create_output_builder::<RawOutput>()
        .enable_get_name()
        .enable_raw_video()
        .enable_raw_audio()
        .enable_update()
        .enable_get_defaults()
        .enable_get_properties()
        .enable_get_total_bytes()
        .enable_get_dropped_frames()
        .enable_get_congestion()
        .enable_get_connect_time_ms()
        .build();
    load.register_output(raw);
    let encoded = load
        .create_output_builder::<EncodedOutput>()
        .with_flags(OBS_OUTPUT_AUDIO)
        .enable_get_name()
        .enable_encoded_packet()
        .enable_get_total_bytes()
        .build();
    load.register_output(encoded);
    // `RawAudio2Output` is implemented above; enabling it would make the
    // encoded output a raw multi-track output, so it stays a trait-level
    // example only.
}

/// Starts the raw output on the main mix, or stops it if it is running.
pub fn toggle_raw(slot: &mut Option<OutputRef>) -> String {
    if let Some(mut output) = slot.take() {
        output.stop();
        return format!(
            "Raw output stopped ({} bytes, {} frames).",
            output.total_bytes(),
            output.total_frames()
        );
    }
    let (Some(video), Some(audio)) = (VideoRef::main(), AudioRef::main()) else {
        return "Video/audio not initialised.".to_owned();
    };
    match OutputRef::new(RAW_ID, c"kitchen sink raw probe", None) {
        Ok(mut output) => {
            // Raw outputs take the media directly (encoded outputs take encoders).
            output.set_video_and_audio(video, audio);
            let started = output.start();
            let text = format!(
                "Raw output start: {started} (active {}, flags {:#x}).",
                output.is_active(),
                OutputRef::registered_flags(RAW_ID)
            );
            *slot = Some(output);
            text
        }
        Err(err) => format!("Raw output create failed: {err}"),
    }
}

/// Runs the encoded output with a kitchen-sink audio encoder until called
/// again.
pub fn toggle_encoded(slot: &mut Option<(OutputRef, EncoderRef)>) -> String {
    if let Some((mut output, _encoder)) = slot.take() {
        output.force_stop();
        return format!("Encoded output stopped ({} bytes).", output.total_bytes());
    }
    let Some(audio) = AudioRef::main() else {
        return "Audio not initialised.".to_owned();
    };
    let encoder = match EncoderRef::new_audio(crate::encoder::ID, c"kitchen sink encoder", None, 0)
    {
        Ok(encoder) => encoder,
        Err(err) => return format!("Encoder create failed: {err}"),
    };
    let output = OutputRef::new(ENCODED_ID, c"kitchen sink encoded probe", None);
    let mut output = match output {
        Ok(output) => output,
        Err(err) => return format!("Encoded output create failed: {err}"),
    };
    let mut encoder = encoder;
    encoder.set_audio(&audio);
    output.set_audio_encoder(&encoder, 0);
    // Delay and reconnect settings only apply to encoded outputs.
    output.set_delay(0, 0);
    output.set_reconnect_settings(0, 0);
    let started = output.start();
    let text = format!(
        "Encoded output start: {started}; encoder {:?} codec {:?} rate {}; track 0 {:?}, \
         video encoder {}, delay {}, can pause {}, paused {}, dropped {}, type data {}.",
        encoder.name(),
        encoder.codec(),
        encoder.sample_rate(),
        output.audio_encoder(0).map(|e| e.name()),
        output.video_encoder().is_some(),
        output.delay(),
        output.can_pause(),
        output.is_paused(),
        output.frames_dropped(),
        !output.type_data().is_null(),
    );
    *slot = Some((output, encoder));
    text
}
