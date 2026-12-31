#!/bin/sh
# 看 smoltcp udp::PacketBuffer::new 与 PacketMetadata::EMPTY。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "pub fn new" -A 14 "$D/src/socket/udp.rs" | head -22
grep -n "pub const EMPTY" -B 3 -A 6 "$D/src/wire/udp.rs" | head -14
grep -n "pub fn new" -A 10 "$D/src/socket/udp.rs" | sed -n '1,5p'
grep -rn "pub struct PacketMetadata" -A 6 "$D/src/wire/udp.rs" | head -10
grep -rn "pub fn v4(" -A 3 "$D/src/wire/ip.rs" | head -6
grep -rn "pub fn new(addr: IpAddress, prefix_len" -A 3 "$D/src/wire/ip.rs" | head -6
