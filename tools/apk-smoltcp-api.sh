#!/bin/sh
# 看 smoltcp 0.13 的 Interface、SocketSet、Config 的签名。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
echo "--- Interface::new ---"
grep -n "pub fn new" "$D/src/iface/interface/mod.rs" | head -5
echo "--- SocketSet::new ---"
grep -n "pub fn new" "$D/src/socket/mod.rs" "$D/src/socket/set.rs" 2>/dev/null | head -5
echo "--- Config ---"
grep -n "pub struct Config" -A 20 "$D/src/iface/interface/mod.rs" | head -25
