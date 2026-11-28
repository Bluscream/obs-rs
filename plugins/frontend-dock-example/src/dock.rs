//! The "Rust Kitchen Sink" dock: a status label plus one button per entry
//! of [`crate::actions::ACTIONS`], so nothing changes OBS unless you click.
//!
//! # Widget lifetime
//!
//! qtrs wrappers keep Rust-side state (signal closures, the layout) that
//! assumes the widgets are still alive when the wrappers drop. OBS deletes
//! the dock when its main window goes away, so the wrappers are dropped on
//! `Event::Exit` (which fires before the main window is destroyed) and
//! deliberately leaked if the module unloads without ever seeing it.

use std::cell::RefCell;

use obs_rs::frontend::{self, OwnedQtPtr};
use qtrs::{AsWidget, FoundWidget, GridLayout, Label, PushButton, Widget, WidgetKind};

use crate::{DOCK_ID, LOG_PREFIX};

const DOCK_TITLE: &str = "Rust Kitchen Sink";
const STATUS_LABEL: &str = "status";
/// Button columns; one column made the dock taller than a 1440p screen.
const COLUMNS: usize = 2;

/// The Rust halves of the dock's widgets. Field order is drop order: the
/// layout (and the buttons with their closures) goes before the root.
struct DockUi {
    _layout: GridLayout,
    root: Widget,
}

thread_local! {
    // Qt widgets are UI-thread-only; every access happens on that thread.
    static DOCK: RefCell<Option<DockUi>> = const { RefCell::new(None) };
}

/// Shows `text` in the dock's status label and logs it.
pub fn set_status(text: &str) {
    log::info!("{LOG_PREFIX} {text}");
    DOCK.with_borrow(|dock| {
        let Some(dock) = dock else { return };
        if let Some(FoundWidget::Label(mut label)) = dock.root.find(WidgetKind::Label, STATUS_LABEL)
        {
            label.set_text(text);
        }
    });
}

/// The configured stream server, never the key.
pub fn describe_stream_target() -> String {
    match frontend::stream_target() {
        Some(target) => format!("Stream server: {}", target.server),
        None => "No streaming service configured.".to_owned(),
    }
}

fn build() -> DockUi {
    let mut root = Widget::new().build();
    let mut layout = GridLayout::with_parent(&root);

    let label = Label::new("Waiting for OBS to finish loading.").build();
    label.set_object_name(STATUS_LABEL);
    // The status label spans both columns above the buttons.
    layout.add(label, 0, 0, 1, 2);

    for (i, &(text, action)) in crate::actions::ACTIONS.iter().enumerate() {
        let button = PushButton::new(text)
            .on_clicked(move || set_status(&action()))
            .build();
        let row = i32::try_from(1 + i / COLUMNS).unwrap_or(i32::MAX);
        let col = i32::try_from(i % COLUMNS).unwrap_or(0);
        layout.add(button, row, col, 1, 1);
    }

    // OBS reparents the root into its QDockWidget and owns it from here on.
    root.set_has_parent();
    DockUi {
        _layout: layout,
        root,
    }
}

/// Builds the dock and hands it to OBS.
pub fn register() {
    let ui = build();
    // SAFETY: `root` is a live QWidget created on the UI thread, and
    // `set_has_parent` above stops qtrs from deleting it, so OBS becomes its
    // only owner.
    let widget = unsafe { OwnedQtPtr::from_raw(ui.root.widget_ptr().cast()) };
    match frontend::add_dock_by_id(DOCK_ID, DOCK_TITLE, widget) {
        Ok(true) => DOCK.set(Some(ui)),
        Ok(false) => {
            // OBS did not take the widget. `set_has_parent` means qtrs won't
            // delete it either, so this leaks one small unparented widget.
            log::warn!("{LOG_PREFIX} a dock with this id already exists");
        }
        Err(err) => log::error!("{LOG_PREFIX} invalid dock id or title: {err}"),
    }
}

/// Drops the Rust halves of the widgets while OBS's are still alive, and
/// stops any probe outputs.
pub fn release() {
    DOCK.take();
    crate::actions::release();
}

/// Called from `obs_module_unload`: without an `Exit` event the widgets may
/// already be gone, so leak the wrappers instead of touching freed objects.
pub fn leak() {
    if let Some(ui) = DOCK.take() {
        std::mem::forget(ui);
    }
}
