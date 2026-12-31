#!/bin/sh
# 看 smoltcp 0.13 的缓冲区类型、SocketSet 存储、DeviceCapabilities 字段。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
echo "--- tcp::Socket::new ---"
sed -n '545,575p' "$D/src/socket/tcp.rs"
echo "--- tcp::SocketBuffer ---"
grep -n "pub struct SocketBuffer\|pub type RingBuffer\|impl.*SocketBuffer" "$D/src/socket/tcp.rs" "$D/src/storage/ring_buffer.rs" | head -10
echo "--- ManagedSlice ---"
grep -rn "pub enum ManagedSlice" -A 12 "$D/src/storage/" | head -20
echo "--- DeviceCapabilities ---"
grep -n "pub struct DeviceCapabilities" -A 30 "$D/src/phy/mod.rs" | head -40
echo "--- socket set Vec ---"
sed -n '1,40p' "$D/src/iface/socket_set.rs"
