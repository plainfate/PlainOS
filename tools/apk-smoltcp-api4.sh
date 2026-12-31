#!/bin/sh
# 看 smoltcp 0.13 SocketSet::new/add 与 iface Config 的用法。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
sed -n '40,120p' "$D/src/iface/socket_set.rs"
echo "--- interface new / config fields ---"
sed -n '160,230p' "$D/src/iface/interface/mod.rs"
