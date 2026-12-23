#!/usr/bin/env bash
# Cross-compiles NOVA Explorer for Windows (x86_64-pc-windows-gnu) using the
# user-space llvm-mingw toolchain. Used by Phase 8 release packaging.
set -euo pipefail
source /home/user/.local/gpui-env.sh
export PATH="$HOME/.cargo/bin:$HOME/.local/opt/llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64/bin:$PATH"
cd /home/user/nova-explorer
echo "== toolchain =="
x86_64-w64-mingw32-gcc --version | head -1
rustup target list --installed | grep windows
echo "== building release for x86_64-pc-windows-gnu =="
# Memory-lean release overrides for the 1.9 GB build sandbox: the tuned
# profile in Cargo.toml (codegen-units=1, thin LTO) needs multiple GB for
# the `windows` mega-crate and stalls in direct reclaim here. Opt-level=3
# and strip stay on; documented in DEVELOPMENT.md (Phase 8).
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_LTO=off
cargo build --release --target x86_64-pc-windows-gnu --jobs 1 --offline
echo "== artifact =="
ls -la target/x86_64-pc-windows-gnu/release/nova-explorer.exe
file target/x86_64-pc-windows-gnu/release/nova-explorer.exe
echo "WINDOWS_BUILD_OK"
