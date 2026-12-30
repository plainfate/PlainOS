#!/usr/bin/env python3
"""把 HANDOFF.md 从 G9 状态更新到 G10 完成、下一步 G11。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()

t = t.replace('**G0–G9 已完成并通过验收**，下一步是 **G10：Linux 兼容层 · 起步**',
              '**G0–G10 已完成并通过验收**，下一步是 **G11：Linux 兼容层 · 扩展与加速**')
t = t.replace('| 已完成（新 arm64 路线） | **G0–G9**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版）、网络服务（用户态 virtio-net 原始帧） |',
              '| 已完成（新 arm64 路线） | **G0–G10**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版）、网络服务（virtio-net 原始帧）、Linux 兼容层起步（静态 Linux hello world） |')
t = t.replace('| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G10 |',
              '| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G11 |')
t = t.replace('| 下一步 | **G10：Linux 兼容层 · 起步**（arm64） |',
              '| 下一步 | **G11：Linux 兼容层 · 扩展与加速**（arm64） |')
t = t.replace('新路线（arm64）**G0–G9 已通过**：最新总验收 `tools/run-g9.sh`（`-smp 2` + virtio-net，G1–G9 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g9-qemu.log`、`logs/g9-run.log`；更早日志保留作历史。',
              '新路线（arm64）**G0–G10 已通过**：最新总验收 `tools/run-g10.sh`（`-smp 2` + virtio-net，G1–G10 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g10-qemu.log`、`logs/g10-run.log`；更早日志保留作历史。')
t = t.replace('### 新路线（arm64）验证命令（G9 已通过）', '### 新路线（arm64）验证命令（G10 已通过）')
t = t.replace('-- sh /mnt/d/plain/tools/run-g9.sh', '-- sh /mnt/d/plain/tools/run-g10.sh')
t = t.replace('### 5.4 新路线（arm64）已完成 G0–G9', '### 5.4 新路线（arm64）已完成 G0–G10')
t = t.replace('2. G0–G9 已完成（`logs/g9-qemu.log`）。下一步 G10：Linux 兼容层 · 起步。',
              '2. G0–G10 已完成（`logs/g10-qemu.log`）。下一步 G11：Linux 兼容层 · 扩展与加速。')
t = t.replace('1. （用户已授权自动推进，不用问）下一步 G10：Linux 兼容层 · 起步。',
              '1. （用户已授权自动推进，不用问）下一步 G11：Linux 兼容层 · 扩展与加速。')
t = t.replace('## 7. 下一步：G10（Linux 兼容层 · 起步，arm64）', '## 7. 下一步：G11（Linux 兼容层 · 扩展与加速，arm64）')
anchor = '- **下一步 G10**：Linux 兼容层 · 起步（同址翻译库 + 兼容服务 + 最小 Linux 系统调用集，先跑静态 Linux hello world）。'
if anchor in t:
    t = t.replace(anchor,
                  '- **G10**（2026-12-30 通过）：`kernel-arm64/src/linux.rs` Linux ABI 分发（x8 号、x0 返回负数 errno）：write/exit_group/ppoll/rt_sigaction/brk/mmap/getrandom 等最小集；`pagetable::new_linux_address_space`（私有 L0→L1→l2_dev 副本，低地址用户区）、`map_linux_page`；`elf::load_linux`；`task::create_linux_task`（16 页用户栈 + argc/argv/envp/auxv）；`user/linux-hello` 是未经修改的 aarch64 musl 静态 Rust 程序（`tools/build-linux-hello.sh` + `g10-strip.sh`）。验收日志 `logs/g10-qemu.log`。\n- **下一步 G11**：Linux 兼容层 · 扩展与加速（动态链接、线程、信号、常用系统调用、热路径白名单、共享页；目标：跑 busybox、apk 装软件）。')
else:
    print('anchor for G10 block not found')

open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated to G10')
