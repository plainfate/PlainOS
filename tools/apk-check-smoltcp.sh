#!/bin/sh
# 看 TUNA 的 crates.io 索引里 smoltcp 有哪些版本。
set -u
curl -sS --max-time 30 https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/sm/ol/smoltcp | tail -3 | head -c 600
echo
echo "--- try http mirror for alpine ---"
curl -sS -I --max-time 20 http://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main/aarch64/APKINDEX.tar.gz | head -5
