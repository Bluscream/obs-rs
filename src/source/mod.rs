//! Bindings for authoring custom OBS sources.
//!
//! A source is the unit OBS uses to model anything that produces video
//! and/or audio: capture devices, media files, browsers, scenes, filters
//! that mutate other sources, transitions between scenes, and so on.
//! Plugins register sources at module load time, after which OBS drives
//! them through the standard libobs source lifecycle.
//!
//! # Authoring a source
//!
//! 1. Define a type that holds the per-instance state of your source.
//! 2. Implement [`Sourceable`](crate::source::traits::Sourceable) for it.
//!    This is mandatory and identifies the source, classifies it (input,
//!    filter, scene, transition), and constructs the per-instance state.
//! 3. Implement any of the optional traits in this module
//!    ([`GetNameSource`](crate::source::traits::GetNameSource),
//!    [`VideoRenderSource`](crate::source::traits::VideoRenderSource),
//!    [`AudioRenderSource`](crate::source::traits::AudioRenderSource),
//!    [`UpdateSource`](crate::source::traits::UpdateSource),
//!    [`MouseClickSource`](crate::source::traits::MouseClickSource), …)
//!    that match the OBS callbacks your source needs.
//! 4. Build a [`SourceInfo`](crate::source::SourceInfo) with
//!    [`SourceInfoBuilder`](crate::source::SourceInfoBuilder), opting each
//!    optional trait in with the matching `enable_*` method, and pass it
//!    to [`LoadContext::register_source`].
//!
//! Asynchronous push-style sources (capture device workers, network
//! receivers) are documented separately in [`push`](crate::source::push).
//!
//! [`LoadContext::register_source`]: crate::module::LoadContext::register_source

use paste::item;

pub mod context;
mod ffi;
pub mod push;
pub mod scene;
pub mod traits;

use crate::{Error, Result, media::state::MediaState, string::cstring_from_ptr};

pub use context::*;
pub use push::*;
pub use traits::*;

use obs_sys_rs::{
    OBS_SOURCE_ASYNC_VIDEO, OBS_SOURCE_AUDIO, OBS_SOURCE_COMPOSITE, OBS_SOURCE_CONTROLLABLE_MEDIA,
    OBS_SOURCE_CUSTOM_DRAW, OBS_SOURCE_INTERACTION, OBS_SOURCE_SRGB, OBS_SOURCE_VIDEO,
    obs_enum_input_types, obs_filter_get_target, obs_get_source_by_name, obs_get_source_by_uuid,
    obs_icon_type, obs_icon_type_OBS_ICON_TYPE_AUDIO_INPUT,
    obs_icon_type_OBS_ICON_TYPE_AUDIO_OUTPUT, obs_icon_type_OBS_ICON_TYPE_BROWSER,
    obs_icon_type_OBS_ICON_TYPE_CAMERA, obs_icon_type_OBS_ICON_TYPE_COLOR,
    obs_icon_type_OBS_ICON_TYPE_CUSTOM, obs_icon_type_OBS_ICON_TYPE_DESKTOP_CAPTURE,
    obs_icon_type_OBS_ICON_TYPE_GAME_CAPTURE, obs_icon_type_OBS_ICON_TYPE_IMAGE,
    obs_icon_type_OBS_ICON_TYPE_MEDIA, obs_icon_type_OBS_ICON_TYPE_SLIDESHOW,
    obs_icon_type_OBS_ICON_TYPE_TEXT, obs_icon_type_OBS_ICON_TYPE_UNKNOWN,
    obs_icon_type_OBS_ICON_TYPE_WINDOW_CAPTURE, obs_mouse_button_type,
    obs_mouse_button_type_MOUSE_LEFT, obs_mouse_button_type_MOUSE_MIDDLE,
    obs_mouse_button_type_MOUSE_RIGHT, obs_source_active, obs_source_create,
    obs_source_create_private, obs_source_dec_active, obs_source_enabled,
    obs_source_get_base_height, obs_source_get_base_width, obs_source_get_height,
    obs_source_get_id, obs_source_get_name, obs_source_get_private_settings, obs_source_get_ref,
    obs_source_get_settings, obs_source_get_type, obs_source_get_uuid, obs_source_get_width,
    obs_source_inc_active, obs_source_info, obs_source_is_group, obs_source_media_ended,
    obs_source_media_get_duration, obs_source_media_get_state, obs_source_media_get_time,
    obs_source_media_next, obs_source_media_play_pause, obs_source_media_previous,
    obs_source_media_restart, obs_source_media_set_time, obs_source_media_started,
    obs_source_media_stop, obs_source_process_filter_begin, obs_source_process_filter_end,
    obs_source_process_filter_tech_end, obs_source_release, obs_source_set_enabled,
    obs_source_set_hidden, obs_source_set_name, obs_source_showing, obs_source_skip_video_filter,
    obs_source_t, obs_source_type, obs_source_type_OBS_SOURCE_TYPE_FILTER,
    obs_source_type_OBS_SOURCE_TYPE_INPUT, obs_source_type_OBS_SOURCE_TYPE_SCENE,
    obs_source_type_OBS_SOURCE_TYPE_TRANSITION, obs_source_update,
};

