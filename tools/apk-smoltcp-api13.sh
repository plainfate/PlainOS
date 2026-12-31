#!/bin/sh
# 定位 IpEndpoint/IpListenEndpoint/IpCidr 定义与 UdpMetadata 的 From。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -rn "IpEndpoint\b" "$D/src/wire/mod.rs" | head -8
grep -rn "struct IpEndpoint\|struct IpListenEndpoint\|struct IpCidr" "$D/src" | head -8
grep -rn "for UdpMetadata" "$D/src" | head -8
grep -rn "impl From<IpEndpoint>" -A 10 "$D/src/socket/udp.rs" | head -14
grep -rn "pub const fn new(addr: IpAddress, prefix_len" "$D/src" | head -4
grep -rn "pub fn v4(" "$D/src/wire/ip.rs" | head -4
