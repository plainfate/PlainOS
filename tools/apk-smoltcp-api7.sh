#!/bin/sh
# 看 Interface 的地址/路由 API。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "pub fn update_ip_addrs\|pub fn add_ip_address\|pub fn routes_mut\|pub fn set_any_ip" "$D/src/iface/interface/mod.rs" | head
echo "--- routes ---"
grep -n "pub fn add_default_ipv4_route\|pub fn add_ipv4_route" "$D/src/iface/route.rs" | head
echo "--- iface methods near update_ip_addrs ---"
grep -n "pub fn update_ip_addrs" -A 12 "$D/src/iface/interface/mod.rs" | head -20
