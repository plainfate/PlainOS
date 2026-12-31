#!/bin/sh
# 看看能不能直接用 curl 从中科大镜像取 aarch64-unknown-uefi 的 rust-std 组件。
set -u
BASE=https://mirrors.ustc.edu.cn/rust-static/dist
echo "--- channel manifest ---"
curl -sS --max-time 20 -o /tmp/channel-rust-1.101.0.toml "$BASE/channel-rust-1.101.0.toml" && echo "got manifest $(ls -l /tmp/channel-rust-1.101.0.toml | awk '{print $5}')"
grep -A3 'target = "aarch64-unknown-uefi"' /tmp/channel-rust-1.101.0.toml | head -10
