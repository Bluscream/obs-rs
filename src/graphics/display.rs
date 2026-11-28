use obs_sys_rs::{
    obs_display_add_draw_callback, obs_display_destroy, obs_display_enabled,
    obs_display_remove_draw_callback, obs_display_resize, obs_display_set_background_color,
    obs_display_set_enabled, obs_display_size, obs_display_t, obs_render_main_texture,
};

use super::GraphicsColorFormat;

/// An sRGB color with 8-bit per-channel components.
///
/// Built-in constants ([`Color::BLACK`], [`Color::WHITE`], [`Color::RED`],
/// [`Color::GREEN`], [`Color::BLUE`]) cover the common cases. Conversion
/// to and from linear-space sRGB is provided for callers that need to
/// blend colors in the OBS render pipeline's working space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel.
    pub a: u8,
}

fn srgb_nonlinear_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb_linear_to_nonlinear(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}
impl Color {
    pub const BLACK: Color = Color::new(0, 0, 0, 255);
    pub const WHITE: Color = Color::new(255, 255, 255, 255);
    pub const RED: Color = Color::new(255, 0, 0, 255);
    pub const GREEN: Color = Color::new(0, 255, 0, 255);
    pub const BLUE: Color = Color::new(0, 0, 255, 255);

    /// Constructs a color from raw 8-bit per-channel components.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }

    /// Encodes the color as a packed 32-bit value in the requested
    /// pixel format.
    ///
    /// # Panics
    ///
    /// Panics if `format` is anything other than
    /// [`GraphicsColorFormat::RGBA`] or [`GraphicsColorFormat::BGRA`].
    #[must_use]
    pub fn as_format(self, format: GraphicsColorFormat) -> u32 {
        match format {
            GraphicsColorFormat::RGBA => self.as_rgba(),
            GraphicsColorFormat::BGRA => self.as_bgra(),
            _ => unimplemented!("unsupported color format"),
        }
    }

    /// Encodes the color as a packed RGBA `u32`.
    #[must_use]
    pub fn as_rgba(self) -> u32 {
        u32::from_ne_bytes([self.r, self.g, self.b, self.a])
    }

    /// Encodes the color as a packed BGRA `u32`.
    #[must_use]
    pub fn as_bgra(self) -> u32 {
        u32::from_ne_bytes([self.b, self.g, self.r, self.a])
    }

    /// Converts the color from sRGB nonlinear to sRGB linear space.
    ///
    /// Mirrors libobs's `gs_float3_srgb_nonlinear_to_linear`.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "channels stay within 0.0..=255.0 and `as` saturates"
    )]
    pub fn srgb_nonlinear_to_linear(self) -> Self {
        let r = srgb_nonlinear_to_linear(f32::from(self.r) / 255.0);
        let g = srgb_nonlinear_to_linear(f32::from(self.g) / 255.0);
        let b = srgb_nonlinear_to_linear(f32::from(self.b) / 255.0);
        Color {
            r: (r * 255.0) as u8,
            g: (g * 255.0) as u8,
            b: (b * 255.0) as u8,
            a: self.a,
        }
    }

    /// Converts the color from sRGB linear to sRGB nonlinear space.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "channels stay within 0.0..=255.0 and `as` saturates"
    )]
    pub fn srgb_linear_to_nonlinear(self) -> Self {
        let r = srgb_linear_to_nonlinear(f32::from(self.r) / 255.0);
        let g = srgb_linear_to_nonlinear(f32::from(self.g) / 255.0);
        let b = srgb_linear_to_nonlinear(f32::from(self.b) / 255.0);
        Color {
            r: (r * 255.0) as u8,
            g: (g * 255.0) as u8,
            b: (b * 255.0) as u8,
            a: self.a,
        }
    }
}

/// A handle to an OBS display (`obs_display_t`).
///
/// `DisplayRef` owns the underlying display and destroys it on drop.
/// The handle is not reference-counted, so [`Clone`] is not implemented;
/// wrap in an [`Arc`](std::sync::Arc) if shared ownership is required.
pub struct DisplayRef {
    inner: *mut obs_display_t,
}

impl_ptr_wrapper!(@ptr: inner, DisplayRef, obs_display_t, @identity, obs_display_destroy);

impl DisplayRef {
    /// Returns whether the display is currently enabled (rendering).
    #[must_use]
    pub fn enabled(&self) -> bool {
        // SAFETY: `self.inner` is the live display this wrapper owns.
        unsafe { obs_display_enabled(self.inner) }
    }

    /// Enables or disables the display.
    pub fn set_enabled(&self, enabled: bool) {
        // SAFETY: `self.inner` is the live display this wrapper owns.
        unsafe { obs_display_set_enabled(self.inner, enabled) }
    }

