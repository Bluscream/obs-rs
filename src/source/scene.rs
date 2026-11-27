use std::{
    ffi::{CString, c_void},
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

use crate::{source::SourceRef, wrapper::PtrWrapper};
use obs_sys_rs::{
    obs_bounds_type, obs_bounds_type_OBS_BOUNDS_NONE, obs_enum_scenes, obs_scene_add,
    obs_scene_enum_items, obs_scene_from_source, obs_scene_get_ref, obs_scene_get_source,
    obs_scene_release, obs_scene_t, obs_sceneitem_addref, obs_sceneitem_crop,
    obs_sceneitem_defer_update_begin, obs_sceneitem_defer_update_end, obs_sceneitem_get_crop,
    obs_sceneitem_get_id, obs_sceneitem_get_info2, obs_sceneitem_get_source,
    obs_sceneitem_group_get_scene, obs_sceneitem_is_group, obs_sceneitem_locked,
    obs_sceneitem_release, obs_sceneitem_set_crop, obs_sceneitem_set_info2,
    obs_sceneitem_set_scale, obs_sceneitem_t, obs_sceneitem_visible, obs_source_t,
    obs_transform_info, vec2,
};

use super::Result;

/// A reference-counted handle to an OBS scene (`obs_scene_t`).
///
/// A scene is a layered composition of sources. `SceneRef` exposes the
/// scene's identity, conversion to the underlying [`SourceRef`], and a
/// helper for adding a source as a new scene item.
pub struct SceneRef {
    inner: *mut obs_scene_t,
}

impl std::fmt::Debug for SceneRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("SceneRef")
            .field(&self.name())
            .field(&self.inner)
            .finish()
    }
}

impl_ptr_wrapper!(@ptr: inner, SceneRef, obs_scene_t, obs_scene_get_ref, obs_scene_release);

/// Shared state for the enumeration trampolines. A panic in the Rust
/// callback stops enumeration and is resumed once libobs has returned and
/// released its locks, so it never unwinds through C.
struct Enumeration<F> {
    callback: F,
    panic: Option<Box<dyn std::any::Any + Send>>,
}

impl<F> Enumeration<F> {
    fn new(callback: F) -> Self {
        Self {
            callback,
            panic: None,
        }
    }

    fn call(&mut self, visit: impl FnOnce(&mut F) -> bool) -> bool {
        match catch_unwind(AssertUnwindSafe(|| visit(&mut self.callback))) {
            Ok(keep_going) => keep_going,
            Err(payload) => {
                self.panic = Some(payload);
                false
            }
        }
    }

    fn finish(self) {
        if let Some(payload) = self.panic {
            resume_unwind(payload);
        }
    }
}

unsafe extern "C" fn enum_items_proc<F: FnMut(&SceneItemRef) -> bool>(
    _scene: *mut obs_scene_t,
    item: *mut obs_sceneitem_t,
    param: *mut c_void,
) -> bool {
    // SAFETY: `param` is the `&mut Enumeration<F>` the caller passed to the libobs
    // enumeration, which calls this synchronously on the same thread.
    let state = unsafe { &mut *param.cast::<Enumeration<F>>() };
    // SAFETY: libobs holds its own reference to `item` (and the scene lock)
    // for the duration of the call; `from_raw` takes ours.
    let Some(item) = (unsafe { SceneItemRef::from_raw(item) }) else {
        return true;
    };
    state.call(|callback| callback(&item))
}

unsafe extern "C" fn enum_scenes_proc<F: FnMut(&SourceRef) -> bool>(
    param: *mut c_void,
    source: *mut obs_source_t,
) -> bool {
    // SAFETY: `param` is the `&mut Enumeration<F>` the caller passed to the libobs
    // enumeration, which calls this synchronously on the same thread.
    let state = unsafe { &mut *param.cast::<Enumeration<F>>() };
    // SAFETY: libobs holds the sources lock while enumerating, so `source` is
    // live while `from_raw` takes our reference.
    let Some(source) = (unsafe { SourceRef::from_raw(source) }) else {
        return true;
    };
    state.call(|callback| callback(&source))
}