use super::graphics::{
    GraphicsAllowDirectRendering, GraphicsColorFormat, GraphicsEffect, GraphicsEffectContext,
};
use crate::{data::DataObj, native_enum, wrapper::PtrWrapper};

use std::{
    ffi::{CStr, CString},
    marker::PhantomData,
};

native_enum!(MouseButton, obs_mouse_button_type {
    Left => MOUSE_LEFT,
    Middle => MOUSE_MIDDLE,
    Right => MOUSE_RIGHT,
});

native_enum!(Icon, obs_icon_type {
    Unknown => OBS_ICON_TYPE_UNKNOWN,
    Image => OBS_ICON_TYPE_IMAGE,
    Color => OBS_ICON_TYPE_COLOR,
    Slideshow => OBS_ICON_TYPE_SLIDESHOW,
    AudioInput => OBS_ICON_TYPE_AUDIO_INPUT,
    AudioOutput => OBS_ICON_TYPE_AUDIO_OUTPUT,
    DesktopCapture => OBS_ICON_TYPE_DESKTOP_CAPTURE,
    WindowCapture => OBS_ICON_TYPE_WINDOW_CAPTURE,
    GameCapture => OBS_ICON_TYPE_GAME_CAPTURE,
    Camera => OBS_ICON_TYPE_CAMERA,
    Text => OBS_ICON_TYPE_TEXT,
    Media => OBS_ICON_TYPE_MEDIA,
    Browser => OBS_ICON_TYPE_BROWSER,
    Custom => OBS_ICON_TYPE_CUSTOM,
});

native_enum!(
/// The role a source plays in the OBS pipeline.
///
/// Returned by [`Sourceable::get_type`] and surfaced through
/// [`SourceRef`]. See the [OBS reference][docs] for the
/// underlying semantics.
///
/// [docs]: https://obsproject.com/docs/reference-sources.html#c.obs_source_get_type
SourceType, obs_source_type {
    /// A standalone input that produces video and/or audio.
    Input => OBS_SOURCE_TYPE_INPUT,
    /// A scene composed of one or more sources.
    Scene => OBS_SOURCE_TYPE_SCENE,
    /// A filter that transforms another source's output.
    Filter => OBS_SOURCE_TYPE_FILTER,
    /// A transition between scenes.
    Transition => OBS_SOURCE_TYPE_TRANSITION,
});

#[deprecated = "use `SourceRef` instead"]
pub type SourceContext = SourceRef;

/// A reference-counted handle to a live OBS source instance.
///
/// `SourceRef` is the safe Rust counterpart to libobs's `obs_source_t`.
/// Cloning increments the underlying reference count; dropping releases it.
/// The handle exposes inspection of the source's identity and dimensions,
/// media-controllable hooks, filter-chain traversal, and the conversions
/// to push-style handles documented in the [`push`] module.
///
/// See the [OBS reference][docs] for the underlying C API.
///
/// [docs]: https://obsproject.com/docs/reference-sources.html#c.obs_source_t
pub struct SourceRef {
    inner: *mut obs_source_t,
}

impl std::fmt::Debug for SourceRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceRef")
            .field("id", &self.id())
            .field("name", &self.name())
            .field("source_id", &self.source_id())
            .field("width", &self.width())
            .field("height", &self.height())
            .field("showing", &self.showing())
            .field("active", &self.active())
            .field("enabled", &self.enabled())
            .finish()
    }
}

