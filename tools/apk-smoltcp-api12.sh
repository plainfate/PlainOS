#!/bin/sh
# 确认 IpEndpoint / IpListenEndpoint / IpCidr / HardwareAddress / UdpMetadata 的定义。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -rn "pub struct IpEndpoint" -A 8 "$D/src" | head -12
grep -rn "pub struct IpListenEndpoint" -A 10 "$D/src" | head -14
grep -rn "pub enum HardwareAddress" -A 8 "$D/src" | head -12
grep -rn "pub struct UdpMetadata" -A 12 "$D/src" | head -16
grep -rn "pub struct IpCidr" -A 6 "$D/src" | head -10
grep -rn "impl.*From<IpEndpoint> for UdpMetadata\|pub fn new(addr: IpAddress, prefix_len" "$D/src" | head -5
