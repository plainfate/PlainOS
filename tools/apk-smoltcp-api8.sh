#!/bin/sh
# 看 tcp::Socket::connect 的签名与 Interface::context。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
sed -n '990,1030p' "$D/src/socket/tcp.rs"
echo "--- context ---"
grep -n "pub fn context" -A 4 "$D/src/iface/interface/mod.rs" | head -8
echo "--- udp ---"
grep -n "pub fn new\|pub fn bind\|pub fn send_slice\|pub fn recv_slice" "$D/src/socket/udp.rs" | head -10
