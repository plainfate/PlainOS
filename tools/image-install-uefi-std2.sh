#!/bin/sh
# 把解压出来的 aarch64-unknown-uefi rust-std 放进工具链目录。
set -eu
SYSROOT=$(/root/.cargo/bin/rustc --print sysroot)
DEST="$SYSROOT/lib/rustlib/aarch64-unknown-uefi"
SRC=/tmp/rust-std-uefi/rust-std-1.101.0-aarch64-unknown-uefi/rust-std-aarch64-unknown-uefi/lib/rustlib/aarch64-unknown-uefi
echo "sysroot: $SYSROOT"
ls -l "$SRC/lib" | head -5
rm -rf "$DEST"
mkdir -p "$DEST"
cp -a "$SRC/." "$DEST/"
ls "$DEST/lib" | head -5
echo "--- rustc check ---"
/root/.cargo/bin/rustc --print target-libdir --target aarch64-unknown-uefi
ls "$( /root/.cargo/bin/rustc --print target-libdir --target aarch64-unknown-uefi )" | head -5
