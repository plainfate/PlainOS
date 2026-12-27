#!/bin/sh
# G1 环境探测：看 QEMU virt 的默认 GIC 版本和定时器中断号（DTB 文本线索）。
set -u

qemu-system-aarch64 -machine virt,dumpdtb=/tmp/virt.dtb -cpu cortex-a72 -m 128M -nographic >/dev/null 2>&1
ls -l /tmp/virt.dtb
echo "--- gic / timer / pl011 strings ---"
strings /tmp/virt.dtb | grep -i -E "gic|timer|pl011|arm,armv8" | head -30
