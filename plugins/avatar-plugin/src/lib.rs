use obs_rs::{
    obs_register_module, obs_sys_rs,
    prelude::*,
    properties::{NumberProp, PathProp, PathType, Properties, TextProp, TextType},
    source::{
        CreateError, GetHeightSource, GetNameSource, GetPropertiesSource, GetWidthSource,
        KeyClickSource, MouseButton, MouseClickSource, MouseMoveSource, SourceRef, SourceType,
        Sourceable, UpdateSource, VideoRenderSource, VideoTickSource, WeakSourceRef,
    },
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::atomic;

pub mod input_capture;
pub mod loader;

use loader::{Avatar, AvatarLoader, ImageData};

/// Logs the render state once, on the first frame.
static FIRST_RENDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Frame counter for the periodic render log.
static FRAME_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Texture cache, so images are not loaded twice
struct TextureCache {
    /// Map of path -> OBS texture (raw pointer)
    textures: HashMap<PathBuf, *mut obs_sys_rs::gs_texture_t>,
}

// Whether sharing these raw gs_texture pointers across threads is sound has
// not been verified; documenting (or removing) these impls is deferred.
#[allow(clippy::undocumented_unsafe_blocks)]
unsafe impl Send for TextureCache {}
#[allow(clippy::undocumented_unsafe_blocks)]
unsafe impl Sync for TextureCache {}

impl TextureCache {
    fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    /// Returns the texture, creating it from `ImageData` if needed
    /// Must only be called in the graphics context (`video_render`)
    fn get_or_create(&mut self, image: &ImageData) -> Option<*mut obs_sys_rs::gs_texture_t> {
        if !self.textures.contains_key(&image.path) {
            // SAFETY: callers are inside the graphics context (see above), and
            // `data_ptr_ptr` points at `image.data`, which outlives the call;
            // libobs copies the pixels into the new texture.
            unsafe {
                let data_ptr = image.data.as_ptr();
                let mut data_ptr_ptr = data_ptr;

                let texture = obs_sys_rs::gs_texture_create(
                    image.width,
                    image.height,
                    obs_sys_rs::gs_color_format_GS_RGBA,
                    1,
                    &raw mut data_ptr_ptr,
                    0,
                );

                if !texture.is_null() {
                    self.textures.insert(image.path.clone(), texture);
                }
            }
        }

        self.textures.get(&image.path).copied()
    }

    /// Clears the cache
    fn clear(&mut self) {
        // SAFETY: every pointer in the map came from `gs_texture_create` and is
        // destroyed exactly once, as `drain` removes it.
        unsafe {
            for (_, texture) in self.textures.drain() {
                obs_sys_rs::gs_texture_destroy(texture);
            }
        }
    }
}

impl Drop for TextureCache {
    fn drop(&mut self) {
        self.clear();
    }
}

/// The avatar source
#[allow(dead_code)] // a few fields are state held for OBS lifetime guarantees and aren't read directly
struct AvatarSource {
    /// Weak handle to our own source: a strong `SourceRef` here would keep
    /// the source alive forever.
    source: WeakSourceRef,

    /// Avatar loader with caching
    loader: AvatarLoader,

    /// OBS texture cache
    texture_cache: TextureCache,

    /// The loaded avatar
    avatar: Option<Avatar>,

    /// The active mode
    current_mode: String,

    /// The current facial expression (None = no face)
    current_face: Option<String>,

    /// Hand state (left and right): current animation frame
    left_hand_frame: usize,
    right_hand_frame: usize,

    /// Pressed keys (for animation)
    pressed_keys: std::collections::HashSet<String>,

    /// Current audio level (0.0 - 1.0)
    audio_level: f32,

    /// Whether the avatar is talking
    is_speaking: bool,

    /// Threshold for detecting speech
    speech_threshold: f32,

    /// Path to `avatar_config.json`
    avatar_path: PathBuf,

    /// Canvas width and height
    width: u32,
    height: u32,

    /// Input capture for keys (Wayland only)
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    input_capture: Option<input_capture::InputCapture>,
}

impl Sourceable for AvatarSource {
    fn get_id() -> &'static CStr {
        c"avatar_source"
    }

    fn get_type() -> SourceType {
        SourceType::Input
    }

    fn create(
        create: &mut CreatableSourceContext<Self>,
        source: SourceRef,
    ) -> Result<Self, CreateError> {
        let settings = &create.settings;

        // Get the avatar directory path
        let avatar_path = settings.get::<Cow<'_, str>>(c"avatar_path").map_or_else(
            || PathBuf::from("./assets/bongo_cat"),
            |s| PathBuf::from(s.as_ref()),
        );

        log::debug!("Avatar path: {}", avatar_path.display());
        let width = settings.get(c"width").unwrap_or(1280);
        let height = settings.get(c"height").unwrap_or(768);
        let speech_threshold = settings.get(c"speech_threshold").unwrap_or(0.15);

        let current_mode = settings
            .get::<Cow<'_, str>>(c"mode")
            .map_or_else(|| "keyboard".to_string(), |s| s.to_string());

        // Load the avatar from its config file
        let avatar = if avatar_path.is_file() {
            log::info!("Loading avatar from config file: {}", avatar_path.display());
            match Avatar::load_from_config(&avatar_path) {
                Ok(av) => {
                    log::info!("Avatar loaded: {}", av.name);
                    log::debug!("Name: {}", av.name);
                    log::debug!("Available modes: {:?}", av.available_modes);
                    log::debug!("Face images: {} loaded", av.face_images.len());
                    log::debug!("Modes loaded: {}", av.modes.len());

                    // Details of the current mode
                    if let Some(mode) = av.get_mode(&current_mode) {
                        log::debug!("Current mode '{current_mode}' details:");
                        let current_face: Option<String> = None; // This variable is not used elsewhere, so it's fine to define it here.
                        log::debug!("Current face: {current_face:?}");
                        log::debug!("Background: {}", mode.background.is_some());
                        log::debug!("Cat background: {}", mode.cat_background.is_some());
                        log::debug!("Left hand: {}", mode.left_hand.is_some());
                        if let Some(ref lh) = mode.left_hand {
                            log::debug!("- up_image: {}", lh.up_image.path.display());
                            log::debug!("- frame_images: {}", lh.frame_images.len());
                        }
                        log::debug!("Right hand: {}", mode.right_hand.is_some());
                        if let Some(ref rh) = mode.right_hand {
                            log::debug!("- up_image: {}", rh.up_image.path.display());
                            log::debug!("- frame_images: {}", rh.frame_images.len());
                        }
                        log::debug!("Key images: {} keys", mode.key_images.len());
                        for key in mode.key_images.keys() {
                            log::debug!("- {key}");
                        }
                    } else {
                        log::warn!("Current mode '{current_mode}' not found!");
                        log::warn!("Available modes: {:?}", av.available_modes);
                    }

                    Some(av)
                }
                Err(e) => {
                    log::error!("✗ Failed to load avatar from config: {e:?}");
                    None
                }
            }
        } else if avatar_path.is_dir() {
            log::info!("Loading avatar from directory: {}", avatar_path.display());
            match Avatar::load_from_file(&avatar_path) {
                Ok(av) => {
                    log::debug!("✓ Avatar loaded successfully!");
                    log::debug!("Name: {}", av.name);
                    log::debug!("Available modes: {:?}", av.available_modes);
                    Some(av)
                }
                Err(e) => {
                    log::error!("✗ Failed to load avatar from directory: {e:?}");
                    None
                }
            }
        } else {
            log::warn!(
                "✗ Avatar path is neither file nor directory: {}",
                avatar_path.display()
            );
            None
        };

        if avatar.is_none() {
            log::error!("Failed to load avatar from: {}", avatar_path.display());
        }

        Ok(Self {
            source: source.downgrade(),
            loader: AvatarLoader::new(),
            texture_cache: TextureCache::new(),
            avatar,
            current_mode,
            current_face: None, // No face by default
            left_hand_frame: 0,
            right_hand_frame: 0,
            pressed_keys: std::collections::HashSet::new(),
            audio_level: 0.0,
            is_speaking: false,
            speech_threshold,
            avatar_path,
            width,
            height,

            #[cfg(all(target_os = "linux", feature = "wayland"))]
            input_capture: {
                match input_capture::InputCapture::new() {
                    Ok(capture) => {
                        log::info!("✓ Input capture initialized (polling mode)");
                        Some(capture)
                    }
                    Err(e) => {
                        log::warn!("✗ Failed to initialize input capture: {e:?}");
                        None
                    }
                }
            },
        })
    }
}