impl SceneRef {
    /// Returns the scene backing `source`, or `None` if `source` is not a
    /// scene. Groups are not scenes here; use [`SceneItemRef::group_scene`].
    #[must_use]
    pub fn from_source(source: &SourceRef) -> Option<Self> {
        // SAFETY: `source` is live, so the scene it backs (or null) is live too;
        // obs_scene_from_source does not take a reference, from_raw does.
        unsafe { Self::from_raw(obs_scene_from_source(source.as_ptr())) }
    }

    /// Invokes `callback` for each scene source in the main canvas,
    /// including groups, until it returns `false` (`obs_enum_scenes`).
    ///
    /// libobs holds its source-list lock throughout, so `callback` must not
    /// create or remove sources. A panic stops enumeration and is resumed
    /// after the lock is released.
    pub fn enum_scenes<F: FnMut(&SourceRef) -> bool>(callback: F) {
        let mut state = Enumeration::new(callback);
        // SAFETY: `self.inner` is live and `state` is a local that outlives the
        // synchronous enumeration; the callback matches the expected signature.
        unsafe {
            obs_enum_scenes(Some(enum_scenes_proc::<F>), (&raw mut state).cast());
        }
        state.finish();
    }

    /// Returns the user-visible name of the scene.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NulPointer`](crate::Error::NulPointer) if `obs_source_get_name` returns null.
    pub fn name(&self) -> Result<CString> {
        self.as_source().name()
    }

    /// Returns the underlying [`SourceRef`] for this scene.
    #[must_use]
    #[allow(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "a scene always has its backing source; obs_scene_get_source cannot return null"
    )]
    pub fn as_source(&self) -> SourceRef {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        let ptr = unsafe {
            // as doc said "The scene’s source. Does not increment the reference"
            // we should manually add_ref for it
            obs_scene_get_source(self.inner)
        };
        // SAFETY: `ptr` is the live source backing this live scene.
        unsafe { SourceRef::from_raw(ptr) }.expect("obs_scene_get_source")
    }

    /// Adds `source` to the scene, returning the new scene item, or `None`
    /// if libobs refuses (for example, when it would create a cycle).
    #[must_use]
    pub fn add_source(&self, source: &SourceRef) -> Option<SceneItemRef> {
        // Docs: "A new scene item for a source within a scene. Does not
        // increment the reference"; from_raw takes one.
        // SAFETY: both pointers are live; obs_scene_add returns null or the new
        // item, which the scene keeps alive while we take our own reference.
        unsafe { SceneItemRef::from_raw(obs_scene_add(self.inner, source.as_ptr_mut())) }
    }

    /// Invokes `callback` for each item in this scene, bottom to top, until
    /// it returns `false` (`obs_scene_enum_items`). Items inside groups are
    /// not visited; enumerate [`SceneItemRef::group_scene`] for those.
    ///
    /// libobs holds the scene's locks throughout. `callback` may enumerate
    /// other scenes and clone items to keep them alive after enumeration,
    /// but must not add or remove items in this scene. A panic stops
    /// enumeration and is resumed after the locks are released.
    pub fn enum_items<F: FnMut(&SceneItemRef) -> bool>(&self, callback: F) {
        let mut state = Enumeration::new(callback);
        // SAFETY: `self.inner` is live and `state` is a local that outlives the
        // synchronous enumeration; the callback matches the expected signature.
        unsafe {
            obs_scene_enum_items(
                self.inner,
                Some(enum_items_proc::<F>),
                (&raw mut state).cast(),
            );
        }
        state.finish();
    }
}

/// Placement of a scene item within its scene (`obs_transform_info`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformInfo {
    /// Position of the alignment point, in canvas pixels.
    pub pos: [f32; 2],
    /// Clockwise rotation, in degrees.
    pub rot: f32,
    /// Horizontal and vertical scale factors.
    pub scale: [f32; 2],
    /// `OBS_ALIGN_*` flags selecting the item's anchor point.
    pub alignment: u32,
    /// How the item is fitted into [`bounds`](Self::bounds).
    pub bounds_type: obs_bounds_type,
    /// `OBS_ALIGN_*` flags positioning the item inside its bounds.
    pub bounds_alignment: u32,
    /// Bounding box size, in canvas pixels.
    pub bounds: [f32; 2],
    /// Whether the item is cropped to its bounds.
    pub crop_to_bounds: bool,
}

