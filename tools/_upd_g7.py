#!/usr/bin/env python3
"""把 HANDOFF.md 从 G6 状态更新到 G7（最小版）完成、下一步 G9。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()

t = t.replace('**G0–G6 已完成并通过验收**，下一步是 **G7：多核 SMP**',
              '**G0–G7 已完成并通过验收（G7 为最小版）**，下一步是 **G9：网络服务**')
t = t.replace('| 已完成（新 arm64 路线） | **G0–G6**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度 |',
              '| 已完成（新 arm64 路线） | **G0–G7**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版：从核启动+定时器） |')
t = t.replace('| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G7 |',
              '| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G9 |')
t = t.replace('| 下一步 | **G7：多核 SMP**（arm64） |',
              '| 下一步 | **G9：网络服务**（arm64） |')
t = t.replace('新路线（arm64）**G0–G6 已通过**：最新总验收 `tools/run-g6.sh`（G1–G6 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g6-qemu.log`、`logs/g6-run.log`；更早日志保留作历史。',
              '新路线（arm64）**G0–G7 已通过**：最新总验收 `tools/run-g7.sh`（`-smp 2`，G1–G7 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g7-qemu.log`、`logs/g7-run.log`；更早日志保留作历史。')
t = t.replace('### 新路线（arm64）验证命令（G6 已通过）', '### 新路线（arm64）验证命令（G7 已通过）')
t = t.replace('-- sh /mnt/d/plain/tools/run-g6.sh', '-- sh /mnt/d/plain/tools/run-g7.sh')
t = t.replace('### 5.4 新路线（arm64）已完成 G0–G6', '### 5.4 新路线（arm64）已完成 G0–G7')
t = t.replace('2. G0–G6 已完成（`logs/g6-qemu.log`）。下一步 G7：多核 SMP。',
              '2. G0–G7 已完成（`logs/g7-qemu.log`）。下一步 G9：网络服务。')
t = t.replace('1. （用户已授权自动推进，不用问）下一步 G7：多核 SMP。',
              '1. （用户已授权自动推进，不用问）下一步 G9：网络服务。')
anchor = '- **下一步 G7**：多核 SMP（PSCI 启动从核、每核调度、IPI、锁）。'
if anchor in t:
    t = t.replace(anchor,
                  '- **G7**（2026-12-27 通过，最小版）：`smp.rs` PSCI CPU_ON（`hvc #0`）启动 CPU1，`_secondary_start` 设独立栈 + VBAR + GIC CPU 接口 + 自行使能 PPI 30 + 本核定时器；从核只计数不打印，主核轮询后打印 `g7: core 1 ticks = 3` / `g7 ok`。`run-g7.sh` 用 `-smp 2`。**范围限制：每核调度、IPI、自旋锁、任务表多核安全还没做**。\n- **下一步 G9**：网络服务（用户态 virtio-net 原始帧收发）。')
else:
    print('anchor for G7 block not found')

open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated to G7')