impl GetNameSource for AvatarSource {
    fn get_name() -> &'static CStr {
        c"Avatar Source"
    }
}

impl GetWidthSource for AvatarSource {
    fn get_width(&self) -> u32 {
        self.width
    }
}

impl GetHeightSource for AvatarSource {
    fn get_height(&self) -> u32 {
        self.height
    }
}

impl GetPropertiesSource for AvatarSource {
    fn get_properties(&self) -> Properties {
        let mut properties = Properties::new();

        // Path to avatar config.json
        properties.add(
            c"avatar_path",
            c"Avatar JSON file",
            PathProp::new(PathType::File),
        );

        // Current mode (text field)
        properties.add(
            c"mode",
            c"Current Mode (e.g., keyboard, standard)",
            TextProp::new(TextType::Default),
        );

        // Canvas size
        properties.add(
            c"width",
            c"Canvas Width",
            NumberProp::new_int().with_range(100u32..=3840),
        );

        properties.add(
            c"height",
            c"Canvas Height",
            NumberProp::new_int().with_range(100u32..=2160),
        );

        // Threshold for detecting speech
        properties.add(
            c"speech_threshold",
            c"Speech Detection Threshold",
            NumberProp::new_float(0.01)
                .with_range(0.0..=1.0)
                .with_slider(),
        );

        // Animation speed
        properties.add(
            c"animation_speed",
            c"Animation Speed",
            NumberProp::new_float(0.1)
                .with_range(0.1..=20.0)
                .with_slider(),
        );

        properties
    }
}

