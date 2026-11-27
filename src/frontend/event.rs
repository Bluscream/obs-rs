//! High-level frontend events and event-callback registration.
//!
//! OBS Studio publishes a stream of [`Event`]s to plugins as the user
//! interacts with the UI: scenes change, recording starts, the theme
//! switches, and so on. This module wraps the C-level
//! `obs_frontend_event_cb` machinery in a Rust closure interface.
//!
//! # Example
//!
//! ```no_run
//! use obs_rs::frontend::{Event, add_event_callback};
//!
//! let _guard = add_event_callback(|event| {
//!     if event == Event::SceneChanged {
//!         eprintln!("scene changed!");
//!     }
//! });
//! // _guard is dropped at end of scope, removing the callback.
//! ```
//!
//! # Threading
//!
//! Callbacks run on OBS's UI thread. The closure type is
//! `FnMut(Event) + 'static` — captures must be `Send`-safe only if you
//! intend to share state with another thread.

use std::os::raw::c_void;

#[allow(unused_imports)]
use obs_sys_rs::{
    obs_frontend_add_event_callback, obs_frontend_event,
    obs_frontend_event_OBS_FRONTEND_EVENT_EXIT,
    obs_frontend_event_OBS_FRONTEND_EVENT_FINISHED_LOADING,
    obs_frontend_event_OBS_FRONTEND_EVENT_PREVIEW_SCENE_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_PROFILE_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_PROFILE_CHANGING,
    obs_frontend_event_OBS_FRONTEND_EVENT_PROFILE_LIST_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_PROFILE_RENAMED,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_PAUSED,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STARTED,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STARTING,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STOPPED,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STOPPING,
    obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_UNPAUSED,
    obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVED,
    obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_STARTED,
    obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_STARTING,
    obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_STOPPED,
    obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_STOPPING,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_COLLECTION_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_COLLECTION_CHANGING,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_COLLECTION_CLEANUP,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_COLLECTION_LIST_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_COLLECTION_RENAMED,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCENE_LIST_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCREENSHOT_TAKEN,
    obs_frontend_event_OBS_FRONTEND_EVENT_SCRIPTING_SHUTDOWN,
    obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STARTED,
    obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STARTING,
    obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STOPPED,
    obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STOPPING,
    obs_frontend_event_OBS_FRONTEND_EVENT_STUDIO_MODE_DISABLED,
    obs_frontend_event_OBS_FRONTEND_EVENT_STUDIO_MODE_ENABLED,
    obs_frontend_event_OBS_FRONTEND_EVENT_TBAR_VALUE_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_THEME_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_TRANSITION_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_TRANSITION_DURATION_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_TRANSITION_LIST_CHANGED,
    obs_frontend_event_OBS_FRONTEND_EVENT_TRANSITION_STOPPED,
    obs_frontend_event_OBS_FRONTEND_EVENT_VIRTUALCAM_STARTED,
    obs_frontend_event_OBS_FRONTEND_EVENT_VIRTUALCAM_STOPPED, obs_frontend_remove_event_callback,
};

#[cfg(obs_33_or_later)]
use obs_sys_rs::obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVING;
#[cfg(obs_32_or_later)]
use obs_sys_rs::{
    obs_frontend_event_OBS_FRONTEND_EVENT_CANVAS_ADDED,
    obs_frontend_event_OBS_FRONTEND_EVENT_CANVAS_REMOVED,
};

use crate::native_enum;

