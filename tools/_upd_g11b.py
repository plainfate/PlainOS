#!/usr/bin/env python3
"""更新 HANDOFF 中 G11 的状态：动态链接已跑通。"""
p = '/mnt/d/plain/docs/HANDOFF.md'
t = open(p, 'r', encoding='utf-8').read()
t = t.replace('G11 进行中（部分完成）**：busybox static-PIE 的 echo / sh -c 已跑通，动态链接与 apk 尚未做',
              'G11 进行中（部分完成）**：busybox static-PIE 与动态版 busybox（经 ld-musl 解释器）的 sh -c 已跑通；apk 尚未做')
t = t.replace('| 当前正在做 | G11（进行中，部分完成）：busybox static-PIE echo + sh -c 跑通；动态链接/apk 待做 |',
              '| 当前正在做 | G11（进行中，部分完成）：动态链接（PT_INTERP + ld-musl + 内嵌只读文件表）已跑通；getdents64/clone/execve、apk 待做 |')
t = t.replace('G11 目前只跑到 busybox 的 echo 与 `sh -c` 内建 echo，动态链接与 apk 未做。',
              'G11 目前跑到 busybox 的 shell（静态与动态版都通），getdents64/clone/execve 与 apk 未做。')
open(p, 'w', encoding='utf-8', newline='\n').write(t)
print('HANDOFF updated')