impl UpdateSource for AvatarSource {
    fn update(&mut self, settings: &mut DataObj, _context: &mut GlobalContext) {
        // Update the avatar path and reload it if it changed
        if let Some(path) = settings.get::<Cow<'_, str>>(c"avatar_path") {
            let new_path = PathBuf::from(path.as_ref());
            if new_path != self.avatar_path {
                self.avatar_path.clone_from(&new_path);
                // Clear the texture cache
                self.texture_cache.clear();

                // Reload the avatar
                self.avatar = if new_path.is_file() {
                    Avatar::load_from_config(&new_path).ok()
                } else if new_path.is_dir() {
                    Avatar::load_from_file(&new_path).ok()
                } else {
                    None
                };

                if self.avatar.is_none() {
                    log::error!("Failed to reload avatar from: {}", new_path.display());
                }
            }
        }

        // Update the current mode
        if let Some(mode) = settings.get::<Cow<'_, str>>(c"mode") {
            self.current_mode = mode.to_string();
        }

        if let Some(width) = settings.get(c"width") {
            self.width = width;
        }

        if let Some(height) = settings.get(c"height") {
            self.height = height;
        }

        if let Some(threshold) = settings.get(c"speech_threshold") {
            self.speech_threshold = threshold;
        }
    }
}

