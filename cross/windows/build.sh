#!/usr/bin/env bash
# Cross-compiles an obs-rs plugin for Windows x64 (x86_64-pc-windows-msvc) on Linux, inside the
# image from ./Dockerfile. Run from the repository root.
#
#   OBS_DLL_DIR  directory holding obs.dll and obs-frontend-api.dll copied from the target OBS
#                install (bin\64bit); import libraries are generated from their export tables.
#   QT_VERSION   Qt version the target OBS ships (Qt6Core.dll's file version), default 6.11.1.
#   QT_ROOT      aqtinstall output directory (cached between runs), default /cache/qt.
#   XWIN_CACHE_DIR  cargo-xwin's MSVC CRT / Windows SDK cache, default /cache/xwin.
#   PLUGIN       workspace package to build, default frontend-dock-example.
#   XWIN_CMD     cargo-xwin subcommand, default build; e.g. `clippy` lints for the Windows
#                target (extra arguments go to it, such as `--all-targets -- -D warnings`)
#                and skips packaging.
#
# Extra arguments are passed to cargo (e.g. `--no-default-features --features obs-32`).
#
# Output: target/windows-dist/<module>/<module>.dll plus any Qt DLL it imports that OBS does not
# ship, in OBS 33's flat plugin layout. Copy <module>/ into %ProgramData%\obs-studio\plugins\.
set -euo pipefail

: "${OBS_DLL_DIR:?OBS_DLL_DIR must point at a directory with obs.dll and obs-frontend-api.dll}"
export QT_VERSION=${QT_VERSION:-6.11.1}
QT_ROOT=${QT_ROOT:-/cache/qt}
export XWIN_CACHE_DIR=${XWIN_CACHE_DIR:-/cache/xwin}
PLUGIN=${PLUGIN:-frontend-dock-example}
TARGET=x86_64-pc-windows-msvc
# Qt DLLs present in OBS 33's bin\64bit; anything else the plugin imports has to ship with it.
OBS_QT_DLLS=" Qt6Core.dll Qt6Gui.dll Qt6Network.dll Qt6Svg.dll Qt6Widgets.dll Qt6Xml.dll "
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

implib_dir=target/windows-implib
mkdir -p "$implib_dir"
for dll in obs.dll obs-frontend-api.dll; do
  name=${dll%.dll}
  {
    echo "LIBRARY $dll"
    echo "EXPORTS"
    llvm-readobj --coff-exports "$OBS_DLL_DIR/$dll" | sed -n 's/^ *Name: \(..*\)$/  \1/p'
  } > "$implib_dir/$name.def"
  llvm-dlltool -m i386:x86-64 -d "$implib_dir/$name.def" -l "$implib_dir/$name.lib"
  echo "import library $implib_dir/$name.lib: $(($(wc -l < "$implib_dir/$name.def") - 2)) exports"
done

export QT_MSVC_DIR="$QT_ROOT/$QT_VERSION/msvc2022_64"
if [[ ! -f $QT_MSVC_DIR/lib/Qt6UiTools.lib ]]; then
  aqt install-qt -O "$QT_ROOT" windows desktop "$QT_VERSION" win64_msvc2022_64 \
    --archives qtbase qttools
fi
shim_dir=$(mktemp -d)
trap 'rm -rf "$shim_dir"' EXIT
install -m 0755 "$here/qmake6" "$shim_dir/qmake6"
export PATH="$shim_dir:$PATH"

# obs-sys-rs: no libobs on the build host to probe, and fail loudly instead of falling back to
# the committed Linux bindings (Windows has 32-bit `long` and differently-typed enums).
export OBS_LIBRARY_MAJOR_VER=${OBS_LIBRARY_MAJOR_VER:-33} DONT_USE_GENERATED_BINDINGS=true
export RUSTFLAGS="${RUSTFLAGS:-} -L native=$PWD/$implib_dir"
XWIN_CMD=${XWIN_CMD:-build}
if [[ $XWIN_CMD != build ]]; then
  # Images built before the Dockerfile added clippy lack it; a no-op otherwise.
  [[ $XWIN_CMD != clippy ]] || rustup component add clippy
  exec cargo xwin "$XWIN_CMD" --release --target "$TARGET" -p "$PLUGIN" "$@"
fi
cargo xwin build --release --target "$TARGET" -p "$PLUGIN" "$@"

module=${PLUGIN//-/_}
dist="target/windows-dist/$module"
rm -rf "$dist"
mkdir -p "$dist"
cp "target/$TARGET/release/$module.dll" "$dist/"
for dep in $(llvm-readobj --coff-imports "$dist/$module.dll" | sed -n 's/^ *Name: \(Qt6.*\.dll\)$/\1/p'); do
  if [[ $OBS_QT_DLLS != *" $dep "* ]]; then
    cp "$QT_MSVC_DIR/bin/$dep" "$dist/"
    echo "bundled $dep (not shipped by OBS)"
  fi
done
echo "imports of $module.dll:"
llvm-readobj --coff-imports "$dist/$module.dll" | sed -n 's/^ *Name: \(.*\.dll\)$/  \1/p'
ls -l "$dist"
