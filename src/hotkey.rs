use std::ffi::{CStr, CString, c_void};

use obs_sys_rs::{
    obs_hotkey_get_id, obs_hotkey_id, obs_hotkey_load, obs_hotkey_register_frontend,
    obs_hotkey_save, obs_hotkey_t, obs_hotkey_unregister,
};

use crate::data::DataArray;
use crate::wrapper::PtrWrapper;

/// Internal collection of hotkey registrations queued during plugin
/// instance construction.
///
/// Each entry pairs a persistent identifier and localized description
/// with the closure that fires when the hotkey is triggered. The closure
/// receives a mutable reference to the live [`Hotkey`] state and to the
/// owning instance (the type parameter `T`).
pub(crate) type HotkeyCallbacks<T> = Vec<(CString, CString, Box<dyn FnMut(&mut Hotkey, &mut T)>)>;

/// A live OBS hotkey passed to a registered callback.
///
/// `Hotkey` carries the press/release state of the triggering event and
/// exposes the underlying hotkey identifier for callers that need to
/// disambiguate between multiple hotkeys sharing a single closure.
#[derive(Debug)]
pub struct Hotkey {
    key: *mut obs_hotkey_t,
    /// `true` if the event was a key press, `false` for a release.
    pub pressed: bool,
}

impl Hotkey {
    pub(crate) unsafe fn from_raw(key: *mut obs_hotkey_t, pressed: bool) -> Self {
        Self { key, pressed }
    }

    /// Returns the hotkey's libobs identifier.
    #[must_use]
    pub fn id(&self) -> obs_hotkey_id {
        // SAFETY: `self.key` is the live hotkey libobs passed to the callback that made
        // this wrapper.
        unsafe { obs_hotkey_get_id(self.key) }
    }
}

type PressedCallback = Box<dyn FnMut(bool) + Send>;

/// A global hotkey owned by the plugin rather than a source or output
/// (`obs_hotkey_register_frontend`), listed under *Settings → Hotkeys*.
///
/// The callback runs on libobs's hotkey thread with `true` on press and
/// `false` on release; hand UI work to the UI thread with
/// [`queue_ui_task`](crate::task::queue_ui_task). libobs does not store
/// frontend hotkey bindings: persist [`save`](Self::save) and restore it
/// with [`load`](Self::load). Dropping the handle unregisters the hotkey;
/// that takes libobs's hotkey lock, which is held while callbacks run, so
/// never drop a handle from inside a hotkey callback.
#[derive(Debug)]
pub struct FrontendHotkey {
    id: obs_hotkey_id,
    callback: *mut PressedCallback,
}

unsafe extern "C" fn frontend_hotkey_trampoline(
    data: *mut c_void,
    _id: obs_hotkey_id,
    _hotkey: *mut obs_hotkey_t,
    pressed: bool,
) {
    // SAFETY: `data` is the boxed callback registered with this hotkey; libobs
    // calls hotkeys one at a time on its hotkey thread, and `Drop` unregisters
    // the hotkey (which waits for a running callback) before freeing the box.
    let callback = unsafe { &mut *data.cast::<PressedCallback>() };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(pressed))).is_err() {
        log::error!("[obs-rs] a hotkey callback panicked");
    }
}

impl FrontendHotkey {
    /// Registers a hotkey with a stable `name` (the key its bindings are
    /// saved under) and a user-visible `description`.
    #[must_use]
    pub fn register(
        name: &CStr,
        description: &CStr,
        callback: impl FnMut(bool) + Send + 'static,
    ) -> Self {
        let callback: *mut PressedCallback = Box::into_raw(Box::new(Box::new(callback)));
        // SAFETY: the C strings outlive the call (libobs copies them); the trampoline
        // matches `obs_hotkey_func`, and `callback` stays valid until `Drop`.
        let id = unsafe {
            obs_hotkey_register_frontend(
                name.as_ptr(),
                description.as_ptr(),
                Some(frontend_hotkey_trampoline),
                callback.cast(),
            )
        };
        Self { id, callback }
    }

    /// The hotkey's current key bindings, for saving.
    #[must_use]
    pub fn save(&self) -> Option<DataArray<'static>> {
        // SAFETY: `self.id` is registered; libobs returns null or a new array we own.
        unsafe { DataArray::from_raw_unchecked(obs_hotkey_save(self.id)) }
    }

    /// Restores key bindings produced by [`save`](Self::save).
    pub fn load(&self, bindings: &DataArray<'_>) {
        // SAFETY: `self.id` is registered and the wrapper keeps `bindings` alive for
        // the call; libobs only reads it.
        unsafe { obs_hotkey_load(self.id, bindings.as_ptr().cast_mut()) }
    }
}

impl Drop for FrontendHotkey {
    fn drop(&mut self) {
        // SAFETY: `self.id` was registered by `register` and is unregistered once;
        // libobs holds its hotkey lock while calling callbacks, so after this returns
        // no callback is running or will run, and the box can be freed.
        unsafe {
            obs_hotkey_unregister(self.id);
            drop(Box::from_raw(self.callback));
        }
    }
}
