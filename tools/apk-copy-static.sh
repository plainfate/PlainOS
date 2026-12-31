#!/bin/sh
# 把 apk.static 复制进 vendor 并看 ELF 头。
set -u
cp /tmp/apkstatic/sbin/apk.static /mnt/d/plain/vendor/apk.static
ls -l /mnt/d/plain/vendor/apk.static
head -c 20 /mnt/d/plain/vendor/apk.static | od -A n -t x1 | head -2
readelf -h /mnt/d/plain/vendor/apk.static | grep -E 'Machine|Type:|Entry'