impl_ptr_wrapper!(
    @ptr: inner,
    SourceRef,
    obs_source_t,
    obs_source_get_ref,
    obs_source_release
);

use obs_sys_rs::{
    obs_source_get_weak_source, obs_weak_source_addref, obs_weak_source_get_source,
    obs_weak_source_release, obs_weak_source_t,
};
impl_weak_ref!(
    WeakSourceRef,
    SourceRef,
    obs_weak_source_t,
    obs_source_get_weak_source,
    obs_weak_source_get_source,
    obs_weak_source_addref,
    obs_weak_source_release
);

impl SourceRef {
    /// Creates a new public source of the registered type `id`
    /// (`obs_source_create`).
    ///
    /// `settings` are copied into the new source's settings. A public
    /// source is reachable by name and UUID until it is removed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_create` fails and returns null.
    pub fn create(id: &CStr, name: &CStr, settings: Option<&DataObj<'_>>) -> Result<Self> {
        // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
        let settings = settings.map_or(std::ptr::null_mut(), |data| unsafe { data.as_ptr_mut() });
        // SAFETY: the C strings outlive the call and `settings` is null or borrowed from
        // a `DataObj` that outlives it; libobs takes its own reference.
        let raw = unsafe {
            obs_source_create(id.as_ptr(), name.as_ptr(), settings, std::ptr::null_mut())
        };
        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(raw) }.ok_or(Error::NulPointer("obs_source_create"))
    }

    /// Creates a private source (`obs_source_create_private`): not listed in
    /// the UI, not saved with the scene collection, and not found by name.
    /// Use it for children a source renders itself.
    ///
    /// # Errors
    ///
    /// [`Error::NulPointer`] if libobs cannot create a source of type `id`.
    pub fn create_private(id: &CStr, name: &CStr, settings: Option<&DataObj<'_>>) -> Result<Self> {
        // SAFETY: the borrowed `DataObj` outlives the call that receives the pointer.
        let settings = settings.map_or(std::ptr::null_mut(), |data| unsafe { data.as_ptr_mut() });
        // SAFETY: the C strings outlive the call and `settings` is null or borrowed from
        // a `DataObj` that outlives it; libobs takes its own reference.
        let raw = unsafe { obs_source_create_private(id.as_ptr(), name.as_ptr(), settings) };
        // SAFETY: libobs returns null or a new reference, which the wrapper takes over.
        unsafe { Self::from_raw_unchecked(raw) }
            .ok_or(Error::NulPointer("obs_source_create_private"))
    }

    /// Looks up a public source by UUID (`obs_get_source_by_uuid`).
    #[must_use]
    pub fn by_uuid(uuid: &CStr) -> Option<Self> {
        // SAFETY: the C string outlives the call; libobs returns null or a new reference.
        unsafe { Self::from_raw_unchecked(obs_get_source_by_uuid(uuid.as_ptr())) }
    }

    /// Looks up a public source by name (`obs_get_source_by_name`).
    #[must_use]
    pub fn by_name(name: &CStr) -> Option<Self> {
        // SAFETY: the C string outlives the call; libobs returns null or a new reference.
        unsafe { Self::from_raw_unchecked(obs_get_source_by_name(name.as_ptr())) }
    }

    /// Returns the registered identifier of every input source type, in
    /// registration order (`obs_enum_input_types`).
    #[must_use]
    pub fn input_types() -> Vec<CString> {
        let mut types = Vec::new();
        let mut id = std::ptr::null();
        for idx in 0.. {
            // SAFETY: `id` is a local out-pointer; libobs bounds-checks `idx` and returns false
            // past the end.
            if !unsafe { obs_enum_input_types(idx, &raw mut id) } {
                break;
            }
            // SAFETY: libobs returned true, so `id` is a registered type id; it is copied.
            types.extend(unsafe { cstring_from_ptr(id) });
        }
        types
    }

    /// Returns the source's UUID, stable across sessions once saved.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_get_uuid` returns null.
    pub fn uuid(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_source_get_uuid(self.inner)) }
            .ok_or(Error::NulPointer("obs_source_get_uuid"))
    }

    /// Returns a new reference to the source's live settings
    /// (`obs_source_get_settings`).
    ///
    /// Writes to the returned object change the source's stored settings
    /// without notifying it; use
    /// [`update_source_settings`](Self::update_source_settings) to apply
    /// changes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_get_settings` fails and returns null.
    pub fn settings(&self) -> Result<DataObj<'static>> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the getter adds a reference (`obs_data_addref`) that the wrapper takes over.
        unsafe { DataObj::from_raw_unchecked(obs_source_get_settings(self.inner)) }
            .ok_or(Error::NulPointer("obs_source_get_settings"))
    }

    /// Returns a new reference to the source's private settings
    /// (`obs_source_get_private_settings`).
    ///
    /// Private settings are saved with the source but never shown to the
    /// user or passed to the source's callbacks, so plugins can use them to
    /// tag sources they manage. Writes apply directly.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_get_private_settings` fails and returns null.
    pub fn private_settings(&self) -> Result<DataObj<'static>> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the getter adds a reference (`obs_data_addref`) that the wrapper takes over.
        unsafe { DataObj::from_raw_unchecked(obs_source_get_private_settings(self.inner)) }
            .ok_or(Error::NulPointer("obs_source_get_private_settings"))
    }

    /// Returns whether this source is a scene group.
    #[must_use]
    pub fn is_group(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_is_group(self.inner) }
    }

    /// Invokes `func` with the next source down the filter chain.
    ///
    /// Has no effect unless this source is a filter; sources of any other
    /// kind are silently ignored.
    pub fn do_with_target<F: FnOnce(&mut SourceRef)>(&mut self, func: F) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // for a filter, `obs_filter_get_target` returns null or the live parent
        // source, which `from_raw` takes its own reference to.
        unsafe {
            if let Ok(SourceType::Filter) = SourceType::from_raw(obs_source_get_type(self.inner)) {
                // doc says "Does not increment the reference."
                let target = obs_filter_get_target(self.inner);
                if let Some(mut context) = SourceRef::from_raw(target) {
                    func(&mut context);
                }
            }
        }
    }

    /// Returns a process-stable identifier for this source.
    ///
    /// Derived from the underlying pointer; identical for any two
    /// [`SourceRef`]s pointing at the same OBS source.
    #[must_use]
    pub fn id(&self) -> usize {
        self.inner as usize
    }

    /// Returns the source's pre-scale width, in pixels.
    #[must_use]
    pub fn get_base_width(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_get_base_width(self.inner) }
    }

    /// Returns the source's pre-scale height, in pixels.
    #[must_use]
    pub fn get_base_height(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_get_base_height(self.inner) }
    }

    /// Returns whether the source is currently visible in any scene.
    #[must_use]
    pub fn showing(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_showing(self.inner) }
    }

    /// Returns whether the source is currently rendered to the program
    /// output.
    #[must_use]
    pub fn active(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_active(self.inner) }
    }

    /// Hides a public source from OBS's source lists and leaves it out of
    /// the saved scene collection (`obs_source_set_hidden`). It can still be
    /// found by name, e.g. by a projector.
    pub fn set_hidden(&mut self, hidden: bool) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_set_hidden(self.inner, hidden) }
    }

    /// Counts one more reason for this source to be active, as if it were
    /// on the program output (`obs_source_inc_active`). Pair every call with
    /// [`dec_active`](Self::dec_active).
    pub fn inc_active(&self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        unsafe { obs_source_inc_active(self.inner) }
    }

    /// Undoes one [`inc_active`](Self::inc_active) (`obs_source_dec_active`).
    pub fn dec_active(&self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to.
        unsafe { obs_source_dec_active(self.inner) }
    }

    /// Returns whether the source is enabled.
    #[must_use]
    pub fn enabled(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_enabled(self.inner) }
    }

    /// Enables or disables the source.
    pub fn set_enabled(&mut self, enabled: bool) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_set_enabled(self.inner, enabled) }
    }

    /// Returns the registered identifier of this source's type.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_get_id` returns null.
    pub fn source_id(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_source_get_id(self.inner)) }
            .ok_or(Error::NulPointer("obs_source_get_id"))
    }

    /// Returns the user-visible name of this source instance.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`] if `obs_source_get_name` returns null.
    pub fn name(&self) -> Result<CString> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // `cstring_from_ptr` copies the returned string (or maps null to None).
        unsafe { cstring_from_ptr(obs_source_get_name(self.inner)) }
            .ok_or(Error::NulPointer("obs_source_get_name"))
    }

    /// Renames the source instance.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulError`] if `name` contains an interior NUL byte;
    /// the source keeps its old name.
    pub fn set_name(&mut self, name: &str) -> Result<()> {
        let cstr = CString::new(name)?;
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values or C strings that outlive the call.
        unsafe {
            obs_source_set_name(self.inner, cstr.as_ptr());
        }
        Ok(())
    }

    /// Returns the source's render width, in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_get_width(self.inner) }
    }

    /// Returns the source's render height, in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_get_height(self.inner) }
    }

    /// Pauses or resumes media playback on this source.
    pub fn media_play_pause(&mut self, pause: bool) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_play_pause(self.inner, pause);
        }
    }

    /// Restarts media playback from the beginning.
    pub fn media_restart(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_restart(self.inner);
        }
    }

    /// Stops media playback.
    pub fn media_stop(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_stop(self.inner);
        }
    }

    /// Advances to the next item in a media playlist.
    pub fn media_next(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_next(self.inner);
        }
    }

    /// Returns to the previous item in a media playlist.
    pub fn media_previous(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_previous(self.inner);
        }
    }

    /// Returns the total duration of the current media, in milliseconds.
    #[must_use]
    pub fn media_duration(&self) -> i64 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_media_get_duration(self.inner) }
    }

    /// Returns the current playback position, in milliseconds.
    #[must_use]
    pub fn media_time(&self) -> i64 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_media_get_time(self.inner) }
    }

    /// Seeks to `ms` milliseconds into the current media.
    pub fn media_set_time(&mut self, ms: i64) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_source_media_set_time(self.inner, ms) }
    }

    /// Returns the current media playback state.
    ///
    /// # Errors
    ///
    /// Returns [`Error::EnumOutOfRange`] if libobs reports a state this
    /// crate does not know (for example one added by a newer OBS).
    pub fn media_state(&self) -> Result<MediaState> {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        let ret = unsafe { obs_source_media_get_state(self.inner) };
        Ok(MediaState::from_raw(ret)?)
    }

    /// Notifies OBS that media playback has started.
    pub fn media_started(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_started(self.inner);
        }
    }

    /// Notifies OBS that media playback has ended.
    pub fn media_ended(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_media_ended(self.inner);
        }
    }

    /// Skips this video filter for the current frame, passing through the
    /// upstream source's video unchanged.
    pub fn skip_video_filter(&mut self) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            obs_source_skip_video_filter(self.inner);
        }
    }

    /// Drives the filter render path with the given effect.
    ///
    /// The provided closure runs inside an active graphics context wrapped
    /// by `obs_source_process_filter_begin` / `_end`. Has no effect unless
    /// this source is a filter.
    ///
    /// See the [OBS reference][docs] for the underlying semantics.
    ///
    /// [docs]: https://obsproject.com/docs/reference-sources.html#c.obs_source_process_filter_begin
    pub fn process_filter<F: FnOnce(&mut GraphicsEffectContext, &mut GraphicsEffect)>(
        &mut self,
        _render: &mut VideoRenderContext,
        effect: &mut GraphicsEffect,
        (cx, cy): (u32, u32),
        format: GraphicsColorFormat,
        direct: GraphicsAllowDirectRendering,
        func: F,
    ) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            if let Ok(SourceType::Filter) = SourceType::from_raw(obs_source_get_type(self.inner))
                && obs_source_process_filter_begin(self.inner, format.as_raw(), direct.as_raw())
            {
                let mut context = GraphicsEffectContext::new();
                func(&mut context, effect);
                obs_source_process_filter_end(self.inner, effect.as_ptr(), cx, cy);
            }
        }
    }

    /// Like [`process_filter`](Self::process_filter), but selects a named
    /// technique on the effect.
    #[allow(clippy::too_many_arguments)]
    pub fn process_filter_tech<F: FnOnce(&mut GraphicsEffectContext, &mut GraphicsEffect)>(
        &mut self,
        _render: &mut VideoRenderContext,
        effect: &mut GraphicsEffect,
        (cx, cy): (u32, u32),
        format: GraphicsColorFormat,
        direct: GraphicsAllowDirectRendering,
        technique: &CStr,
        func: F,
    ) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe {
            if let Ok(SourceType::Filter) = SourceType::from_raw(obs_source_get_type(self.inner))
                && obs_source_process_filter_begin(self.inner, format.as_raw(), direct.as_raw())
            {
                let mut context = GraphicsEffectContext::new();
                func(&mut context, effect);
                obs_source_process_filter_tech_end(
                    self.inner,
                    effect.as_ptr(),
                    cx,
                    cy,
                    technique.as_ptr(),
                );
            }
        }
    }

    /// Applies updated settings to this source.
    pub fn update_source_settings(&mut self, settings: &mut DataObj) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values or C strings that outlive the call.
        unsafe {
            obs_source_update(self.inner, settings.as_ptr_mut());
        }
    }
}

