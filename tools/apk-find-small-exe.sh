#!/bin/sh
# 找 Alpine main 里"小、只依赖 musl、带可执行文件"的包，用来验证 apk 装的软件能跑。
set -u
cd /tmp/alpine-aarch64
python3 - <<'EOF'
import re
data = open('APKINDEX', 'r', encoding='utf-8', errors='replace').read()
blocks = data.split('\n\n')
out = []
for b in blocks:
    d = {}
    for line in b.split('\n'):
        if ':' in line:
            k, v = line.split(':', 1)
            d[k] = v
    name = d.get('P', '')
    if not name or name in ('busybox', 'apk-tools'):
        continue
    deps = d.get('D', '')
    size = int(d.get('S', '0') or 0)
    # 只依赖 musl 的小包
    if deps and deps != 'so:libc.musl-aarch64.so.1':
        continue
    if size == 0 or size > 60000:
        continue
    out.append((size, name, d.get('V',''), deps))
out.sort()
for s, n, v, dp in out[:25]:
    print(f"{s:6d}  {n:28s} {v:14s} D={dp}")
EOF
