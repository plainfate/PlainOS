#!/bin/sh
# 看 smoltcp 0.13 是否支持 std/alloc 特性，以及 busybox 有没有 wget。
set -u
curl -sS --max-time 30 https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/sm/ol/smoltcp | tail -1 | python3 -c "
import sys,json
d=json.loads(sys.stdin.read())
f=d.get('features',{})
print('has std:', 'std' in f, ' has alloc:', 'alloc' in f)
print('default:', f.get('default'))
print('alloc deps:', f.get('alloc'))
"
echo "--- busybox applets: wget/nc ---"
strings /mnt/d/plain/vendor/busybox.dynamic | grep -x -E 'wget|nc|nslookup|ping' | sort -u