/// The callback libobs passes to `enum_active_sources`/`enum_all_sources`.
#[derive(Debug)]
pub(crate) struct EnumProc {
    pub(crate) parent: *mut obs_source_t,
    pub(crate) callback: obs_sys_rs::obs_source_enum_proc_t,
    pub(crate) param: *mut std::ffi::c_void,
}

impl EnumProc {
    fn report(&self, child: &SourceRef) {
        // SAFETY: the wrapper keeps `child` alive for the call.
        self.report_raw(unsafe { child.as_ptr().cast_mut() });
    }

    fn report_raw(&self, child: *mut obs_source_t) {
        if let Some(callback) = self.callback {
            // SAFETY: `callback`, `parent` and `param` are what libobs passed to the
            // enum callback that created this context, which is still running.
            unsafe { callback(self.parent, child, self.param) }
        }
    }
}

#[cfg(test)]
mod enum_tests {
    use super::*;

    unsafe extern "C" fn record(
        parent: *mut obs_source_t,
        child: *mut obs_source_t,
        param: *mut std::ffi::c_void,
    ) {
        // SAFETY: the test passes a `Vec<(usize, usize)>` as `param`.
        let seen = unsafe { &mut *param.cast::<Vec<(usize, usize)>>() };
        seen.push((parent as usize, child as usize));
    }

