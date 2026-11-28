//! What the dock's buttons do: every state-changing SDK call, each behind
//! an explicit click. Calls that would rewrite the user's profile (creating,
//! duplicating or deleting profiles and scene collections, replacing the
//! streaming service) are deliberately not wired up; see the README.

use std::cell::RefCell;
use std::ffi::c_char;

use obs_rs::encoder::EncoderRef;
use obs_rs::frontend;
use obs_rs::media::{VideoFormat, VideoRef};
use obs_rs::output::OutputRef;
use obs_rs::source::SourceRef;
use obs_rs::source::scene::{SceneItemCrop, SceneRef};

use crate::LOG_PREFIX;
use crate::dock::describe_stream_target;

/// One dock button: its label and what it does.
pub type Action = (&'static str, fn() -> String);

/// Every dock button, in order.
pub const ACTIONS: &[Action] = &[
    ("Run API tour", crate::tour::run),
    ("Show stream server", describe_stream_target),
    ("Start/stop recording", toggle_recording),
    ("Pause/resume recording", toggle_pause),
    ("Add recording chapter", add_chapter),
    ("Split recording file", split_recording),
    ("Start/stop replay buffer", toggle_replay_buffer),
    ("Save replay", save_replay),
    ("Start/stop virtual camera", toggle_virtualcam),
    ("Start/stop streaming", toggle_streaming),
    ("Take screenshot", take_screenshot),
    ("Switch to next scene", next_scene),
    ("Toggle studio mode", toggle_studio_mode),
    (
        "Studio: preview next scene + transition",
        preview_and_transition,
    ),
    ("Cycle transition and its duration", cycle_transition),
    ("Toggle preview rendering", toggle_preview),
    ("Open windowed projector", open_projector),
    ("Deferred save", deferred_save),
    ("Reset video", reset_video),
    ("Add and remove a canvas", canvas_round_trip),
    ("Add kitchen sink source to scene", add_source),
    ("Exercise kitchen sink source", exercise_source),
    ("Start/stop raw output", toggle_raw_output),
    ("Start/stop encoded output", toggle_encoded_output),
    ("Probe encoders", probe_encoders),
    ("Probe kitchen sink service", crate::service::probe),
];

/// Outputs started from the dock; dropping them releases our references.
#[derive(Default)]
struct Probes {
    raw: Option<OutputRef>,
    encoded: Option<(OutputRef, EncoderRef)>,
}

thread_local! {
    // Dock buttons run on the UI thread.
    static PROBES: RefCell<Probes> = RefCell::new(Probes::default());
}

/// Stops the probe outputs (called on `Exit`).
pub fn release() {
    PROBES.take();
}

fn toggle(active: bool, start: fn(), stop: fn(), what: &str) -> String {
    if active {
        stop();
        format!("{what}: stop requested.")
    } else {
        start();
        format!("{what}: start requested.")
    }
}

fn toggle_recording() -> String {
    toggle(
        frontend::recording_active(),
        frontend::recording_start,
        frontend::recording_stop,
        "Recording",
    )
}

fn toggle_replay_buffer() -> String {
    if frontend::replay_buffer_output().is_none() {
        return REPLAY_DISABLED.to_owned();
    }
    toggle(
        frontend::replay_buffer_active(),
        frontend::replay_buffer_start,
        frontend::replay_buffer_stop,
        "Replay buffer",
    )
}

fn toggle_virtualcam() -> String {
    toggle(
        frontend::virtualcam_active(),
        frontend::virtualcam_start,
        frontend::virtualcam_stop,
        "Virtual camera",
    )
}

fn toggle_streaming() -> String {
    // Streams to whatever the profile is configured for; check
    // "Show stream server" first.
    toggle(
        frontend::streaming_active(),
        frontend::streaming_start,
        frontend::streaming_stop,
        "Streaming",
    )
}

const REPLAY_DISABLED: &str = "The replay buffer is disabled in Settings > Output.";

fn save_replay() -> String {
    if frontend::replay_buffer_output().is_none() {
        return REPLAY_DISABLED.to_owned();
    }
    frontend::replay_buffer_save();
    "Replay save requested (needs an active replay buffer).".to_owned()
}

fn toggle_pause() -> String {
    if !frontend::recording_active() {
        return "Not recording.".to_owned();
    }
    // OBS silently ignores the request when it considers the recording not
    // pausable, so read the state back instead of assuming it changed.
    let pause = !frontend::recording_paused();
    frontend::recording_pause(pause);
    if frontend::recording_paused() == pause {
        format!("Recording paused: {pause}.")
    } else {
        "OBS ignored the request: this recording is not pausable \
         (e.g. it shares the stream encoder)."
            .to_owned()
    }
}

fn add_chapter() -> String {
    match frontend::recording_add_chapter(Some("Kitchen sink chapter")) {
        Ok(true) => "Chapter added.".to_owned(),
        Ok(false) => "No chapter: not recording, or the format has no chapters.".to_owned(),
        Err(err) => format!("Chapter name rejected: {err}"),
    }
}

fn split_recording() -> String {
    format!(
        "Split file requested: {}.",
        frontend::recording_split_file()
    )
}

fn take_screenshot() -> String {
    match frontend::current_scene() {
        Some(scene) => frontend::take_source_screenshot(&scene),
        None => frontend::take_screenshot(),
    }
    "Screenshot requested; see `last screenshot` in the API tour.".to_owned()
}

/// The scene after the current one, wrapping around.
fn following_scene(current: Option<SourceRef>) -> Option<SourceRef> {
    let scenes = frontend::scenes();
    let current = current.and_then(|scene| scene.name().ok());
    let index = scenes
        .iter()
        .position(|scene| scene.name().ok() == current)
        .map_or(0, |i| i + 1);
    scenes.into_iter().cycle().nth(index)
}

fn next_scene() -> String {
    match following_scene(frontend::current_scene()) {
        Some(scene) => {
            frontend::set_current_scene(&scene);
            format!("Switched to {:?}.", scene.name())
        }
        None => "No scenes.".to_owned(),
    }
}

fn toggle_studio_mode() -> String {
    let enable = !frontend::preview_program_mode_active();
    frontend::set_preview_program_mode(enable);
    format!("Studio mode {enable} requested.")
}

fn preview_and_transition() -> String {
    if !frontend::preview_program_mode_active() {
        return "Enable studio mode first.".to_owned();
    }
    let Some(scene) = following_scene(frontend::current_preview_scene()) else {
        return "No scenes.".to_owned();
    };
    frontend::set_current_preview_scene(&scene);
    // Move the T-bar halfway, release it (OBS finishes or cancels the
    // transition), then trigger a regular one.
    let moved = frontend::set_tbar_position(512) && frontend::release_tbar();
    log::info!("{LOG_PREFIX} T-bar moved and released: {moved}");
    frontend::preview_program_trigger_transition();
    format!("Previewed {:?} and transitioned.", scene.name())
}

fn cycle_transition() -> String {
    let transitions = frontend::transitions();
    let current = frontend::current_transition().and_then(|t| t.name().ok());
    let index = transitions
        .iter()
        .position(|t| t.name().ok() == current)
        .map_or(0, |i| i + 1);
    let Some(next) = transitions.into_iter().cycle().nth(index) else {
        return "No transitions.".to_owned();
    };
    frontend::set_current_transition(&next);
    let duration = if frontend::transition_duration_ms() == 300 {
        600
    } else {
        300
    };
    frontend::set_transition_duration_ms(duration);
    format!("Transition {:?}, {duration} ms.", next.name())
}

fn toggle_preview() -> String {
    let enable = !frontend::preview_enabled();
    frontend::set_preview_enabled(enable);
    if frontend::preview_enabled() == enable {
        format!("Preview rendering {enable}.")
    } else {
        "OBS keeps the preview on in studio mode.".to_owned()
    }
}

fn open_projector() -> String {
    match frontend::current_scene().and_then(|scene| scene.name().ok()) {
        Some(name) => match frontend::open_projector("Scene", -1, "", &name.to_string_lossy()) {
            Ok(()) => format!("Projector opened for {name:?}."),
            Err(err) => format!("Projector rejected: {err}"),
        },
        None => "No current scene.".to_owned(),
    }
}

fn deferred_save() -> String {
    frontend::defer_save_begin();
    frontend::save();
    frontend::defer_save_end();
    let _guard = frontend::DeferSaveGuard::new();
    "Saved inside a deferred-save scope.".to_owned()
}

fn reset_video() -> String {
    frontend::reset_video();
    "Video reset requested.".to_owned()
}

#[cfg(any(feature = "obs-32", feature = "obs-33"))]
fn canvas_round_trip() -> String {
    let Some(mut info) = VideoRef::main_info() else {
        return "Video not initialised.".to_owned();
    };
    // SAFETY: `info` is the fully initialised main video configuration.
    match unsafe { frontend::add_canvas("Kitchen sink canvas", &mut info, 0) } {
        Ok(Some(canvas)) => format!(
            "Canvas added ({} canvases), removed: {}.",
            frontend::canvases().len(),
            frontend::remove_canvas(&canvas)
        ),
        Ok(None) => "OBS refused the canvas.".to_owned(),
        Err(err) => format!("Canvas name rejected: {err}"),
    }
}

#[cfg(not(any(feature = "obs-32", feature = "obs-33")))]
fn canvas_round_trip() -> String {
    "Canvases need OBS 32 or later.".to_owned()
}

/// Undo/redo handlers for "Add kitchen sink source"; OBS passes back the
/// data strings given to `add_undo_redo_action`.
unsafe extern "C" fn undo_add(data: *const c_char) {
    // SAFETY: OBS passes the NUL-terminated undo string it copied.
    let data = unsafe { std::ffi::CStr::from_ptr(data) };
    log::info!("{LOG_PREFIX} undo requested for {data:?} (remove the source by hand)");
}

unsafe extern "C" fn redo_add(data: *const c_char) {
    // SAFETY: OBS passes the NUL-terminated redo string it copied.
    let data = unsafe { std::ffi::CStr::from_ptr(data) };
    log::info!("{LOG_PREFIX} redo requested for {data:?}");
}

fn add_source() -> String {
    let Some(scene) = frontend::current_scene().and_then(|s| SceneRef::from_source(&s)) else {
        return "No current scene.".to_owned();
    };
    let source = match SourceRef::create(crate::source::ID, c"Kitchen Sink", None) {
        Ok(source) => source,
        Err(err) => return format!("Source create failed: {err}"),
    };
    let Some(mut item) = scene.add_source(&source) else {
        return "OBS refused to add the source.".to_owned();
    };
    item.defer_update(|item| {
        let mut info = item.info();
        info.pos = [32.0, 32.0];
        item.set_info(&info);
        item.set_scale([0.5, 0.5]);
        item.set_crop(&SceneItemCrop {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        });
    });
    if let Err(err) = frontend::add_undo_redo_action(
        "Add kitchen sink source",
        undo_add,
        redo_add,
        "kitchen sink source",
        "kitchen sink source",
        false,
    ) {
        log::warn!("{LOG_PREFIX} undo action rejected: {err}");
    }
    frontend::open_source_properties(&source);
    frontend::open_sceneitem_edit_transform(&item);
    format!(
        "Added item {} to {:?}.",
        item.id(),
        scene.as_source().name()
    )
}

/// Drives a kitchen sink source added with the button above through every
/// `SourceRef` control and accessor.
fn exercise_source() -> String {
    let Some(mut source) = SourceRef::by_name(c"Kitchen Sink") else {
        return "Add a kitchen sink source first.".to_owned();
    };
    let found_by_uuid = source
        .uuid()
        .ok()
        .and_then(|uuid| SourceRef::by_uuid(&uuid))
        .is_some();
    source.media_play_pause(false);
    source.media_next();
    source.media_previous();
    source.media_set_time(1500);
    let media = (
        source.media_state(),
        source.media_time(),
        source.media_duration(),
    );
    source.media_restart();
    source.media_stop();
    source.media_started();
    source.media_ended();
    source.set_enabled(!source.enabled());
    source.set_enabled(true);
    if let Ok(mut settings) = source.settings() {
        settings.set_int(c"width", 800);
        source.update_source_settings(&mut settings);
    }
    let private = source.private_settings().map(|data| data.get_json());
    if let Err(err) = source.set_name("Kitchen Sink") {
        log::warn!("{LOG_PREFIX} rename rejected: {err}");
    }
    frontend::open_source_filters(&source);
    frontend::open_source_interaction(&source);
    format!(
        "Source {:?} uuid-lookup={found_by_uuid} media={media:?} base={}x{} private={private:?}",
        source.source_id(),
        source.get_base_width(),
        source.get_base_height(),
    )
}

fn toggle_raw_output() -> String {
    PROBES.with_borrow_mut(|probes| crate::output::toggle_raw(&mut probes.raw))
}

fn toggle_encoded_output() -> String {
    PROBES.with_borrow_mut(|probes| crate::output::toggle_encoded(&mut probes.encoded))
}

/// Creates (and drops) one encoder of each kitchen sink type.
fn probe_encoders() -> String {
    let video = EncoderRef::new_video(
        crate::encoder::TEXTURE_ID,
        c"kitchen sink video probe",
        None,
    );
    let video = video.map(|mut encoder| {
        if let Some(main) = VideoRef::main() {
            encoder.set_video(&main);
        }
        encoder.set_preferred_video_format(VideoFormat::NV12);
        (
            encoder.codec(),
            encoder.width(),
            encoder.height(),
            encoder.video().is_some(),
        )
    });
    let audio = EncoderRef::new_audio(crate::encoder::ID, c"kitchen sink audio probe", None, 0)
        .map(|encoder| (encoder.codec(), encoder.audio().is_some()));
    format!("Video encoder: {video:?}; audio encoder: {audio:?}.")
}
