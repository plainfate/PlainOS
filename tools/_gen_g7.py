#!/usr/bin/env python3
"""生成 tools/run-g7.sh：在 run-g6.sh 基础上改成 -smp 2 并加 G7 标记。"""
src = open(r'/mnt/d/plain/tools/run-g6.sh', 'rb').read().decode('utf-8')
src = src.replace('g6-qemu.log', 'g7-qemu.log').replace('g6-run.log', 'g7-run.log')
src = src.replace('G6（异步通知与优先级调度）', 'G7（多核 SMP）')
src = src.replace('（G6，arm64）', '（G7，arm64，-smp 2）')
src = src.replace('G6 验收：', 'G7 验收：')
src = src.replace('    -smp 1 \\\n', '    -smp 2 \\\n')
marks = '''say "--- 检查 G7 标记 ---"
for mark in "g7: starting secondary core" "core 1: up" "core 1: tick 3" \\
            "g7: core 1 ticks =" "g7 ok"; do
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
src = src.replace('|g4|serial|', '|g4|serial|g7|core 1|')
open('/mnt/d/plain/tools/run-g7.sh', 'wb').write(src.encode('utf-8'))
print('written run-g7.sh')
