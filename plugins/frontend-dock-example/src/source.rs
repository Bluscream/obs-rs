//! "Kitchen Sink Source": implements every source callback the SDK offers.
//!
//! It draws a checkerboard (re-uploaded to a small texture whenever the
//! settings or the animation phase change), exposes one property of every
//! kind, keeps a fake media playlist for the media controls, logs input
//! events and registers a hotkey.

use std::ffi::{CStr, CString};

use obs_rs::data::DataObj;
use obs_rs::graphics::{GraphicsColorFormat, GraphicsTexture};
use obs_rs::hotkey::Hotkey;
use obs_rs::media::MediaState;
use obs_rs::obs_sys_rs::{obs_key_event, obs_mouse_event};
use obs_rs::properties::{
    BoolProp, ColorProp, EditableListProp, EditableListType, FontProp, NumberProp, PathProp,
    PathType, Properties, TextProp, TextType,
};
use obs_rs::source::context::{
    AudioRenderContext, CreatableSourceContext, GlobalContext, VideoRenderContext,
};
use obs_rs::source::traits::{
    ActivateSource, AudioRenderSource, CreateError, DeactivateSource, EnumActiveSource,
    EnumAllSource, FocusSource, GetDefaultsSource, GetHeightSource, GetNameSource,
    GetPropertiesSource, GetWidthSource, KeyClickSource, MediaGetDurationSource,
    MediaGetStateSource, MediaGetTimeSource, MediaNextSource, MediaPlayPauseSource,
    MediaPreviousSource, MediaRestartSource, MediaSetTimeSource, MediaStopSource, MouseClickSource,
    MouseMoveSource, MouseWheelSource, Sourceable, TransitionStartSource, TransitionStopSource,
    UpdateSource, VideoRenderSource, VideoTickSource,
};
use obs_rs::source::{
    EnumActiveContext, EnumAllContext, MouseButton, SourceRef, SourceType, WeakSourceRef,
};

use crate::LOG_PREFIX;

/// Registered source id.
pub const ID: &CStr = c"kitchen_sink_source";
/// Side length of the checkerboard texture, in texels.
const TILE: u32 = 16;
/// Length of the fake media "track", in milliseconds.
const TRACK_MS: i64 = 30_000;
/// Number of fake playlist entries.
const TRACKS: i64 = 3;

/// Settings read from the source's `DataObj`.
struct Settings {
    width: u32,
    height: u32,
    color: u32,
    checker: bool,
}

impl Settings {
    fn read(settings: &DataObj) -> Self {
        Self {
            width: settings.get::<u32>(c"width").unwrap_or(640),
            height: settings.get::<u32>(c"height").unwrap_or(360),
            color: settings.get::<u32>(c"color").unwrap_or(0xFF_33_99_FF),
            checker: settings.get::<bool>(c"checker").unwrap_or(true),
        }
    }
}

/// Per-instance state of the kitchen sink source.
pub struct KitchenSinkSource {
    /// Weak: a strong `SourceRef` here would keep the source alive forever.
    source: WeakSourceRef,
    settings: Settings,
    texture: Option<GraphicsTexture>,
    dirty: bool,
    phase: bool,
    elapsed: f32,
    media_state: MediaState,
    media_time_ms: i64,
    track: i64,
    hotkey_presses: u32,
}

impl KitchenSinkSource {
    /// The checkerboard in RGBA, `TILE * TILE` texels.
    fn pixels(&self) -> Vec<u8> {
        let [red, green, blue, alpha] = self.settings.color.to_le_bytes();
        let mut out = Vec::with_capacity((TILE * TILE * 4) as usize);
        for row in 0..TILE {
            for col in 0..TILE {
                let dark = self.settings.checker && ((col / 4 + row / 4) % 2 == 0) == self.phase;
                let shade = if dark { 2 } else { 1 };
                out.extend_from_slice(&[red / shade, green / shade, blue / shade, alpha]);
            }
        }
        out
    }

    fn name(&self) -> String {
        self.source
            .upgrade()
            .and_then(|source| source.name().ok())
            .map_or_else(|| "?".to_owned(), |n| n.to_string_lossy().into_owned())
    }
}

