use std::ffi::{CStr, CString};

use obs_sys_rs::{
    bfree, obs_data_t, obs_enum_service_types, obs_enum_services, obs_get_service_by_name,
    obs_service_apply_encoder_settings, obs_service_can_try_to_connect,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_BEARER_TOKEN,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_ENCRYPT_PASSPHRASE,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_PASSWORD,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_SERVER_URL,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_STREAM_KEY,
    obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_USERNAME, obs_service_create,
    obs_service_create_private, obs_service_get_connect_info, obs_service_get_display_name,
    obs_service_get_id, obs_service_get_max_bitrate, obs_service_get_max_fps, obs_service_get_name,
    obs_service_get_protocol, obs_service_get_ref, obs_service_get_settings,
    obs_service_get_supported_resolutions, obs_service_get_type, obs_service_release,
    obs_service_resolution, obs_service_t, obs_service_update,
};

use crate::data::DataObj;
use crate::string::cstring_from_ptr;
use crate::wrapper::PtrWrapper;
use crate::{Error, Result};

/// A 2D resolution exposed to libobs as `obs_service_resolution`.
///
/// Used by [`GetSupportedResolutionsService`](super::traits::GetSupportedResolutionsService)
/// to advertise the resolutions a service ingest accepts.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Resolution {
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

impl Resolution {
    /// Constructs a resolution.
    #[must_use]
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    pub(crate) fn into_raw(self) -> obs_service_resolution {
        obs_service_resolution {
            cx: self.width,
            cy: self.height,
        }
    }
}

/// One of the connect-info fields requested by libobs through
/// [`GetConnectInfoService`].
///
/// Mirrors `obs_service_connect_info`. Unknown values are preserved
/// through the [`Other`](Self::Other) variant so newer libobs revisions
/// that introduce additional fields don't break existing services.
///
/// # Raw representation
///
/// libobs declares `obs_service_connect_info` as an unnamed C enum, and
/// the bindgen-emitted typedef is platform-dependent (`c_uint` on
/// Unix-like targets, `c_int` on Windows MSVC). However, both
/// [`obs_service_get_connect_info`] and the
/// [`obs_service_info::get_connect_info`] function-pointer field are
/// declared by libobs against `uint32_t`, so bindgen pins the parameter
/// at [`u32`] across every platform.
///
/// [`as_raw`](Self::as_raw) and [`from_raw`](Self::from_raw) therefore
/// speak in [`u32`] — the type the FFI surface actually expects — and
/// internally cast the per-variant constants (which carry the
/// platform-dependent typedef) to match.
///
/// [`GetConnectInfoService`]: super::traits::GetConnectInfoService
/// [`obs_service_get_connect_info`]: obs_sys_rs::obs_service_get_connect_info
/// [`obs_service_info::get_connect_info`]: obs_sys_rs::obs_service_info::get_connect_info
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ConnectInfo {
    /// The ingest URL the output should connect to.
    ServerUrl,
    /// The stream key (alias of `STREAM_ID` in libobs).
    StreamKey,
    /// The user name credential.
    Username,
    /// The password credential.
    Password,
    /// The passphrase used to encrypt the stream (e.g. SRT encryption).
    EncryptPassphrase,
    /// A bearer token credential (e.g. WHIP).
    BearerToken,
    /// A connect-info field this version of `obs-rs` does not name.
    Other(u32),
}

impl ConnectInfo {
    /// Maps the libobs raw kind into a [`ConnectInfo`].
    // The `as u32` casts on each arm are a no-op on Unix (where the
    // bindgen typedef is `c_uint`) but mandatory on Windows MSVC (where
    // it's `c_int`); silence clippy on the platform that doesn't need them.
    #[allow(non_upper_case_globals, non_snake_case, clippy::unnecessary_cast)]
    #[must_use]
    pub fn from_raw(kind: u32) -> Self {
        match kind {
            x if x == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_SERVER_URL as u32 => {
                Self::ServerUrl
            }
            x if x == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_STREAM_KEY as u32 => {
                Self::StreamKey
            }
            x if x == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_USERNAME as u32 => {
                Self::Username
            }
            x if x == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_PASSWORD as u32 => {
                Self::Password
            }
            x if x
                == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_ENCRYPT_PASSPHRASE as u32 =>
            {
                Self::EncryptPassphrase
            }
            x if x == obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_BEARER_TOKEN as u32 => {
                Self::BearerToken
            }
            other => Self::Other(other),
        }
    }

