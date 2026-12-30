#!/usr/bin/env python3
"""把 HANDOFF.md 更新到 G11 进行中（部分完成）。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()

t = t.replace('**G0–G10 已完成并通过验收**，下一步是 **G11：Linux 兼容层 · 扩展与加速**',
              '**G0–G10 已完成并通过验收；G11 进行中（部分完成）**：busybox static-PIE 的 echo / sh -c 已跑通，动态链接与 apk 尚未做')
t = t.replace('| 当前正在做 | 自动推进中（用户授权不等确认）；当前 G11 |',
              '| 当前正在做 | G11（进行中，部分完成）：busybox static-PIE echo + sh -c 跑通；动态链接/apk 待做 |')
t = t.replace('| 下一步 | **G11：Linux 兼容层 · 扩展与加速**（arm64） |',
              '| 下一步 | **G11 剩余**：动态链接（PT_INTERP）、openat/read/getdents64/clone/execve 等系统调用、文件系统、apk 联网装软件；然后 G12 与发行镜像 |')
t = t.replace('新路线（arm64）**G0–G10 已通过**：最新总验收 `tools/run-g10.sh`（`-smp 2` + virtio-net，G1–G10 标记不回归 + 反向检查 + 退出码 0），日志 `logs/g10-qemu.log`、`logs/g10-run.log`；更早日志保留作历史。',
              '新路线（arm64）**G0–G10 已通过，G11 部分完成**：最新验收 `tools/run-g11.sh`（G1–G11 标记不回归 + 反向检查 + 退出码 0，日志 `logs/g11-qemu.log`、`logs/g11-run.log`）。G11 目前只跑到 busybox 的 echo 与 `sh -c` 内建 echo，动态链接与 apk 未做。')
t = t.replace('### 新路线（arm64）验证命令（G10 已通过）', '### 新路线（arm64）验证命令（G11 部分完成）')
t = t.replace('-- sh /mnt/d/plain/tools/run-g10.sh', '-- sh /mnt/d/plain/tools/run-g11.sh')
t = t.replace('### 5.4 新路线（arm64）已完成 G0–G10', '### 5.4 新路线（arm64）已完成 G0–G10，G11 部分完成')
t = t.replace('2. G0–G10 已完成（`logs/g10-qemu.log`）。下一步 G11：Linux 兼容层 · 扩展与加速。',
              '2. G0–G10 已完成，G11 部分完成（`logs/g11-qemu.log`：busybox echo / sh -c）。G11 剩余：动态链接、文件系统、apk。')
t = t.replace('## 7. 下一步：G11（Linux 兼容层 · 扩展与加速，arm64）',
              '## 7. 下一步：G11 剩余（动态链接 / 文件系统 / apk，arm64）')
open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated to G11 partial')
