#!/usr/bin/env python3
"""读 ISO 的 El Torito boot catalog，看 platform id（arm64 EFI 应为 0xaa）。"""
iso = '/mnt/d/plain/dist/plainos-v0.01-aarch64.iso'
f = open(iso, 'rb')
# Validation Entry at LBA 33 (0-based 33*2048)
f.seek(33 * 2048)
cat = f.read(2048)
print('validation entry:')
print('  header id   :', hex(cat[0]))
print('  platform id :', hex(cat[1]))
print('  id string   :', cat[4:28])
print('  key bytes   :', cat[30:32].hex())
print('initial/default entry:')
print('  boot indicator:', hex(cat[32]))
print('  media type    :', hex(cat[33]))
print('  load segment  :', hex(int.from_bytes(cat[34:36], 'little')))
print('  sector count  :', cat[38])
print('  load rba      :', hex(int.from_bytes(cat[40:44], 'little')))