    /// Returns the underlying libobs raw kind.
    #[allow(non_upper_case_globals, non_snake_case, clippy::unnecessary_cast)]
    #[must_use]
    pub fn as_raw(&self) -> u32 {
        match self {
            Self::ServerUrl => obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_SERVER_URL as u32,
            Self::StreamKey => obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_STREAM_KEY as u32,
            Self::Username => obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_USERNAME as u32,
            Self::Password => obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_PASSWORD as u32,
            Self::EncryptPassphrase => {
                obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_ENCRYPT_PASSPHRASE as u32
            }
            Self::BearerToken => {
                obs_service_connect_info_OBS_SERVICE_CONNECT_INFO_BEARER_TOKEN as u32
            }
            Self::Other(v) => *v,
        }
    }
}

/// A reference-counted handle to a live OBS service instance.
///
/// `ServiceRef` is the safe Rust counterpart to libobs's `obs_service_t`.
/// Cloning increments the underlying reference count; dropping releases it.
/// Pass a `ServiceRef` to
/// [`OutputRef::set_service`](crate::output::OutputRef::set_service) to
/// bind it to a streaming output.
///
/// See the [OBS reference][docs] for the underlying C API.
///
/// [docs]: https://obsproject.com/docs/reference-services.html
pub struct ServiceRef {
    pub(crate) inner: *mut obs_service_t,
}

impl_ptr_wrapper!(
    @ptr: inner,
    ServiceRef,
    obs_service_t,
    obs_service_get_ref,
    obs_service_release
);

use obs_sys_rs::{
    obs_service_get_weak_service, obs_weak_service_addref, obs_weak_service_get_service,
    obs_weak_service_release, obs_weak_service_t,
};
impl_weak_ref!(
    WeakServiceRef,
    ServiceRef,
    obs_weak_service_t,
    obs_service_get_weak_service,
    obs_weak_service_get_service,
    obs_weak_service_addref,
    obs_weak_service_release
);

/// Collects a reference to each enumerated object into the `Vec<ServiceRef>`
/// behind `params`.
unsafe extern "C" fn enum_proc(params: *mut std::ffi::c_void, service: *mut obs_service_t) -> bool {
    // SAFETY: `params` is the `&mut Vec<ServiceRef>` that `all_services` passes to
    // `obs_enum_services`, which calls this synchronously.
    let services = unsafe { &mut *params.cast::<Vec<ServiceRef>>() };
    // libobs holds `services_mutex` while calling us, so `service` cannot be destroyed
    // before the reference is taken; one already being destroyed yields None.
    // SAFETY: see above; `service` is live for the duration of this call.
    services.extend(unsafe { ServiceRef::from_raw(service) });
    true
}

