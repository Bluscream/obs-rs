use std::{
    ffi::{CStr, CString, c_void},
    os::raw::c_char,
    path::Path,
    ptr::null,
};

use obs_sys_rs::bfree;

/// Copies a C string returned from OBS into an owned [`CString`].
/// Returns `None` if `ptr` is null.
///
/// # Safety
/// `ptr` must be null or point to a valid nul-terminated C string that
/// remains live for the duration of the call.
#[must_use]
pub unsafe fn cstring_from_ptr(ptr: *const c_char) -> Option<CString> {
    if ptr.is_null() {
        None
    } else {
        // SAFETY: `ptr` is non-null (checked above) and, per the caller's contract,
        // NUL-terminated and live for the call.
        Some(unsafe { CStr::from_ptr(ptr) }.to_owned())
    }
}

/// Copies bytes into a [`CString`], silently stripping any interior nul bytes
/// (`\0`). C strings cannot contain interior nuls, and the conversion would
/// otherwise have to fail. If you need to detect interior nuls, do that
/// check before calling this.
pub fn cstring_strip_nuls(bytes: impl Into<Vec<u8>>) -> CString {
    let mut bytes: Vec<u8> = bytes.into();
    bytes.retain(|&b| b != 0);
    // Cannot fail: every nul byte was just removed.
    CString::new(bytes).unwrap_or_default()
}

/// Lossily converts a path into a [`CString`]. Non-UTF-8 sequences become
/// U+FFFD and any interior nul bytes are stripped (see [`cstring_strip_nuls`]).
#[must_use]
pub fn cstring_from_path(p: &Path) -> CString {
    cstring_strip_nuls(p.to_string_lossy().into_owned())
}

/// Returns the C pointer for `opt`, or null when `None`.
pub fn ptr_or_null(opt: Option<&CStr>) -> *const c_char {
    opt.map_or(null(), CStr::as_ptr)
}

/// Consumes a `*mut c_char` returned from a `bfree`-managed OBS API,
/// returning an owned `String`. The pointer is freed with `bfree` regardless
/// of whether the contents are valid UTF-8.
///
/// # Safety
///
/// `ptr` must be either null or a pointer obtained from an OBS API whose
/// documented contract is "free with bfree".
pub(crate) unsafe fn take_bfree_string(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is non-null (checked above) and NUL-terminated.
    let s = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: `ptr` came from bmalloc and is freed exactly once.
    unsafe { bfree(ptr.cast::<c_void>()) };
    Some(s)
}
