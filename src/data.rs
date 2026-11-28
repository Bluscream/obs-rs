#![allow(non_upper_case_globals)]
use std::{
    borrow::Cow,
    ffi::{CStr, CString},
    marker::PhantomData,
};

use obs_sys_rs::{
    obs_data_array_count, obs_data_array_item, obs_data_array_release, obs_data_array_t,
    obs_data_clear, obs_data_create, obs_data_create_from_json, obs_data_create_from_json_file,
    obs_data_create_from_json_file_safe, obs_data_erase, obs_data_get_bool, obs_data_get_int,
    obs_data_get_json, obs_data_get_string, obs_data_item_byname, obs_data_item_get_array,
    obs_data_item_get_bool, obs_data_item_get_double, obs_data_item_get_int, obs_data_item_get_obj,
    obs_data_item_get_string, obs_data_item_gettype, obs_data_item_numtype, obs_data_item_release,
    obs_data_item_t, obs_data_number_type, obs_data_number_type_OBS_DATA_NUM_DOUBLE,
    obs_data_number_type_OBS_DATA_NUM_INT, obs_data_release, obs_data_set_array, obs_data_set_bool,
    obs_data_set_default_bool, obs_data_set_default_double, obs_data_set_default_int,
    obs_data_set_default_obj, obs_data_set_default_string, obs_data_set_int, obs_data_set_string,
    obs_data_t, obs_data_type, obs_data_type_OBS_DATA_ARRAY, obs_data_type_OBS_DATA_BOOLEAN,
    obs_data_type_OBS_DATA_NUMBER, obs_data_type_OBS_DATA_OBJECT, obs_data_type_OBS_DATA_STRING,
    size_t,
};

use crate::string::{cstring_from_ptr, cstring_strip_nuls};
use crate::wrapper::PtrWrapper;

/// The runtime type tag of a value stored in a [`DataObj`].
///
/// Mirrors the `obs_data_type` / `obs_data_number_type` enums, collapsing
/// the integer and floating-point number sub-types into distinct
/// [`DataType::Int`] and [`DataType::Double`] variants.
#[derive(Debug, Eq, PartialEq, Copy, Clone)]
pub enum DataType {
    /// A C-string value.
    String,
    /// An integer number.
    Int,
    /// A floating-point number.
    Double,
    /// A boolean.
    Boolean,
    /// A nested key-value object — see [`DataObj`].
    Object,
    /// An ordered list of objects — see [`DataArray`].
    Array,
}

impl DataType {
    /// Computes a `DataType` from a libobs type pair, or `None` for
    /// `OBS_DATA_NULL`, `OBS_DATA_NUM_INVALID` and values this crate does
    /// not know.
    #[must_use]
    pub fn new(typ: obs_data_type, numtyp: obs_data_number_type) -> Option<Self> {
        match typ {
            obs_data_type_OBS_DATA_STRING => Some(Self::String),
            obs_data_type_OBS_DATA_NUMBER => match numtyp {
                obs_data_number_type_OBS_DATA_NUM_INT => Some(Self::Int),
                obs_data_number_type_OBS_DATA_NUM_DOUBLE => Some(Self::Double),
                _ => None,
            },
            obs_data_type_OBS_DATA_BOOLEAN => Some(Self::Boolean),
            obs_data_type_OBS_DATA_OBJECT => Some(Self::Object),
            obs_data_type_OBS_DATA_ARRAY => Some(Self::Array),
            _ => None,
        }
    }

