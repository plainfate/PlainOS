#!/bin/sh
# 看 Interface 结构体字段与 Config 字段（是否有 hardware_addr / ipv4_addr）。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "pub struct Interface" -A 30 "$D/src/iface/interface/mod.rs" | head -40
echo "--- Config fields ---"
sed -n '160,260p' "$D/src/iface/interface/mod.rs" | grep -n "pub " | head -30
