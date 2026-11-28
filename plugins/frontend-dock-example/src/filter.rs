//! "Kitchen Sink Filter": a video filter running a custom effect, an async
//! video frame observer and an audio gain, all in one filter type.

use std::ffi::CStr;

use obs_rs::data::DataObj;
use obs_rs::graphics::{
    GraphicsAddressMode, GraphicsAllowDirectRendering, GraphicsColorFormat, GraphicsEffect,
    GraphicsEffectContext, GraphicsEffectTextureParam, GraphicsEffectVec2Param,
    GraphicsSampleFilter, GraphicsSamplerInfo, GraphicsSamplerState, Vec2,
};
use obs_rs::media::{AudioDataContext, VideoDataSourceContext};
use obs_rs::properties::{NumberProp, Properties};
use obs_rs::source::context::{CreatableSourceContext, GlobalContext, VideoRenderContext};
use obs_rs::source::traits::{
    CreateError, FilterAudioSource, FilterVideoSource, GetDefaultsSource, GetNameSource,
    GetPropertiesSource, Sourceable, UpdateSource, VideoRenderSource,
};
use obs_rs::source::{SourceRef, SourceType, WeakSourceRef};

use crate::LOG_PREFIX;

/// Registered filter id.
pub const ID: &CStr = c"kitchen_sink_filter";

/// Blends the image towards grey by `amount.x`.
const EFFECT: &CStr = cr"
uniform float4x4 ViewProj;
uniform texture2d image;
uniform float2 amount;

sampler_state def_sampler {
    Filter   = Linear;
    AddressU = Clamp;
    AddressV = Clamp;
};

struct VertInOut {
    float4 pos : POSITION;
    float2 uv  : TEXCOORD0;
};

VertInOut VSDefault(VertInOut vert_in)
{
    VertInOut vert_out;
    vert_out.pos = mul(float4(vert_in.pos.xyz, 1.0), ViewProj);
    vert_out.uv  = vert_in.uv;
    return vert_out;
}

float4 PSDesaturate(VertInOut vert_in) : TARGET
{
    float4 c = image.Sample(def_sampler, vert_in.uv);
    float g = dot(c.rgb, float3(0.299, 0.587, 0.114));
    return float4(lerp(c.rgb, float3(g, g, g), amount.x), c.a);
}

technique Draw
{
    pass
    {
        vertex_shader = VSDefault(vert_in);
        pixel_shader  = PSDesaturate(vert_in);
    }
}
";

/// Per-instance state of the kitchen sink filter.
pub struct KitchenSinkFilter {
    /// Weak: a strong `SourceRef` here would keep the filter alive forever.
    source: WeakSourceRef,
    effect: Option<GraphicsEffect>,
    amount: Option<GraphicsEffectVec2Param>,
    image: Option<GraphicsEffectTextureParam>,
    sampler: GraphicsSamplerState,
    desaturate: f32,
    gain: f32,
    async_frames: u64,
}

impl Sourceable for KitchenSinkFilter {
    fn get_id() -> &'static CStr {
        ID
    }

    fn get_type() -> SourceType {
        SourceType::Filter
    }

    fn create(
        context: &mut CreatableSourceContext<Self>,
        source: SourceRef,
    ) -> Result<Self, CreateError> {
        let mut effect = GraphicsEffect::from_effect_string(EFFECT, c"kitchen_sink_filter.effect");
        let (amount, image) = if let Some(effect) = effect.as_mut() {
            (
                effect.get_effect_param_by_name(c"amount"),
                effect.get_effect_param_by_name(c"image"),
            )
        } else {
            log::warn!("{LOG_PREFIX} filter effect failed to compile; passing through");
            (None, None)
        };
        let sampler = GraphicsSamplerInfo::new()
            .with_address_u(GraphicsAddressMode::Clamp)
            .with_address_v(GraphicsAddressMode::Clamp)
            .with_address_w(GraphicsAddressMode::Clamp)
            .with_filter(GraphicsSampleFilter::Linear)
            .into();
        let mut filter = Self {
            source: source.downgrade(),
            effect,
            amount,
            image,
            sampler,
            desaturate: 0.5,
            gain: 1.0,
            async_frames: 0,
        };
        filter.apply(&context.settings);
        Ok(filter)
    }
}

