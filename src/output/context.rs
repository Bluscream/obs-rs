use std::ffi::{CStr, CString};

use obs_sys_rs::{
    obs_enum_output_types, obs_enum_outputs, obs_get_output_flags, obs_obj_get_data,
    obs_output_active, obs_output_audio, obs_output_begin_data_capture,
    obs_output_can_begin_data_capture, obs_output_can_pause, obs_output_create,
    obs_output_end_data_capture, obs_output_force_stop, obs_output_get_audio_encoder,
    obs_output_get_delay, obs_output_get_frames_dropped, obs_output_get_id, obs_output_get_name,
    obs_output_get_ref, obs_output_get_service, obs_output_get_total_bytes,
    obs_output_get_total_frames, obs_output_get_video_encoder, obs_output_initialize_encoders,
    obs_output_pause, obs_output_paused, obs_output_release, obs_output_set_audio_encoder,
    obs_output_set_delay, obs_output_set_media, obs_output_set_reconnect_settings,
    obs_output_set_service, obs_output_set_video_encoder, obs_output_start, obs_output_stop,
    obs_output_t, obs_output_video,
};

use crate::encoder::EncoderRef;
use crate::hotkey::HotkeyCallbacks;
use crate::media::{audio::AudioRef, video::VideoRef};
use crate::service::context::ServiceRef;
use crate::string::cstring_from_ptr;
use crate::{Error, Result};
use crate::{hotkey::Hotkey, prelude::DataObj, wrapper::PtrWrapper};

#[deprecated = "use `OutputRef` instead"]
pub type OutputContext = OutputRef;

/// A reference-counted handle to a live OBS output instance.
///
/// `OutputRef` is the safe Rust counterpart to libobs's `obs_output_t`.
/// Cloning increments the underlying reference count; dropping releases it.
/// The handle exposes lifecycle controls (start, stop, pause), encoder
/// bindings, and statistics reporting on the underlying output.
///
/// See the [OBS reference][docs] for the underlying C API.
///
/// [docs]: https://obsproject.com/docs/reference-outputs.html#c.obs_output_t
pub struct OutputRef {
    pub(crate) inner: *mut obs_output_t,
}

impl_ptr_wrapper!(
    @ptr: inner,
    OutputRef,
    obs_output_t,
    obs_output_get_ref,
    obs_output_release
);

use obs_sys_rs::{
    obs_output_get_weak_output, obs_weak_output_addref, obs_weak_output_get_output,
    obs_weak_output_release, obs_weak_output_t,
};
impl_weak_ref!(
    WeakOutputRef,
    OutputRef,
    obs_weak_output_t,
    obs_output_get_weak_output,
    obs_weak_output_get_output,
    obs_weak_output_addref,
    obs_weak_output_release
);

/// Collects a reference to each enumerated object into the `Vec<OutputRef>`
/// behind `params`.
unsafe extern "C" fn enum_proc(params: *mut std::ffi::c_void, output: *mut obs_output_t) -> bool {
    // SAFETY: `params` is the `&mut Vec<OutputRef>` that `all_outputs` passes to
    // `obs_enum_outputs`, which calls this synchronously.
    let outputs = unsafe { &mut *params.cast::<Vec<OutputRef>>() };
    // libobs holds `outputs_mutex` while calling us, so `output` cannot be destroyed
    // before the reference is taken; one already being destroyed yields None.
    // SAFETY: see above; `output` is live for the duration of this call.
    outputs.extend(unsafe { OutputRef::from_raw(output) });
    true
}

