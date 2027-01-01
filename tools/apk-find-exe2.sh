#!/bin/sh
# 找带可执行文件的小包：看几个常见的小工具包是否在仓库里。
set -u
cd /tmp/alpine-aarch64
python3 - <<'EOF'
data = open('APKINDEX', 'r', encoding='utf-8', errors='replace').read()
blocks = data.split('\n\n')
want = ['hello', 'figlet', 'sl', 'bc', 'cowsay', 'fortune', 'tty-clock', 'oneko',
        'asciiquarium', 'pv', 'time', 'which', 'tput', 'xz', 'bzip2', 'gzip']
for b in blocks:
    d = {}
    for line in b.split('\n'):
        if ':' in line:
            k, v = line.split(':', 1)
            d[k] = v
    n = d.get('P', '')
    if n in want:
        print(f"{n:14s} V={d.get('V',''):14s} S={d.get('S',''):>8s} D={d.get('D','')}")
EOF
