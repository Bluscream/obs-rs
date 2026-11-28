//! The outputs OBS Studio's UI controls: streaming, recording, the replay
//! buffer and the virtual camera.

use std::ffi::CString;
use std::path::PathBuf;

use obs_sys_rs::{
    obs_frontend_get_current_record_output_path, obs_frontend_get_last_recording,
    obs_frontend_get_last_replay, obs_frontend_get_recording_output,
    obs_frontend_get_replay_buffer_output, obs_frontend_get_streaming_output,
    obs_frontend_get_virtualcam_output, obs_frontend_recording_active,
    obs_frontend_recording_add_chapter, obs_frontend_recording_pause,
    obs_frontend_recording_paused, obs_frontend_recording_split_file, obs_frontend_recording_start,
    obs_frontend_recording_stop, obs_frontend_replay_buffer_active,
    obs_frontend_replay_buffer_save, obs_frontend_replay_buffer_start,
    obs_frontend_replay_buffer_stop, obs_frontend_start_virtualcam, obs_frontend_stop_virtualcam,
    obs_frontend_streaming_active, obs_frontend_streaming_start, obs_frontend_streaming_stop,
    obs_frontend_virtualcam_active,
};

use super::take_bfree_string;
use crate::wrapper::PtrWrapper;

// ---------------------------------------------------------------------------
// Streaming
// ---------------------------------------------------------------------------

/// Asks OBS Studio to start the configured streaming output.
///
/// Equivalent to clicking "Start Streaming" in the UI. Returns immediately;
/// listen for [`Event::StreamingStarting`](super::Event::StreamingStarting) / [`Event::StreamingStarted`](super::Event::StreamingStarted) /
/// [`Event::StreamingStopped`](super::Event::StreamingStopped) to track progress.
pub fn streaming_start() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_streaming_start() }
}

/// Asks OBS Studio to stop the active streaming output.
///
/// No-op if streaming is already stopped.
pub fn streaming_stop() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_streaming_stop() }
}

/// Whether OBS is currently streaming.
#[must_use]
pub fn streaming_active() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_streaming_active() }
}

/// Returns the active streaming output, if any.
///
/// Equivalent to [`std::env::var`] — `None` if streaming is not configured.
#[must_use]
pub fn streaming_output() -> Option<crate::output::OutputRef> {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    let ptr = unsafe { obs_frontend_get_streaming_output() };
    // SAFETY: the frontend returns null or a new reference (`obs_output_get_ref`), which
    // the wrapper takes over.
    unsafe { crate::output::OutputRef::from_raw_unchecked(ptr) }
}

// ---------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------

/// Starts the configured recording output.
pub fn recording_start() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_recording_start() }
}

/// Stops the active recording output.
pub fn recording_stop() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_recording_stop() }
}

/// Whether OBS is currently recording.
#[must_use]
pub fn recording_active() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_recording_active() }
}

/// Pauses or resumes the active recording.
///
/// Has no effect if OBS Studio considers the recording not pausable (it
/// hides its pause button, e.g. when the recording shares the stream
/// encoder); check [`recording_paused`] afterwards.
pub fn recording_pause(pause: bool) {
    // SAFETY: plain value argument; see the no-argument calls above.
    unsafe { obs_frontend_recording_pause(pause) }
}

/// Whether the active recording is currently paused.
#[must_use]
pub fn recording_paused() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_recording_paused() }
}

/// Splits the current recording file at this point.
///
/// Returns `false` if splitting is not supported by the current output or if
/// no recording is active.
#[must_use]
pub fn recording_split_file() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_recording_split_file() }
}

/// Adds a chapter marker to the current recording.
///
/// `name` may be `None` to use the default chapter name (an incrementing
/// number). Returns `false` if no recording is active or the output does
/// not support chapter markers.
///
/// # Errors
///
/// Returns a [`NulError`](std::ffi::NulError) if `name` contains an interior NUL byte.
pub fn recording_add_chapter(name: Option<&str>) -> Result<bool, std::ffi::NulError> {
    let cstr = name.map(CString::new).transpose()?;
    let ptr = cstr.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
    // SAFETY: `ptr` is null or points into `cstr`, which outlives the call.
    Ok(unsafe { obs_frontend_recording_add_chapter(ptr) })
}

