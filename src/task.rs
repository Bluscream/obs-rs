//! Running closures on libobs task queues.
//!
//! Widgets and most frontend calls are only valid on OBS Studio's UI
//! thread, while network or disk work belongs on a worker thread. A worker
//! hands its result back with [`queue_ui_task`](crate::task::queue_ui_task),
//! which runs the closure on the UI thread the next time its event loop
//! spins.

use std::ffi::c_void;

use obs_sys_rs::{obs_queue_task, obs_task_type, obs_task_type_OBS_TASK_UI};

type Task = Box<dyn FnOnce() + Send + 'static>;

/// Queues `task` to run once on OBS Studio's UI thread and returns at once.
///
/// Safe to call from any thread. If OBS has no UI task handler (it was
/// never set, or the frontend is shutting down) libobs logs an error and
/// drops the request; the closure then never runs and its captures leak.
pub fn queue_ui_task<F: FnOnce() + Send + 'static>(task: F) {
    queue(obs_task_type_OBS_TASK_UI, Box::new(task));
}

fn queue(kind: obs_task_type, task: Task) {
    // Double box: `Box<dyn FnOnce>` is a fat pointer and the C side takes one `void *`.
    let param = Box::into_raw(Box::new(task)).cast::<c_void>();
    // SAFETY: `run_task` matches `obs_task_t`; `param` is a leaked `Box<Task>` that
    // `run_task` reclaims exactly once. `wait = false` never blocks this thread.
    unsafe { obs_queue_task(kind, Some(run_task), param, false) };
}

unsafe extern "C" fn run_task(param: *mut c_void) {
    // SAFETY: `param` is the `Box<Task>` leaked in `queue`, handed back by libobs once.
    let task = unsafe { Box::from_raw(param.cast::<Task>()) };
    // A panic must not unwind into C.
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).is_err() {
        log::error!("[obs-rs] a queued task panicked");
    }
}
