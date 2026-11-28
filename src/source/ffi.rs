use super::context::{
    AudioRenderContext, CreatableSourceContext, GlobalContext, VideoRenderContext,
};
use super::{EnumActiveContext, EnumAllContext, EnumProc};
use super::{
    SourceRef,
    traits::{
        ActivateSource, AudioRenderSource, DeactivateSource, EnumActiveSource, EnumAllSource,
        FilterAudioSource, FilterVideoSource, FocusSource, GetDefaultsSource, GetHeightSource,
        GetNameSource, GetPropertiesSource, GetWidthSource, HideSource, KeyClickSource,
        MediaGetDurationSource, MediaGetStateSource, MediaGetTimeSource, MediaNextSource,
        MediaPlayPauseSource, MediaPreviousSource, MediaRestartSource, MediaSetTimeSource,
        MediaStopSource, MouseClickSource, MouseMoveSource, MouseWheelSource, ShowSource,
        Sourceable, TransitionStartSource, TransitionStopSource, UpdateSource, VideoRenderSource,
        VideoTickSource,
    },
};
use crate::media::{audio::AudioDataContext, video::VideoDataSourceContext};
use crate::{
    data::DataObj,
    hotkey::{Hotkey, HotkeyCallbacks},
    wrapper::PtrWrapper,
};
use paste::item;
use std::collections::HashMap;
use std::convert::TryFrom;
use std::ffi::c_void;
use std::mem::forget;
use std::os::raw::c_char;

use obs_sys_rs::{
    gs_effect_t, obs_audio_data, obs_button_type, obs_data_t, obs_hotkey_id,
    obs_hotkey_register_source, obs_hotkey_t, obs_key_event, obs_media_state, obs_mouse_event,
    obs_properties, obs_source_audio_mix, obs_source_enum_proc_t, obs_source_frame, obs_source_t,
    size_t,
};

/// The per-instance state behind the `data` pointer OBS passes to every
/// callback: `create` boxes it and returns `Box::into_raw`, `destroy` frees
/// it, and libobs passes that same pointer to all callbacks in between.
///
/// # Known soundness gap
///
/// libobs calls one source's callbacks from several threads (render/tick on
/// the graphics thread, audio filtering on the audio thread, properties,
/// updates and input on the UI thread, hotkeys on the hotkey thread), and
/// nothing here serialises them. The trampolines create `&`/`&mut`
/// references to the same `DataWrapper` from those threads, so overlapping
/// calls alias. Fixing this needs an API decision (`&self` callbacks with
/// interior mutability, or a lock that survives re-entrant callbacks).
struct DataWrapper<D> {
    data: D,
    /// The `obs_source_t` this instance belongs to, which the enum
    /// callbacks report as the parent of each child.
    source: *mut obs_source_t,
    #[allow(clippy::type_complexity)]
    hotkey_callbacks: HashMap<obs_hotkey_id, Box<dyn FnMut(&mut Hotkey, &mut D)>>,
}

impl<D> DataWrapper<D> {
    pub(crate) unsafe fn register_callbacks(
        &mut self,
        callbacks: HotkeyCallbacks<D>,
        source: *mut obs_source_t,
        data: *mut c_void,
    ) {
        for (name, description, func) in callbacks {
            // SAFETY: the caller passes the live source being created and its
            // `DataWrapper` as `data`; libobs copies the name strings.
            let id = unsafe {
                obs_hotkey_register_source(
                    source,
                    name.as_ptr(),
                    description.as_ptr(),
                    Some(hotkey_callback::<D>),
                    data,
                )
            };

            self.hotkey_callbacks.insert(id, func);
        }
    }
}

impl<D> DataWrapper<D> {
    fn new(data: D, source: *mut obs_source_t) -> Self {
        Self {
            data,
            source,
            hotkey_callbacks: HashMap::new(),
        }
    }
}

