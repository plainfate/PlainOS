#!/usr/bin/env python3
"""生成 tools/run-g10.sh：在 run-g9.sh 基础上加 G10 标记。"""
src = open(r'/mnt/d/plain/tools/run-g9.sh', 'rb').read().decode('utf-8')
src = src.replace('g9-qemu.log', 'g10-qemu.log').replace('g9-run.log', 'g10-run.log')
src = src.replace('G9（网络服务 virtio-net）', 'G10（Linux 兼容层 · 静态 Linux hello world）')
src = src.replace('（G9，arm64，-smp 2 + virtio-net）', '（G10，arm64，-smp 2 + virtio-net）')
src = src.replace('G9 验收：', 'G10 验收：')
src = src.replace(
    '/mnt/d/plain/user/netd/build.rs /mnt/d/plain/user/net-alive/build.rs \\\n',
    '/mnt/d/plain/user/netd/build.rs /mnt/d/plain/user/net-alive/build.rs \\\n'
    '         /mnt/d/plain/kernel-arm64/src/linux.rs /mnt/d/plain/user/linux-hello/src/main.rs \\\n'
    '         /mnt/d/plain/user/linux-hello/Cargo.toml \\\n'
    '         /mnt/d/plain/target/aarch64-unknown-linux-musl/release/linux-hello.stripped \\\n'
    '         /mnt/d/plain/tools/build-linux-hello.sh /mnt/d/plain/tools/g10-strip.sh \\\n',
)
marks = '''say "--- 检查 G10 标记 ---"
for mark in "g10: linux-hello started" "task: created Linux task linux-hello" \\
            "hello from linux" "g10 ok"; do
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
src = src.replace('|g4|serial|g7|core 1|g9|netd|net-alive|', '|g4|serial|g7|core 1|g9|netd|net-alive|g10|linux|Linux task|')
open('/mnt/d/plain/tools/run-g10.sh', 'wb').write(src.encode('utf-8'))
print('written run-g10.sh')
