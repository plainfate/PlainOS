#!/bin/sh
# 看 smoltcp SocketBuffer 别名、ManagedSlice alloc 变体、PollResult。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "SocketBuffer" "$D/src/socket/tcp.rs" | head -5
grep -rn "pub type SocketBuffer\|pub struct RingBuffer" "$D/src" | head -5
echo "--- managed ---"
M=$(find /root/.cargo/registry/src -maxdepth 2 -type d -name 'managed-*' | head -1); echo "$M"
grep -rn "pub enum ManagedSlice" -A 14 "$M/src/lib.rs" | head -20
echo "--- PollResult ---"
grep -n "pub enum PollResult" -A 10 "$D/src/iface/interface/mod.rs" | head -14
echo "--- socket set exports ---"
grep -n "SocketSet\|SocketStorage" "$D/src/iface/mod.rs" | head -6
echo "--- tcp State ---"
grep -n "pub enum State" -A 30 "$D/src/socket/tcp.rs" | head -36
