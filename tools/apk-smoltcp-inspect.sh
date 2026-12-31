#!/bin/sh
# 看 smoltcp 0.13.1 的 Device trait 与相关结构。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
ls "$D/src/phy"
echo "--- Device trait ---"
grep -rn "pub trait Device" "$D/src" | head
