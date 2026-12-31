#!/bin/sh
# 看 smoltcp SocketSet 定义位置与 Interface::poll 签名。
set -u
D=/root/.cargo/registry/src/mirrors.tuna.tsinghua.edu.cn-4dc01642fd091eda/smoltcp-0.13.1
grep -rn "pub struct SocketSet" "$D/src" | head -3
echo "--- poll ---"
sed -n '460,490p' "$D/src/iface/interface/mod.rs"
echo "--- socket mod exports ---"
grep -n "pub use\|pub mod" "$D/src/socket/mod.rs" | head -20