    #[test]
    fn reports_parent_and_child_to_the_libobs_callback() {
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let proc_ = EnumProc {
            parent: 0x10 as *mut obs_source_t,
            callback: Some(record),
            param: (&raw mut seen).cast(),
        };
        proc_.report_raw(0x20 as *mut obs_source_t);
        proc_.report_raw(0x30 as *mut obs_source_t);
        assert_eq!(seen, [(0x10, 0x20), (0x10, 0x30)]);
    }

    #[test]
    fn missing_callback_is_a_no_op() {
        let proc_ = EnumProc {
            parent: std::ptr::null_mut(),
            callback: None,
            param: std::ptr::null_mut(),
        };
        proc_.report_raw(std::ptr::null_mut());
    }
}

/// Passed to [`EnumActiveSource::enum_active_sources`]: report each child
/// that is active while this source is.
///
/// libobs uses the answer to activate, show and render children along with
/// their parent (audio included), so a source that renders a child must
/// report it.
///
/// [`EnumActiveSource::enum_active_sources`]: traits::EnumActiveSource::enum_active_sources
#[derive(Debug)]
pub struct EnumActiveContext(pub(crate) EnumProc);

impl EnumActiveContext {
    /// Reports `child` to libobs.
    pub fn enumerate(&self, child: &SourceRef) {
        self.0.report(child);
    }
}

