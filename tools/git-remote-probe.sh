#!/bin/sh
# 看 NAS 这台机器通不通，常见端口有没有开。
set -u
echo "--- ping ---"
ping -c 2 -W 2 192.168.31.174 2>&1 | tail -3
for p in 22 80 443 2222 3000 5000 8080 9000; do
    if timeout 3 nc -z 192.168.31.174 "$p" 2>/dev/null; then
        echo "port $p: open"
    else
        echo "port $p: closed/unreachable"
    fi
done
echo "--- my ip ---"
ip -4 addr show 2>/dev/null | grep inet | head -5