impl Sourceable for KitchenSinkSource {
    fn get_id() -> &'static CStr {
        ID
    }

    fn get_type() -> SourceType {
        SourceType::Input
    }

    fn create(
        context: &mut CreatableSourceContext<Self>,
        source: SourceRef,
    ) -> Result<Self, CreateError> {
        context.register_hotkey(
            c"kitchen_sink.toggle_checker",
            c"Kitchen sink: toggle checkerboard",
            |hotkey: &mut Hotkey, data: &mut Self| {
                if hotkey.pressed {
                    data.hotkey_presses += 1;
                    data.settings.checker = !data.settings.checker;
                    data.dirty = true;
                    log::info!(
                        "{LOG_PREFIX} hotkey {} pressed ({} times)",
                        hotkey.id(),
                        data.hotkey_presses
                    );
                }
            },
        );
        let audio_rate = context.with_audio(obs_rs::media::AudioRef::sample_rate);
        log::info!("{LOG_PREFIX} source created; main audio sample rate {audio_rate:?}");
        Ok(Self {
            source: source.downgrade(),
            settings: Settings::read(&context.settings),
            texture: None,
            dirty: true,
            phase: false,
            elapsed: 0.0,
            media_state: MediaState::Stopped,
            media_time_ms: 0,
            track: 0,
            hotkey_presses: 0,
        })
    }
}

impl GetNameSource for KitchenSinkSource {
    fn get_name() -> &'static CStr {
        c"Kitchen Sink Source (obs-rs)"
    }
}

impl GetWidthSource for KitchenSinkSource {
    fn get_width(&self) -> u32 {
        self.settings.width
    }
}

impl GetHeightSource for KitchenSinkSource {
    fn get_height(&self) -> u32 {
        self.settings.height
    }
}

impl GetDefaultsSource for KitchenSinkSource {
    fn get_defaults(settings: &mut DataObj) {
        settings.set_default::<i64>(c"width", 640);
        settings.set_default::<i64>(c"height", 360);
        settings.set_default::<i64>(c"color", 0xFF_33_99_FF_i64);
        settings.set_default::<bool>(c"checker", true);
        settings.set_default::<f64>(c"speed", 1.0);
        settings.set_default::<CString>(c"label", c"obs-rs".to_owned());
    }
}

impl GetPropertiesSource for KitchenSinkSource {
    fn get_properties(&self) -> Properties {
        let mut props = Properties::new();
        props
            .add(
                c"width",
                c"Width",
                NumberProp::<i32>::new_int()
                    .with_range(16..=3840)
                    .with_slider(),
            )
            .add(
                c"height",
                c"Height",
                NumberProp::<i32>::new_int()
                    .with_range(16..=2160)
                    .with_step(2),
            )
            .add(c"color", c"Colour", ColorProp)
            .add(c"checker", c"Checkerboard", BoolProp)
            .add(
                c"speed",
                c"Animation speed",
                NumberProp::<f64>::new_float(0.1)
                    .with_range(0.0..=10.0)
                    .with_slider(),
            )
            .add(c"label", c"Label", TextProp::new(TextType::Default))
            .add(
                c"secret",
                c"Secret (password field)",
                TextProp::new(TextType::Password),
            )
            .add(c"notes", c"Notes", TextProp::new(TextType::Multiline))
            .add(c"font", c"Font", FontProp)
            .add(
                c"image",
                c"Image file",
                PathProp::new(PathType::File)
                    .with_filter(c"Images (*.png *.jpg)".to_owned())
                    .with_default_path(c"C:/".to_owned()),
            )
            .add(c"folder", c"Folder", PathProp::new(PathType::Directory))
            .add(
                c"playlist",
                c"Playlist",
                EditableListProp::new(EditableListType::FilesAndUrls),
            );
        if let Some(mut list) =
            props.add_list::<CString>(c"mode", c"Mode (editable string list)", true)
        {
            list.push(c"First", c"first".to_owned());
            list.push(c"Third", c"third".to_owned());
            // Out of range on purpose: the SDK clamps the index and appends.
            list.insert(99, c"Fourth", c"fourth".to_owned());
            list.insert(1, c"Second", c"second".to_owned());
            list.push(c"Removed", c"removed".to_owned());
            list.remove(4);
            list.disable(3, true);
        }
        if let Some(mut list) = props.add_list::<i64>(c"rate", c"Rate (int list)", false) {
            list.push(c"30", 30);
            list.push(c"60", 60);
        }
        if let Some(mut list) = props.add_list::<f64>(c"gamma", c"Gamma (float list)", false) {
            list.push(c"1.0", 1.0);
            list.push(c"2.2", 2.2);
        }
        if props
            .add_list::<i64>(c"rate", c"Duplicate", false)
            .is_none()
        {
            log::info!("{LOG_PREFIX} duplicate list property rejected, as expected");
        }
        props
    }
}