    /// # Safety
    ///
    /// `item_ptr` must be a live `obs_data_item_t`.
    unsafe fn from_item(item_ptr: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item_ptr` is live.
        let (typ, numtyp) = unsafe {
            (
                obs_data_item_gettype(item_ptr),
                obs_data_item_numtype(item_ptr),
            )
        };
        Self::new(typ, numtyp)
    }
}

/// A type that can be read from and written to a [`DataObj`].
///
/// Implemented by the integer, floating-point, boolean, string,
/// [`DataObj`], and [`DataArray`] types so they can flow through
/// [`DataObj::get`] and [`DataObj::set_default`].
pub trait FromDataItem: Sized {
    /// Returns the [`DataType`] this implementation reads and writes.
    fn typ() -> DataType;

    /// Reads a value of this type from a libobs data item.
    ///
    /// # Safety
    ///
    /// `item` must be a valid `obs_data_item_t*` whose stored type
    /// matches [`Self::typ`].
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self>;

    /// Writes a default value for `name` into the given data object.
    ///
    /// # Safety
    ///
    /// `obj` must be a valid `obs_data_t*` and `name` must outlive the
    /// call.
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self);
}

impl FromDataItem for Cow<'_, str> {
    fn typ() -> DataType {
        DataType::String
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe {
            let ptr = obs_data_item_get_string(item);
            if ptr.is_null() {
                return None;
            }
            // Owned, not borrowed: the item's buffer belongs to libobs and is freed
            // or replaced when the object changes, which a caller-chosen `'_` (up
            // to `'static`) would not track.
            Some(Cow::Owned(
                CStr::from_ptr(ptr).to_string_lossy().into_owned(),
            ))
        }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            let s = cstring_strip_nuls(val.as_ref());
            obs_data_set_default_string(obj, name.as_ptr(), s.as_ptr());
        }
    }
}

impl FromDataItem for CString {
    fn typ() -> DataType {
        DataType::String
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live string item; the string
        // is copied while the item is alive.
        unsafe { cstring_from_ptr(obs_data_item_get_string(item)) }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            obs_data_set_default_string(obj, name.as_ptr(), val.as_ptr());
        }
    }
}

macro_rules! impl_get_int {
    ($($t:ty)*) => {
        $(
            impl FromDataItem for $t {
                fn typ() -> DataType {
                    DataType::Int
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_possible_wrap,
                    clippy::cast_sign_loss,
                    clippy::cast_lossless,
                    reason = "documented: integers are narrowed or widened like `as`"
                )]
                unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
                    // SAFETY: the caller guarantees `item` is a live item whose type matches
                    // `Self::typ()`; getters that return objects/arrays add a reference the
                    // wrapper takes over.
                    unsafe {
                        Some(obs_data_item_get_int(item) as $t)
                    }
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_possible_wrap,
                    clippy::cast_sign_loss,
                    clippy::cast_lossless,
                    reason = "documented: integers are narrowed or widened like `as`"
                )]
                unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
                    // SAFETY: the caller guarantees `obj` is a live data object and `name`
                    // outlives the call; libobs copies the name and value (and takes its
                    // own reference to objects).
                    unsafe {
                        obs_data_set_default_int(obj, name.as_ptr(), val as i64)
                    }
                }
            }
        )*
    };
}

impl_get_int!(i64 u64 i32 u32 i16 u16 i8 u8 isize usize);

impl FromDataItem for f64 {
    fn typ() -> DataType {
        DataType::Double
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe { Some(obs_data_item_get_double(item)) }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            obs_data_set_default_double(obj, name.as_ptr(), val);
        }
    }
}

impl FromDataItem for f32 {
    fn typ() -> DataType {
        DataType::Double
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the caller asked for f32; libobs stores doubles"
    )]
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe { Some(obs_data_item_get_double(item) as f32) }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            obs_data_set_default_double(obj, name.as_ptr(), f64::from(val));
        }
    }
}

impl FromDataItem for bool {
    fn typ() -> DataType {
        DataType::Boolean
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe { Some(obs_data_item_get_bool(item)) }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            obs_data_set_default_bool(obj, name.as_ptr(), val);
        }
    }
}

