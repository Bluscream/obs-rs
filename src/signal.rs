//! libobs signals: the global handler (`source_create`, `source_destroy`,
//! …) and each source's own (`audio_monitoring`, `mute`, …).
//!
//! A [`SignalConnection`](crate::signal::SignalConnection) disconnects when dropped. libobs calls handlers on
//! whichever thread emits the signal, so callbacks must be `Send`.
//!
//! A connection to a source's handler must be dropped before the source is
//! destroyed: watch the global `source_destroy` signal for that.

use std::ffi::{CStr, CString, c_void};
use std::marker::PhantomData;
use std::mem::size_of;
use std::ptr;

use obs_sys_rs::{
    calldata_get_data, calldata_t, obs_get_signal_handler, obs_source_get_signal_handler,
    obs_source_t, signal_handler_connect, signal_handler_disconnect, signal_handler_t,
};

use crate::source::SourceRef;
use crate::wrapper::PtrWrapper;

/// The parameters of one signal emission (`calldata_t`), valid for the call.
#[derive(Debug)]
pub struct CallData<'a> {
    raw: *mut calldata_t,
    _call: PhantomData<&'a ()>,
}

impl CallData<'_> {
    fn read<T: Copy>(&self, name: &CStr) -> Option<T> {
        let mut value = std::mem::MaybeUninit::<T>::uninit();
        // SAFETY: `raw` is the live calldata of the running emission; libobs copies at
        // most `size_of::<T>()` bytes into `value` and only reports success if the
        // parameter exists with exactly that size.
        let found = unsafe {
            calldata_get_data(
                self.raw,
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                size_of::<T>(),
            )
        };
        // SAFETY: on success all `size_of::<T>()` bytes were written.
        found.then(|| unsafe { value.assume_init() })
    }

    /// A `ptr source` parameter, with its own reference.
    #[must_use]
    pub fn source(&self, name: &CStr) -> Option<SourceRef> {
        let raw = self.read::<*mut obs_source_t>(name)?;
        // SAFETY: libobs signals pass live sources in `ptr` parameters for the duration
        // of the call; `from_raw` takes our own reference (null gives `None`).
        unsafe { SourceRef::from_raw(raw) }
    }

    /// The raw pointer of a `ptr` parameter, without taking a reference:
    /// usable as an identity key even while the object is being destroyed.
    #[must_use]
    pub fn ptr(&self, name: &CStr) -> Option<*mut c_void> {
        self.read::<*mut c_void>(name)
    }

    /// An `int` parameter (libobs stores them as `long long`).
    #[must_use]
    pub fn int(&self, name: &CStr) -> Option<i64> {
        self.read::<i64>(name)
    }

    /// A `bool` parameter.
    #[must_use]
    pub fn bool(&self, name: &CStr) -> Option<bool> {
        self.read::<bool>(name)
    }
}

type Callback = Box<dyn FnMut(&CallData<'_>) + Send>;

/// A connected signal handler; dropping it disconnects.
#[derive(Debug)]
pub struct SignalConnection {
    handler: *mut signal_handler_t,
    signal: CString,
    callback: *mut Callback,
}

// SAFETY: the handler pointer is only passed back to libobs's thread-safe
// `signal_handler_disconnect`, and the callback is `Send`.
unsafe impl Send for SignalConnection {}

unsafe extern "C" fn trampoline(data: *mut c_void, calldata: *mut calldata_t) {
    // SAFETY: `data` is the boxed callback this connection registered; libobs does not
    // call it after `signal_handler_disconnect` returns, which happens before the box
    // is freed.
    let callback = unsafe { &mut *data.cast::<Callback>() };
    let call = CallData {
        raw: calldata,
        _call: PhantomData,
    };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(&call))).is_err() {
        log::error!("[obs-rs] a signal callback panicked");
    }
}

fn connect(
    handler: *mut signal_handler_t,
    signal: &CStr,
    callback: impl FnMut(&CallData<'_>) + Send + 'static,
) -> Option<SignalConnection> {
    if handler.is_null() {
        return None;
    }
    let callback: *mut Callback = Box::into_raw(Box::new(Box::new(callback)));
    // SAFETY: `handler` is live (checked non-null by the caller's source); the signal
    // name outlives the call (libobs copies it) and `callback` stays valid until
    // `Drop` disconnects.
    unsafe { signal_handler_connect(handler, signal.as_ptr(), Some(trampoline), callback.cast()) };
    Some(SignalConnection {
        handler,
        signal: signal.to_owned(),
        callback,
    })
}

/// Connects to a signal of libobs's global handler, e.g. `source_create`
/// or `source_destroy` (parameter `source`). `None` before libobs started.
pub fn connect_global(
    signal: &CStr,
    callback: impl FnMut(&CallData<'_>) + Send + 'static,
) -> Option<SignalConnection> {
    // SAFETY: no arguments; returns null before startup or libobs's handler.
    connect(unsafe { obs_get_signal_handler() }, signal, callback)
}

impl SourceRef {
    /// Connects to one of this source's signals, e.g. `audio_monitoring`
    /// (parameters `source`, `type`) or `mute` (`source`, `muted`). Drop the
    /// connection before the source is destroyed.
    pub fn connect_signal(
        &self,
        signal: &CStr,
        callback: impl FnMut(&CallData<'_>) + Send + 'static,
    ) -> Option<SignalConnection> {
        // SAFETY: the wrapper keeps the source alive for the call.
        let handler = unsafe { obs_source_get_signal_handler(self.as_ptr()) };
        connect(handler, signal, callback)
    }
}

impl Drop for SignalConnection {
    fn drop(&mut self) {
        // SAFETY: the handler is still live (see the module docs), the arguments match
        // the connection; afterwards libobs no longer calls the trampoline, so the box
        // can be freed.
        unsafe {
            signal_handler_disconnect(
                self.handler,
                self.signal.as_ptr(),
                Some(trampoline),
                self.callback.cast(),
            );
            drop(Box::from_raw(self.callback));
        }
        self.callback = ptr::null_mut();
    }
}