impl UpdateSource for KitchenSinkSource {
    fn update(&mut self, settings: &mut DataObj, _context: &mut GlobalContext) {
        self.settings = Settings::read(settings);
        self.dirty = true;
        log::info!(
            "{LOG_PREFIX} update: {}x{} label={:?} json={}",
            self.settings.width,
            self.settings.height,
            settings.get::<CString>(c"label"),
            settings.get_json().map_or(0, |json| json.len()),
        );
    }
}

impl VideoTickSource for KitchenSinkSource {
    fn video_tick(&mut self, seconds: f32) {
        self.elapsed += seconds;
        if self.elapsed >= 0.5 {
            self.elapsed = 0.0;
            self.phase = !self.phase;
            self.dirty = true;
        }
        if self.media_state == MediaState::Playing {
            let elapsed = std::time::Duration::from_secs_f32(seconds.max(0.0)).as_millis();
            self.media_time_ms =
                (self.media_time_ms + i64::try_from(elapsed).unwrap_or(0)).min(TRACK_MS);
        }
    }
}

impl VideoRenderSource for KitchenSinkSource {
    fn video_render(&mut self, _context: &mut GlobalContext, _render: &mut VideoRenderContext) {
        let pixels = std::mem::take(&mut self.dirty).then(|| self.pixels());
        let texture = self
            .texture
            .get_or_insert_with(|| GraphicsTexture::new(TILE, TILE, GraphicsColorFormat::RGBA));
        if let Some(pixels) = pixels
            && let Err(err) = texture.set_image(&pixels, TILE * 4, false)
        {
            log::warn!("{LOG_PREFIX} texture upload failed: {err}");
        }
        texture.draw(0, 0, self.settings.width, self.settings.height, false);
    }
}

impl AudioRenderSource for KitchenSinkSource {
    // Silent: it has no children whose audio it could forward.
    fn audio_render(&mut self, _audio: &mut AudioRenderContext) {}
}

impl ActivateSource for KitchenSinkSource {
    fn activate(&mut self) {
        log::info!(
            "{LOG_PREFIX} '{}' activated (shown on program)",
            self.name()
        );
    }
}

impl DeactivateSource for KitchenSinkSource {
    fn deactivate(&mut self) {
        log::info!("{LOG_PREFIX} '{}' deactivated", self.name());
    }
}

impl EnumActiveSource for KitchenSinkSource {
    fn enum_active_sources(&mut self, _context: &EnumActiveContext) {}
}

impl EnumAllSource for KitchenSinkSource {
    fn enum_all_sources(&mut self, _context: &EnumAllContext) {}
}

impl TransitionStartSource for KitchenSinkSource {
    fn transition_start(&mut self) {
        log::info!("{LOG_PREFIX} transition start");
    }
}

impl TransitionStopSource for KitchenSinkSource {
    fn transition_stop(&mut self) {
        log::info!("{LOG_PREFIX} transition stop");
    }
}

impl MediaPlayPauseSource for KitchenSinkSource {
    fn play_pause(&mut self, pause: bool) {
        self.media_state = if pause {
            MediaState::Paused
        } else {
            MediaState::Playing
        };
        log::info!("{LOG_PREFIX} media {:?}", self.media_state);
    }
}