/// Returns the currently-recording output, if any.
#[must_use]
pub fn recording_output() -> Option<crate::output::OutputRef> {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    let ptr = unsafe { obs_frontend_get_recording_output() };
    // SAFETY: the frontend returns null or a new reference (`obs_output_get_ref`), which
    // the wrapper takes over.
    unsafe { crate::output::OutputRef::from_raw_unchecked(ptr) }
}

/// Path to the most recently completed recording, or `None` if no recording
/// has been completed in this session.
pub fn last_recording() -> Option<PathBuf> {
    // SAFETY: the frontend returns null or a bmalloc'd string that we own;
    // `take_bfree_string` copies and frees it.
    unsafe { take_bfree_string(obs_frontend_get_last_recording()) }.map(PathBuf::from)
}

/// Output directory currently configured for recordings, or `None` if not
/// applicable (e.g. when configured to record to a custom path).
pub fn current_record_output_path() -> Option<PathBuf> {
    // SAFETY: the frontend returns null or a bmalloc'd string that we own;
    // `take_bfree_string` copies and frees it.
    unsafe { take_bfree_string(obs_frontend_get_current_record_output_path()) }.map(PathBuf::from)
}

// ---------------------------------------------------------------------------
// Replay buffer
// ---------------------------------------------------------------------------

/// Starts the replay buffer.
pub fn replay_buffer_start() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_replay_buffer_start() }
}

/// Saves the current replay buffer contents to disk.
pub fn replay_buffer_save() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_replay_buffer_save() }
}

/// Stops the replay buffer.
pub fn replay_buffer_stop() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_replay_buffer_stop() }
}

/// Whether the replay buffer is currently running.
#[must_use]
pub fn replay_buffer_active() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_replay_buffer_active() }
}

/// Replay buffer output, or `None` if the replay buffer is disabled in OBS
/// Studio's output settings. It exists while stopped, too.
#[must_use]
pub fn replay_buffer_output() -> Option<crate::output::OutputRef> {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    let ptr = unsafe { obs_frontend_get_replay_buffer_output() };
    // SAFETY: the frontend returns null or a new reference (`obs_output_get_ref`), which
    // the wrapper takes over.
    unsafe { crate::output::OutputRef::from_raw_unchecked(ptr) }
}

/// Path to the most recently saved replay, or `None` if no replay has been
/// saved this session.
pub fn last_replay() -> Option<PathBuf> {
    // SAFETY: the frontend returns null or a bmalloc'd string that we own;
    // `take_bfree_string` copies and frees it.
    unsafe { take_bfree_string(obs_frontend_get_last_replay()) }.map(PathBuf::from)
}

// ---------------------------------------------------------------------------
// Virtual camera
// ---------------------------------------------------------------------------

/// Starts the virtual camera output.
pub fn virtualcam_start() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_start_virtualcam() }
}

/// Stops the virtual camera output.
pub fn virtualcam_stop() {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_stop_virtualcam() }
}

/// Whether the virtual camera is currently active.
#[must_use]
pub fn virtualcam_active() -> bool {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    unsafe { obs_frontend_virtualcam_active() }
}

/// Virtual-camera output, if active.
#[must_use]
pub fn virtualcam_output() -> Option<crate::output::OutputRef> {
    // SAFETY: no pointer arguments; the frontend API returns a default (null, 0,
    // false) instead of dereferencing anything when OBS Studio's UI is not running.
    let ptr = unsafe { obs_frontend_get_virtualcam_output() };
    // SAFETY: the frontend returns null or a new reference (`obs_output_get_ref`), which
    // the wrapper takes over.
    unsafe { crate::output::OutputRef::from_raw_unchecked(ptr) }
}
