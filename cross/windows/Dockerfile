# Toolchain for cross-compiling obs-rs plugins to x86_64-pc-windows-msvc from Linux.
# cargo-xwin downloads the MSVC CRT + Windows SDK on first use (cache: XWIN_CACHE_DIR);
# aqtinstall fetches the MSVC build of Qt that matches the target OBS release. Pinned to a git
# revision: Qt 6.11 moved to per-toolchain repository directories (qt6_6111/qt6_6111_msvc2022_64),
# which the latest release (3.3.0) cannot read; revert to a release once one supports it.
FROM rust:1-slim-trixie
RUN apt-get update \
 && apt-get install -y --no-install-recommends clang lld llvm libclang-dev git ca-certificates \
      python3 python3-venv \
 && rm -rf /var/lib/apt/lists/* \
 && python3 -m venv /opt/aqt && /opt/aqt/bin/pip install --no-cache-dir \
      "aqtinstall @ git+https://github.com/miurahr/aqtinstall@4c759852b1108cc801d8e24979136b895b5155d4" \
 && rustup target add x86_64-pc-windows-msvc \
 && rustup component add clippy \
 && cargo install --locked cargo-xwin \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git
ENV PATH=/opt/aqt/bin:$PATH