/// Passed to [`EnumAllSource::enum_all_sources`]: report every child,
/// active or not.
///
/// [`EnumAllSource::enum_all_sources`]: traits::EnumAllSource::enum_all_sources
#[derive(Debug)]
pub struct EnumAllContext(pub(crate) EnumProc);

impl EnumAllContext {
    /// Reports `child` to libobs.
    pub fn enumerate(&self, child: &SourceRef) {
        self.0.report(child);
    }
}

/// A fully-configured source registration, ready to be handed to OBS.
///
/// Produced by [`SourceInfoBuilder::build`] and consumed by
/// [`LoadContext::register_source`], which keeps the underlying allocation
/// alive until the module is unloaded.
///
/// [`LoadContext::register_source`]: crate::module::LoadContext::register_source
pub struct SourceInfo {
    info: Box<obs_source_info>,
}

impl SourceInfo {
    /// Consumes the wrapper and returns the raw `obs_source_info` pointer.
    ///
    /// Ownership of the heap allocation is transferred to the caller; in
    /// normal use this is performed by
    /// [`LoadContext`](crate::module::LoadContext) at module unload.
    #[must_use]
    pub fn into_raw(self) -> *mut obs_source_info {
        Box::into_raw(self.info)
    }

    /// Sets the icon shown in the OBS source-picker UI.
    pub fn set_icon(&mut self, icon: Icon) {
        self.info.icon_type = icon.into();
    }
}

