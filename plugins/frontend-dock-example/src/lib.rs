//! The obs-rs kitchen sink: an OBS Studio plugin that exercises every
//! surface of the SDK.
//!
//! - `source`: an input implementing every source callback, every
//!   property type and a hotkey; `filter`: a GPU effect, async-video and
//!   audio filter; `push`: an async source fed from a worker thread.
//! - `output`: a raw output and an encoded output; `encoder`: internal
//!   audio and texture encoders; `service`: a service that never
//!   connects.
//! - `dock` / `actions`: a qtrs dock with a button per state-changing
//!   frontend call; `tour`: a read-only tour of every getter, run when OBS
//!   has loaded.
//! - Here: every frontend event is logged, a Tools menu item and action are
//!   added, and save/preload callbacks round-trip a counter through the
//!   scene collection.
//!
//! OBS owns the `QApplication`, so the plugin never creates one; it only
//! builds widgets on the UI thread (where `obs_module_post_load` runs).

mod actions;
mod dock;
mod encoder;
mod filter;
mod output;
mod push;
mod service;
mod source;
mod tour;

use std::ffi::CStr;

use obs_rs::data::DataObj;
use obs_rs::frontend::{self, Event, EventCallbackHandle, SaveCallbackHandle, SaveDirection};
use obs_rs::obs_register_module;
use obs_rs::prelude::*;

/// Dock id, also the prefix of every log line.
const DOCK_ID: &str = "frontend-dock-example";
const LOG_PREFIX: &str = "[kitchen-sink]";
/// Key of the counter the save callback stores in the scene collection.
const SAVE_KEY: &CStr = c"kitchen_sink_saves";

struct KitchenSinkModule {
    context: ModuleRef,
    events: Option<EventCallbackHandle>,
}

thread_local! {
    // Frontend registrations live on the UI thread; dropped on `Exit`.
    static SAVE_CALLBACKS: std::cell::RefCell<Vec<SaveCallbackHandle>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn on_save(data: &mut DataObj<'_>, direction: SaveDirection) {
    match direction {
        SaveDirection::Saving => {
            let saves = data.get_int(SAVE_KEY) + 1;
            data.set_int(SAVE_KEY, saves);
            log::info!("{LOG_PREFIX} scene collection saved ({saves} times)");
        }
        SaveDirection::Loading => {
            log::info!(
                "{LOG_PREFIX} scene collection loaded (saved {} times)",
                data.get_int(SAVE_KEY)
            );
        }
    }
}

fn on_event(event: Event) {
    log::info!("{LOG_PREFIX} frontend event: {event:?}");
    match event {
        Event::FinishedLoading => {
            dock::set_status(&tour::run());
        }
        Event::RecordingStarting
        | Event::RecordingStarted
        | Event::RecordingStopping
        | Event::RecordingStopped
        | Event::StreamingStarting
        | Event::StreamingStarted
        | Event::StreamingStopping
        | Event::StreamingStopped => dock::set_status(&format!("Last event: {event:?}")),
        Event::Exit => {
            log::info!("{LOG_PREFIX} OBS is exiting, releasing dock widgets and callbacks");
            dock::release();
            // The frontend API is destroyed right after `Exit`; unregister now.
            SAVE_CALLBACKS.take();
        }
        _ => {}
    }
}

fn register_frontend() {
    SAVE_CALLBACKS.set(vec![
        frontend::add_save_callback(on_save),
        frontend::add_preload_callback(|data, direction| {
            log::info!(
                "{LOG_PREFIX} preload ({direction:?}), counter {}",
                data.get_int(SAVE_KEY)
            );
        }),
    ]);
    if let Err(err) = frontend::add_tools_menu_item("Kitchen sink: run API tour", || {
        dock::set_status(&tour::run());
    }) {
        log::warn!("{LOG_PREFIX} tools menu item rejected: {err}");
    }
    match frontend::add_tools_menu_qaction("Kitchen sink (QAction)") {
        Ok(action) => log::info!("{LOG_PREFIX} tools QAction present: {}", action.is_some()),
        Err(err) => log::warn!("{LOG_PREFIX} tools QAction rejected: {err}"),
    }
    dock::register();
}

impl Module for KitchenSinkModule {
    fn new(context: ModuleRef) -> Self {
        Self {
            context,
            events: None,
        }
    }

    fn get_ctx(&self) -> &ModuleRef {
        &self.context
    }

    fn load(&mut self, load_context: &mut LoadContext) -> bool {
        let logger = obs_rs::log::Logger::new()
            .with_max_level(log::LevelFilter::Info)
            .with_promote_debug(false);
        if logger.init().is_err() {
            // Another plugin in this process already installed a `log` backend.
            eprintln!("{LOG_PREFIX} logger already initialised");
        }
        let source = source::info(load_context);
        load_context.register_source(source);
        let filter = filter::info(load_context);
        load_context.register_source(filter);
        let push = push::info(load_context);
        load_context.register_source(push);
        output::register(load_context);
        encoder::register(load_context);
        service::register(load_context);
        log::info!(
            "{LOG_PREFIX} registered; {}",
            encoder::describe_registration()
        );
        true
    }

    fn post_load(&mut self) {
        self.events = Some(frontend::add_event_callback(on_event));
        register_frontend();
    }

    fn unload(&mut self) {
        self.events = None;
        dock::leak();
    }

    fn description() -> &'static CStr {
        c"obs-rs kitchen sink: exercises every surface of the SDK."
    }

    fn name() -> &'static CStr {
        c"obs-rs Kitchen Sink"
    }

    fn author() -> &'static CStr {
        c"obs-rs contributors"
    }
}

obs_register_module!(KitchenSinkModule);