impl MediaGetStateSource for KitchenSinkSource {
    fn get_state(&self) -> MediaState {
        self.media_state
    }
}

impl MediaRestartSource for KitchenSinkSource {
    fn restart(&mut self) {
        self.media_time_ms = 0;
        self.media_state = MediaState::Playing;
    }
}

impl MediaStopSource for KitchenSinkSource {
    fn stop(&mut self) {
        self.media_time_ms = 0;
        self.media_state = MediaState::Stopped;
    }
}

impl MediaNextSource for KitchenSinkSource {
    fn next(&mut self) {
        self.track = (self.track + 1) % TRACKS;
        self.media_time_ms = 0;
        log::info!("{LOG_PREFIX} media track {}", self.track);
    }
}

impl MediaPreviousSource for KitchenSinkSource {
    fn previous(&mut self) {
        self.track = (self.track + TRACKS - 1) % TRACKS;
        self.media_time_ms = 0;
        log::info!("{LOG_PREFIX} media track {}", self.track);
    }
}

impl MediaGetDurationSource for KitchenSinkSource {
    fn get_duration(&self) -> i64 {
        TRACK_MS
    }
}

impl MediaGetTimeSource for KitchenSinkSource {
    fn get_time(&self) -> i64 {
        self.media_time_ms
    }
}

impl MediaSetTimeSource for KitchenSinkSource {
    fn set_time(&mut self, milliseconds: i64) {
        self.media_time_ms = milliseconds.clamp(0, TRACK_MS);
    }
}

impl MouseClickSource for KitchenSinkSource {
    fn mouse_click(
        &mut self,
        event: obs_mouse_event,
        button: MouseButton,
        pressed: bool,
        click_count: u8,
    ) {
        log::info!(
            "{LOG_PREFIX} click {button:?} pressed={pressed} count={click_count} at {},{}",
            event.x,
            event.y
        );
    }
}

impl MouseMoveSource for KitchenSinkSource {
    fn mouse_move(&mut self, event: obs_mouse_event, leave: bool) {
        log::debug!("{LOG_PREFIX} move {},{} leave={leave}", event.x, event.y);
    }
}

impl MouseWheelSource for KitchenSinkSource {
    fn mouse_wheel(&mut self, _event: obs_mouse_event, xdelta: i32, ydelta: i32) {
        log::info!("{LOG_PREFIX} wheel {xdelta},{ydelta}");
    }
}

impl KeyClickSource for KitchenSinkSource {
    fn key_click(&mut self, event: obs_key_event, pressed: bool) {
        log::info!(
            "{LOG_PREFIX} key vkey={} pressed={pressed}",
            event.native_vkey
        );
    }
}

impl FocusSource for KitchenSinkSource {
    fn focus(&mut self, focused: bool) {
        log::info!("{LOG_PREFIX} focus {focused}");
    }
}

/// Builds the source registration with every callback enabled.
pub fn info(load: &obs_rs::module::LoadContext) -> obs_rs::source::SourceInfo {
    load.create_source_builder::<KitchenSinkSource>()
        .with_icon(obs_rs::source::Icon::Custom)
        .enable_get_name()
        .enable_get_width()
        .enable_get_height()
        .enable_get_defaults()
        .enable_get_properties()
        .enable_update()
        .enable_video_tick()
        .enable_video_render()
        .enable_audio_render()
        .enable_activate()
        .enable_deactivate()
        .enable_enum_active_sources()
        .enable_enum_all_sources()
        .enable_transition_start()
        .enable_transition_stop()
        .enable_media_play_pause()
        .enable_media_get_state()
        .enable_media_restart()
        .enable_media_stop()
        .enable_media_next()
        .enable_media_previous()
        .enable_media_get_duration()
        .enable_media_get_time()
        .enable_media_set_time()
        .enable_mouse_click()
        .enable_mouse_move()
        .enable_mouse_wheel()
        .enable_key_click()
        .enable_focus()
        .build()
}
