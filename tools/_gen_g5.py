#!/usr/bin/env python3
"""生成 tools/run-g5.sh：在 run-g4.sh 基础上加 G5 标记。"""
src = open(r'/mnt/d/plain/tools/run-g4.sh', 'rb').read().decode('utf-8')
src = src.replace('g4-qemu.log', 'g5-qemu.log').replace('g4-run.log', 'g5-run.log')
src = src.replace('G4（用户态串口服务与中断）', 'G5（内存文件系统）')
src = src.replace('（G4，arm64）', '（G5，arm64）')
src = src.replace('G4 验收：', 'G5 验收：')
src = src.replace(
    '/mnt/d/plain/user/seriald/build.rs /mnt/d/plain/user/serial-client/build.rs \\\n',
    '/mnt/d/plain/user/seriald/build.rs /mnt/d/plain/user/serial-client/build.rs \\\n'
    '         /mnt/d/plain/user/memfs/src/main.rs /mnt/d/plain/user/memfs-client/src/main.rs \\\n'
    '         /mnt/d/plain/user/memfs/Cargo.toml /mnt/d/plain/user/memfs-client/Cargo.toml \\\n'
    '         /mnt/d/plain/user/memfs/build.rs /mnt/d/plain/user/memfs-client/build.rs \\\n',
)
marks = '''say "--- 检查 G5 标记 ---"
for mark in "g5: memfs and client started" "memfs: up" \\
            "memfs-client: create+write ok" "memfs-client: read back ok" \\
            "memfs-client: overwrite ok" "memfs-client: list ok" \\
            "memfs-client: delete ok" "memfs-client: deleted file not found ok" \\
            "memfs-client: long name rejected ok" "memfs-client: big data rejected ok" \\
            "memfs-client: asked memfs to exit" "memfs: exit" \\
            "memfs-client: memfs gone ok" "memfs-client: exit" "g5 ok"; do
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
open('/mnt/d/plain/tools/run-g5.sh', 'wb').write(src.encode('utf-8'))
print('written run-g5.sh')