macro_rules! impl_simple_fn_mut {
    ($($name:ident => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn $name<D: $trait>(
                data: *mut std::os::raw::c_void,
            ) $(-> $ret)? {
                // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
                let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
                D::$name(&mut wrapper.data)
            }
        }
    )*)
}

macro_rules! impl_simple_fn_ref {
    ($($name:ident => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn $name<D: $trait>(
                data: *mut std::os::raw::c_void,
            ) $(-> $ret)? {
                // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
                let wrapper = unsafe { &*data.cast::<DataWrapper<D>>() };
                D::$name(&wrapper.data)
            }
        }
    )*)
}

pub unsafe extern "C" fn get_name<D: GetNameSource>(_type_data: *mut c_void) -> *const c_char {
    D::get_name().as_ptr()
}

impl_simple_fn_ref!(
    get_width => GetWidthSource -> u32
    get_height => GetHeightSource -> u32
);

impl_simple_fn_mut!(
    activate => ActivateSource
    deactivate => DeactivateSource
    show => ShowSource
    hide => HideSource
);

pub unsafe extern "C" fn create<D: Sourceable>(
    settings: *mut obs_data_t,
    source: *mut obs_source_t,
) -> *mut c_void {
    let mut global = GlobalContext;
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!(
            "obs handed null settings to source::create for `{}`; aborting create",
            D::get_id().to_string_lossy()
        );
        return std::ptr::null_mut();
    };
    // SAFETY: `settings` is forgotten on every path below, never released.
    let mut context = unsafe { CreatableSourceContext::from_raw(settings, &mut global) };
    // SAFETY: libobs passes null or the live source being created.
    let Some(source_context) = (unsafe { SourceRef::from_raw(source) }) else {
        log::error!(
            "obs handed null obs_source_t to source::create for `{}`; aborting create",
            D::get_id().to_string_lossy()
        );
        forget(context.settings);
        return std::ptr::null_mut();
    };

    let data = match D::create(&mut context, source_context) {
        Ok(data) => data,
        Err(e) => {
            log::error!(
                "source::create for `{}` failed: {}",
                D::get_id().to_string_lossy(),
                e
            );
            forget(context.settings);
            return std::ptr::null_mut();
        }
    };

    let wrapper = DataWrapper::new(data, source);
    forget(context.settings);
    let callbacks = context.hotkey_callbacks;

    let pointer = Box::into_raw(Box::new(wrapper));

    // SAFETY: `pointer` came from `Box::into_raw` and is non-null, and
    // `source` is the live source being created.
    unsafe { (*pointer).register_callbacks(callbacks, source, pointer.cast::<c_void>()) };

    pointer.cast::<c_void>()
}

pub unsafe extern "C" fn destroy<D>(data: *mut c_void) {
    // SAFETY: `data` is the `Box::into_raw` pointer `create` returned; libobs
    // calls `destroy` once, after the last callback.
    let wrapper: Box<DataWrapper<D>> = unsafe { Box::from_raw(data.cast::<DataWrapper<D>>()) };
    drop(wrapper);
}

pub unsafe extern "C" fn update<D: UpdateSource>(data: *mut c_void, settings: *mut obs_data_t) {
    let mut global = GlobalContext;
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let data: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(mut settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!("obs handed null settings to source::update; skipping");
        return;
    };
    D::update(&mut data.data, &mut settings, &mut global);
    forget(settings);
}

pub unsafe extern "C" fn video_render<D: VideoRenderSource>(
    data: *mut std::os::raw::c_void,
    _effect: *mut gs_effect_t,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    let mut global = GlobalContext;
    let mut render = VideoRenderContext::new();
    D::video_render(&mut wrapper.data, &mut global, &mut render);
}