impl ServiceRef {
    /// Creates a new service instance of the given type.
    ///
    /// `id` selects the service type (matching a
    /// [`Serviceable::get_id`](super::traits::Serviceable::get_id)),
    /// `name` is the user-visible instance name, and `settings` are the
    /// initial settings handed to the service's `create` callback.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_service_create` fails and returns null.
    pub fn new(id: &CStr, name: &CStr, settings: Option<&DataObj<'_>>) -> Result<Self> {
        let settings = settings.map_or(std::ptr::null_mut(), |data| {
            // SAFETY: the caller's borrowed `DataObj` outlives the call below.
            unsafe { data.as_ptr_mut() }
        });
        // SAFETY: the C strings outlive the call and `settings` is null or borrowed from
        // a `DataObj` that outlives it; libobs takes its own reference.
        let service = unsafe {
            obs_service_create(id.as_ptr(), name.as_ptr(), settings, std::ptr::null_mut())
        };
        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(service) }.ok_or(Error::NulPointer("obs_service_create"))
    }

    /// Creates a private (unnamed, not enumerable) service instance.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_service_create_private` fails and returns null.
    pub fn new_private(id: &CStr, name: &CStr, settings: Option<&DataObj<'_>>) -> Result<Self> {
        let settings = settings.map_or(std::ptr::null_mut(), |data| {
            // SAFETY: the caller's borrowed `DataObj` outlives the call below.
            unsafe { data.as_ptr_mut() }
        });
        // SAFETY: the C strings outlive the call and `settings` is null or borrowed from
        // a `DataObj` that outlives it; libobs takes its own reference.
        let service = unsafe { obs_service_create_private(id.as_ptr(), name.as_ptr(), settings) };
        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(service) }
            .ok_or(Error::NulPointer("obs_service_create_private"))
    }

    /// Looks up a service by its user-visible name.
    #[must_use]
    pub fn by_name(name: &CStr) -> Option<Self> {
        // SAFETY: `name` outlives the call; libobs returns null or a new reference.
        let ptr = unsafe { obs_get_service_by_name(name.as_ptr()) };
        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(ptr) }
    }

    /// Returns handles to every service OBS currently knows about.
    pub fn all_services() -> Vec<Self> {
        let mut services = Vec::new();
        // SAFETY: `enum_proc` matches the callback signature and only uses
        // `params` as the `Vec<ServiceRef>` it points to, which outlives the call.
        unsafe { obs_enum_services(Some(enum_proc), (&raw mut services).cast()) };
        services
    }

    /// Returns the registered identifier of every service type known to
    /// OBS.
    #[must_use]
    pub fn all_types() -> Vec<String> {
        let mut types = Vec::new();
        let mut id: *const std::os::raw::c_char = std::ptr::null();
        for idx in 0.. {
            // SAFETY: `id` is a local out-pointer; libobs bounds-checks `idx` and returns false
            // past the end.
            unsafe {
                if !obs_enum_service_types(idx, &raw mut id) {
                    break;
                }
            }
            if id.is_null() {
                types.push(String::new());
            } else {
                // SAFETY: libobs returned true, so `id` points at a registered type id that
                // lives as long as libobs.
                types.push(unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned());
            }
        }
        types
    }

    /// Returns the localized display name registered for `id`, if known.
    #[must_use]
    pub fn display_name_for(id: &CStr) -> Option<CString> {
        // SAFETY: `id` is a NUL-terminated string that outlives the call; the result is
        // copied (or null).
        unsafe { cstring_from_ptr(obs_service_get_display_name(id.as_ptr())) }
    }

    /// Returns the registered identifier of this service's type.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_service_get_id` returns null.
    pub fn service_id(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_service_get_id(self.inner)) }
            .ok_or(Error::NulPointer("obs_service_get_id"))
    }

    /// Returns the user-visible name of the service instance.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_service_get_name` returns null.
    pub fn name(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_service_get_name(self.inner)) }
            .ok_or(Error::NulPointer("obs_service_get_name"))
    }

    /// Returns the libobs internal `type` string for the service. In
    /// practice this matches [`service_id`](Self::service_id).
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_service_get_type` returns null.
    pub fn type_id(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_service_get_type(self.inner)) }
            .ok_or(Error::NulPointer("obs_service_get_type"))
    }

    /// Returns the protocol identifier reported by the service
    /// (e.g. `RTMP`, `RTMPS`, `WHIP`).
    #[must_use]
    pub fn protocol(&self) -> Option<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_service_get_protocol(self.inner)) }
    }

    /// Returns the current settings of the service. The wrapper does not
    /// take an additional reference; cloning the [`DataObj`] borrow if
    /// needed is the caller's responsibility.
    #[must_use]
    pub fn settings(&self) -> Option<DataObj<'_>> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        let raw = unsafe { obs_service_get_settings(self.inner) };
        // SAFETY: `raw` carries the reference added by the getter above.
        unsafe { DataObj::from_raw_unchecked(raw) }
    }

    /// Updates the service's settings.
    pub fn update(&mut self, settings: &mut DataObj) {
        // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
        let ptr = (unsafe { settings.as_ptr_mut() }).cast::<obs_data_t>();
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to; `ptr` comes
        // from the borrowed settings, which outlive the call.
        unsafe { obs_service_update(self.inner, ptr) }
    }

    /// Returns the field requested by `kind`, or `None` if the service
    /// reports a null value.
    #[must_use]
    pub fn connect_info(&self, kind: ConnectInfo) -> Option<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_service_get_connect_info(self.inner, kind.as_raw())) }
    }

    /// Returns whether the service is in a state that permits a
    /// connection attempt.
    #[must_use]
    pub fn can_try_to_connect(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_service_can_try_to_connect(self.inner) }
    }

    /// Returns the maximum frame rate the service accepts, in whole
    /// frames per second.
    #[must_use]
    pub fn max_fps(&self) -> i32 {
        let mut fps: std::os::raw::c_int = 0;
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_service_get_max_fps(self.inner, &raw mut fps) };
        fps
    }

    /// Returns `(video_kbps, audio_kbps)`.
    #[must_use]
    pub fn max_bitrate(&self) -> (i32, i32) {
        let mut video: std::os::raw::c_int = 0;
        let mut audio: std::os::raw::c_int = 0;
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_service_get_max_bitrate(self.inner, &raw mut video, &raw mut audio) };
        (video, audio)
    }

    /// Returns the resolutions the service advertises as supported.
    #[must_use]
    pub fn supported_resolutions(&self) -> Vec<Resolution> {
        let mut ptr: *mut obs_service_resolution = std::ptr::null_mut();
        let mut count: usize = 0;
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_service_get_supported_resolutions(self.inner, &raw mut ptr, &raw mut count) };
        if ptr.is_null() || count == 0 {
            return Vec::new();
        }
        // SAFETY: libobs returned `count` initialised resolutions at non-null `ptr`, a
        // bmalloc'd array the caller owns.
        let list = unsafe { std::slice::from_raw_parts(ptr, count) }
            .iter()
            .map(|r| Resolution::new(r.cx, r.cy))
            .collect();
        // SAFETY: the array is ours (see above) and freed exactly once, after the
        // last read.
        unsafe { bfree(ptr.cast()) };
        list
    }

    /// Applies any service-specific tweaks to the given encoder settings.
    /// Either argument may be `None`.
    pub fn apply_encoder_settings(
        &mut self,
        video_settings: Option<&mut DataObj>,
        audio_settings: Option<&mut DataObj>,
    ) {
        let video = match video_settings {
            // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
            Some(s) => (unsafe { s.as_ptr_mut() }).cast::<obs_data_t>(),
            None => std::ptr::null_mut(),
        };
        let audio = match audio_settings {
            // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
            Some(s) => (unsafe { s.as_ptr_mut() }).cast::<obs_data_t>(),
            None => std::ptr::null_mut(),
        };
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to; the settings
        // pointers are null or come from the borrowed settings.
        unsafe { obs_service_apply_encoder_settings(self.inner, video, audio) }
    }
}

/// Construction-time context handed to [`Serviceable::create`].
///
/// Carries the initial [`DataObj`] settings supplied by OBS. Unlike the
/// source/output contexts, services do not register hotkeys.
///
/// [`Serviceable::create`]: super::traits::Serviceable::create
pub struct CreatableServiceContext<'a> {
    /// Initial service settings.
    pub settings: DataObj<'a>,
}

impl<'a> CreatableServiceContext<'a> {
    /// Constructs a new context wrapping the given settings object.
    #[must_use]
    pub fn from_raw(settings: DataObj<'a>) -> Self {
        Self { settings }
    }
}