impl VideoTickSource for AvatarSource {
    fn video_tick(&mut self, _seconds: f32) {
        // Poll input capture (Wayland)
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        if let Some(ref mut capture) = self.input_capture {
            let events = capture.poll();
            for event in events {
                match event {
                    input_capture::InputEvent::KeyPress(key) => {
                        log::debug!("🎹 Key PRESSED: {key} (0x{key:04X})");
                        self.pressed_keys.insert(key.to_string());

                        // Name common keys
                        match key {
                            1 => log::debug!("→ ESC"),
                            28 => log::debug!("→ ENTER"),
                            57 => log::debug!("→ SPACE"),
                            30 => log::debug!("→ A"),
                            48 => log::debug!("→ B"),
                            _ => {}
                        }
                    }
                    input_capture::InputEvent::KeyRelease(key) => {
                        log::debug!("🎹 Key RELEASED: {key} (0x{key:04X})");
                        self.pressed_keys.remove(&key.to_string());
                    }
                    // if !running.load(Ordering::Relaxed) {
                    //     break;
                    // }
                    _ => {}
                }
            }
        }

        // Update the talking state from the audio level
        self.is_speaking = self.audio_level > self.speech_threshold;

        // TODO: animate hands from pressed keys
        // TODO: animate the mouth while talking
    }
}

impl VideoRenderSource for AvatarSource {
    fn video_render(&mut self, _context: &mut GlobalContext, _render: &mut VideoRenderContext) {
        // Destructure to borrow fields separately
        let Self {
            texture_cache,
            avatar,
            current_mode,
            current_face,
            pressed_keys,
            ..
        } = self;

        let Some(avatar) = avatar.as_ref() else {
            return;
        };

        let Some(mode) = avatar.get_mode(current_mode) else {
            static LOGGED_NO_MODE: atomic::AtomicBool = atomic::AtomicBool::new(false);
            if !LOGGED_NO_MODE.load(atomic::Ordering::Relaxed) {
                log::warn!(
                    "✗ Mode '{}' not found. Available modes: {:?}",
                    current_mode,
                    avatar.available_modes
                );
                LOGGED_NO_MODE.store(true, atomic::Ordering::Relaxed);
            }
            return;
        };

        // Debug output, once
        if FIRST_RENDER.load(std::sync::atomic::Ordering::Relaxed) {
            log::debug!("=== AVATAR RENDERING ===");
            log::debug!("Mode: {current_mode}");
            log::debug!("Face: {current_face:?}");
            log::debug!("Has background: {}", mode.background.is_some());
            log::debug!("Has cat_background: {}", mode.cat_background.is_some());
            log::debug!("Has left_hand: {}", mode.left_hand.is_some());
            log::debug!("Has right_hand: {}", mode.right_hand.is_some());
            log::debug!("Left hand key frames: {}", mode.left_hand_key_frames.len());
            log::debug!(
                "Right hand key frames: {}",
                mode.right_hand_key_frames.len()
            );
            log::debug!("Key images: {}", mode.key_images.len());
            log::debug!("=========================");
            FIRST_RENDER.store(false, std::sync::atomic::Ordering::Relaxed);
        }

        // Helper that draws a sprite
        // Keeps the unsafe code in one function for clarity
        let draw_sprite = |texture_cache: &mut TextureCache, image: &ImageData, x: f32, y: f32| {
            if let Some(tex_ptr) = texture_cache.get_or_create(image) {
                // The unsafe block is isolated and its purpose is clear
                // Sprite positions are small, in-frame pixel offsets.
                #[allow(clippy::cast_possible_truncation)]
                let (x, y) = (x as i32, y as i32);
                // SAFETY: called from `video_render`, i.e. inside the graphics
                // context, with a texture this cache created and still owns.
                unsafe {
                    // Uses obs_source_draw, like the C++ version
                    // This is the right call for a source (not a filter)
                    obs_sys_rs::obs_source_draw(
                        tex_ptr, x,     // x position
                        y,     // y position
                        0,     // cx (0 = use texture width)
                        0,     // cy (0 = use texture height)
                        false, // flip vertically
                    );
                }
            }
        };

        // ===== Render every layer (safe logic) =====

        // 1. Background
        if let Some(ref bg) = mode.background {
            draw_sprite(texture_cache, bg, 0.0, 0.0);
        }

        // 2. The cat's body
        if let Some(ref cat) = mode.cat_background {
            draw_sprite(texture_cache, cat, 0.0, 0.0);
        }

        // 3. The face
        if let Some(face_name) = current_face
            && let Some(face) = avatar.face_images.get(face_name)
        {
            draw_sprite(texture_cache, face, 0.0, 0.0);
        }

        // 4. Pressed keys (before the hands, so the hands are on top)
        for (key_str, key_image) in &mode.key_images {
            // Try to parse the key string as a keycode
            if let Ok(key_code) = key_str.parse::<u32>() {
                // Check whether this key is pressed
                if pressed_keys.contains(&key_code.to_string()) {
                    draw_sprite(texture_cache, key_image, 0.0, 0.0);
                }
            }
        }

        // 5. Work out which hands are pressing and which frames to use
        let mut left_hand_pressed_key: Option<u32> = None;
        let mut right_hand_pressed_key: Option<u32> = None;

        // Check every pressed key
        for key_str in pressed_keys.iter() {
            if let Ok(key_code) = key_str.parse::<u32>() {
                // Check the left hand
                if mode.left_hand_key_frames.contains_key(&key_code) {
                    left_hand_pressed_key = Some(key_code);
                }

                // Check the right hand
                if mode.right_hand_key_frames.contains_key(&key_code) {
                    right_hand_pressed_key = Some(key_code);
                }
            }
        }

        // 6. Left hand, animated by key presses
        if let Some(ref hand) = mode.left_hand {
            // Use the animation frame of a pressed key, if any
            if let Some(key_code) = left_hand_pressed_key {
                if let Some(frame_image) = mode.left_hand_key_frames.get(&key_code) {
                    draw_sprite(texture_cache, frame_image, 0.0, 0.0);
                } else {
                    // Fall back to the raised hand
                    draw_sprite(texture_cache, &hand.up_image, 0.0, 0.0);
                }
            } else {
                // Hand raised (no key pressed)
                draw_sprite(texture_cache, &hand.up_image, 0.0, 0.0);
            }
        }

        // 7. Right hand, animated by key presses
        if let Some(ref hand) = mode.right_hand {
            // Use the animation frame of a pressed key, if any
            if let Some(key_code) = right_hand_pressed_key {
                if let Some(frame_image) = mode.right_hand_key_frames.get(&key_code) {
                    draw_sprite(texture_cache, frame_image, 0.0, 0.0);
                } else {
                    // Fall back to the raised hand
                    draw_sprite(texture_cache, &hand.up_image, 0.0, 0.0);
                }
            } else {
                // Hand raised (no key pressed)
                draw_sprite(texture_cache, &hand.up_image, 0.0, 0.0);
            }
        }

        // Debug output (less often)
        let frame = FRAME_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if frame.is_multiple_of(300) {
            log::debug!("✓ Rendered frame {frame}");
        }
    }
}

