#!/bin/sh
# 检查两次启动后：哪个盘被写入了 PLAINFS2 超级块。
set -u
for f in /tmp/plainos-boot-test.img /tmp/plainos-boot-data.img; do
    echo "=== $f ==="
    ls -l "$f" 2>/dev/null
    head -c 24 "$f" | od -A n -t x1 | head -2
    echo "-- magic as text:"
    head -c 8 "$f"
    echo
done
