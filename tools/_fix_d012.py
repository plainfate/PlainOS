#!/usr/bin/env python3
"""修复 D-012 里的控制字符（\\x07、\\x09 转义事故）并补末尾换行。"""
p = '/mnt/d/plain/docs/DECISIONS.md'
b = open(p, 'rb').read()
print('has BEL:', b'\x07' in b, ' has TAB:', b'\t' in b, ' ends with newline:', b.endswith(b'\n'))
b = b.replace(b'\x07bi', b'abi').replace(b'\tools/run-g10.sh', b'tools/run-g10.sh')
if not b.endswith(b'\n'):
    b += b'\n'
open(p, 'wb').write(b)
print('fixed')
