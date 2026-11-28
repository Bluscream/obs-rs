use super::{
    CreatableOutputContext, OutputRef,
    traits::{
        EncodedPacketOutput, GetCongestionOutput, GetConnectTimeMsOutput, GetDefaultsOutput,
        GetDroppedFramesOutput, GetNameOutput, GetPropertiesOutput, GetTotalBytesOutput,
        Outputable, RawAudio2Output, RawAudioOutput, RawVideoOutput, UpdateOutput,
    },
};
use crate::hotkey::{Hotkey, HotkeyCallbacks};
use crate::{data::DataObj, wrapper::PtrWrapper};
use obs_sys_rs::{
    audio_data, encoder_packet, obs_hotkey_id, obs_hotkey_register_output, obs_hotkey_t,
    obs_properties, size_t, video_data,
};
use paste::item;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::forget;
use std::os::raw::{c_char, c_int};

use obs_sys_rs::{obs_data_t, obs_output_t};

/// The per-instance state behind OBS's `data` pointer: `create` boxes it,
/// `destroy` frees it, libobs passes it to every callback in between.
///
/// The concurrency caveat on the source `DataWrapper` applies here too:
/// libobs calls output callbacks from the UI, encoder and output threads
/// without serialising them, so overlapping calls alias.
struct DataWrapper<D> {
    data: D,
    #[allow(clippy::type_complexity)]
    hotkey_callbacks: HashMap<obs_hotkey_id, Box<dyn FnMut(&mut Hotkey, &mut D)>>,
}

impl<D> DataWrapper<D> {
    pub(crate) unsafe fn register_callbacks(
        &mut self,
        callbacks: HotkeyCallbacks<D>,
        output: *mut obs_output_t,
        data: *mut c_void,
    ) {
        for (name, description, func) in callbacks {
            // SAFETY: the caller passes the live output being created and its
            // `DataWrapper` as `data`; libobs copies the name strings.
            let id = unsafe {
                obs_hotkey_register_output(
                    output,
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

impl<D> From<D> for DataWrapper<D> {
    fn from(data: D) -> Self {
        DataWrapper {
            data,
            hotkey_callbacks: HashMap::new(),
        }
    }
}

pub unsafe extern "C" fn create<D: Outputable>(
    settings: *mut obs_data_t,
    output: *mut obs_output_t,
) -> *mut c_void {
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!(
            "obs handed null settings to output::create for `{}`; aborting create",
            D::get_id().to_string_lossy()
        );
        return std::ptr::null_mut();
    };
    let mut context = CreatableOutputContext::from_raw(settings);
    // SAFETY: libobs passes null or the live output being created.
    let Some(output_context) = (unsafe { OutputRef::from_raw(output) }) else {
        log::error!(
            "obs handed null obs_output_t to output::create for `{}`; aborting create",
            D::get_id().to_string_lossy()
        );
        forget(context.settings);
        return std::ptr::null_mut();
    };

    let data = match D::create(&mut context, output_context) {
        Ok(data) => data,
        Err(e) => {
            log::error!(
                "output::create for `{}` failed: {}",
                D::get_id().to_string_lossy(),
                e
            );
            forget(context.settings);
            return std::ptr::null_mut();
        }
    };
    let wrapper = Box::new(DataWrapper::from(data));
    forget(context.settings);
    let callbacks = context.hotkey_callbacks;

    let pointer = Box::into_raw(wrapper);

    // SAFETY: `pointer` came from `Box::into_raw` and is non-null, and
    // `output` is the live output being created.
    unsafe { (*pointer).register_callbacks(callbacks, output, pointer.cast::<c_void>()) };

    pointer.cast::<c_void>()
}

pub unsafe extern "C" fn destroy<D>(data: *mut c_void) {
    // SAFETY: `data` is the `Box::into_raw` pointer `create` returned; libobs
    // calls `destroy` once, after the last callback.
    let wrapper: Box<DataWrapper<D>> = unsafe { Box::from_raw(data.cast::<DataWrapper<D>>()) };
    drop(wrapper);
}

macro_rules! impl_simple_fn_mut {
    ($($name:ident$(($($params_name:tt:$params_ty:ty),*))? => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn $name<D: $trait>(
                data: *mut ::std::os::raw::c_void,
                $($($params_name:$params_ty),*)?
            ) $(-> $ret)? {
                // SAFETY: `data` is null (create failed; libobs still calls update and
                // get_properties) or the live `DataWrapper` `create` returned.
                let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
                    return Default::default();
                };
                D::$name(&mut wrapper.data $(,$($params_name),*)?)
            }
        }
    )*)
}

macro_rules! impl_simple_fn_ref {
    ($($name:ident$(($($params_name:tt:$params_ty:ty),*))? => $trait:ident $(-> $ret:ty)?)*) => ($(
        item! {
            pub unsafe extern "C" fn $name<D: $trait>(
                data: *mut ::std::os::raw::c_void,
                $($($params_name:$params_ty),*)?
            ) $(-> $ret)? {
                // SAFETY: `data` is null (create failed; libobs still calls update and
                // get_properties) or the live `DataWrapper` `create` returned.
                let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_ref() }) else {
                    return Default::default();
                };
                D::$name(&wrapper.data $(,$($params_name),*)?)
            }
        }
    )*)
}

