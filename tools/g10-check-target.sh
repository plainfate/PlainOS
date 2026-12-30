#!/bin/sh
# G10：确认 Rust 目标是否装好。
set -u
export PATH="/root/.cargo/bin:$PATH"
echo "--- installed targets ---"
rustup target list --installed
echo "--- aarch64-unknown-linux-musl present? ---"
rustup target list --installed | grep -c aarch64-unknown-linux-musl || true
