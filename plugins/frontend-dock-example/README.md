# frontend-dock-example

A minimal OBS Studio plugin that

- registers a dock ("Rust Dock Example") built from [`qtrs`](https://crates.io/crates/qtrs)
  widgets: a status label and a button that shows the configured stream server, and
- logs the frontend's streaming and recording lifecycle events.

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
copy `target/windows-dist/frontend_dock_example` into `%ProgramData%\obs-studio\plugins\`.
The Windows build loads in OBS 32.1.2 (Qt 6.8.3) and 33.0.3 (Qt 6.11.1) and registers the
**Rust Dock Example** dock (Docks menu).

## Notes

- OBS owns the `QApplication`; the plugin only creates widgets, on the UI thread.
- Build against a Qt 6 that is not newer than the one OBS runs with. A Qt from a newer
  minor release can pull in symbols the running Qt doesn't have.
- qtrs wrappers must be dropped while the widgets still exist, so the plugin drops them on
  `Event::Exit` and leaks them if the module unloads without that event.