impl AsRef<obs_source_info> for SourceInfo {
    fn as_ref(&self) -> &obs_source_info {
        self.info.as_ref()
    }
}

impl AsMut<obs_source_info> for SourceInfo {
    fn as_mut(&mut self) -> &mut obs_source_info {
        self.info.as_mut()
    }
}

/// Builder that wires up the OBS callbacks for a custom source.
///
/// Obtain a builder from
/// [`LoadContext::create_source_builder`](crate::module::LoadContext::create_source_builder)
/// and call the matching `enable_*` method for each optional trait you
/// implemented on `D`. Each `enable_*` method is bounded on the
/// corresponding trait, so the compiler will refuse to enable a callback
/// the source cannot service. Finalize with [`build`](Self::build).
///
/// # Examples
///
/// ```ignore
/// let source = load_context
///     .create_source_builder::<FocusFilter>()
///     .enable_get_name()
///     .enable_video_render()
///     .build();
/// ```
pub struct SourceInfoBuilder<D: Sourceable> {
    __data: PhantomData<D>,
    info: obs_source_info,
}

impl<D: Sourceable> SourceInfoBuilder<D> {
    pub(crate) fn new() -> Self {
        Self {
            __data: PhantomData,
            info: obs_source_info {
                id: D::get_id().as_ptr(),
                type_: D::get_type().as_raw(),
                create: Some(ffi::create::<D>),
                destroy: Some(ffi::destroy::<D>),
                type_data: std::ptr::null_mut(),
                ..Default::default()
            },
        }
    }

    /// Finalizes the builder into a [`SourceInfo`] suitable for
    /// [`LoadContext::register_source`].
    ///
    /// `output_flags` is computed automatically from the callbacks that
    /// have been enabled (e.g. enabling
    /// [`enable_video_render`](Self::enable_video_render) sets
    /// `OBS_SOURCE_VIDEO`).
    ///
    /// [`LoadContext::register_source`]: crate::module::LoadContext::register_source
    #[must_use]
    pub fn build(mut self) -> SourceInfo {
        if self.info.video_render.is_some() {
            self.info.output_flags |= OBS_SOURCE_VIDEO;
        }

        // libobs only calls `audio_render` for composite sources, and refuses
        // to register a composite source that also sets `OBS_SOURCE_AUDIO`
        // ("Composite sources cannot be audio sources").
        if self.info.audio_render.is_some() {
            self.info.output_flags |= OBS_SOURCE_COMPOSITE;
        } else if self.info.filter_audio.is_some() {
            self.info.output_flags |= OBS_SOURCE_AUDIO;
        }

        if self.info.media_get_state.is_some() || self.info.media_play_pause.is_some() {
            self.info.output_flags |= OBS_SOURCE_CONTROLLABLE_MEDIA;
        }

        if self.info.mouse_click.is_some()
            || self.info.mouse_move.is_some()
            || self.info.mouse_wheel.is_some()
            || self.info.focus.is_some()
            || self.info.key_click.is_some()
        {
            self.info.output_flags |= OBS_SOURCE_INTERACTION;
        }

        SourceInfo {
            info: Box::new(self.info),
        }
    }