impl Default for TransformInfo {
    fn default() -> Self {
        Self {
            pos: [0.0; 2],
            rot: 0.0,
            scale: [1.0; 2],
            alignment: 0,
            bounds_type: obs_bounds_type_OBS_BOUNDS_NONE,
            bounds_alignment: 0,
            bounds: [0.0; 2],
            crop_to_bounds: false,
        }
    }
}

fn from_vec2(value: vec2) -> [f32; 2] {
    // Every vec2 union variant is two plain f32 values.
    // SAFETY: every field of this bindgen union is plain-old-data covering the same
    // bytes, so reading any of them is defined.
    unsafe { value.__bindgen_anon_1.ptr }
}

fn to_vec2(value: [f32; 2]) -> vec2 {
    let mut raw = vec2::default();
    raw.__bindgen_anon_1.ptr = value;
    raw
}

impl From<obs_transform_info> for TransformInfo {
    fn from(raw: obs_transform_info) -> Self {
        Self {
            pos: from_vec2(raw.pos),
            rot: raw.rot,
            scale: from_vec2(raw.scale),
            alignment: raw.alignment,
            bounds_type: raw.bounds_type,
            bounds_alignment: raw.bounds_alignment,
            bounds: from_vec2(raw.bounds),
            crop_to_bounds: raw.crop_to_bounds,
        }
    }
}

impl From<TransformInfo> for obs_transform_info {
    fn from(info: TransformInfo) -> Self {
        Self {
            pos: to_vec2(info.pos),
            rot: info.rot,
            scale: to_vec2(info.scale),
            alignment: info.alignment,
            bounds_type: info.bounds_type,
            bounds_alignment: info.bounds_alignment,
            bounds: to_vec2(info.bounds),
            crop_to_bounds: info.crop_to_bounds,
        }
    }
}

/// Pixels cropped from each edge of a scene item's source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneItemCrop {
    /// Pixels cropped from the left edge.
    pub left: i32,
    /// Pixels cropped from the top edge.
    pub top: i32,
    /// Pixels cropped from the right edge.
    pub right: i32,
    /// Pixels cropped from the bottom edge.
    pub bottom: i32,
}

/// A reference-counted handle to an OBS scene item (`obs_sceneitem_t`).
///
/// A scene item is the binding of a single [`SourceRef`] into a
/// [`SceneRef`], carrying its position, scale, visibility, and other
/// per-instance state.
pub struct SceneItemRef {
    inner: *mut obs_sceneitem_t,
}

impl_ptr_wrapper!(
    @ptr: inner,
    SceneItemRef,
    obs_sceneitem_t,
    @addref: obs_sceneitem_addref,
    obs_sceneitem_release
);

/// Ends a deferred-update batch even if the batch closure unwinds.
struct DeferredUpdate(*mut obs_sceneitem_t);

impl Drop for DeferredUpdate {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the live item `defer_update` began deferring.
        unsafe { obs_sceneitem_defer_update_end(self.0) }
    }
}

