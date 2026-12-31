#!/bin/sh
# 看 smoltcp 0.13.0 的 features。
set -u
curl -sS --max-time 30 https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/sm/ol/smoltcp | tail -1 | python3 -c "import sys,json; d=json.loads(sys.stdin.read()); print(list(d.get('features',{}).keys()))"
