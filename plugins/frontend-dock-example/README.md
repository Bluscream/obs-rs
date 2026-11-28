# frontend-dock-example

The kitchen-sink example of obs-rs for OBS Studio 33: one plugin that exercises as much of
the SDK as possible, so a single click test covers the API against a real OBS.

- **Dock** "Rust Dock Example", built from [`qtrs`](https://crates.io/crates/qtrs) widgets: a
  status label and 26 buttons in two columns. Each button calls one part of the frontend API
  and reports in the label what OBS actually did (not just that it was requested):
  - outputs: start/stop streaming, recording (pause/resume, chapter, split file), replay
    buffer (save replay), virtual camera; show the stream server (never the key)
  - scenes and studio mode: next scene, studio mode, preview next scene + transition (T-bar),
    cycle transition and duration, preview rendering, windowed projector
  - frontend misc: screenshot, deferred save, video reset, add/remove a canvas, API tour
  - SDK types: a kitchen sink source and filter, raw and encoded outputs, encoder probes and
    a kitchen sink service
- **Event log:** every frontend event (streaming, recording, scenes, exit, …) goes to the OBS log.

| Module         | What it registers or does                                  |
| -------------- | ---------------------------------------------------------- |
| `dock.rs`      | the dock widgets and button layout                         |
| `actions.rs`   | the button handlers (frontend API calls)                   |
| `tour.rs`      | "Run API tour": read-only calls, results in the OBS log    |
| `source.rs`, `filter.rs`, `push.rs` | kitchen sink source/filter, async push handles |
| `output.rs`, `encoder.rs`, `service.rs` | raw/encoded outputs, encoder and service probes |

Some buttons depend on OBS's state and say so instead of failing silently: pause needs a
recording with its own encoder, the preview stays on in studio mode, and the replay buffer
must be enabled in **Settings → Output**.

> [!WARNING]
> "Start/stop streaming" streams to whatever server is configured in OBS. Point OBS at a
> test server first.

## Build

Needs the OBS 33 libraries (`libobs`, `libobs-frontend-api`), libclang for bindgen and the
Qt 6 widgets development files (`qmake6` on `PATH`; `qtrs` also links `Qt6UiTools`).

```bash
git submodule update --init obs-sys-rs/obs-v33
cargo build --release -p frontend-dock-example
```

Copy `target/release/libfrontend_dock_example.so` to
`~/.config/obs-studio/plugins/frontend_dock_example/bin/64bit/` (Flatpak OBS:
`~/.var/app/com.obsproject.Studio/config/obs-studio/plugins/frontend_dock_example/bin/64bit/`)
and restart OBS. The Linux install has not been tested yet; check the OBS log's
`Loaded Modules:` list.

For Windows, cross-compile from Linux with [`cross/windows`](../../cross/windows/README.md) and
copy `target/windows-dist/frontend_dock_example` into `%ProgramData%\obs-studio\plugins\`
(OBS 33's flat layout: `plugins\frontend_dock_example\frontend_dock_example.dll`).
Tested on Windows with OBS 33.0.3 (Qt 6.11.1): every button clicked, no crashes. Open the dock
from the **Docks** menu.

## Notes

- OBS owns the `QApplication`; the plugin only creates widgets, on the UI thread.
- Build against a Qt 6 that is not newer than the one OBS runs with. A Qt from a newer
  minor release can pull in symbols the running Qt doesn't have.
- qtrs wrappers must be dropped while the widgets still exist, so the plugin drops them on
  `Event::Exit` and leaks them if the module unloads without that event.