impl FromDataItem for DataObj<'_> {
    fn typ() -> DataType {
        DataType::Object
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe {
            // https://github.com/obsproject/obs-studio/blob/01610d8c06edb08d0cc3155cb91b3e52e9a6473e/libobs/obs-data.c#L1798
            // `os_atomic_inc_long(&obj->ref);`
            Self::from_raw_unchecked(obs_data_item_get_obj(item))
        }
    }
    unsafe fn set_default_unchecked(obj: *mut obs_data_t, name: &CStr, val: Self) {
        // SAFETY: the caller guarantees `obj` is a live data object and `name`
        // outlives the call; libobs copies the name and value (and takes its
        // own reference to objects).
        unsafe {
            obs_data_set_default_obj(obj, name.as_ptr(), val.as_ptr_mut());
        }
    }
}

impl FromDataItem for DataArray<'_> {
    fn typ() -> DataType {
        DataType::Array
    }
    unsafe fn from_item_unchecked(item: *mut obs_data_item_t) -> Option<Self> {
        // SAFETY: the caller guarantees `item` is a live item whose type matches
        // `Self::typ()`; getters that return objects/arrays add a reference the
        // wrapper takes over.
        unsafe {
            // https://github.com/obsproject/obs-studio/blob/01610d8c06edb08d0cc3155cb91b3e52e9a6473e/libobs/obs-data.c#L1811
            // `os_atomic_inc_long(&array->ref);`
            Self::from_raw_unchecked(obs_data_item_get_array(item))
        }
    }
    unsafe fn set_default_unchecked(_obj: *mut obs_data_t, _name: &CStr, _val: Self) {
        unimplemented!("obs_data_set_default_array function doesn't exist")
    }
}

/// A reference-counted handle to an `obs_data_t` settings object.
///
/// `DataObj` is the JSON-shaped key/value store OBS uses for plugin
/// settings. Values are accessed by name through [`DataObj::get`] and
/// [`DataObj::set_default`], which dispatch on the value's runtime type
/// via the [`FromDataItem`] trait. The contents can also be serialized
/// to and from JSON with [`DataObj::from_json`] and [`DataObj::get_json`].
///
/// The `'parent` lifetime constrains a borrowed view of a parent object
/// to its parent's lifetime; objects produced by [`DataObj::new`] or
/// [`DataObj::from_json`] are unconstrained (`'static`).
pub struct DataObj<'parent> {
    raw: *mut obs_data_t,
    _parent: PhantomData<&'parent DataObj<'parent>>,
}

impl crate::wrapper::PtrWrapperInternal for DataObj<'_> {
    unsafe fn new_internal(ptr: *mut Self::Pointer) -> Self {
        Self {
            raw: ptr,
            _parent: PhantomData,
        }
    }

    unsafe fn get_internal(&self) -> *mut Self::Pointer {
        self.raw
    }
}

impl_ptr_wrapper!(DataObj<'_>, obs_data_t, @identity, obs_data_release);

impl Default for DataObj<'_> {
    fn default() -> Self {
        DataObj::new()
    }
}

