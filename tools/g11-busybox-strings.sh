#!/bin/sh
# 看 busybox 有没有 standalone shell 相关的字符串。
set -u
BB=/tmp/alpine-aarch64/bbd/bin/busybox
strings "$BB" | grep -i standalone | head -5
echo "--- PATH strings ---"
strings "$BB" | grep -E 'PATH=' | head -5
echo "--- applet names ---"
strings "$BB" | grep -x -E 'ls|cat|echo|sh' | head -10