native_enum!(
    /// High-level UI / engine events emitted by OBS Studio.
    ///
    /// New variants are added across OBS major versions; the variants
    /// that exist depend on the selected `obs-XX` feature. Values the
    /// selected version does not know are surfaced via
    /// [`from_raw`'s error path][Self::from_raw].
    #[non_exhaustive]
    Event, obs_frontend_event {
        StreamingStarting => OBS_FRONTEND_EVENT_STREAMING_STARTING,
        StreamingStarted => OBS_FRONTEND_EVENT_STREAMING_STARTED,
        StreamingStopping => OBS_FRONTEND_EVENT_STREAMING_STOPPING,
        StreamingStopped => OBS_FRONTEND_EVENT_STREAMING_STOPPED,
        RecordingStarting => OBS_FRONTEND_EVENT_RECORDING_STARTING,
        RecordingStarted => OBS_FRONTEND_EVENT_RECORDING_STARTED,
        RecordingStopping => OBS_FRONTEND_EVENT_RECORDING_STOPPING,
        RecordingStopped => OBS_FRONTEND_EVENT_RECORDING_STOPPED,
        SceneChanged => OBS_FRONTEND_EVENT_SCENE_CHANGED,
        SceneListChanged => OBS_FRONTEND_EVENT_SCENE_LIST_CHANGED,
        TransitionChanged => OBS_FRONTEND_EVENT_TRANSITION_CHANGED,
        TransitionStopped => OBS_FRONTEND_EVENT_TRANSITION_STOPPED,
        TransitionListChanged => OBS_FRONTEND_EVENT_TRANSITION_LIST_CHANGED,
        SceneCollectionChanged => OBS_FRONTEND_EVENT_SCENE_COLLECTION_CHANGED,
        SceneCollectionListChanged => OBS_FRONTEND_EVENT_SCENE_COLLECTION_LIST_CHANGED,
        ProfileChanged => OBS_FRONTEND_EVENT_PROFILE_CHANGED,
        ProfileListChanged => OBS_FRONTEND_EVENT_PROFILE_LIST_CHANGED,
        Exit => OBS_FRONTEND_EVENT_EXIT,
        ReplayBufferStarting => OBS_FRONTEND_EVENT_REPLAY_BUFFER_STARTING,
        ReplayBufferStarted => OBS_FRONTEND_EVENT_REPLAY_BUFFER_STARTED,
        ReplayBufferStopping => OBS_FRONTEND_EVENT_REPLAY_BUFFER_STOPPING,
        ReplayBufferStopped => OBS_FRONTEND_EVENT_REPLAY_BUFFER_STOPPED,
        StudioModeEnabled => OBS_FRONTEND_EVENT_STUDIO_MODE_ENABLED,
        StudioModeDisabled => OBS_FRONTEND_EVENT_STUDIO_MODE_DISABLED,
        PreviewSceneChanged => OBS_FRONTEND_EVENT_PREVIEW_SCENE_CHANGED,
        SceneCollectionCleanup => OBS_FRONTEND_EVENT_SCENE_COLLECTION_CLEANUP,
        FinishedLoading => OBS_FRONTEND_EVENT_FINISHED_LOADING,
        RecordingPaused => OBS_FRONTEND_EVENT_RECORDING_PAUSED,
        RecordingUnpaused => OBS_FRONTEND_EVENT_RECORDING_UNPAUSED,
        TransitionDurationChanged => OBS_FRONTEND_EVENT_TRANSITION_DURATION_CHANGED,
        ReplayBufferSaved => OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVED,
        VirtualcamStarted => OBS_FRONTEND_EVENT_VIRTUALCAM_STARTED,
        VirtualcamStopped => OBS_FRONTEND_EVENT_VIRTUALCAM_STOPPED,
        TbarValueChanged => OBS_FRONTEND_EVENT_TBAR_VALUE_CHANGED,
        SceneCollectionChanging => OBS_FRONTEND_EVENT_SCENE_COLLECTION_CHANGING,
        ProfileChanging => OBS_FRONTEND_EVENT_PROFILE_CHANGING,
        ScriptingShutdown => OBS_FRONTEND_EVENT_SCRIPTING_SHUTDOWN,
        ProfileRenamed => OBS_FRONTEND_EVENT_PROFILE_RENAMED,
        SceneCollectionRenamed => OBS_FRONTEND_EVENT_SCENE_COLLECTION_RENAMED,
        ThemeChanged => OBS_FRONTEND_EVENT_THEME_CHANGED,
        ScreenshotTaken => OBS_FRONTEND_EVENT_SCREENSHOT_TAKEN,
    } #[cfg(obs_32_or_later)] {
        /// A canvas was added. **OBS 32+ only.**
        CanvasAdded => OBS_FRONTEND_EVENT_CANVAS_ADDED,
        /// A canvas was removed. **OBS 32+ only.**
        CanvasRemoved => OBS_FRONTEND_EVENT_CANVAS_REMOVED,
    } #[cfg(obs_33_or_later)] {
        /// A replay buffer save was requested and is being written.
        /// **OBS 33+ only.**
        ReplayBufferSaving => OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVING,
    }
);

