# Cross-compiling plugins for Windows x64

Builds an obs-rs plugin for `x86_64-pc-windows-msvc` on a Linux host, with no toolchain on the
Windows side:

- [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) supplies `clang-cl`, `lld-link` and
  the MSVC CRT / Windows SDK (downloaded on first run, cached in `XWIN_CACHE_DIR`).
- `obs.lib` and `obs-frontend-api.lib` are import libraries generated (`llvm-dlltool`) from the
  export tables of `obs.dll` / `obs-frontend-api.dll` copied from the target OBS install, so they
  match that release exactly.
- Qt comes from [aqtinstall](https://github.com/miurahr/aqtinstall) (MSVC 2022 build, `qtbase` +
  `qttools`). `qtrs`'s build script only runs `qmake6 -query`, so [`qmake6`](qmake6) is a shim
  answering those queries for the Windows Qt; no qtrs patch is needed.

## Matching the target OBS

Use the Qt version that OBS ships (the file version of `Qt6Core.dll` in
`C:\Program Files\obs-studio\bin\64bit`); OBS 33.0.3 ships Qt 6.11.1, the default here (OBS 32.1.2 ships Qt 6.8.3). A plugin
built against an older Qt 6 minor than the one OBS runs works; a newer one may not.

## Build

```bash
docker build -t obsrs-xwin cross/windows
docker run --rm -v "$PWD":/src -w /src \
  -v /path/to/obs-dlls:/obs-dll:ro -e OBS_DLL_DIR=/obs-dll \
  -v obsrs-xwin-cache:/cache \
  obsrs-xwin bash cross/windows/build.sh
```

The `obs-sys-rs/obs-v33` submodule must be checked out. `PLUGIN` selects the package
(default `frontend-dock-example`), `QT_VERSION` the Qt release. For an OBS 32 target, pass
`--no-default-features --features obs-32` as arguments to `build.sh` and set
`OBS_LIBRARY_MAJOR_VER=32` and `QT_VERSION=6.8.3`. By default `build.sh` targets OBS 33
(`OBS_LIBRARY_MAJOR_VER=33`, `QT_VERSION=6.11.1`) and always runs bindgen
(`DONT_USE_GENERATED_BINDINGS=true`).

The result is `target/windows-dist/<module>/`, in the flat layout OBS 33 expects in its
per-machine plugin directory:

```
%ProgramData%\obs-studio\plugins\<module>\<module>.dll
%ProgramData%\obs-studio\plugins\<module>\data\…        (only if the plugin has data files)
```

`<module>` must equal the DLL's base name (`frontend_dock_example`). The older
`<module>\bin\64bit\<module>.dll` layout still loads in OBS 33 but its Plug-in Manager marks
it "Legacy", and OBS 34 will stop loading it
([OBS knowledge base](https://obsproject.com/kb/legacy-plugin-developer-info)); remove an old
`bin\` folder when upgrading. Any Qt DLL the plugin imports that OBS does not ship is copied
next to the plugin DLL, where Windows looks for it first. The dock example only imports `Qt6Core`, `Qt6Gui` and
`Qt6Widgets`, which OBS provides.