impl DataObj<'_> {
    /// Creates a new, empty data object.
    #[must_use]
    #[allow(
        clippy::expect_used,
        clippy::missing_panics_doc,
        reason = "obs_data_create: libobs allocations abort on out-of-memory, so this never returns null"
    )]
    pub fn new() -> Self {
        // SAFETY: `obs_data_create` returns a new object with one reference, which the
        // wrapper takes over.
        unsafe {
            let raw = obs_data_create();
            Self::from_raw_unchecked(raw).expect("obs_data_create")
        }
    }

    /// Parses a data object from a JSON string.
    ///
    /// Returns `None` if the JSON is malformed.
    pub fn from_json(json_str: impl AsRef<CStr>) -> Option<Self> {
        // SAFETY: the JSON string outlives the call; libobs returns null or a new object.
        unsafe {
            let raw = obs_data_create_from_json(json_str.as_ref().as_ptr());
            Self::from_raw_unchecked(raw)
        }
    }

    /// Loads a data object from a JSON file.
    ///
    /// If `backup_ext` is provided, OBS uses it as the suffix for a
    /// fallback file to consult when `json_file` is corrupted (matching
    /// the semantics of `obs_data_create_from_json_file_safe`).
    pub fn from_json_file(json_file: impl AsRef<CStr>, backup_ext: Option<&CStr>) -> Option<Self> {
        // SAFETY: the path strings outlive the call; libobs returns null or a new object.
        unsafe {
            let raw = if let Some(backup_ext) = backup_ext {
                obs_data_create_from_json_file_safe(
                    json_file.as_ref().as_ptr(),
                    backup_ext.as_ptr(),
                )
            } else {
                obs_data_create_from_json_file(json_file.as_ref().as_ptr())
            };
            Self::from_raw_unchecked(raw)
        }
    }

    /// Looks up `name` and decodes its value as `T`.
    ///
    /// Returns `None` if `name` is missing or its stored type does not
    /// match `T::typ()`. Integer types are implicitly narrowed or widened
    /// as the type system permits.
    pub fn get<T: FromDataItem>(&self, name: impl AsRef<CStr>) -> Option<T> {
        let name = name.as_ref();
        // SAFETY: `self` holds a reference to its object and `name` outlives the
        // call; libobs returns null or a new reference to the item.
        let mut item_ptr = unsafe { obs_data_item_byname(self.as_ptr().cast_mut(), name.as_ptr()) };
        if item_ptr.is_null() {
            return None;
        }
        // SAFETY: we hold a reference to `item_ptr`, and its stored type is
        // checked against `T::typ()` before `from_item_unchecked` reads it.
        let value = unsafe {
            if DataType::from_item(item_ptr) == Some(T::typ()) {
                T::from_item_unchecked(item_ptr)
            } else {
                None
            }
        };
        // SAFETY: releases the reference `obs_data_item_byname` returned, after
        // the last read through it.
        unsafe { obs_data_item_release(&raw mut item_ptr) };
        value
    }

    /// Sets the default value of `name`.
    ///
    /// The default is used when OBS reads `name` and no explicit value
    /// has been stored. Defaults survive across calls to [`clear`]
    /// (they live on a separate underlying `obs_data_t`).
    ///
    /// # Panics
    ///
    /// Defaulting a [`DataArray`] is not supported by libobs and will
    /// panic.
    ///
    /// [`clear`]: Self::clear
    pub fn set_default<T: FromDataItem>(&mut self, name: impl AsRef<CStr>, value: impl Into<T>) {
        // SAFETY: `self` holds a reference to its live object and `name` outlives the call,
        // which is `set_default_unchecked`'s contract.
        unsafe { T::set_default_unchecked(self.as_ptr_mut(), name.as_ref(), value.into()) }
    }

    /// Stores a string value under `name`, replacing any previous value.
    pub fn set_string(&mut self, name: impl AsRef<CStr>, value: impl AsRef<CStr>) {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; the C strings outlive
        // the call and libobs copies them.
        unsafe {
            obs_data_set_string(self.raw, name.as_ref().as_ptr(), value.as_ref().as_ptr());
        }
    }

    /// Stores an integer value under `name`, replacing any previous value.
    pub fn set_int(&mut self, name: impl AsRef<CStr>, value: i64) {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call.
        unsafe { obs_data_set_int(self.raw, name.as_ref().as_ptr(), value) }
    }

    /// Stores a boolean value under `name`, replacing any previous value.
    pub fn set_bool(&mut self, name: impl AsRef<CStr>, value: bool) {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call.
        unsafe { obs_data_set_bool(self.raw, name.as_ref().as_ptr(), value) }
    }

    /// Stores an array under `name`, replacing any previous value. libobs
    /// takes its own reference, so `value` can be dropped afterwards.
    pub fn set_array(&mut self, name: impl AsRef<CStr>, value: &DataArray<'_>) {
        // SAFETY: `self.raw` and `value` are live objects these wrappers hold references
        // to; `name` outlives the call, and libobs adds its own reference to the array.
        unsafe { obs_data_set_array(self.raw, name.as_ref().as_ptr(), value.as_ptr().cast_mut()) }
    }

    /// Reads `name` with `obs_data_get_string` semantics.
    ///
    /// Unlike [`get`](Self::get), this falls back to the default and
    /// autoselect values and yields an empty string for a missing or
    /// non-string item. Returns `None` only if libobs returns null. The
    /// value is copied before returning, so it does not borrow `self`.
    pub fn get_string(&self, name: impl AsRef<CStr>) -> Option<CString> {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call
        // and the returned string is copied before the object can change.
        unsafe { cstring_from_ptr(obs_data_get_string(self.raw, name.as_ref().as_ptr())) }
    }

    /// Reads `name` with `obs_data_get_int` semantics.
    ///
    /// Unlike [`get`](Self::get), this falls back to the default and
    /// autoselect values, converts floating-point numbers, and yields `0`
    /// for a missing or non-numeric item.
    pub fn get_int(&self, name: impl AsRef<CStr>) -> i64 {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call.
        unsafe { obs_data_get_int(self.raw, name.as_ref().as_ptr()) }
    }

    /// Reads `name` with `obs_data_get_bool` semantics.
    ///
    /// Unlike [`get`](Self::get), this falls back to the default and
    /// autoselect values and yields `false` for a missing or non-boolean
    /// item.
    pub fn get_bool(&self, name: impl AsRef<CStr>) -> bool {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call.
        unsafe { obs_data_get_bool(self.raw, name.as_ref().as_ptr()) }
    }

    /// Serializes this object to a JSON string.
    ///
    /// Returns `None` if libobs declines to produce a JSON
    /// representation (typically only on out-of-memory).
    #[must_use]
    pub fn get_json(&self) -> Option<String> {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; the JSON buffer libobs
        // returns is copied before the next call can overwrite it.
        unsafe {
            let ptr = obs_data_get_json(self.raw);
            Some(cstring_from_ptr(ptr)?.to_string_lossy().into_owned())
        }
    }

    /// Removes every key-value pair from this object.
    pub fn clear(&mut self) {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to.
        unsafe {
            obs_data_clear(self.raw);
        }
    }

    /// Removes `name` from this object, if present.
    pub fn remove(&mut self, name: impl AsRef<CStr>) {
        // SAFETY: `self.raw` is the live object this wrapper holds a reference to; `name` outlives the call.
        unsafe {
            obs_data_erase(self.raw, name.as_ref().as_ptr());
        }
    }
}

