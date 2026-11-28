//! The streaming service configured in OBS Studio's settings.
//!
//! OBS Studio keeps exactly one active streaming service — the destination
//! under *Settings → Stream*. These wrappers read it, replace it, and
//! persist it to the active profile.

use std::ffi::CString;

use obs_sys_rs::{
    obs_frontend_get_streaming_service, obs_frontend_save_streaming_service,
    obs_frontend_set_streaming_service,
};

use crate::Result;
use crate::data::DataObj;
use crate::service::{ConnectInfo, ServiceRef};
use crate::wrapper::PtrWrapper;

/// Service type id of OBS's built-in "Custom..." streaming destination.
const CUSTOM_SERVICE_ID: &std::ffi::CStr = c"rtmp_custom";

/// Where a stream is sent: the ingest server URL and the stream key.
///
/// `server` is whatever the service reports as its ingest URL
/// (`rtmp://…`, `rtmps://…`, `srt://…`, `whip` endpoints…). `key` is empty
/// for services that carry their credentials in the URL, such as SRT with
/// a `streamid` query parameter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamTarget {
    /// Ingest server URL.
    pub server: String,
    /// Stream key; empty if the service has none.
    pub key: String,
}

/// Returns a new reference to the active streaming service, or `None` if
/// the frontend has none (or is not running).
#[must_use]
pub fn streaming_service() -> Option<ServiceRef> {
    // SAFETY: the frontend returns null or its live (borrowed) service, which
    // stays alive on this UI thread while `from_raw` takes our own reference.
    unsafe { ServiceRef::from_raw(obs_frontend_get_streaming_service()) }
}

/// Replaces the active streaming service.
///
/// OBS takes its own reference, so `service` can be dropped afterwards.
/// The change is in-memory only until [`save_streaming_service`] runs.
pub fn set_streaming_service(service: &ServiceRef) {
    // SAFETY: the borrowed wrapper keeps the service alive; the frontend takes its own
    // reference.
    unsafe { obs_frontend_set_streaming_service(service.as_ptr().cast_mut()) }
}

/// Persists the active streaming service to the current profile.
pub fn save_streaming_service() {
    // SAFETY: no pointer arguments; a no-op when the frontend is not running.
    unsafe { obs_frontend_save_streaming_service() }
}

/// Server URL and stream key of the active streaming service.
///
/// Returns `None` if there is no active service or it reports no server.
#[must_use]
pub fn stream_target() -> Option<StreamTarget> {
    let service = streaming_service()?;
    let server = service.connect_info(ConnectInfo::ServerUrl)?;
    let key = service
        .connect_info(ConnectInfo::StreamKey)
        .unwrap_or_default();
    Some(StreamTarget {
        server: server.to_string_lossy().into_owned(),
        key: key.to_string_lossy().into_owned(),
    })
}

/// Points OBS at `target` using the built-in custom service, makes it the
/// active streaming service and saves it to the profile.
///
/// Returns the new service. Fails if `target` contains a nul byte or the
/// custom service type cannot be created.
///
/// # Errors
///
/// Returns [`Error::NulError`](crate::Error::NulError) if the server or key contains a NUL byte, or
/// [`Error::NulPointer`](crate::Error::NulPointer) if OBS cannot create the custom service.
pub fn set_custom_stream_target(target: &StreamTarget) -> Result<ServiceRef> {
    let settings = custom_service_settings(target)?;
    // Same instance name OBS Studio gives the service it creates itself.
    let service = ServiceRef::new(CUSTOM_SERVICE_ID, c"default_service", Some(&settings))?;
    set_streaming_service(&service);
    save_streaming_service();
    Ok(service)
}

/// Settings object understood by the `rtmp_custom` service.
fn custom_service_settings(target: &StreamTarget) -> Result<DataObj<'static>> {
    let mut settings = DataObj::new();
    settings.set_string(c"server", CString::new(target.server.as_str())?);
    settings.set_string(c"key", CString::new(target.key.as_str())?);
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn custom_settings_carry_server_and_key() {
        let target = StreamTarget {
            server: "rtmp://restreamer.example:1935/live".into(),
            key: "abc123".into(),
        };
        let settings = custom_service_settings(&target).expect("settings");
        assert_eq!(
            settings.get_string(c"server").as_deref(),
            Some(c"rtmp://restreamer.example:1935/live")
        );
        assert_eq!(settings.get_string(c"key").as_deref(), Some(c"abc123"));
    }

    #[test]
    fn custom_settings_reject_interior_nul() {
        let target = StreamTarget {
            server: "rtmp://host/live\0".into(),
            key: String::new(),
        };
        assert!(matches!(
            custom_service_settings(&target),
            Err(Error::NulError(_))
        ));
    }
}