pub unsafe extern "C" fn audio_render<D: AudioRenderSource>(
    data: *mut std::os::raw::c_void,
    ts_out: *mut u64,
    audio_output: *mut obs_source_audio_mix,
    mixers: u32,
    channels: size_t,
    _sample_rate: size_t,
) -> bool {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    // SAFETY: these are this callback's live arguments, valid until it returns.
    let mut audio = unsafe { AudioRenderContext::new(ts_out, audio_output, mixers, channels) };
    D::audio_render(&mut wrapper.data, &mut audio);
    // `false` (nothing written) makes libobs mark the source's audio as
    // pending instead of reading an unset timestamp.
    audio.produced()
}

pub unsafe extern "C" fn get_properties<D: GetPropertiesSource>(
    data: *mut std::os::raw::c_void,
) -> *mut obs_properties {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &DataWrapper<D> = unsafe { &*data.cast::<DataWrapper<D>>() };
    let properties = D::get_properties(&wrapper.data);
    properties.into_raw()
}

pub unsafe extern "C" fn enum_active_sources<D: EnumActiveSource>(
    data: *mut std::os::raw::c_void,
    enum_callback: obs_source_enum_proc_t,
    param: *mut std::os::raw::c_void,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    let context = EnumActiveContext(EnumProc {
        parent: wrapper.source,
        callback: enum_callback,
        param,
    });
    D::enum_active_sources(&mut wrapper.data, &context);
}

pub unsafe extern "C" fn enum_all_sources<D: EnumAllSource>(
    data: *mut std::os::raw::c_void,
    enum_callback: obs_source_enum_proc_t,
    param: *mut std::os::raw::c_void,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    let context = EnumAllContext(EnumProc {
        parent: wrapper.source,
        callback: enum_callback,
        param,
    });
    D::enum_all_sources(&mut wrapper.data, &context);
}

impl_simple_fn_mut!(
    transition_start => TransitionStartSource
    transition_stop => TransitionStopSource
);

pub unsafe extern "C" fn video_tick<D: VideoTickSource>(
    data: *mut std::os::raw::c_void,
    seconds: f32,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::video_tick(&mut wrapper.data, seconds);
}

pub unsafe extern "C" fn filter_audio<D: FilterAudioSource>(
    data: *mut std::os::raw::c_void,
    audio: *mut obs_audio_data,
) -> *mut obs_audio_data {
    // SAFETY: libobs passes the audio buffer it is filtering, valid and
    // exclusively ours for the duration of the call.
    let mut context = unsafe { AudioDataContext::from_raw(audio) };
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::filter_audio(&mut wrapper.data, &mut context);
    audio
}

pub unsafe extern "C" fn filter_video<D: FilterVideoSource>(
    data: *mut std::os::raw::c_void,
    video: *mut obs_source_frame,
) -> *mut obs_source_frame {
    // SAFETY: libobs passes the frame it is filtering, valid and exclusively
    // ours for the duration of the call.
    let mut context = unsafe { VideoDataSourceContext::from_raw(video) };
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::filter_video(&mut wrapper.data, &mut context);
    video
}

pub unsafe extern "C" fn media_play_pause<D: MediaPlayPauseSource>(
    data: *mut std::os::raw::c_void,
    pause: bool,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::play_pause(&mut wrapper.data, pause);
}

pub unsafe extern "C" fn media_get_state<D: MediaGetStateSource>(
    data: *mut std::os::raw::c_void,
) -> obs_media_state {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &*data.cast::<DataWrapper<D>>() };
    D::get_state(&wrapper.data).as_raw()
}

pub unsafe extern "C" fn media_set_time<D: MediaSetTimeSource>(
    data: *mut std::os::raw::c_void,
    milliseconds: i64,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::set_time(&mut wrapper.data, milliseconds);
}

macro_rules! impl_media_mut {
    ($($name:ident => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn [<media_$name>]<D: $trait>(
                data: *mut std::os::raw::c_void,
            ) $(-> $ret)? {
                // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
                let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
                D::$name(&mut wrapper.data)
            }
        }
    )*)
}

