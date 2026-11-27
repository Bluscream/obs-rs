//! Example OBS Studio plugin: a dock built with [`qtrs`] widgets and a log
//! of the frontend's streaming / recording lifecycle events.
//!
//! OBS owns the `QApplication`, so the plugin never creates one — it only
//! builds a `QWidget` tree on the UI thread (where `obs_module_post_load`
//! runs) and hands the root widget to [`frontend::add_dock_by_id`].
//!
//! # Widget lifetime
//!
//! qtrs wrappers keep Rust-side state (signal closures, the layout) that
//! assumes the widgets are still alive when the wrappers drop. OBS deletes
//! the dock when its main window goes away, so the wrappers are dropped on
//! [`Event::Exit`] — which fires before the main window is destroyed — and
//! deliberately leaked if the module unloads without ever seeing it.

use std::cell::RefCell;
use std::ffi::CStr;

use obs_rs::frontend::{self, Event, EventCallbackHandle, OwnedQtPtr};
use obs_rs::obs_register_module;
use obs_rs::prelude::*;
use qtrs::{AsWidget, FoundWidget, Label, PushButton, VBoxLayout, Widget, WidgetKind};

const DOCK_ID: &str = "frontend-dock-example";
const DOCK_TITLE: &str = "Rust Dock Example";
const STATUS_LABEL: &str = "status";

/// The Rust halves of the dock's widgets. Field order is drop order: the
/// layout (and the button with its click closure) goes before the root.
struct DockUi {
    _layout: VBoxLayout,
    root: Widget,
}

thread_local! {
    // Qt widgets are UI-thread-only; every access happens on that thread.
    static DOCK: RefCell<Option<DockUi>> = const { RefCell::new(None) };
}

fn set_status(text: &str) {
    DOCK.with_borrow(|dock| {
        let Some(dock) = dock else { return };
        if let Some(FoundWidget::Label(mut label)) = dock.root.find(WidgetKind::Label, STATUS_LABEL)
        {
            label.set_text(text);
        }
    });
}

fn describe_stream_target() -> String {
    // Deliberately shows only the server: the stream key is a secret.
    match frontend::stream_target() {
        Some(target) => format!("Stream server: {}", target.server),
        None => "No streaming service configured.".to_owned(),
    }
}

fn build_dock() -> DockUi {
    let mut root = Widget::new().build();
    let mut layout = VBoxLayout::with_parent(&root);

    let label = Label::new("Waiting for OBS to finish loading.").build();
    label.set_object_name(STATUS_LABEL);
    layout.add(label);

    let button = PushButton::new("Show stream server")
        .on_clicked(|| {
            let text = describe_stream_target();
            log::info!("[{DOCK_ID}] button clicked: {text}");
            set_status(&text);
        })
        .build();
    layout.add(button);

    // OBS reparents the root into its QDockWidget and owns it from here on.
    root.set_has_parent();
    DockUi {
        _layout: layout,
        root,
    }
}

fn register_dock() {
    let ui = build_dock();
    // SAFETY: `root` is a live QWidget created on the UI thread, and
    // `set_has_parent` above stops qtrs from deleting it, so OBS becomes its
    // only owner.
    let widget = unsafe { OwnedQtPtr::from_raw(ui.root.widget_ptr().cast()) };
    match frontend::add_dock_by_id(DOCK_ID, DOCK_TITLE, widget) {
        Ok(true) => DOCK.set(Some(ui)),
        Ok(false) => {
            // OBS did not take the widget. `set_has_parent` means qtrs won't
            // delete it either, so this leaks one small unparented widget.
            log::warn!("[{DOCK_ID}] a dock with this id already exists");
        }
        Err(err) => log::error!("[{DOCK_ID}] invalid dock id or title: {err}"),
    }
}

fn on_event(event: Event) {
    match event {
        Event::StreamingStarting
        | Event::StreamingStarted
        | Event::StreamingStopping
        | Event::StreamingStopped
        | Event::RecordingStarting
        | Event::RecordingStarted
        | Event::RecordingStopping
        | Event::RecordingStopped => {
            log::info!("[{DOCK_ID}] frontend event: {event:?}");
            set_status(&format!("Last event: {event:?}"));
        }
        Event::FinishedLoading => {
            log::info!("[{DOCK_ID}] OBS finished loading");
            set_status(&describe_stream_target());
        }
        Event::Exit => {
            log::info!("[{DOCK_ID}] OBS is exiting, releasing dock widgets");
            DOCK.take();
        }
        _ => {}
    }
}

struct DockExampleModule {
    context: ModuleRef,
    events: Option<EventCallbackHandle>,
}

impl Module for DockExampleModule {
    fn new(context: ModuleRef) -> Self {
        Self {
            context,
            events: None,
        }
    }

    fn get_ctx(&self) -> &ModuleRef {
        &self.context
    }

    fn load(&mut self, _load_context: &mut LoadContext) -> bool {
        if obs_rs::log::Logger::new().init().is_err() {
            // Another plugin in this process already installed a `log` backend.
            eprintln!("[{DOCK_ID}] logger already initialised");
        }
        true
    }

    fn post_load(&mut self) {
        self.events = Some(frontend::add_event_callback(on_event));
        register_dock();
    }

    fn unload(&mut self) {
        self.events = None;
        // Without an Exit event the widgets may already be gone; leak the
        // wrappers instead of letting them touch freed Qt objects.
        if let Some(ui) = DOCK.take() {
            std::mem::forget(ui);
        }
    }

    fn description() -> &'static CStr {
        c"Example dock built with qtrs that logs frontend streaming events."
    }

    fn name() -> &'static CStr {
        c"Frontend Dock Example"
    }

    fn author() -> &'static CStr {
        c"obs-rs contributors"
    }
}

obs_register_module!(DockExampleModule);
