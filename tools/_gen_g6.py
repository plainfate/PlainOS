#!/usr/bin/env python3
"""生成 tools/run-g6.sh：在 run-g5.sh 基础上加 G6 标记与优先级顺序检查。"""
src = open(r'/mnt/d/plain/tools/run-g5.sh', 'rb').read().decode('utf-8')
src = src.replace('g5-qemu.log', 'g6-qemu.log').replace('g5-run.log', 'g6-run.log')
src = src.replace('G5（内存文件系统）', 'G6（异步通知与优先级调度）')
src = src.replace('（G5，arm64）', '（G6，arm64）')
src = src.replace('G5 验收：', 'G6 验收：')
src = src.replace(
    '/mnt/d/plain/user/memfs/build.rs /mnt/d/plain/user/memfs-client/build.rs \\\n',
    '/mnt/d/plain/user/memfs/build.rs /mnt/d/plain/user/memfs-client/build.rs \\\n'
    '         /mnt/d/plain/user/notify-sender/src/main.rs /mnt/d/plain/user/notify-waiter/src/main.rs \\\n'
    '         /mnt/d/plain/user/prio/src/main.rs \\\n'
    '         /mnt/d/plain/user/notify-sender/Cargo.toml /mnt/d/plain/user/notify-waiter/Cargo.toml \\\n'
    '         /mnt/d/plain/user/prio/Cargo.toml \\\n'
    '         /mnt/d/plain/user/notify-sender/build.rs /mnt/d/plain/user/notify-waiter/build.rs \\\n'
    '         /mnt/d/plain/user/prio/build.rs \\\n',
)
marks = '''say "--- 检查 G6 标记 ---"
for mark in "g6: notify tasks started" "notify-sender: sent 3" \\
            "notify-waiter: got 3" "notify-waiter: timeout ok" \\
            "notify-waiter: exit" "notify ok" \\
            "g6: priority policy started" "prio: 5" "prio: 3" "prio: 1" "g6 ok"; do
    if grep -qF "$mark" "$LOG"; then
        say "  [OK] $mark"
    else
        say "  [缺失] $mark"
        fail=1
    fi
done

say "--- 优先级顺序检查（Priority 策略应按 5 → 3 → 1 运行） ---"
l5=$(grep -nF "prio: 5" "$LOG" | head -1 | cut -d: -f1)
l3=$(grep -nF "prio: 3" "$LOG" | head -1 | cut -d: -f1)
l1=$(grep -nF "prio: 1" "$LOG" | head -1 | cut -d: -f1)
if [ -n "$l5" ] && [ -n "$l3" ] && [ -n "$l1" ] && [ "$l5" -lt "$l3" ] && [ "$l3" -lt "$l1" ]; then
    say "  [OK] 顺序 5 → 3 → 1（行号 $l5 < $l3 < $l1）"
else
    say "  [顺序不对] 5=$l5 3=$l3 1=$l1"
    fail=1
fi

'''
anchor = 'say "--- 反向检查：不应出现故障标记 ---"'
assert anchor in src
src = src.replace(anchor, marks + anchor)
src = src.replace('"kernel panic" "unexpected" "FAILED" "user panic" "user task fault"',
                  '"kernel panic" "unexpected" "FAILED" "user panic" "user task fault" "prio: unexpected"')
open('/mnt/d/plain/tools/run-g6.sh', 'wb').write(src.encode('utf-8'))
print('written run-g6.sh')