pub unsafe extern "C" fn get_name<D: GetNameOutput>(_type_data: *mut c_void) -> *const c_char {
    D::get_name().as_ptr()
}

impl_simple_fn_mut! {
    start => Outputable -> bool
    stop(ts: u64) => Outputable
}

pub unsafe extern "C" fn raw_video<D: RawVideoOutput>(data: *mut c_void, frame: *mut video_data) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };
    // SAFETY: libobs passes the raw frame it is delivering, valid for the call.
    let mut ctx = unsafe { crate::media::video::VideoDataOutputContext::from_raw(frame) };
    D::raw_video(&mut wrapper.data, &mut ctx);
}

pub unsafe extern "C" fn raw_audio<D: RawAudioOutput>(data: *mut c_void, frame: *mut audio_data) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };
    // SAFETY: libobs passes the raw audio it is delivering, valid for the call.
    let mut ctx = unsafe { crate::media::audio::AudioDataOutputContext::from_raw(frame) };
    D::raw_audio(&mut wrapper.data, &mut ctx);
}

pub unsafe extern "C" fn raw_audio2<D: RawAudio2Output>(
    data: *mut c_void,
    idx: size_t,
    frame: *mut audio_data,
) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };
    // SAFETY: libobs passes the raw audio it is delivering, valid for the call.
    let mut ctx = unsafe { crate::media::audio::AudioDataOutputContext::from_raw(frame) };
    D::raw_audio2(&mut wrapper.data, idx, &mut ctx);
}

pub unsafe extern "C" fn encoded_packet<D: EncodedPacketOutput>(
    data: *mut c_void,
    packet: *mut encoder_packet,
) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };
    // SAFETY: libobs passes a non-null packet that is valid for the call; the
    // view borrows it no longer than that.
    let view = unsafe { crate::encoder::context::EncodedPacketView::from_raw(&*packet) };
    D::encoded_packet(&mut wrapper.data, &view);
}

pub unsafe extern "C" fn update<D: UpdateOutput>(data: *mut c_void, settings: *mut obs_data_t) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(data) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(mut settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!("obs handed null settings to output::update; skipping");
        return;
    };
    D::update(&mut data.data, &mut settings);
    forget(settings);
}

pub unsafe extern "C" fn get_defaults<D: GetDefaultsOutput>(settings: *mut obs_data_t) {
    // SAFETY: libobs passes null or the instance's live settings and keeps its
    // reference; ours is `forget`-ed below instead of released.
    let Some(mut settings) = (unsafe { DataObj::from_raw_unchecked(settings) }) else {
        log::error!("obs handed null settings to output::get_defaults; skipping");
        return;
    };
    D::get_defaults(&mut settings);
    forget(settings);
}

pub unsafe extern "C" fn get_properties<D: GetPropertiesOutput>(
    data: *mut ::std::os::raw::c_void,
) -> *mut obs_properties {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_ref() }) else {
        return Default::default();
    };
    let properties = D::get_properties(&wrapper.data);
    properties.into_raw()
}

impl_simple_fn_ref! {
    get_total_bytes => GetTotalBytesOutput -> u64
    get_dropped_frames => GetDroppedFramesOutput-> c_int
    get_congestion => GetCongestionOutput -> f32
    get_connect_time_ms => GetConnectTimeMsOutput -> c_int
}

pub unsafe extern "C" fn hotkey_callback<D>(
    data: *mut c_void,
    id: obs_hotkey_id,
    hotkey: *mut obs_hotkey_t,
    pressed: bool,
) {
    // SAFETY: `data` is null (create failed; libobs still calls update and
    // get_properties) or the live `DataWrapper` `create` returned.
    let Some(wrapper) = (unsafe { data.cast::<DataWrapper<D>>().as_mut() }) else {
        return Default::default();
    };

    let data = &mut wrapper.data;
    let hotkey_callbacks = &mut wrapper.hotkey_callbacks;
    // SAFETY: libobs passes the live hotkey that fired.
    let mut key = unsafe { Hotkey::from_raw(hotkey, pressed) };

    if let Some(callback) = hotkey_callbacks.get_mut(&id) {
        callback(&mut key, data);
    }
}
