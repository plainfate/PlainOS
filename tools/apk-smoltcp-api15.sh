#!/bin/sh
# 看 smoltcp udp PacketBuffer / PacketMetadata 定义。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -rn "pub struct PacketBuffer" "$D/src" | head -3
grep -rn "pub struct PacketMetadata" "$D/src" | head -3
grep -rn "PacketMetadata::EMPTY\|pub const EMPTY" "$D/src/socket/udp.rs" "$D/src/wire/udp.rs" | head -5
grep -rn "impl.*PacketBuffer" -A 40 "$D/src/socket/udp.rs" | grep -n "pub fn new" -A 10 | head -14
