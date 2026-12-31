#!/bin/sh
# 看 smoltcp udp::Socket 的访问器。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "pub fn " "$D/src/socket/udp.rs" | head -30
