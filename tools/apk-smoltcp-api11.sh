#!/bin/sh
# 看 smoltcp RingBuffer::new、tcp Socket 状态查询与关闭、IpEndpoint/IpListenEndpoint 字段。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
echo "--- RingBuffer::new ---"
grep -n "pub fn new" -A 12 "$D/src/storage/ring_buffer.rs" | head -20
echo "--- tcp helpers ---"
grep -n "pub fn can_recv\|pub fn can_send\|pub fn may_recv\|pub fn may_send\|pub fn close\|pub fn abort\|pub fn is_open\|pub fn is_active\|pub fn local_endpoint\|pub fn remote_endpoint" "$D/src/socket/tcp.rs" | head -20
echo "--- IpEndpoint ---"
grep -n "pub struct IpEndpoint" -A 8 "$D/src/wire/ip.rs" | head -14
grep -n "pub struct IpListenEndpoint" -A 12 "$D/src/wire/ip.rs" | head -16
echo "--- udp send_slice ---"
sed -n '370,420p' "$D/src/socket/udp.rs"
