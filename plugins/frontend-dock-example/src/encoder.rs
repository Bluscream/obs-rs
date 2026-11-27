//! Kitchen-sink encoders, both hidden from OBS's encoder lists
//! (`EncoderCap::Internal`):
//!
//! - an audio encoder that turns every frame into a tiny packet (frame
//!   count + pts), which the encoded output consumes, and
//! - a video encoder implementing the GPU texture path, registered only
//!   (running it needs a real hardware encoder behind it).

use std::ffi::CStr;

use obs_rs::data::DataObj;
use obs_rs::encoder::{
    CreatableEncoderContext, Encodable, EncodeEncoder, EncodeError, EncodeStatus,
    EncodeTextureEncoder, EncoderCap, EncoderFrame, EncoderPacket, EncoderRef, EncoderType,
    GetDefaultsEncoder, GetExtraDataEncoder, GetFrameSizeEncoder, GetNameEncoder,
    GetPropertiesEncoder, GetSeiDataEncoder, UpdateEncoder, WeakEncoderRef,
};
use obs_rs::properties::{NumberProp, Properties};
use obs_rs::source::traits::CreateError;

use crate::LOG_PREFIX;

/// Registered id of the audio encoder.
pub const ID: &CStr = c"kitchen_sink_audio_encoder";
/// Registered id of the texture (video) encoder.
pub const TEXTURE_ID: &CStr = c"kitchen_sink_texture_encoder";
/// Samples per packet.
const FRAME_SIZE: usize = 1024;

/// The audio encoder's state.
pub struct AudioEncoder {
    /// Weak: a strong `EncoderRef` here would keep the encoder alive forever.
    encoder: WeakEncoderRef,
    bitrate: i64,
    packets: u64,
}

impl Encodable for AudioEncoder {
    fn get_id() -> &'static CStr {
        ID
    }

    fn get_codec() -> &'static CStr {
        c"kitchen_sink_pcm"
    }

    fn get_type() -> EncoderType {
        EncoderType::Audio
    }

    fn create(
        context: &mut CreatableEncoderContext<Self>,
        encoder: EncoderRef,
    ) -> Result<Self, CreateError> {
        log::info!(
            "{LOG_PREFIX} encoder created: id={:?} rate={}",
            encoder.id(),
            encoder.sample_rate()
        );
        Ok(Self {
            encoder: encoder.downgrade(),
            bitrate: context.settings.get::<i64>(c"bitrate").unwrap_or(128),
            packets: 0,
        })
    }
}

impl GetNameEncoder for AudioEncoder {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Audio Encoder (obs-rs)"
    }
}

impl EncodeEncoder for AudioEncoder {
    fn encode(
        &mut self,
        frame: &EncoderFrame<'_>,
        packet: &mut EncoderPacket<'_>,
    ) -> Result<EncodeStatus, EncodeError> {
        let rate = self
            .encoder
            .upgrade()
            .map_or(48_000, |encoder| encoder.sample_rate());
        packet.write(&frame.frames().to_le_bytes());
        packet
            .writer()
            .extend_from_slice(&frame.pts().to_le_bytes());
        if self.packets == 0 {
            log::info!(
                "{LOG_PREFIX} first audio frame: plane 0 present={} linesize={}",
                !frame.plane_ptr(0).is_null(),
                frame.linesize(0)
            );
        }
        packet.set_pts(frame.pts());
        packet.set_dts(frame.pts());
        packet.set_keyframe(true);
        packet.set_priority(0);
        packet.set_drop_priority(0);
        packet.set_track_idx(0);
        packet.set_timebase(1, i32::try_from(rate).unwrap_or(48_000));
        packet.set_packet_type(EncoderType::Audio);
        self.packets += 1;
        Ok(EncodeStatus::Received)
    }
}

impl GetFrameSizeEncoder for AudioEncoder {
    fn get_frame_size(&self) -> usize {
        FRAME_SIZE
    }
}

impl GetExtraDataEncoder for AudioEncoder {
    fn get_extra_data(&mut self, out: &mut Vec<u8>) -> bool {
        out.extend_from_slice(b"kitchen-sink");
        true
    }
}

impl UpdateEncoder for AudioEncoder {
    fn update(&mut self, settings: &mut DataObj) -> bool {
        self.bitrate = settings.get::<i64>(c"bitrate").unwrap_or(self.bitrate);
        log::info!("{LOG_PREFIX} encoder bitrate now {} kbps", self.bitrate);
        true
    }
}

impl GetDefaultsEncoder for AudioEncoder {
    fn get_defaults(settings: &mut DataObj) {
        settings.set_default::<i64>(c"bitrate", 128);
    }
}

impl GetPropertiesEncoder for AudioEncoder {
    fn get_properties(&self) -> Properties {
        let mut props = Properties::new();
        props.add(
            c"bitrate",
            c"Bitrate (kbps)",
            NumberProp::<i32>::new_int()
                .with_range(32..=320)
                .with_step(32),
        );
        props
    }
}

/// The texture encoder's state (never runs; see the module docs).
pub struct TextureEncoder;

impl Encodable for TextureEncoder {
    fn get_id() -> &'static CStr {
        TEXTURE_ID
    }

    fn get_codec() -> &'static CStr {
        c"kitchen_sink_texture"
    }

    fn get_type() -> EncoderType {
        EncoderType::Video
    }

    fn create(
        _context: &mut CreatableEncoderContext<Self>,
        _encoder: EncoderRef,
    ) -> Result<Self, CreateError> {
        Ok(Self)
    }
}

impl GetNameEncoder for TextureEncoder {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Texture Encoder (obs-rs)"
    }
}

impl EncodeTextureEncoder for TextureEncoder {
    fn encode_texture(
        &mut self,
        _handle: u32,
        pts: i64,
        lock_key: u64,
        next_key: &mut u64,
        packet: &mut EncoderPacket<'_>,
    ) -> Result<EncodeStatus, EncodeError> {
        *next_key = lock_key;
        packet.set_pts(pts);
        Ok(EncodeStatus::NotReady)
    }
}

impl GetSeiDataEncoder for TextureEncoder {
    fn get_sei_data(&mut self, _out: &mut Vec<u8>) -> bool {
        false
    }
}

/// Registers both encoders.
pub fn register(load: &mut obs_rs::module::LoadContext) {
    let audio = load
        .create_encoder_builder::<AudioEncoder>()
        .with_caps(EncoderCap::Internal.into())
        .enable_get_name()
        .enable_encode()
        .enable_get_frame_size()
        .enable_get_extra_data()
        .enable_update()
        .enable_get_defaults()
        .enable_get_properties()
        .build();
    load.register_encoder(audio);
    let texture = load
        .create_encoder_builder::<TextureEncoder>()
        .with_caps(EncoderCap::Internal | EncoderCap::PassTexture)
        // libobs rejects encoders without a name.
        .enable_get_name()
        .enable_encode_texture()
        .enable_get_sei_data()
        .build();
    load.register_encoder(texture);
}

/// What `EncoderRef::registered_type` reports for the audio encoder.
pub fn describe_registration() -> String {
    format!("{:?}", EncoderRef::registered_type(ID))
}
