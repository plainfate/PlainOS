#!/bin/sh
# 看 smoltcp 0.13 的 SocketSet、tcp::Socket、Interface::poll 等 API。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
echo "--- socket mod ---"
ls "$D/src/socket"
echo "--- SocketSet ---"
grep -rn "pub struct SocketSet\|pub fn new\|pub fn add" "$D/src/socket/set.rs" 2>/dev/null | head -10
echo "--- Interface poll ---"
grep -n "pub fn poll\|pub fn add_socket\|pub fn routes_mut" "$D/src/iface/interface/mod.rs" | head -10
echo "--- tcp connect ---"
grep -n "pub fn connect\|pub fn state\|pub fn send_slice\|pub fn recv_slice" "$D/src/socket/tcp.rs" | head -12
