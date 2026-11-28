//! Audio monitoring (what OBS plays to the user's own speakers or
//! headphones, separate from the recorded/streamed mix), muting, and
//! enumerating input sources.

use std::ffi::{CString, c_char, c_void};

use obs_sys_rs::{
    obs_enum_audio_monitoring_devices, obs_enum_sources, obs_get_audio_monitoring_device,
    obs_monitoring_type, obs_monitoring_type_OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT,
    obs_monitoring_type_OBS_MONITORING_TYPE_MONITOR_ONLY,
    obs_monitoring_type_OBS_MONITORING_TYPE_NONE, obs_set_audio_monitoring_device,
    obs_source_get_monitoring_type, obs_source_muted, obs_source_set_monitoring_type,
    obs_source_set_muted, obs_source_t,
};

use super::SourceRef;
use crate::native_enum;
use crate::string::cstring_from_ptr;
use crate::wrapper::PtrWrapper;

native_enum!(
    /// Whether a source's audio is played to the monitoring device
    /// (*Advanced Audio Properties → Audio Monitoring*).
    MonitoringType, obs_monitoring_type {
    /// Not monitored.
    None => OBS_MONITORING_TYPE_NONE,
    /// Played to the monitoring device only, left out of recordings and streams.
    MonitorOnly => OBS_MONITORING_TYPE_MONITOR_ONLY,
    /// Played to the monitoring device and kept in the output mix.
    MonitorAndOutput => OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT,
});

impl SourceRef {
    /// The source's audio monitoring setting.
    #[must_use]
    pub fn monitoring_type(&self) -> MonitoringType {
        // SAFETY: the wrapper keeps the source alive for the call.
        let raw = unsafe { obs_source_get_monitoring_type(self.as_ptr()) };
        MonitoringType::from_raw(raw).unwrap_or(MonitoringType::None)
    }

    /// Changes the source's audio monitoring setting.
    pub fn set_monitoring_type(&self, monitoring: MonitoringType) {
        // SAFETY: the wrapper keeps the source alive for the call.
        unsafe { obs_source_set_monitoring_type(self.as_ptr().cast_mut(), monitoring.as_raw()) }
    }

    /// Whether the source is muted.
    #[must_use]
    pub fn muted(&self) -> bool {
        // SAFETY: the wrapper keeps the source alive for the call.
        unsafe { obs_source_muted(self.as_ptr()) }
    }

    /// Mutes or unmutes the source.
    pub fn set_muted(&self, muted: bool) {
        // SAFETY: the wrapper keeps the source alive for the call.
        unsafe { obs_source_set_muted(self.as_ptr().cast_mut(), muted) }
    }

    /// Every public input source (`obs_enum_sources`): what the Sources and
    /// Audio Mixer docks list, without scenes, transitions or filters.
    #[must_use]
    pub fn inputs() -> Vec<SourceRef> {
        unsafe extern "C" fn collect(param: *mut c_void, source: *mut obs_source_t) -> bool {
            // SAFETY: `param` is the `Vec` passed below, alive for the enumeration.
            let sources = unsafe { &mut *param.cast::<Vec<SourceRef>>() };
            // SAFETY: libobs passes a live source; `from_raw` takes our own reference.
            if let Some(source) = unsafe { SourceRef::from_raw(source) } {
                sources.push(source);
            }
            true
        }
        let mut sources: Vec<SourceRef> = Vec::new();
        // SAFETY: `collect` matches the callback type and `sources` outlives the call.
        unsafe { obs_enum_sources(Some(collect), (&raw mut sources).cast()) };
        sources
    }
}

/// An audio output device sources can be monitored on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitoringDevice {
    /// Name shown to the user.
    pub name: String,
    /// Platform device id; `default` is the system default device.
    pub id: String,
}

/// The devices OBS can monitor on (`obs_enum_audio_monitoring_devices`).
#[must_use]
pub fn monitoring_devices() -> Vec<MonitoringDevice> {
    unsafe extern "C" fn collect(
        param: *mut c_void,
        name: *const c_char,
        id: *const c_char,
    ) -> bool {
        // SAFETY: `param` is the `Vec` passed below, alive for the enumeration.
        let devices = unsafe { &mut *param.cast::<Vec<MonitoringDevice>>() };
        // SAFETY: libobs passes NUL-terminated strings valid for this call.
        let (name, id) = unsafe { (cstring_from_ptr(name), cstring_from_ptr(id)) };
        if let (Some(name), Some(id)) = (name, id) {
            devices.push(MonitoringDevice {
                name: name.to_string_lossy().into_owned(),
                id: id.to_string_lossy().into_owned(),
            });
        }
        true
    }
    let mut devices: Vec<MonitoringDevice> = Vec::new();
    // SAFETY: `collect` matches the callback type and `devices` outlives the call.
    unsafe { obs_enum_audio_monitoring_devices(Some(collect), (&raw mut devices).cast()) };
    devices
}

/// The device OBS currently monitors on.
#[must_use]
pub fn monitoring_device() -> Option<MonitoringDevice> {
    let mut name: *const c_char = std::ptr::null();
    let mut id: *const c_char = std::ptr::null();
    // SAFETY: both out-pointers are valid; libobs points them at strings it owns.
    unsafe { obs_get_audio_monitoring_device(&raw mut name, &raw mut id) };
    // SAFETY: null or NUL-terminated strings owned by libobs, copied at once.
    let (name, id) = unsafe { (cstring_from_ptr(name)?, cstring_from_ptr(id)?) };
    Some(MonitoringDevice {
        name: name.to_string_lossy().into_owned(),
        id: id.to_string_lossy().into_owned(),
    })
}

/// Switches the monitoring device (takes effect at once, also while
/// recording). OBS's own setting lives in the profile config (`Audio`,
/// `MonitoringDeviceName` / `MonitoringDeviceId`); write it there too to
/// keep it.
///
/// Returns `false` if libobs refused the device, or a string contained a
/// NUL byte.
#[must_use = "libobs may refuse the device"]
pub fn set_monitoring_device(device: &MonitoringDevice) -> bool {
    let (Ok(name), Ok(id)) = (
        CString::new(device.name.as_str()),
        CString::new(device.id.as_str()),
    ) else {
        return false;
    };
    // SAFETY: the C strings outlive the call; libobs copies them.
    unsafe { obs_set_audio_monitoring_device(name.as_ptr(), id.as_ptr()) }
}