/// Registers `callback` to receive [`Event`] notifications and returns a
/// guard that detaches the callback when dropped.
///
/// Unknown event values (e.g. when running against a newer OBS than this
/// crate was built for) are silently ignored.
///
/// OBS destroys the frontend API right after dispatching [`Event::Exit`],
/// before modules are unloaded. The registration therefore detaches itself
/// from OBS once the callback has handled `Exit`, and a handle dropped
/// afterwards (typically in `obs_module_unload`) only frees the closure
/// instead of calling into the destroyed API.
pub fn add_event_callback<F: FnMut(Event) + 'static>(callback: F) -> EventCallbackHandle {
    let registration = Box::into_raw(Box::new(Registration {
        callback: Box::new(callback),
        registered: true,
    }));
    // SAFETY: `registration` is a leaked box that stays valid until
    // `EventCallbackHandle::drop` frees it.
    unsafe {
        obs_frontend_add_event_callback(Some(thunk), registration.cast::<c_void>());
    }
    EventCallbackHandle { registration }
}

/// The closure plus whether OBS still holds a pointer to it.
struct Registration {
    callback: Box<dyn FnMut(Event)>,
    registered: bool,
}

unsafe extern "C" fn thunk(event: obs_frontend_event, data: *mut c_void) {
    if data.is_null() {
        return;
    }
    // SAFETY: `data` is the registration `add_event_callback` leaked; OBS calls the
    // thunk on the UI thread, one event at a time.
    let registration = unsafe { &mut *data.cast::<Registration>() };
    if let Ok(ev) = Event::from_raw(event) {
        (registration.callback)(ev);
    }
    if event == obs_frontend_event_OBS_FRONTEND_EVENT_EXIT && registration.registered {
        // OBS copies each callback entry before invoking it, so removing the
        // current one while it is being dispatched is allowed.
        // SAFETY: called from inside the dispatch of `Exit`, while the frontend API still
        // exists; OBS copies each entry before calling it, so removal is allowed.
        unsafe { obs_frontend_remove_event_callback(Some(thunk), data) };
        registration.registered = false;
    }
}

/// RAII handle for an event callback registration.
///
/// Dropping the handle removes the callback from OBS (unless OBS is already
/// past [`Event::Exit`]) and frees the closure storage. To keep the callback
/// alive for the rest of the process, call [`Self::leak`].
pub struct EventCallbackHandle {
    registration: *mut Registration,
}

impl EventCallbackHandle {
    /// Gives up the handle without dropping the closure. The closure stays
    /// registered until OBS shuts its frontend down.
    pub fn leak(self) {
        std::mem::forget(self);
    }
}