impl OutputRef {
    /// Creates a new output instance of the given type.
    ///
    /// `id` selects the output type to instantiate (matching an
    /// [`Outputable::get_id`](super::traits::Outputable::get_id)),
    /// `name` is the user-visible instance name, and `settings` are the
    /// initial settings passed to the output's `create` callback.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_output_create` fails and returns null.
    pub fn new(id: &CStr, name: &CStr, settings: Option<DataObj<'_>>) -> Result<Self> {
        let settings = match settings {
            // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
            Some(data) => unsafe { data.as_ptr_mut() },
            None => std::ptr::null_mut(),
        };
        // SAFETY: the C strings outlive the call and `settings` is null or borrowed from
        // a `DataObj` that outlives it; libobs takes its own reference.
        let output = unsafe {
            obs_output_create(id.as_ptr(), name.as_ptr(), settings, std::ptr::null_mut())
        };

        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(output) }.ok_or(Error::NulPointer("obs_output_cretae"))
    }

    /// Returns handles to every output OBS currently knows about.
    pub fn all_outputs() -> Vec<Self> {
        let mut outputs = Vec::new();
        // SAFETY: `enum_proc` matches the callback signature and only uses
        // `params` as the `Vec<OutputRef>` it points to, which outlives the call.
        unsafe { obs_enum_outputs(Some(enum_proc), (&raw mut outputs).cast()) };
        outputs
    }
    /// Returns the registered identifier of every output type known to
    /// OBS.
    #[must_use]
    pub fn all_types() -> Vec<String> {
        let mut types = Vec::new();
        let mut id = std::ptr::null();
        for idx in 0.. {
            // SAFETY: `id` is a local out-pointer; libobs bounds-checks `idx` and returns false
            // past the end.
            unsafe {
                if !obs_enum_output_types(idx, &raw mut id) {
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

    /// Returns the registered identifier of this output's type.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_output_get_id` returns null.
    pub fn output_id(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_output_get_id(self.inner)) }
            .ok_or(Error::NulPointer("obs_output_get_id"))
    }

    /// Returns the user-visible name of the output instance.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_output_get_name` returns null.
    pub fn name(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_output_get_name(self.inner)) }
            .ok_or(Error::NulPointer("obs_output_get_name"))
    }

    /// Starts the output. Returns `true` if delivery began.
    pub fn start(&mut self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_start(self.inner) }
    }

    /// Stops the output gracefully.
    pub fn stop(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_stop(self.inner) }
    }

    /// Stops the output immediately, without flushing pending data.
    pub fn force_stop(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_force_stop(self.inner) }
    }

    /// Returns whether the output is currently delivering data.
    #[must_use]
    pub fn is_active(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_active(self.inner) }
    }

    /// Configures a delivery delay, in seconds. `flags` accepts the
    /// `OBS_OUTPUT_DELAY_*` constants.
    pub fn set_delay(&mut self, delay_secs: u32, flags: u32) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_set_delay(self.inner, delay_secs, flags) }
    }

    /// Returns the configured delivery delay, in seconds.
    #[must_use]
    pub fn delay(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_get_delay(self.inner) }
    }

    /// Returns whether the output supports pausing.
    #[must_use]
    pub fn can_pause(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_can_pause(self.inner) }
    }

    /// Pauses or resumes the output. Returns `true` on success.
    pub fn pause(&mut self, pause: bool) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_pause(self.inner, pause) }
    }

    /// Returns whether the output is currently paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_paused(self.inner) }
    }

    /// Binds `encoder` as this output's video encoder.
    ///
    /// OBS 30 does not take a reference (OBS 31+ does), so keep `encoder`
    /// alive for as long as the output should use it. Destroying a bound
    /// encoder detaches it. libobs ignores the call while the output is
    /// active.
    pub fn set_video_encoder(&mut self, encoder: &EncoderRef) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to, and so is
        // the borrowed argument; libobs takes its own reference and bounds-checks `idx`.
        unsafe { obs_output_set_video_encoder(self.inner, encoder.as_ptr_mut()) }
    }

    /// Returns a new reference to the bound video encoder, or `None` if
    /// none is set.
    #[must_use]
    pub fn video_encoder(&self) -> Option<EncoderRef> {
        // SAFETY: `self.inner` is live; libobs returns null or the bound encoder,
        // which the output keeps alive while we take our own reference.
        unsafe { EncoderRef::from_raw(obs_output_get_video_encoder(self.inner)) }
    }

    /// Binds `encoder` as this output's audio encoder for track `idx`.
    ///
    /// OBS 30 does not take a reference (OBS 31+ does), so keep `encoder`
    /// alive for as long as the output should use it. Destroying a bound
    /// encoder detaches it. libobs ignores the call while the output is
    /// active.
    pub fn set_audio_encoder(&mut self, encoder: &EncoderRef, idx: usize) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to, and so is
        // the borrowed argument; libobs takes its own reference and bounds-checks `idx`.
        unsafe { obs_output_set_audio_encoder(self.inner, encoder.as_ptr_mut(), idx as _) }
    }

    /// Returns a new reference to the audio encoder bound to track `idx`,
    /// or `None` if none is set.
    #[must_use]
    pub fn audio_encoder(&self, idx: usize) -> Option<EncoderRef> {
        // SAFETY: as for `video_encoder`; libobs returns null for an
        // out-of-range `idx`.
        unsafe { EncoderRef::from_raw(obs_output_get_audio_encoder(self.inner, idx as _)) }
    }

    /// Configures automatic reconnection after a network failure.
    /// `retry_count` of `0` disables reconnection.
    pub fn set_reconnect_settings(&mut self, retry_count: i32, retry_sec: i32) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_set_reconnect_settings(self.inner, retry_count, retry_sec) }
    }

    /// Returns the `OBS_OUTPUT_*` flags of the registered output type
    /// `id`, or `0` if no such type is registered.
    #[must_use]
    pub fn registered_flags(id: &CStr) -> u32 {
        // SAFETY: `id` is a NUL-terminated string that outlives the call.
        unsafe { obs_get_output_flags(id.as_ptr()) }
    }

    /// Returns the per-instance data pointer that the output type's
    /// `create` callback returned, or null if creation produced none.
    ///
    /// Only the module that registered the output type knows the pointee's
    /// type and synchronization; dereferencing it is that module's
    /// responsibility.
    #[must_use]
    pub fn type_data(&self) -> *mut std::ffi::c_void {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_obj_get_data(self.inner.cast()) }
    }

    /// Initializes the bound encoders. Returns `true` on success.
    pub fn init_encoders(&mut self, flags: u32) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_initialize_encoders(self.inner, flags) }
    }

    /// Returns whether the output is ready to begin capturing data.
    #[must_use]
    pub fn can_start_capture(&self, flags: u32) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_can_begin_data_capture(self.inner, flags) }
    }

    /// Begins data capture, returning `true` on success.
    pub fn start_capture(&mut self, flags: u32) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_begin_data_capture(self.inner, flags) }
    }

    /// Ends the current data-capture session.
    pub fn stop_capture(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_end_data_capture(self.inner) }
    }

    /// Returns the video output bound to this output, or `None` if it has
    /// none.
    #[must_use]
    pub fn video(&self) -> Option<VideoRef> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        let video = unsafe { obs_output_video(self.inner) };
        // SAFETY: non-null; libobs owns the output's video output until shutdown.
        (!video.is_null()).then(|| unsafe { VideoRef::from_raw(video) })
    }

    /// Returns the audio output bound to this output, or `None` if it has
    /// none (for example a video-only output).
    #[must_use]
    pub fn audio(&self) -> Option<AudioRef> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        let audio = unsafe { obs_output_audio(self.inner) };
        // SAFETY: non-null; libobs owns the output's audio output until shutdown.
        (!audio.is_null()).then(|| unsafe { AudioRef::from_raw(audio) })
    }

    /// Equivalent to [`set_video_and_audio`](Self::set_video_and_audio).
    #[allow(
        clippy::needless_pass_by_value,
        reason = "public API; taking references is a breaking change, deferred"
    )]
    pub fn set_media(&mut self, video: VideoRef, audio: AudioRef) {
        self.set_video_and_audio(video, audio);
    }

    /// Binds the given video and audio outputs to this output.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "public API; taking references is a breaking change, deferred"
    )]
    pub fn set_video_and_audio(&mut self, video: VideoRef, audio: AudioRef) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to; libobs owns
        // the video/audio outputs until shutdown.
        unsafe { obs_output_set_media(self.inner, video.pointer, audio.pointer) }
    }

    /// Returns the total number of bytes the output has delivered.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_output_get_total_bytes(self.inner) }
    }

    /// Returns the number of frames the output has dropped.
    #[must_use]
    pub fn frames_dropped(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        u32::try_from(unsafe { obs_output_get_frames_dropped(self.inner) }).unwrap_or(0)
    }

    /// Returns the number of frames the output has delivered.
    #[must_use]
    pub fn total_frames(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        u32::try_from(unsafe { obs_output_get_total_frames(self.inner) }).unwrap_or(0)
    }

    /// Binds a service to this output. Streaming outputs read the
    /// protocol, ingest URL, and credentials they need from the service.
    ///
    /// libobs takes its own reference; the supplied [`ServiceRef`] keeps
    /// its reference too, so the caller can drop it without invalidating
    /// the binding.
    pub fn set_service(&mut self, service: &ServiceRef) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to, and so is
        // the borrowed argument; libobs takes its own reference and bounds-checks `idx`.
        unsafe { obs_output_set_service(self.inner, service.inner) }
    }

    /// Returns the service currently bound to the output, or `None` if
    /// none has been set.
    #[must_use]
    pub fn service(&self) -> Option<ServiceRef> {
        // SAFETY: `self.inner` is live; libobs returns null or the bound service,
        // which the output keeps alive while we take our own reference.
        unsafe { ServiceRef::from_raw(obs_output_get_service(self.inner)) }
    }
}

/// Construction-time context handed to [`Outputable::create`].
///
/// Carries the initial [`DataObj`] settings supplied by OBS and lets the
/// output register hotkeys that fire callbacks with mutable access to the
/// output's per-instance state.
///
/// [`Outputable::create`]: super::traits::Outputable::create
pub struct CreatableOutputContext<'a, D> {
    pub(crate) hotkey_callbacks: HotkeyCallbacks<D>,
    /// Initial output settings.
    pub settings: DataObj<'a>,
}

impl<'a, D> CreatableOutputContext<'a, D> {
    /// Constructs a new context wrapping the given settings object.
    #[must_use]
    pub fn from_raw(settings: DataObj<'a>) -> Self {
        Self {
            hotkey_callbacks: vec![],
            settings,
        }
    }

    /// Registers a hotkey that invokes `func` while the output instance is
    /// alive. `name` is the persistent identifier and `description` is the
    /// localized label shown in the hotkey configuration UI.
    pub fn register_hotkey<F: FnMut(&mut Hotkey, &mut D) + 'static>(
        &mut self,
        name: impl Into<CString>,
        description: impl Into<CString>,
        func: F,
    ) {
        self.hotkey_callbacks
            .push((name.into(), description.into(), Box::new(func)));
    }
}
