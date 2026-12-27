#!/usr/bin/env python3
"""简易 DTB 解析：打印 GIC、timer、pl011 节点的属性（G1 探测用，只读）。"""
import struct
import sys

path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/virt.dtb"
data = open(path, "rb").read()
magic, totalsize, off_struct, off_strings, off_rsv, version, last_comp, boot_cpuid, size_strings, size_struct = struct.unpack(">10I", data[:40])
assert magic == 0xD00DFEED, hex(magic)
strings = data[off_strings:off_strings + size_strings]

def getstr(off):
    end = strings.find(b"\0", off)
    return strings[off:end].decode("ascii", "replace")

i = off_struct
stack = []
while i < off_struct + size_struct:
    token, = struct.unpack(">I", data[i:i+4]); i += 4
    if token == 1:  # BEGIN_NODE
        end = data.find(b"\0", i)
        name = data[i:end].decode("ascii", "replace")
        i = end + 1
        if (end + 1) % 4:
            i += 4 - ((end + 1) % 4)
        stack.append(name)
    elif token == 2:  # END_NODE
        stack.pop()
    elif token == 3:  # PROP
        plen, nameoff = struct.unpack(">II", data[i:i+8]); i += 8
        val = data[i:i+plen]
        i += plen
        if i % 4:
            i += 4 - (i % 4)
        pname = getstr(nameoff)
        nodepath = "/".join(stack)
        if any(k in nodepath for k in ("timer", "gic", "intc", "pl011", "cpus")) and pname in ("reg", "interrupts", "compatible", "interrupt-parent"):
            if pname == "compatible":
                s = val.split(b"\0")
                print(f"{nodepath} :: compatible = {s}")
            else:
                words = struct.unpack(">%dI" % (len(val)//4), val[:len(val)//4*4]) if len(val) % 4 == 0 else ()
                print(f"{nodepath} :: {pname} = {[hex(w) for w in words]} raw={val.hex()}")
    elif token == 4:
        continue
    elif token == 9:
        break
