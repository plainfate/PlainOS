#!/usr/bin/env python3
"""打印 DTB 里 virtio_mmio 节点的 reg / interrupts（只读）。"""
import struct
d = open('/tmp/virt.dtb', 'rb').read()
magic, totalsize, off_struct, off_strings, off_rsv, version, last_comp, boot_cpuid, size_strings, size_struct = struct.unpack('>10I', d[:40])
strings = d[off_strings:off_strings + size_strings]
def getstr(o):
    e = strings.find(b'\0', o)
    return strings[o:e].decode('ascii', 'replace')
i = off_struct
stack = []
while i < off_struct + size_struct:
    token, = struct.unpack('>I', d[i:i+4]); i += 4
    if token == 1:
        e = d.find(b'\0', i); name = d[i:e].decode('ascii', 'replace'); i = e + 1
        if i % 4: i += 4 - (i % 4)
        stack.append(name)
    elif token == 2:
        stack.pop()
    elif token == 3:
        plen, nameoff = struct.unpack('>II', d[i:i+8]); i += 8
        val = d[i:i+plen]; i += plen
        if i % 4: i += 4 - (i % 4)
        pname = getstr(nameoff)
        if 'virtio_mmio' in '/'.join(stack) and pname in ('reg', 'interrupts', 'compatible'):
            print('/'.join(stack), pname, val.hex())
    elif token == 4:
        continue
    elif token == 9:
        break