    /// Sets the icon shown in the OBS source-picker UI.
    #[must_use]
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.info.icon_type = icon.into();
        self
    }

    /// Mark this source as an asynchronous video input (sets
    /// `OBS_SOURCE_ASYNC_VIDEO`). Required to use
    /// [`SourceRef::as_async_video`] and push frames via
    /// [`AsyncVideoSource::output_video`]. Async sources must NOT also
    /// implement `VideoRenderSource`.
    #[must_use]
    pub fn enable_async_video(mut self) -> Self {
        self.info.output_flags |= OBS_SOURCE_ASYNC_VIDEO;
        self
    }

    /// Draw without the default effect (sets `OBS_SOURCE_CUSTOM_DRAW`):
    /// `video_render` runs outside any effect pass, which a source needs
    /// when it renders other sources itself (see
    /// [`VideoRenderContext::render_source`](context::VideoRenderContext::render_source)).
    #[must_use]
    pub fn enable_custom_draw(mut self) -> Self {
        self.info.output_flags |= OBS_SOURCE_CUSTOM_DRAW;
        self
    }

    /// Declare that `video_render` handles sRGB correctly (sets
    /// `OBS_SOURCE_SRGB`), as OBS's own scenes do.
    #[must_use]
    pub fn enable_srgb(mut self) -> Self {
        self.info.output_flags |= OBS_SOURCE_SRGB;
        self
    }

    /// Mark this source as an audio input (sets `OBS_SOURCE_AUDIO`). Required
    /// to use [`SourceRef::as_async_audio`] and push samples via
    /// [`AsyncAudioSource::output_audio`].
    #[must_use]
    pub fn enable_async_audio(mut self) -> Self {
        self.info.output_flags |= OBS_SOURCE_AUDIO;
        self
    }
}

macro_rules! impl_source_builder {
    ($($f:ident => $t:ident)*) => ($(
        item! {
            impl<D: Sourceable + [<$t>]> SourceInfoBuilder<D> {
                #[must_use]
                pub fn [<enable_$f>](mut self) -> Self {
                    self.info.[<$f>] = Some(ffi::[<$f>]::<D>);
                    self
                }
            }
        }
    )*)
}

impl_source_builder! {
    get_name => GetNameSource
    get_width => GetWidthSource
    get_height => GetHeightSource
    activate => ActivateSource
    deactivate => DeactivateSource
    show => ShowSource
    hide => HideSource
    update => UpdateSource
    video_render => VideoRenderSource
    audio_render => AudioRenderSource
    get_properties => GetPropertiesSource
    enum_active_sources => EnumActiveSource
    enum_all_sources => EnumAllSource
    transition_start => TransitionStartSource
    transition_stop => TransitionStopSource
    video_tick => VideoTickSource
    filter_audio => FilterAudioSource
    filter_video => FilterVideoSource
    get_defaults => GetDefaultsSource
    media_play_pause => MediaPlayPauseSource
    media_restart => MediaRestartSource
    media_stop => MediaStopSource
    media_next => MediaNextSource
    media_previous => MediaPreviousSource
    media_get_duration => MediaGetDurationSource
    media_get_time => MediaGetTimeSource
    media_set_time => MediaSetTimeSource
    media_get_state => MediaGetStateSource
    mouse_wheel => MouseWheelSource
    mouse_click => MouseClickSource
    mouse_move => MouseMoveSource
    key_click => KeyClickSource
    focus => FocusSource
}

#[cfg(test)]
mod flag_tests {
    use super::context::{AudioRenderContext, CreatableSourceContext};
    use super::traits::{AudioRenderSource, CreateError, Sourceable};
    use super::*;

    struct Composite;

    impl Sourceable for Composite {
        fn get_id() -> &'static CStr {
            c"flag_test_composite"
        }

        fn get_type() -> SourceType {
            SourceType::Input
        }

        fn create(
            _context: &mut CreatableSourceContext<Self>,
            _source: SourceRef,
        ) -> Result<Self, CreateError> {
            Ok(Self)
        }
    }

    impl AudioRenderSource for Composite {
        fn audio_render(&mut self, _audio: &mut AudioRenderContext) {}
    }

    /// Regression: libobs refuses to register a composite source that also
    /// sets `OBS_SOURCE_AUDIO`.
    #[test]
    fn audio_render_makes_a_composite_not_an_audio_source() {
        let info = SourceInfoBuilder::<Composite>::new()
            .enable_audio_render()
            .build();
        let flags = info.info.output_flags;
        assert_ne!(flags & OBS_SOURCE_COMPOSITE, 0);
        assert_eq!(flags & OBS_SOURCE_AUDIO, 0);
    }
}