impl KitchenSinkFilter {
    fn apply(&mut self, settings: &DataObj) {
        self.desaturate = settings.get::<f32>(c"desaturate").unwrap_or(0.5);
        let db = settings.get::<f32>(c"gain_db").unwrap_or(0.0);
        self.gain = 10_f32.powf(db / 20.0);
    }
}

impl GetNameSource for KitchenSinkFilter {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Filter (obs-rs)"
    }
}

impl GetDefaultsSource for KitchenSinkFilter {
    fn get_defaults(settings: &mut DataObj) {
        settings.set_default::<f64>(c"desaturate", 0.5);
        settings.set_default::<f64>(c"gain_db", 0.0);
    }
}

impl GetPropertiesSource for KitchenSinkFilter {
    fn get_properties(&self) -> Properties {
        let mut props = Properties::new();
        props
            .add(
                c"desaturate",
                c"Desaturate",
                NumberProp::<f64>::new_float(0.01)
                    .with_range(0.0..=1.0)
                    .with_slider(),
            )
            .add(
                c"gain_db",
                c"Audio gain (dB)",
                NumberProp::<f64>::new_float(0.5)
                    .with_range(-30.0..=30.0)
                    .with_slider(),
            );
        props
    }
}

impl UpdateSource for KitchenSinkFilter {
    fn update(&mut self, settings: &mut DataObj, _context: &mut GlobalContext) {
        self.apply(settings);
    }
}

impl VideoRenderSource for KitchenSinkFilter {
    fn video_render(&mut self, _context: &mut GlobalContext, render: &mut VideoRenderContext) {
        let Self {
            source,
            effect,
            amount,
            image,
            sampler,
            desaturate,
            ..
        } = self;
        let Some(mut source) = source.upgrade() else {
            return;
        };
        let Some(effect) = effect.as_mut() else {
            source.skip_video_filter();
            return;
        };
        let mut size = (0, 0);
        source.do_with_target(|target| size = (target.width(), target.height()));
        let desaturate = *desaturate;
        let set_params = |context: &mut GraphicsEffectContext, _effect: &mut GraphicsEffect| {
            if let Some(amount) = amount {
                amount.set_vec2(context, &Vec2::new(desaturate, 0.0));
            }
            if let Some(image) = image {
                image.set_next_sampler(context, sampler);
            }
        };
        // Both entry points: a fully desaturated filter names the technique
        // explicitly, otherwise the effect's default ("Draw") is used.
        if desaturate >= 1.0 {
            source.process_filter_tech(
                render,
                effect,
                size,
                GraphicsColorFormat::RGBA,
                GraphicsAllowDirectRendering::AllowDirectRendering,
                c"Draw",
                set_params,
            );
        } else {
            source.process_filter(
                render,
                effect,
                size,
                GraphicsColorFormat::RGBA,
                GraphicsAllowDirectRendering::AllowDirectRendering,
                set_params,
            );
        }
    }
}

impl FilterVideoSource for KitchenSinkFilter {
    fn filter_video(&mut self, video: &mut VideoDataSourceContext) {
        self.async_frames += 1;
        if self.async_frames % 300 == 1 {
            log::info!(
                "{LOG_PREFIX} async frame #{} {:?} {}x{} ts={}",
                self.async_frames,
                video.format(),
                video.width(),
                video.height(),
                video.timestamp()
            );
        }
    }
}

impl FilterAudioSource for KitchenSinkFilter {
    fn filter_audio(&mut self, audio: &mut AudioDataContext) {
        for channel in 0..audio.channels() {
            if let Some(samples) = audio.get_channel_as_mut_slice(channel) {
                for sample in samples {
                    *sample *= self.gain;
                }
            }
        }
    }
}

/// Builds the filter registration.
pub fn info(load: &obs_rs::module::LoadContext) -> obs_rs::source::SourceInfo {
    load.create_source_builder::<KitchenSinkFilter>()
        .enable_get_name()
        .enable_get_defaults()
        .enable_get_properties()
        .enable_update()
        .enable_video_render()
        .enable_filter_video()
        .enable_filter_audio()
        .build()
}
