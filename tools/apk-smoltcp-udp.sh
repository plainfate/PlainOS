#!/bin/sh
# 确认 smoltcp 0.13 里 PacketMetadata / PacketBuffer 的导出路径。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -n "PacketMetadata\|PacketBuffer" "$D/src/socket/udp.rs" | head -12
echo "--- socket mod exports ---"
grep -n "pub use" "$D/src/socket/mod.rs" | head -20
echo "--- socket udp re-export ---"
grep -n "pub use\|^use " "$D/src/socket/udp.rs" | head -12
