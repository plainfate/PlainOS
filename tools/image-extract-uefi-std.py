#!/usr/bin/env python3
"""用 Python lzma 解压 rust-std-uefi tar.xz（busybox tar 的 xz 支持有问题）。"""
import tarfile, io, os
p = '/tmp/rust-std-uefi.tar.xz'
out = '/tmp/rust-std-uefi'
os.makedirs(out, exist_ok=True)
with tarfile.open(p, 'r:xz') as tf:
    names = tf.getnames()
    print('entries:', len(names))
    for n in names[:12]:
        print(' ', n)
    tf.extractall(out)
print('extracted to', out)
