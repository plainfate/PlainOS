#!/usr/bin/env python3
"""检查 ELF 里带 ALLOC 标志的段是否只有链接脚本预期的那些（防止孤儿段挤进镜像）。

用法：python3 tools/elf-alloc-check.py <elf>
只读操作。发现意外段时返回非 0。
"""
import subprocess
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "/mnt/d/plain/target/aarch64-unknown-none/release/plainkernel-aarch64"
out = subprocess.check_output(["readelf", "-SW", path], text=True)
lines = out.splitlines()
hdr = next(l for l in lines if "Flg" in l and "Name" in l)
flg_idx = hdr.index("Flg")

allowed = {".text", ".rodata", ".data", ".bss"}
alloc = []
for line in lines:
    if not line.lstrip().startswith("["):
        continue
    rest = line.split("]", 1)[1].strip()
    parts = rest.split()
    if not parts:
        continue
    name = parts[0]
    flags = line[flg_idx:flg_idx + 3] if len(line) > flg_idx else ""
    if "A" in flags:
        alloc.append(name)

bad = [n for n in alloc if n not in allowed]
print("ALLOC sections:", ", ".join(alloc))
if bad:
    print("意外出现的 ALLOC 段（孤儿段）:", ", ".join(bad))
    sys.exit(1)
print("alloc section check: ok (only .text/.rodata/.data/.bss)")
