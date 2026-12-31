#!/bin/sh
# 找 rust-std 的 aarch64-unknown-uefi 条目。
set -u
grep -n 'pkg.rust-std.target.aarch64-unknown-uefi' /tmp/channel-rust-1.101.0.toml | head -3
L=$(grep -n '^\[pkg.rust-std.target.aarch64-unknown-uefi\]' /tmp/channel-rust-1.101.0.toml | head -1 | cut -d: -f1)
if [ -n "$L" ]; then
  E=$((L+8))
  sed -n "${L},${E}p" /tmp/channel-rust-1.101.0.toml
fi