macro_rules! impl_media_ref {
    ($($name:ident => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn [<media_$name>]<D: $trait>(
                data: *mut std::os::raw::c_void,
            ) $(-> $ret)? {
                // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
                let wrapper = unsafe { &*data.cast::<DataWrapper<D>>() };
                D::$name(&wrapper.data)
            }
        }
    )*)
}

impl_media_mut!(
    stop => MediaStopSource
    restart => MediaRestartSource
    next => MediaNextSource
    previous => MediaPreviousSource
);

impl_media_ref!(
    get_duration => MediaGetDurationSource -> i64
    get_time => MediaGetTimeSource -> i64
);

pub unsafe extern "C" fn get_defaults<D: GetDefaultsSource>(settings: *mut obs_data_t) {
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(mut settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!("obs handed null settings to source::get_defaults; skipping");
        return;
    };
    D::get_defaults(&mut settings);
    forget(settings);
}

pub unsafe extern "C" fn hotkey_callback<D>(
    data: *mut c_void,
    id: obs_hotkey_id,
    hotkey: *mut obs_hotkey_t,
    pressed: bool,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper: &mut DataWrapper<D> = unsafe { &mut *data.cast::<DataWrapper<D>>() };

    let data = &mut wrapper.data;
    let hotkey_callbacks = &mut wrapper.hotkey_callbacks;
    // SAFETY: libobs passes the live hotkey that fired.
    let mut key = unsafe { Hotkey::from_raw(hotkey, pressed) };

    if let Some(callback) = hotkey_callbacks.get_mut(&id) {
        callback(&mut key, data);
    }
}

pub unsafe extern "C" fn mouse_click<D: MouseClickSource>(
    data: *mut std::os::raw::c_void,
    event: *const obs_mouse_event,
    type_: i32,
    mouse_up: bool,
    click_count: u32,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    let Some(button) = obs_button_type::try_from(type_)
        .ok()
        .and_then(|raw| super::MouseButton::try_from(raw).ok())
    else {
        log::warn!("obs sent unknown mouse button type {type_}; dropping click");
        return;
    };
    let click_count = u8::try_from(click_count).unwrap_or(u8::MAX);
    // SAFETY: libobs passes a pointer to an event that is valid for the call.
    D::mouse_click(
        &mut wrapper.data,
        unsafe { *event },
        button,
        !mouse_up,
        click_count,
    );
}

pub unsafe extern "C" fn mouse_move<D: MouseMoveSource>(
    data: *mut std::os::raw::c_void,
    event: *const obs_mouse_event,
    mouse_leave: bool,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    // SAFETY: libobs passes a pointer to an event that is valid for the call.
    D::mouse_move(&mut wrapper.data, unsafe { *event }, mouse_leave);
}

pub unsafe extern "C" fn mouse_wheel<D: MouseWheelSource>(
    data: *mut std::os::raw::c_void,
    event: *const obs_mouse_event,
    xdelta: i32,
    ydelta: i32,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    // SAFETY: libobs passes a pointer to an event that is valid for the call.
    D::mouse_wheel(&mut wrapper.data, unsafe { *event }, xdelta, ydelta);
}

pub unsafe extern "C" fn key_click<D: KeyClickSource>(
    data: *mut std::os::raw::c_void,
    event: *const obs_key_event,
    key_up: bool,
) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    // SAFETY: libobs passes a pointer to an event that is valid for the call.
    D::key_click(&mut wrapper.data, unsafe { *event }, !key_up);
}

pub unsafe extern "C" fn focus<D: FocusSource>(data: *mut std::os::raw::c_void, focus: bool) {
    // SAFETY: `data` is the live `DataWrapper` `create` returned (see `DataWrapper`).
    let wrapper = unsafe { &mut *data.cast::<DataWrapper<D>>() };
    D::focus(&mut wrapper.data, focus);
}
