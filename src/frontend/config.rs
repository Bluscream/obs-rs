//! Safe access to OBS Studio's INI-style configs (`config_t`): the active
//! profile's `basic.ini` (video, output and audio settings) and the
//! user-level config.
//!
//! A [`Config`](crate::frontend::config::Config) borrows a pointer OBS owns. OBS replaces the profile config
//! when the user switches profile, so get a fresh one for each piece of work
//! on the UI thread instead of keeping it (it is neither `Send` nor stored by
//! the SDK).

use std::ffi::{CStr, c_char};
use std::ptr::NonNull;

use obs_sys_rs::{
    config_get_bool, config_get_double, config_get_int, config_get_string, config_get_uint,
    config_save_safe, config_set_bool, config_set_double, config_set_int, config_set_string,
    config_set_uint, config_t, obs_frontend_get_profile_config,
};

use crate::string::cstring_from_ptr;

/// A config file owned by OBS Studio.
#[derive(Debug)]
pub struct Config {
    raw: NonNull<config_t>,
}

/// The active profile's config (`basic.ini`): `Video` (`BaseCX`,
/// `OutputCX`, `FPSType`, …), `Output`, `SimpleOutput`, `AdvOut`, `Audio`.
/// `None` when no profile is loaded or OBS Studio's UI is not running.
#[must_use]
pub fn profile() -> Option<Config> {
    // SAFETY: no arguments; the frontend returns null or the live profile config,
    // which stays valid on the UI thread until the profile changes.
    NonNull::new(unsafe { obs_frontend_get_profile_config() }).map(|raw| Config { raw })
}

impl Config {
    fn ptr(&self) -> *mut config_t {
        self.raw.as_ptr()
    }

    /// A string value, or `None` if it is unset.
    #[must_use]
    pub fn get_string(&self, section: &CStr, name: &CStr) -> Option<String> {
        // SAFETY: `ptr` is live (see `profile`), the C strings outlive the call, and
        // the returned string is owned by the config and copied at once.
        let value: *const c_char =
            unsafe { config_get_string(self.ptr(), section.as_ptr(), name.as_ptr()) };
        // SAFETY: null or a NUL-terminated string valid until the next config write.
        unsafe { cstring_from_ptr(value) }.map(|value| value.to_string_lossy().into_owned())
    }

    /// Sets a string value.
    pub fn set_string(&mut self, section: &CStr, name: &CStr, value: &CStr) {
        // SAFETY: `ptr` is live and the C strings outlive the call; the config copies them.
        unsafe { config_set_string(self.ptr(), section.as_ptr(), name.as_ptr(), value.as_ptr()) }
    }

    /// A signed integer value (0 if unset).
    #[must_use]
    pub fn get_int(&self, section: &CStr, name: &CStr) -> i64 {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_get_int(self.ptr(), section.as_ptr(), name.as_ptr()) }
    }

    /// Sets a signed integer value.
    pub fn set_int(&mut self, section: &CStr, name: &CStr, value: i64) {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_set_int(self.ptr(), section.as_ptr(), name.as_ptr(), value) }
    }

    /// An unsigned integer value (0 if unset).
    #[must_use]
    pub fn get_uint(&self, section: &CStr, name: &CStr) -> u64 {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_get_uint(self.ptr(), section.as_ptr(), name.as_ptr()) }
    }

    /// Sets an unsigned integer value.
    pub fn set_uint(&mut self, section: &CStr, name: &CStr, value: u64) {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_set_uint(self.ptr(), section.as_ptr(), name.as_ptr(), value) }
    }

    /// A boolean value (`false` if unset).
    #[must_use]
    pub fn get_bool(&self, section: &CStr, name: &CStr) -> bool {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_get_bool(self.ptr(), section.as_ptr(), name.as_ptr()) }
    }

    /// Sets a boolean value.
    pub fn set_bool(&mut self, section: &CStr, name: &CStr, value: bool) {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_set_bool(self.ptr(), section.as_ptr(), name.as_ptr(), value) }
    }

    /// A floating-point value (0.0 if unset).
    #[must_use]
    pub fn get_double(&self, section: &CStr, name: &CStr) -> f64 {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_get_double(self.ptr(), section.as_ptr(), name.as_ptr()) }
    }

    /// Sets a floating-point value.
    pub fn set_double(&mut self, section: &CStr, name: &CStr, value: f64) {
        // SAFETY: `ptr` is live and the C strings outlive the call.
        unsafe { config_set_double(self.ptr(), section.as_ptr(), name.as_ptr(), value) }
    }

    /// Writes the config to disk through a temporary file, keeping a `.bak`.
    ///
    /// # Errors
    ///
    /// The libobs error code if the file could not be written.
    pub fn save(&mut self) -> Result<(), i32> {
        // SAFETY: `ptr` is live and the extension strings are static.
        let code = unsafe { config_save_safe(self.ptr(), c"tmp".as_ptr(), c"bak".as_ptr()) };
        if code == 0 { Ok(()) } else { Err(code) }
    }
}