    /// Returns the display's `(width, height)` in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        let mut cx = 0;
        let mut cy = 0;
        // SAFETY: `self.inner` is the live display this wrapper owns; the out-pointers are locals.
        unsafe { obs_display_size(self.inner, &raw mut cx, &raw mut cy) }
        (cx, cy)
    }

    /// Resizes the display.
    pub fn set_size(&self, cx: u32, cy: u32) {
        // SAFETY: `self.inner` is the live display this wrapper owns.
        unsafe { obs_display_resize(self.inner, cx, cy) }
    }

    /// Sets the display's clear color.
    pub fn set_background_color(&self, color: Color) {
        // SAFETY: `self.inner` is the live display this wrapper owns.
        unsafe { obs_display_set_background_color(self.inner, color.as_rgba()) }
    }

    /// Registers a draw callback on the display.
    ///
    /// Returns a [`DrawCallbackId`] that removes the callback on drop.
    /// Use [`DrawCallbackId::forever`] to leak the registration if the
    /// callback should fire for the rest of the display's lifetime.
    ///
    /// OBS calls the callback on its graphics thread, so it must be `Send`.
    pub fn add_draw_callback<S: DrawCallback + Send>(&self, callback: S) -> DrawCallbackId<'_, S> {
        let data = Box::into_raw(Box::new(callback));
        // force the pointer to be a function pointer, since it is not garantueed to be the same pointer
        // for different instance of generic functions
        // see https://users.rust-lang.org/t/generic-functions-and-their-pointer-uniquness/36989
        // clippy: #[deny(clippy::fn_address_comparisons)]
        let callback: DrawFn = draw_callback::<S>;
        // SAFETY: `self.inner` is the live display this wrapper owns; `data` is a leaked box that stays
        // valid until the returned handle removes it (or forever).
        unsafe {
            obs_display_add_draw_callback(
                self.inner,
                Some(callback),
                data.cast::<std::ffi::c_void>(),
            );
        }
        DrawCallbackId::new(data, callback, self)
    }

    /// Removes a previously-registered draw callback and returns the
    /// owned callback value.
    #[must_use]
    pub fn remove_draw_callback<S: DrawCallback>(&self, data: DrawCallbackId<S>) -> S {
        data.take(self)
    }
}

/// A [`DrawCallback`] that renders the OBS main composition texture.
///
/// Useful as a drop-in callback when the only thing the display should
/// draw is the program output.
#[derive(Debug)]
pub struct RenderMainTexture;

impl DrawCallback for RenderMainTexture {
    fn draw(&self, _cx: u32, _cy: u32) {
        // SAFETY: called from a display draw callback, i.e. inside the graphics context.
        unsafe { obs_render_main_texture() }
    }
}

/// The C signature of a display draw callback.
type DrawFn = unsafe extern "C" fn(*mut std::ffi::c_void, u32, u32);

/// A type that can be invoked as a [`DisplayRef`] draw callback.
pub trait DrawCallback {
    /// Renders into the active display.
    ///
    /// `cx` and `cy` are the display's current width and height in
    /// pixels.
    fn draw(&self, cx: u32, cy: u32);
}

/// FFI thunk that adapts a [`DrawCallback`] into the
/// `obs_display_add_draw_callback` calling convention.
///
/// # Safety
///
/// Called only by OBS with a `data` pointer obtained from
/// [`DisplayRef::add_draw_callback`]; user code should not invoke it directly.
pub unsafe extern "C" fn draw_callback<S: DrawCallback>(
    data: *mut std::ffi::c_void,
    cx: u32,
    cy: u32,
) {
    // SAFETY: `data` is the `Box<S>` registered by `add_draw_callback`, alive
    // until its handle removes the registration; OBS only reads it here, on
    // the graphics thread (`S: Send`).
    let callback = unsafe { &*data.cast::<S>() };
    callback.draw(cx, cy);
}

/// RAII handle returned from [`DisplayRef::add_draw_callback`].
///
/// Dropping the handle removes the callback from the display and frees
/// the boxed callback value. Use [`DrawCallbackId::forever`] to keep
/// the registration alive for the rest of the display's lifetime.
pub struct DrawCallbackId<'a, S> {
    data: *mut S,
    callback: DrawFn,
    display: *mut obs_display_t,
    _marker: std::marker::PhantomData<&'a S>,
}

impl<'a, S> DrawCallbackId<'a, S> {
    /// Constructs a new handle binding `data` and `callback` to
    /// `display`. Used internally by [`DisplayRef::add_draw_callback`].
    pub(crate) fn new(data: *mut S, callback: DrawFn, display: &'a DisplayRef) -> Self {
        DrawCallbackId {
            data,
            callback,
            display: display.inner,
            _marker: std::marker::PhantomData,
        }
    }

    /// Removes the callback and returns its owned value.
    ///
    /// # Panics
    ///
    /// Panics if `display` is not the same display the callback was
    /// registered on.
    #[must_use]
    pub fn take(self, display: &DisplayRef) -> S {
        assert_eq!(self.display, display.inner);
        let ptr = self.data;
        // SAFETY: the assert above checks the display, which the handle's lifetime keeps
        // alive; this removes the registration added by `add_draw_callback`.
        unsafe {
            obs_display_remove_draw_callback(
                self.display,
                Some(self.callback),
                ptr.cast::<std::ffi::c_void>(),
            );
        }
        std::mem::forget(self);
        // SAFETY: the registration was removed above, so OBS no longer uses `ptr`, which
        // came from `Box::into_raw` and is freed exactly once (`self` is forgotten).
        unsafe { *Box::from_raw(ptr) }
    }

    /// Leaks the registration so that it survives until the display is
    /// destroyed.
    ///
    /// The callback continues to run for the lifetime of the underlying
    /// display. Its box is never freed: libobs drops the registration with
    /// the display but knows nothing of the Rust value.
    pub fn forever(self) {
        std::mem::forget(self);
    }
}

impl<S> Drop for DrawCallbackId<'_, S> {
    fn drop(&mut self) {
        // SAFETY: the handle's lifetime keeps the display alive; the callback is removed
        // before its box is freed, exactly once.
        unsafe {
            // we don't check validity of the display here
            obs_display_remove_draw_callback(
                self.display,
                Some(self.callback),
                self.data.cast::<std::ffi::c_void>(),
            );
            drop(Box::from_raw(self.data));
        }
    }
}
