#!/usr/bin/env python3
"""把 HANDOFF.md 从 G5 状态更新到 G6 状态。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()

t = t.replace('**G0–G5 已完成并通过验收**，下一步是 **G6：异步 IPC 与调度扩展**',
              '**G0–G6 已完成并通过验收**，下一步是 **G7：多核 SMP**')
t = t.replace('| 已完成（新 arm64 路线） | **G0–G5**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统 |',
              '| 已完成（新 arm64 路线） | **G0–G6**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度 |')
t = t.replace('| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G6 |',
              '| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G7 |')
t = t.replace('| 下一步 | **G6：异步 IPC 与调度扩展**（arm64） |',
              '| 下一步 | **G7：多核 SMP**（arm64） |')
t = t.replace('新路线（arm64）**G0–G5 已通过**：最新总验收 `tools/run-g5.sh`（G1–G5 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g5-qemu.log`、`logs/g5-run.log`；更早日志保留作历史。',
              '新路线（arm64）**G0–G6 已通过**：最新总验收 `tools/run-g6.sh`（G1–G6 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g6-qemu.log`、`logs/g6-run.log`；更早日志保留作历史。')
t = t.replace('### 新路线（arm64）验证命令（G5 已通过）', '### 新路线（arm64）验证命令（G6 已通过）')
t = t.replace('-- sh /mnt/d/plain/tools/run-g5.sh', '-- sh /mnt/d/plain/tools/run-g6.sh')
t = t.replace('### 5.4 新路线（arm64）已完成 G0–G5', '### 5.4 新路线（arm64）已完成 G0–G6')
t = t.replace('2. G0–G5 已完成（`logs/g5-qemu.log`）。下一步 G6：异步 IPC 与调度扩展。',
              '2. G0–G6 已完成（`logs/g6-qemu.log`）。下一步 G7：多核 SMP。')
t = t.replace('1. （用户已授权自动推进，不用问）下一步 G6：异步 IPC 与调度扩展。',
              '1. （用户已授权自动推进，不用问）下一步 G7：多核 SMP。')
anchor = '- **下一步 G6**：异步 IPC（通知）与调度扩展（优先级、多策略）。'
if anchor in t:
    t = t.replace(anchor,
                  '- **G6**（2026-12-27 通过）：`notify.rs` 通知对象（16 槽、计数+等待者）；系统调用 15 notify_create / 16 notify_signal / 17 notify_wait、18 set_priority / 19 sched_set_policy / 20 get_priority；调度策略 RoundRobin/Priority 可切换；`user/notify-sender`、`user/notify-waiter`、`user/prio`；`run-g6.sh` 校验优先级顺序 5→3→1。日志 `logs/g6-qemu.log`。\n- **下一步 G7**：多核 SMP（PSCI 启动从核、每核调度、IPI、锁）。')
else:
    print('anchor for G6 block not found')

open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated')
