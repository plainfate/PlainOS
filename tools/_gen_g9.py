#!/usr/bin/env python3
"""生成 tools/run-g9.sh：在 run-g7.sh 基础上加 virtio-net 设备和 G9 标记。"""
src = open(r'/mnt/d/plain/tools/run-g7.sh', 'rb').read().decode('utf-8')
src = src.replace('g7-qemu.log', 'g9-qemu.log').replace('g7-run.log', 'g9-run.log')
src = src.replace('G7（多核 SMP）', 'G9（网络服务 virtio-net）')
src = src.replace('（G7，arm64，-smp 2）', '（G9，arm64，-smp 2 + virtio-net）')
src = src.replace('G7 验收：', 'G9 验收：')
src = src.replace('    -smp 2 \\\n', '    -smp 2 \\\n    -device virtio-net-device,netdev=n0 \\\n    -netdev user,id=n0 \\\n')
src = src.replace(
    '/mnt/d/plain/user/notify-bad/Cargo.toml /mnt/d/plain/user/notify-bad/build.rs \\\n',
    '/mnt/d/plain/user/notify-bad/Cargo.toml /mnt/d/plain/user/notify-bad/build.rs \\\n'
    '         /mnt/d/plain/user/netd/src/main.rs /mnt/d/plain/user/net-alive/src/main.rs \\\n'
    '         /mnt/d/plain/user/netd/Cargo.toml /mnt/d/plain/user/net-alive/Cargo.toml \\\n'
    '         /mnt/d/plain/user/netd/build.rs /mnt/d/plain/user/net-alive/build.rs \\\n',
)
marks = '''say "--- 检查 G9 标记 ---"
for mark in "g9: netd started" "netd: up" "netd: virtio-net device found" \\
            "netd: virtio-mmio version 2" "netd: arp request sent" \\
            "netd: got arp reply" "netd: arp reply from 10.0.2.2" \\
            "netd: exit" "net-alive: running" "net-alive: exit" "g9 ok"; do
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
src = src.replace('|g4|serial|g7|core 1|', '|g4|serial|g7|core 1|g9|netd|net-alive|')
open('/mnt/d/plain/tools/run-g9.sh', 'wb').write(src.encode('utf-8'))
print('written run-g9.sh')