impl KeyClickSource for AvatarSource {
    fn key_click(&mut self, event: obs_sys_rs::obs_key_event, pressed: bool) {
        let Some(ref avatar) = self.avatar else {
            return;
        };

        // Simple vkey -> string mapping
        let key_str = match event.native_vkey {
            // 0-9 and A-Z are their ASCII codes.
            48..=57 | 65..=90 => char::from_u32(event.native_vkey).map_or_else(
                || "unknown".to_string(),
                |c| c.to_ascii_lowercase().to_string(),
            ),
            112..=123 => format!("f{}", event.native_vkey - 111), // f1-f12
            27 => "escape".to_string(),
            _ => "unknown".to_string(),
        };

        if pressed {
            // Add to the set of pressed keys
            self.pressed_keys.insert(key_str.clone());

            // Switch faces with keys 1-4
            let face_id = match key_str.as_str() {
                "1" => Some("f1"),
                "2" => Some("f2"),
                "3" => Some("f3"),
                "4" => Some("f4"),
                _ => None, // includes "0" / "escape": reset the face
            };

            if let Some(fid) = face_id {
                // Check that the face exists
                if avatar.face_images.contains_key(fid) {
                    log::debug!("Switching to face: {fid}");
                    self.current_face = Some(fid.to_string());
                }
            } else if key_str == "0" || key_str == "escape" {
                log::debug!("Clearing face");
                self.current_face = None;
            }

            // Check whether this is a facial expression (from the config)
            if let Some(_face_img) = avatar.get_face_by_key(&key_str) {
                self.current_face = Some(key_str.clone());
            }

            // Check whether this key belongs to the current mode
            if let Some(mode) = avatar.get_mode(&self.current_mode)
                && let Some(_key_img) = mode.key_images.get(&key_str)
            {
                // TODO: show the key press animation
                // TODO: animate the hands
            }
        } else {
            // Remove from the set of pressed keys
            self.pressed_keys.remove(&key_str);
        }
    }
}