impl SceneItemRef {
    /// Returns whether the scene item is currently visible.
    #[must_use]
    pub fn visible(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_sceneitem_visible(self.inner) }
    }

    /// Returns the item's scene-unique numeric identifier.
    #[must_use]
    pub fn id(&self) -> i64 {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_sceneitem_get_id(self.inner) }
    }

    /// Returns a new reference to the item's source, or `None` if the
    /// source is already being destroyed.
    #[must_use]
    pub fn source(&self) -> Option<SourceRef> {
        // SAFETY: the live item holds a reference to its source.
        unsafe { SourceRef::from_raw(obs_sceneitem_get_source(self.inner)) }
    }

    /// Returns whether the item is locked against user edits in OBS.
    #[must_use]
    pub fn locked(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_sceneitem_locked(self.inner) }
    }

    /// Returns whether the item is a group.
    #[must_use]
    pub fn is_group(&self) -> bool {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_sceneitem_is_group(self.inner) }
    }

    /// Returns the scene holding a group item's children, or `None` if the
    /// item is not a group.
    #[must_use]
    pub fn group_scene(&self) -> Option<SceneRef> {
        // SAFETY: a live group item keeps its scene alive; null otherwise.
        unsafe { SceneRef::from_raw(obs_sceneitem_group_get_scene(self.inner)) }
    }

    /// Returns the item's full transform (`obs_sceneitem_get_info2`).
    #[must_use]
    pub fn info(&self) -> TransformInfo {
        let mut raw = obs_transform_info::from(TransformInfo::default());
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_sceneitem_get_info2(self.inner, &raw mut raw) };
        raw.into()
    }

    /// Replaces the item's full transform (`obs_sceneitem_set_info2`).
    pub fn set_info(&mut self, info: &TransformInfo) {
        let raw = obs_transform_info::from(*info);
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_sceneitem_set_info2(self.inner, &raw const raw) }
    }

    /// Returns the item's crop.
    #[must_use]
    pub fn crop(&self) -> SceneItemCrop {
        let mut raw = obs_sceneitem_crop::default();
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_sceneitem_get_crop(self.inner, &raw mut raw) };
        SceneItemCrop {
            left: raw.left,
            top: raw.top,
            right: raw.right,
            bottom: raw.bottom,
        }
    }

    /// Replaces the item's crop.
    pub fn set_crop(&mut self, crop: &SceneItemCrop) {
        let raw = obs_sceneitem_crop {
            left: crop.left,
            top: crop.top,
            right: crop.right,
            bottom: crop.bottom,
        };
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments point at locals that outlive the call.
        unsafe { obs_sceneitem_set_crop(self.inner, &raw const raw) }
    }

    /// Sets the item's horizontal and vertical scale factors.
    pub fn set_scale(&mut self, scale: [f32; 2]) {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the vector is a temporary that outlives the call.
        unsafe { obs_sceneitem_set_scale(self.inner, &to_vec2(scale)) }
    }

    /// Runs `update` with transform recalculation deferred until it
    /// returns, so several edits apply as one change
    /// (`obs_sceneitem_defer_update_begin`/`_end`).
    pub fn defer_update<R>(&mut self, update: impl FnOnce(&mut Self) -> R) -> R {
        // SAFETY: `self.inner` is the live object this wrapper holds a reference to;
        // the other arguments are plain values.
        unsafe { obs_sceneitem_defer_update_begin(self.inner) };
        let _batch = DeferredUpdate(self.inner);
        update(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_info_round_trips_through_the_c_layout() {
        let info = TransformInfo {
            pos: [12.5, -3.0],
            rot: 90.0,
            scale: [0.5, 2.0],
            alignment: obs_sys_rs::OBS_ALIGN_LEFT | obs_sys_rs::OBS_ALIGN_TOP,
            bounds_type: obs_sys_rs::obs_bounds_type_OBS_BOUNDS_SCALE_INNER,
            bounds_alignment: obs_sys_rs::OBS_ALIGN_RIGHT,
            bounds: [640.0, 360.0],
            crop_to_bounds: true,
        };
        let raw = obs_transform_info::from(info);
        // SAFETY: every field of this bindgen union is plain-old-data covering the same
        // bytes, so reading any of them is defined.
        let vec2 = |value: vec2| unsafe { value.__bindgen_anon_1.__bindgen_anon_1 };
        assert_eq!((vec2(raw.pos).x, vec2(raw.pos).y), (12.5, -3.0));
        assert_eq!((vec2(raw.scale).x, vec2(raw.scale).y), (0.5, 2.0));
        assert_eq!((vec2(raw.bounds).x, vec2(raw.bounds).y), (640.0, 360.0));
        assert_eq!(TransformInfo::from(raw), info);
    }
}
