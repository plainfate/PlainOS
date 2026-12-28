#!/usr/bin/env python3
"""把 HANDOFF.md 从 G7 状态更新到 G9 完成、下一步 G10。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()

t = t.replace('**G0–G7 已完成并通过验收（G7 为最小版）**，下一步是 **G9：网络服务**',
              '**G0–G9 已完成并通过验收**，下一步是 **G10：Linux 兼容层 · 起步**')
t = t.replace('| 已完成（新 arm64 路线） | **G0–G7**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版：从核启动+定时器） |',
              '| 已完成（新 arm64 路线） | **G0–G9**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版）、网络服务（用户态 virtio-net 原始帧） |')
t = t.replace('| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G9 |',
              '| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G10 |')
t = t.replace('| 下一步 | **G9：网络服务**（arm64） |',
              '| 下一步 | **G10：Linux 兼容层 · 起步**（arm64） |')
t = t.replace('新路线（arm64）**G0–G7 已通过**：最新总验收 `tools/run-g7.sh`（`-smp 2`，G1–G7 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g7-qemu.log`、`logs/g7-run.log`；更早日志保留作历史。',
              '新路线（arm64）**G0–G9 已通过**：最新总验收 `tools/run-g9.sh`（`-smp 2` + virtio-net，G1–G9 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g9-qemu.log`、`logs/g9-run.log`；更早日志保留作历史。')
t = t.replace('### 新路线（arm64）验证命令（G7 已通过）', '### 新路线（arm64）验证命令（G9 已通过）')
t = t.replace('-- sh /mnt/d/plain/tools/run-g7.sh', '-- sh /mnt/d/plain/tools/run-g9.sh')
t = t.replace('### 5.4 新路线（arm64）已完成 G0–G7', '### 5.4 新路线（arm64）已完成 G0–G9')
t = t.replace('2. G0–G7 已完成（`logs/g7-qemu.log`）。下一步 G9：网络服务。',
              '2. G0–G9 已完成（`logs/g9-qemu.log`）。下一步 G10：Linux 兼容层 · 起步。')
t = t.replace('1. （用户已授权自动推进，不用问）下一步 G9：网络服务。',
              '1. （用户已授权自动推进，不用问）下一步 G10：Linux 兼容层 · 起步。')
t = t.replace('## 7. 下一步：G9（网络服务，arm64）', '## 7. 下一步：G10（Linux 兼容层 · 起步，arm64）')
anchor = '- **下一步 G9**：网络服务（用户态 virtio-net 原始帧收发）。'
if anchor in t:
    t = t.replace(anchor,
                  '- **G9**（2026-12-29 通过）：`user/netd` 用户态 virtio-net 驱动（QEMU virt 的 virtio-mmio 是 legacy v1：GuestPageSize/QueueAlign/QueuePFN，virtio-net 头 10 字节）；扫描槽找 DeviceID=1 → 两个队列 → 发 ARP 请求网关 10.0.2.2 → 收到回复；`user/net-alive` 在 netd 退出后运行证明内核不受影响；新系统调用 21 `phys_addr(va)`；`tools/run-g9.sh` 加 `-device virtio-net-device,netdev=n0 -netdev user,id=n0`。日志 `logs/g9-qemu.log`。\n- **下一步 G10**：Linux 兼容层 · 起步（同址翻译库 + 兼容服务 + 最小 Linux 系统调用集，先跑静态 Linux hello world）。')
else:
    print('anchor for G9 block not found')

open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated to G9')
