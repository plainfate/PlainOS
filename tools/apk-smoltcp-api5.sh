#!/bin/sh
# 看 smoltcp 0.13 tcp::Socket::new / udp::Socket::new / dns::Socket::new 的签名。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "pub fn new" "$D/src/socket/tcp.rs" | head -3
sed -n '790,860p' "$D/src/socket/tcp.rs"
echo "--- udp ---"
grep -n "pub fn new" "$D/src/socket/udp.rs" | head -3
echo "--- dns ---"
grep -n "pub fn new\|pub fn add_server\|pub fn start_query\|pub fn get_query_result" "$D/src/socket/dns.rs" | head -8
