#!/bin/sh
# Builds dist/grampad-windows.exe from a Mac or Linux machine.
# Needs: rustup target add x86_64-pc-windows-gnu, cargo-zigbuild and zig.
set -eu
cd "$(dirname "$0")/.."
T="${CARGO_TARGET_DIR:-target}"
# Keep the builder's home folder path out of the program.
export RUSTFLAGS="--remap-path-prefix=$PWD=/grampad --remap-path-prefix=$HOME=/home --remap-path-prefix=$T=/build"
cargo zigbuild --release --target x86_64-pc-windows-gnu --target-dir "$T"
mkdir -p dist
cp "$T/x86_64-pc-windows-gnu/release/grampad.exe" dist/grampad-windows.exe
echo "Made dist/grampad-windows.exe"