/// A reference-counted handle to an `obs_data_array_t`.
///
/// `DataArray` is the ordered-collection counterpart to [`DataObj`];
/// elements are themselves [`DataObj`] values, looked up by index via
/// [`DataArray::get`].
pub struct DataArray<'parent> {
    raw: *mut obs_data_array_t,
    _parent: PhantomData<&'parent DataArray<'parent>>,
}

impl crate::wrapper::PtrWrapperInternal for DataArray<'_> {
    unsafe fn new_internal(raw: *mut Self::Pointer) -> Self {
        Self {
            raw,
            _parent: PhantomData,
        }
    }

    unsafe fn get_internal(&self) -> *mut Self::Pointer {
        self.raw
    }
}

impl_ptr_wrapper!(DataArray<'_>, obs_data_array_t, @identity, obs_data_array_release);

impl DataArray<'_> {
    /// Returns the number of elements in the array.
    #[must_use]
    pub fn len(&self) -> usize {
        // SAFETY: `self.raw` is the live array this wrapper holds a reference to.
        unsafe { obs_data_array_count(self.raw) }
    }

    /// Returns `true` if the array has no elements.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the element at `index`, or `None` if out of bounds.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<DataObj<'_>> {
        // https://github.com/obsproject/obs-studio/blob/01610d8c06edb08d0cc3155cb91b3e52e9a6473e/libobs/obs-data.c#L1395
        // os_atomic_inc_long(&data->ref);
        // SAFETY: `self.raw` is live; libobs returns null for an out-of-range index and
        // otherwise adds a reference to the element.
        let ptr = unsafe { obs_data_array_item(self.raw, index as size_t) };
        // SAFETY: `ptr` is null or carries the reference added above.
        unsafe { DataObj::from_raw_unchecked(ptr) }
    }
}