impl Drop for EventCallbackHandle {
    fn drop(&mut self) {
        // SAFETY: `self.registration` came from `Box::into_raw` and is freed exactly once;
        // it is unregistered first unless OBS is past `Exit`.
        unsafe {
            let registration = Box::from_raw(self.registration);
            if registration.registered {
                obs_frontend_remove_event_callback(Some(thunk), self.registration.cast::<c_void>());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_events_round_trip_through_native_values() {
        let cases = [
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STARTING,
                Event::StreamingStarting,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STARTED,
                Event::StreamingStarted,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STOPPING,
                Event::StreamingStopping,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_STREAMING_STOPPED,
                Event::StreamingStopped,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STARTED,
                Event::RecordingStarted,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_RECORDING_STOPPED,
                Event::RecordingStopped,
            ),
            (obs_frontend_event_OBS_FRONTEND_EVENT_EXIT, Event::Exit),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_FINISHED_LOADING,
                Event::FinishedLoading,
            ),
        ];
        for (raw, event) in cases {
            assert_eq!(Event::from_raw(raw).ok(), Some(event));
            assert_eq!(event.as_raw(), raw);
        }
    }

    #[cfg(obs_32_or_later)]
    #[test]
    fn canvas_events_are_part_of_event() {
        for (raw, event) in [
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_CANVAS_ADDED,
                Event::CanvasAdded,
            ),
            (
                obs_frontend_event_OBS_FRONTEND_EVENT_CANVAS_REMOVED,
                Event::CanvasRemoved,
            ),
        ] {
            assert_eq!(Event::from_raw(raw).ok(), Some(event));
            assert_eq!(event.as_raw(), raw);
        }
    }

    #[cfg(obs_33_or_later)]
    #[test]
    fn replay_buffer_saving_round_trips() {
        let raw = obs_frontend_event_OBS_FRONTEND_EVENT_REPLAY_BUFFER_SAVING;
        assert_eq!(Event::from_raw(raw).ok(), Some(Event::ReplayBufferSaving));
        assert_eq!(Event::ReplayBufferSaving.as_raw(), raw);
    }

    #[test]
    fn unknown_native_value_is_rejected() {
        assert!(Event::from_raw(obs_frontend_event::MAX).is_err());
    }

    // A test process has no OBS frontend, which is the state OBS is in after
    // `Exit`: every frontend call logs "Tried to call %s with no callbacks!".
    // Counting those messages shows which calls reached the frontend. The
    // log handler's `va_list` parameter type is target specific.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    mod shutdown {
        use std::ffi::CStr;
        use std::os::raw::{c_char, c_int, c_void};
        use std::ptr::null_mut;
        use std::sync::atomic::{AtomicUsize, Ordering};

        use obs_sys_rs::{__va_list_tag, base_get_log_handler, base_set_log_handler};

        use super::super::*;

        static FRONTEND_CALLS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "C" fn count_frontend_calls(
            _level: c_int,
            msg: *const c_char,
            _args: *mut __va_list_tag,
            _param: *mut c_void,
        ) {
            // SAFETY: libobs passes its NUL-terminated format string.
            let msg = unsafe { CStr::from_ptr(msg) };
            if msg.to_bytes().ends_with(b"with no callbacks!") {
                FRONTEND_CALLS.fetch_add(1, Ordering::SeqCst);
            }
        }

        fn calls() -> usize {
            FRONTEND_CALLS.load(Ordering::SeqCst)
        }

        #[test]
        fn handle_dropped_after_exit_does_not_call_destroyed_frontend() {
            let mut previous_handler = None;
            let mut previous_param = null_mut();
            // SAFETY: plain getters/setters of libobs's global log handler.
            unsafe {
                base_get_log_handler(&raw mut previous_handler, &raw mut previous_param);
                base_set_log_handler(Some(count_frontend_calls), null_mut());
            }

            let before = calls();
            drop(add_event_callback(|_| {}));
            let dropped_early = calls() - before;

            let handle = add_event_callback(|_| {});
            let before_exit = calls();
            // SAFETY: the pointer is the live registration owned by `handle`.
            unsafe {
                thunk(
                    obs_frontend_event_OBS_FRONTEND_EVENT_EXIT,
                    handle.registration.cast::<c_void>(),
                );
            }
            let on_exit = calls() - before_exit;
            drop(handle);
            let after_exit_drop = calls() - before_exit - on_exit;

            // SAFETY: restores the handler that was installed before.
            unsafe { base_set_log_handler(previous_handler, previous_param) };

            assert_eq!(dropped_early, 2, "add and remove both reach the frontend");
            assert_eq!(on_exit, 1, "Exit detaches the registration once");
            assert_eq!(
                after_exit_drop, 0,
                "a drop after Exit must not call the frontend"
            );
        }
    }
}
