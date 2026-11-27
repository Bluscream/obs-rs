//! OBS 31.1+ canvas API, available with the `obs-32` feature.
//!
//! Canvases are independent video pipelines added in OBS 31.1. The `obs-31`
//! feature also covers OBS 31.0, whose libobs doesn't export them, and MSVC
//! rejects unresolved symbols even in unused code. The frontend API exposes
//! them via [`canvases`] / [`add_canvas`] / [`remove_canvas`].

use std::ffi::CString;
use std::os::raw::c_void;

use obs_sys_rs::{
    bfree, obs_canvas_get_ref, obs_canvas_release, obs_canvas_t, obs_frontend_add_canvas,
    obs_frontend_canvas_list, obs_frontend_get_canvases, obs_frontend_remove_canvas,
    obs_video_info,
};

use crate::wrapper::PtrWrapper;

/// Owned reference to an `obs_canvas_t`.
///
/// Drop releases OBS's refcount.
pub struct CanvasRef {
    inner: *mut obs_canvas_t,
}

impl_ptr_wrapper!(
    @ptr: inner,
    CanvasRef,
    obs_canvas_t,
    obs_canvas_get_ref,
    obs_canvas_release
);

/// Every active canvas in OBS Studio.
#[must_use]
pub fn canvases() -> Vec<CanvasRef> {
    let mut list = obs_frontend_canvas_list::default();
    // SAFETY: `list` is a valid, zeroed darray; the frontend pushes a new reference
    // (`obs_canvas_get_ref`) per canvas.
    unsafe { obs_frontend_get_canvases(&raw mut list) };
    // SAFETY: the frontend initialised the darray; this is the view libobs's own
    // helpers read.
    let inner = unsafe { list.canvases.__bindgen_anon_1 };
    let mut out = Vec::with_capacity(inner.num);
    for i in 0..inner.num {
        // SAFETY: `i < inner.num`, so the element is inside the array.
        let ptr: *mut obs_canvas_t = unsafe { *inner.array.add(i) };
        // SAFETY: each element is a new reference, which the wrapper takes over.
        if let Some(r) = unsafe { CanvasRef::from_raw_unchecked(ptr) } {
            out.push(r);
        }
    }
    if !inner.array.is_null() {
        // SAFETY: the array came from bmalloc (`da_push_back`) and is freed exactly once.
        unsafe { bfree(inner.array.cast::<c_void>()) };
    }
    out
}

/// Creates a new canvas with the given name and video parameters.
///
/// `flags` is a bitmask of `OBS_CANVAS_*` flags from `libobs`. Returns
/// `None` if OBS rejects the request.
///
/// # Safety
///
/// `video_info` must point at a fully-initialized [`obs_video_info`]
/// struct. The struct is read but not retained by OBS.
///
/// # Errors
///
/// Returns a [`NulError`](std::ffi::NulError) if `name` contains an interior NUL byte.
pub unsafe fn add_canvas(
    name: &str,
    video_info: &mut obs_video_info,
    flags: i32,
) -> Result<Option<CanvasRef>, std::ffi::NulError> {
    let cstr = CString::new(name)?;
    // SAFETY: `cstr` outlives the call; the caller guarantees `video_info` is fully
    // initialised.
    let ptr = unsafe { obs_frontend_add_canvas(cstr.as_ptr(), video_info, flags) };
    // SAFETY: the frontend returns null or a new reference (`obs_canvas_get_ref`).
    Ok(unsafe { CanvasRef::from_raw_unchecked(ptr) })
}

/// Removes the given canvas. Returns `true` if the canvas was found and
/// removed.
#[must_use]
pub fn remove_canvas(canvas: &CanvasRef) -> bool {
    // SAFETY: the borrowed wrapper keeps the canvas alive for the call.
    unsafe { obs_frontend_remove_canvas(canvas.as_ptr().cast_mut()) }
}
