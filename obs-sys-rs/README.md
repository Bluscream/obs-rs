# obs-sys-rs

Raw [`bindgen`](https://github.com/rust-lang/rust-bindgen) bindings to the OBS Studio C API
(`libobs`, and optionally `obs-frontend-api`). Everything here is `unsafe` and mirrors the C
headers one to one; plugins should use the safe wrapper [`obs-rs`](../README.md) instead.

## Features

| Feature              | Effect                                                                                  |
| -------------------- | --------------------------------------------------------------------------------------- |
| `obs-30` … `obs-33`  | OBS major to build against; headers come from the `obs-v{N}` submodule. Default `obs-33`. |
| `frontend` (default) | Also generates `obs-frontend-api.h` bindings and links `obs-frontend-api` (the OBS Studio UI library). Turn it off for plugins that only use libobs, so they load in any libobs host. |

Pick exactly one `obs-XX` feature; if several are enabled, the newest wins.

## Build inputs

- **Headers:** the git submodule `obs-v{N}` for the selected major
  (`git submodule update --init obs-sys-rs/obs-v33`). Without the submodule of the
  default major, the pre-generated bindings in `generated/` are used; other majors need
  their submodule.
- **libclang** for bindgen, and [simde](https://github.com/simd-everywhere/simde) headers
  (`SIMDE_INCLUDE_DIR` if they are not on the default include path).
- **The OBS libraries to link:** found via `pkg-config` on Linux, the OBS install on
  macOS/Windows, or the import libraries described in
  [`cross/windows`](../cross/windows/README.md).

## Environment variables

| Variable                      | Meaning                                                                 |
| ----------------------------- | ----------------------------------------------------------------------- |
| `OBS_LIBRARY_MAJOR_VER`       | Major version of the libobs that will be linked; the build fails if it doesn't match the selected `obs-XX` feature. Always honored, otherwise detected (see the [root README](../README.md#compatibility)). |
| `DONT_USE_GENERATED_BINDINGS` | If set, a bindgen failure fails the build instead of falling back to `generated/bindings.rs`. |
| `SIMDE_INCLUDE_DIR`           | Extra include directory for the simde headers.                          |

A successful bindgen run for the default major with `frontend` enabled also refreshes
`generated/bindings.rs` in the source tree, so the fallback stays current.

The build script exports `OBS_TARGET_MAJOR` and `OBS_TARGET_VERSION` to the crate, so
dependents can tell which OBS release the bindings came from.

## License

GPL-2.0, like OBS Studio. See [LICENSE](../LICENSE).
