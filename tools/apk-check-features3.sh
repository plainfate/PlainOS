#!/bin/sh
# 看 smoltcp 0.13 索引记录的 features2 / deps（alloc 相关）。
set -u
curl -sS --max-time 30 https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/sm/ol/smoltcp | tail -1 | python3 -c "
import sys,json
d=json.loads(sys.stdin.read())
print('features keys sample:', sorted(list(d.get('features',{}).keys()))[:10])
print('features2:', d.get('features2'))
print('deps:', [x['name'] for x in d.get('deps',[])])
"