impl MouseClickSource for AvatarSource {
    fn mouse_click(
        &mut self,
        _event: obs_sys_rs::obs_mouse_event,
        button: MouseButton,
        pressed: bool,
        _click_count: u8,
    ) {
        if !pressed {
            return;
        }

        // TODO: react to mouse clicks
        match button {
            // Left: e.g. show a pointing gesture (self.point_gesture());
            // Right: a different reaction.
            MouseButton::Left | MouseButton::Right | MouseButton::Middle => {}
        }
    }
}

impl MouseMoveSource for AvatarSource {
    fn mouse_move(&mut self, _event: obs_sys_rs::obs_mouse_event, _leave: bool) {
        // TODO: make the avatar's eyes follow the mouse
        // let mouse_x = event.x;
        // let mouse_y = event.y;

        // self.look_at(mouse_x, mouse_y);
    }
}

// impl FilterAudioSource to process audio input
// If this should be a filter instead of a source,
// uncomment this block and change get_type() to SourceType::Filter

/*
impl FilterAudioSource for AvatarSource {
    fn filter_audio(&mut self, audio: &mut AudioDataContext) {
        // Compute the audio level to detect speech
        if let Some(channel_data) = audio.get_channel_as_mut_slice(0) {
            let mut sum = 0.0;
            for sample in channel_data.iter() {
                sum += sample.abs();
            }

            self.audio_level = sum / channel_data.len() as f32;
        }
    }
}
*/

// Plugin Module
struct AvatarModule {
    context: ModuleRef,
}

impl Module for AvatarModule {
    fn new(context: ModuleRef) -> Self {
        Self { context }
    }

    fn get_ctx(&self) -> &ModuleRef {
        &self.context
    }

    fn load(&mut self, load_context: &mut LoadContext) -> bool {
        // Route `log` records to the OBS log (debug details are dropped).
        let logger = obs_rs::log::Logger::new()
            .with_max_level(log::LevelFilter::Info)
            .with_promote_debug(false);
        if logger.init().is_err() {
            // Another plugin in this process already installed a `log` backend.
            eprintln!("[avatar-plugin] logger already initialised");
        }
        let source = load_context
            .create_source_builder::<AvatarSource>()
            .enable_get_name()
            .enable_get_width()
            .enable_get_height()
            .enable_get_properties()
            .enable_update()
            .enable_video_tick()
            .enable_video_render()
            .enable_key_click()
            .enable_mouse_click()
            .enable_mouse_move()
            // TODO: Uncomment when FilterAudioSource is implemented
            // .enable_filter_audio()
            .build();

        load_context.register_source(source);

        true
    }

    fn unload(&mut self) {
        log::info!("Avatar Plugin: Unloading module...");
        // Note: Resources (textures, input devices) are automatically cleaned up
        // when AvatarSource instances are dropped by OBS.
        // No manual cleanup is required here for the current architecture.
        log::info!("Avatar Plugin: Module unloaded successfully.");
    }

    fn description() -> &'static CStr {
        c"A virtual avatar with animated PNG parts that respond to keyboard, mouse, and audio input events."
    }

    fn name() -> &'static CStr {
        c"Avatar Plugin"
    }

    fn author() -> &'static CStr {
        c"TakiMoysha"
    }
}

obs_register_module!(AvatarModule);
