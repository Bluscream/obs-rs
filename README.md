# obs-rs

> Forked from [TakiMoysha/rust-obs-plugins](https://github.com/TakiMoysha/rust-obs-plugins),
> which was forked from [bennetthardwick/rust-obs-plugins](https://github.com/bennetthardwick/rust-obs-plugins).

A safe Rust wrapper around the [OBS Studio](https://github.com/obsproject/obs-studio)
plugin API for building sources, filters, and effects, plus a small set of
plugins built on top of it.

> **Status:** the wrapper API is incomplete and may change. Expect breakage.

## Compatibility

This crate supports the OBS Studio v30, v31, v32, and v33 release lines. A single
crate version targets a _range_ of supported OBS versions; you pick which one
to build against via a Cargo feature on `obs-rs` (and, on NixOS, the
matching dev shell).

| OBS Studio line | Cargo feature      | Nix dev shell               |
| --------------- | ------------------ | --------------------------- |
| v30 (≥ 30.2.3)  | `obs-30`           | `nix develop .#obs-v30`     |
| v31 (≥ 31.0.3)  | `obs-31`           | `nix develop .#obs-v31`     |
| v32 (≥ 32.1.0)  | `obs-32`           | `nix develop` (= `obs-v32`) |
| v33 (≥ 33.0.3)  | `obs-33` (default) | none yet (see below)        |

The workspace crates are currently versioned `0.1.0` and are not published from this
fork; depend on them via git (see [Usage](#usage)).

The default feature is `obs-33` — the latest stable OBS major. To build against
an older major, set `default-features = false` and pick exactly one `obs-XX`
feature in your plugin's `Cargo.toml`:

```toml
[dependencies]
obs-rs = { git = "https://github.com/Bluscream/obs-rs", branch = "frontend-api", default-features = false, features = ["obs-31"] }
```

Cargo features are additive, so if several `obs-XX` features end up enabled
(for example `cargo clippy --all-features`), the newest one wins. API that needs
a minimum OBS version is gated on `obs_NN_or_later` cfgs that `obs-rs`'s build
script derives from the selected major.

`obs-sys-rs`'s `build.rs` hard-errors if the selected feature doesn't match the
OBS major version checked out in `obs-sys-rs/obs-v{N}`, or — when detectable —
the major version of the libobs your machine will link against. Detection
sources, in order: `OBS_LIBRARY_MAJOR_VER` env var (always honored); on Linux
`pkg-config --modversion libobs` then `libobs.so.<major>` symlinks under
`LD_LIBRARY_PATH` / standard lib dirs; on macOS the bundled
`Info.plist` of the OBS install; on Windows the `DisplayVersion` value under
the OBS Studio uninstall registry key.

### Breaking changes in this fork

Compared with upstream, these APIs changed incompatibly (each fixed a crash or leak found on
OBS 33.0.3):

- `OutputRef::new`, `ServiceRef::new` and `ServiceRef::new_private` borrow their settings
  (`&DataObj`) instead of taking them by value; before, the settings were released before
  libobs read them.
- `Serviceable::create` no longer receives a `ServiceRef`: libobs calls it before the service
  can be referenced.
- `frontend::tbar_position()` returns `Option<i32>` (`None` outside studio mode);
  `set_tbar_position` / `release_tbar` return `false` outside studio mode. The range is
  `0..=1023`.
- `AsyncVideoSource` / `AsyncAudioSource` hold a weak reference; once the source is destroyed
  their pushes return `Error::NulPointer`, so worker threads can stop.
- `Vec2` / `Vec3` / `Vec4`: `dot`, `len` and `close` take `&self`.
- `AudioRenderSource::audio_render` receives an `AudioRenderContext` (mix buffers, e.g.
  `forward_child`) instead of `GlobalContext`. It registers an `OBS_SOURCE_AUDIO` source
  (normal mixer strip, filters and monitoring), not `OBS_SOURCE_COMPOSITE`; libobs refuses a
  source with both flags.
- `EnumActiveContext` / `EnumAllContext` report children to libobs (`enumerate`); they were
  empty markers that dropped libobs's callback.
- `VideoRenderContext` can no longer be constructed (or `Default`-ed) outside `video_render`,
  because `render_source` relies on running inside the render pass.

## Repository layout

| Path                     | Description                                      |
| ------------------------ | ------------------------------------------------ |
| `/`                      | `obs-rs` — the safe Rust wrapper crate           |
| `/obs-sys-rs`            | Raw `bindgen` bindings against `<obs/obs.h>`     |
| `/plugins/avatar-plugin` | Renders an avatar driven by keyboard/mouse input |
| `/plugins/frontend-dock-example` | Kitchen-sink example: Qt dock (via `qtrs`) exercising the frontend API and SDK |
| `/scripts`               | Python helper (`obsws-python`) that drives OBS over obs-websocket |
| `/cross/windows`         | Cross-compiling plugins for Windows x64 from Linux ([README](cross/windows/README.md)) |

### Frontend API

The `frontend-api` feature of `obs-rs` (on by default) wraps
`obs-frontend-api`, the OBS Studio UI library: frontend events, the
streaming service (`frontend::stream_target`,
`frontend::set_custom_stream_target`), docks, the Tools menu and more. It
turns on the `frontend` feature of `obs-sys-rs`, which generates the
`obs-frontend-api.h` bindings and links the library. Plugins that only use
libobs can turn it off with `default-features = false`.

`plugins/frontend-dock-example` shows a dock built with
[`qtrs`](https://crates.io/crates/qtrs) widgets. OBS owns the
`QApplication`, so the plugin never creates one; it builds its widget tree
in `post_load` and drops the Rust wrappers on `Event::Exit`, before OBS
destroys the main window. Building it needs Qt 6 development files
(`qmake6` on `PATH`) in addition to the OBS libraries.

## Usage

Add the wrapper to your plugin crate's `Cargo.toml`, replacing
`<module-name>` with your plugin's name:

```toml
[dependencies]
obs-rs = { git = "https://github.com/Bluscream/obs-rs", branch = "frontend-api" }
log = "0.4"

[lib]
name = "<module-name>"
crate-type = ["cdylib"]
```

The shape of a plugin is:

1. Create a struct that implements `Module`.
2. Create a struct that holds your source/filter state.
3. Implement the source traits you need.
4. Enable those traits in the module's `load` method.

```rust
use obs_rs::{
    prelude::*,
    source::*,
    obs_register_module,
    obs_string,
};

struct TestModule {
    context: ModuleRef,
}

struct TestSource;

impl Sourceable for TestSource {
    fn get_id() -> ObsString { obs_string!("test_source") }
    fn get_type() -> SourceType { SourceType::Filter }
    fn create(_create: &mut CreatableSourceContext<Self>, _source: SourceContext) -> Self { Self }
}

impl GetNameSource for TestSource {
    fn get_name() -> ObsString { obs_string!("Test Source") }
}

impl Module for TestModule {
    fn new(context: ModuleRef) -> Self { Self { context } }
    fn get_ctx(&self) -> &ModuleRef { &self.context }

    fn description() -> ObsString { obs_string!("A test source") }
    fn name() -> ObsString { obs_string!("Test Module") }
    fn author() -> ObsString { obs_string!("you") }

    fn load(&mut self, load_context: &mut LoadContext) -> bool {
        let source = load_context
            .create_source_builder::<TestSource>()
            .enable_get_name()
            .build();
        load_context.register_source(source);
        true
    }
}

obs_register_module!(TestModule);
```

> If your plugin spawns threads, signal them to stop from the `unload` method.

### Source traits

Each trait must be enabled on the source builder via the matching
`.enable_*()` call so OBS sees the corresponding callback.

| Trait                 | Description                         | Builder method             |
| :-------------------- | :---------------------------------- | :------------------------- |
| `GetNameSource`       | Display name of the source          | `.enable_get_name()`       |
| `GetWidthSource`      | Source width                        | `.enable_get_width()`      |
| `GetHeightSource`     | Source height                       | `.enable_get_height()`     |
| `VideoRenderSource`   | Video rendering                     | `.enable_video_render()`   |
| `AudioRenderSource`   | Audio rendering                     | `.enable_audio_render()`   |
| `UpdateSource`        | Settings updated                    | `.enable_update()`         |
| `GetPropertiesSource` | Define user-configurable properties | `.enable_get_properties()` |
| `GetDefaultsSource`   | Default values for settings         | `.enable_get_defaults()`   |
| `VideoTickSource`     | Per-video-frame tick                | `.enable_video_tick()`     |
| `ActivateSource`      | Source becomes active               | `.enable_activate()`       |
| `DeactivateSource`    | Source becomes inactive             | `.enable_deactivate()`     |
| `MouseClickSource`    | Mouse clicks                        | `.enable_mouse_click()`    |
| `MouseMoveSource`     | Mouse movement                      | `.enable_mouse_move()`     |
| `MouseWheelSource`    | Mouse wheel                         | `.enable_mouse_wheel()`    |
| `KeyClickSource`      | Keyboard events                     | `.enable_key_click()`      |
| `FocusSource`         | Focus changes                       | `.enable_focus()`          |
| `FilterVideoSource`   | Filter: process video data          | `.enable_filter_video()`   |
| `FilterAudioSource`   | Filter: process audio data          | `.enable_filter_audio()`   |

### Property types (`GetPropertiesSource`)

- `NumberProp` — integer or float; can render as a slider.
- `BoolProp` — checkbox.
- `TextProp` — text input (default, password, multiline).
- `ColorProp` — color picker.
- `PathProp` — file or directory picker.
- `ListProp` — dropdown (via `props.add_list`).
- `FontProp` — font selection.
- `EditableListProp` — editable list of strings or files.

### Logging

`obs_rs::log::Logger` bridges the [`log`](https://crates.io/crates/log) crate to
OBS's log, so records end up in the OBS log file instead of only on stdout.
Install it once in `load`, then use the normal `log` macros:

```rust
// in Module::load
let _ = obs_rs::log::Logger::new().init();

log::info!("audio level: {}", self.audio_level);
```

OBS only prints `debug` records in debug builds of OBS;
`Logger::new().with_promote_debug(true)` forwards `debug`/`trace` as `info`.

## Building and installing a plugin

```sh
cargo build --release
```

Then copy the resulting library into a per-user or per-machine plugin directory,
where `<module>` is the library's base name (`[lib] name`, without the `lib` prefix):

| Platform / install | Install location                                                                    |
| ------------------ | ----------------------------------------------------------------------------------- |
| Linux              | `~/.config/obs-studio/plugins/<module>/bin/64bit/lib<module>.so`                    |
| Linux (Flatpak)    | `~/.var/app/com.obsproject.Studio/config/obs-studio/plugins/<module>/bin/64bit/lib<module>.so` |
| Windows            | `%ProgramData%\obs-studio\plugins\<module>\<module>.dll` (flat; OBS 33+)              |
| macOS              | `~/Library/Application Support/obs-studio/plugins/<module>.plugin` (bundle)         |

On Windows, OBS 33 marks the older `<module>\bin\64bit\` layout "Legacy" and OBS 34 will stop
loading it ([OBS knowledge base](https://obsproject.com/kb/legacy-plugin-developer-info)). OBS
has not yet published the new Linux layout, so the Linux rows still use `bin/64bit`.
Only the Windows layout has been tested with this fork so far (OBS 32.1.2, 33.0.0 and 33.0.3);
check the OBS log (`Loaded Modules:`) to confirm a plugin was picked up.
The Flatpak build of OBS only loads plugins built against libraries compatible with its
runtime (notably its Qt 6), so build inside a matching environment.
For Windows, [`cross/windows`](cross/windows/README.md) builds the DLL on Linux.

## Development

The repo ships a Nix flake with one dev shell per supported OBS major. Each
shell pins both the libraries (`libobs`, `libobs-frontend-api`) and the
matching `obs-studio` package version, plus the rust toolchain and
`libclang` for `obs-sys-rs` bindgen:

```sh
cp .envrc.template .envrc          # if you use direnv
direnv allow                       # or: nix develop  (= obs-v32)
nix develop .#obs-v30              # target OBS v30
nix develop .#obs-v31              # target OBS v31
nix develop .#obs-v32              # target OBS v32 (also the default)
```

Each shell exports `OBS_LIBRARY_MAJOR_VER=<N>` so `obs-sys-rs`'s build script can
verify the linked libobs matches the selected `obs-XX` feature without you
having to think about it.

OBS **headers** come from per-version git submodules under `obs-sys-rs/`, not
from nixpkgs — the submodule pin is the OBS version this repo builds
against. Each major has its own pinned submodule:

```sh
git submodule update --init obs-sys-rs/obs-v30          # only v30
git submodule update --init obs-sys-rs/obs-v31          # only v31
git submodule update --init obs-sys-rs/obs-v32          # only v32
git submodule update --init obs-sys-rs/obs-v33          # only v33
git submodule update --init --recursive              # all four
```

To bump a major's pin to a newer release in the same line:

```sh
git -C obs-sys-rs/obs-v33 fetch --tags
git -C obs-sys-rs/obs-v33 checkout <tag>                 # e.g. 33.0.4
git add obs-sys-rs/obs-v33 && git commit
```

If the submodule for the _default_ major (`obs-v33`) isn't checked out,
`obs-sys-rs`'s `build.rs` falls back to its pre-generated bindings — fine for
casual builds, but the compatibility table above only applies to the pinned
submodule revision. Non-default majors (`obs-30`, `obs-31`, `obs-32`) require their
submodule to be initialized; there is no fallback for them.

The Nix dev shells still stop at v32: `nix develop` links OBS 32, so build with
`--no-default-features --features obs-32` there until the flake gains an `obs-v33` shell.

## License

Like [obs-studio](https://github.com/obsproject/obs-studio), this
project is licensed under GPL-2.0. See [LICENSE](./LICENSE).
