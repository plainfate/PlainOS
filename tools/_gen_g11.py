#!/usr/bin/env python3
"""生成 tools/run-g11.sh：在 run-g10.sh 基础上加 G11 标记。"""
src = open(r'/mnt/d/plain/tools/run-g10.sh', 'rb').read().decode('utf-8')
src = src.replace('g10-qemu.log', 'g11-qemu.log').replace('g10-run.log', 'g11-run.log')
src = src.replace('G10（Linux 兼容层 · 静态 Linux hello world）', 'G11（Linux 兼容层 · busybox / shell）')
src = src.replace('（G10，arm64，-smp 2 + virtio-net）', '（G11，arm64，-smp 2 + virtio-net）')
src = src.replace('G10 验收：', 'G11 验收：')
src = src.replace(
    '/mnt/d/plain/tools/build-linux-hello.sh /mnt/d/plain/tools/g10-strip.sh \\\n',
    '/mnt/d/plain/tools/build-linux-hello.sh /mnt/d/plain/tools/g10-strip.sh \\\n'
    '         /mnt/d/plain/vendor/busybox.static \\\n'
    '         /mnt/d/plain/tools/g11-fetch-busybox.sh \\\n',
)
marks = '''say "--- 检查 G11 标记 ---"
for mark in "g11: busybox started" "task: created Linux task busybox" \\
            "hello from busybox" "g11 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

'''
anchor = 'say "--- 反向检查：不应出现故障标记 ---"'
assert anchor in src
src = src.replace(anchor, marks + anchor)
open('/mnt/d/plain/tools/run-g11.sh', 'wb').write(src.encode('utf-8'))
print('written run-g11.sh')
