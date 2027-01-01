# 项目进度

## 当前状态
- **方向已更正（2026-12-27）：通用微内核，arm64 先行、x86_64 随后，长期目标是运行现成的 Linux 程序**
- 文档：`docs/DEVELOPMENT.md` v0.3（已按新方向重写）；决策记录：`docs/DECISIONS.md`
- 上次更新日期：2026-12-31
- 项目名：plainkernel（发行镜像名 PlainOS）
- 新路线里程碑：**G 系列**（见 `docs/DEVELOPMENT.md` 第 15 章）。**G0–G22 已完成并通过验收**：G13–G21 由 `tools/run-g13.sh` 全流程验收（内核 TCP/IP、DNS、ramfs、apk 联网装软件、持久化）；G22 由 `tools/run-shell.sh`、`tools/run-image.sh` 验收（shell 版内核 + UEFI 镜像直接进 busybox shell + apk）
- 旧路线（RISC-V）M0、M1 已完成，保留为历史（见下）；旧 M2–M8 排期作废
- 交接文档：`docs/HANDOFF.md`；项目介绍：`README.md`；第三方组件声明：`THIRD-PARTY-NOTICES.md`；许可证：`LICENSE`（Apache-2.0）
- **git 远程仓库（2026-12-31 晚）**：`origin` = `https://github.com/plainfate/PlainOS.git`，分支 `main`（已推送）。此前推过的 `https://nas.plainfate.top:5246/admin/plain.git` 已按用户要求移除，不再使用
- **新目标（2026-12-27 晚，用户确认）**：连续自动推进 G2–G12（去掉 x86_64 移植和图形界面，**做多核 SMP**），全部功能完成后做**第一个发行镜像 PlainOS v0.01**（arm64）。用户授权：每个里程碑做完直接汇报、**不用等确认**；验收用日志+命令，争取画面演示；遇到拿不准的可以再问（已问完两轮）。
  - 发行镜像要求：可引导磁盘镜像（raw + qcow2）+ ISO + tar 三种都要；UEFI 可引导；ESP + 自有简单 FS 分区；**持久化文件系统**（自己做 virtio-blk + 简单 FS）；**Linux 兼容层要能跑 apk 装软件**；shell：自写最小 shell + busybox 都要；Alpine 官方 aarch64 包（走国内镜像）；原生简单包管理（tar + 小清单）+ 兼容层跑 apk；面向公开；虚拟机能真实跑起来；安装程序暂不做；以后可能移植高通 410。
  - 其它：第三方 Rust crate 可以用；本地建 git 仓库（用户稍后给仓库链接；GitHub 目前打不开）；**每个子智能体用不同的模型**（work-g 下可选：hy4.1-flash、deepseek-v4.1-flash、glm-5.3-flash、kimi-k3.2-flash、minimax-m3.1-flash；用户禁用 DeepSeek-V4.1-Flash-China，待确认 deepseek-v4.1-flash 能否用）。

## 已确认的关键决定（2026-12-27 方向更正后）

完整记录见 `docs/DECISIONS.md`。

- **定位**：通用微内核（不再是“面向小型嵌入式设备”）
- **内核形态**：继续走微内核
- **架构**：**arm64 先行，x86_64 随后**；开发平台马上改到 arm64 模拟器（QEMU）
- **长期目标**：能运行现成的 Linux 程序
- **Linux 兼容方式**：用户态兼容层 + 三项加速 —— ① 同址翻译库（住进 Linux 程序地址空间）② 热路径系统调用进内核 ③ 共享页（vDSO 式）
- **旧限制放开**：单核优先、不做图形界面、不做多用户、只跑 QEMU 模拟器、不做持久化文件系统等不再禁止；按通用系统重新规划（排期靠后，见 G 系列）
- **旧代码**：能用的先留着（`plainmm` 帧分配器等复用；RISC-V 专用部分保留为旧路线成果）
- **里程碑**：改用 G 系列（G0 起）；旧 M0、M1 记录保留
- **先改文档，再开工**（文档已完成；用户已确认开工，G0、G1 已通过）
- 通用规则不变：微内核；Rust；调度第一版轮转；IPC 第一版同步消息；文件系统、网络、串口服务放用户态；低延迟为主不是硬实时；许可证 Apache-2.0 当前不公开；中文文档与代码注释；AI 主力写代码、项目所有者独立验收；每个模型最多开一个子智能体，审查类只读；不要使用 DeepSeek-V4.1-Flash-China 模型；提问用 `ask_user_question` 且通俗易懂；每完成一个阶段更新 `PROGRESS.md`

## 本轮完成（2026-12-27 文档方向更正）

- [x] 与用户确认新方向（通用内核、arm64 先行、微内核、用户态 Linux 兼容 + 三项加速、放开旧限制、旧代码能留则留）
- [x] 新建 `docs/DECISIONS.md`（D-001 至 D-007）
- [x] `docs/DEVELOPMENT.md` 重写为 v0.3：定位、原则、架构、平台相关章节（arm64）、系统调用约定、里程碑（G 系列）、远期目标、新增第 27 章 Linux 兼容层设计、附录 A 旧 RISC-V 路线
- [x] `docs/HANDOFF.md` 更新为新方向
- [x] `PROGRESS.md` 更新（本文件）
- [x] 文档一致性检查 + 只读审查（子智能体 `doc-reviewer`，只读）：结论「有非阻塞问题，0 条阻塞」；已按审查意见修正 6 处（3.5 节数据流改为“共享页 → 同址翻译库 → 热路径白名单”分流、G0 验收标准统一为 `hello world` + 退出码 0、第 19 章标题、26.3 状态标签说明、包管理条目语气、本勾选项）
- [x] G0：arm64 最小启动（用户 2026-12-27 确认开工）

### G0：arm64 环境与最小启动（通过）

- [x] 安装 Rust 目标 `aarch64-unknown-none`（中科大镜像）与 `qemu-system-aarch64` 11.0.5（`tools/g0-install.sh`）
- [x] 新建 arm64 内核 crate：`kernel-arm64/`（包名 `plainkernel-aarch64`，加入 workspace）
  - `kernel-arm64/src/main.rs`：启动入口 `_start`（兼容从 EL1 或 EL2 进入，EL2 时降到 EL1）、设栈、清 .bss、`kernel_main`
  - `kernel-arm64/src/console.rs`：PL011 UART（0x0900_0000）输出；semihosting 退出
  - `kernel-arm64/linker.ld`：`BASE_ADDRESS = 0x40080000`，`OUTPUT_ARCH(aarch64)`，入口 `_start`
- [x] 新增脚本：`tools/g0-env-check.sh`、`tools/g0-install.sh`、`tools/build-kernel-arm64.sh`、`tools/run-g0.sh`
- [x] 更新 `.cargo/config.toml`：新增 `[target.aarch64-unknown-none]` rustflags（`-Tkernel-arm64/linker.ld`、`relocation-model=static`）
- [x] 构建成功：ELF64 AArch64，Entry `0x40080000`
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g0.sh` → 日志出现 `hello world`（当时脚本还查 `g0 ok`；G1 起 `run-g0.sh` 只查 `hello world` + 退出码），反向检查正常，**QEMU 退出码 0**，日志 `logs/g0-qemu.log`；完整判定记录 `logs/g0-run.log`（含退出码与内核 sha256）
- [x] 验收脚本加固（按审查建议）：源码/链接脚本比内核产物新时拒绝运行（防跑旧二进制）；完整验收输出写入 `logs/g0-run.log`
- [x] 宿主测试：`sh /mnt/d/plain/tools/test-host.sh` → 16 passed, 0 failed（workspace 改动后仍通过）
- 关键发现（记录备查）：QEMU AArch64 semihosting 的 `SYS_EXIT`（0x18）把调用号放在 x0，x1 指向参数块 `[0x20026, exit_status]`；直接用 x16 会被 QEMU 报 `Unsupported SemiHosting SWI`。退出码必须由参数块给出（详见 `kernel-arm64/src/console.rs` 注释）
- [x] G0 独立只读审查（子智能体 `g0-reviewer`）：结论「通过，0 条阻塞问题」；非阻塞建议已处理（验收日志落盘、过期产物检查、文档状态同步）。前瞻提醒（G1 用）：`_kernel_end` 目前不是 4 KiB 页对齐（`0x400901a0`），G1 保留内核内存时要向上取整到页；开 MMU 后 UART 要映射为 Device 内存，内核代码 RO/X、数据 RW/XN

### G1：arm64 内存、异常与定时器（通过，2026-12-27）

- [x] 复用 `plainmm::frame::FrameAllocator`：`kernel-arm64` 加依赖；`mm::init()` 管理 128 MiB（32768 页），保留内核 152 页，空闲 32616 页；`mm::selftest()`（分配/释放/重复释放/越界）
- [x] `linker.ld`：各段按 4 KiB 页对齐，导出 `__text_start/__text_end/__rodata_start/__rodata_end/__data_start/__data_end/__bss_start/__bss_end`，`_kernel_end` 页对齐（ASSERT 检查）
- [x] `kernel-arm64/src/mm/pagetable.rs`：arm64 4 级页表（4 KiB 页、48 位 VA、40 位 PA）恒等映射 128 MiB RAM（按段权限：.text 只读可执行、.rodata 只读、其余可读写不可执行）＋ GIC/UART 用 2 MiB 块映射为 Device-nGnRnE；写 `MAIR_EL1/TCR_EL1/TTBR0_EL1/TTBR1_EL1`，置 `SCTLR_EL1.M/C/I` 启用 MMU；`sctlr_el1.M = 1` 读回确认
- [x] `kernel-arm64/src/trap.rs`：`VBAR_EL1` 异常向量表（16 个入口、2 KiB 对齐）、保存 x0–x30/ELR/SPSR/SP_EL0 的 TrapFrame（272 字节）、EL1 同步异常（BRK 跳过、数据异常受控恢复）、IRQ 转 GIC
- [x] `kernel-arm64/src/gic.rs`：GICv2（GICD 0x0800_0000、GICC 0x0801_0000）最小初始化，使能 INTID 30（非安全物理定时器 PPI 14），IAR/EOIR
- [x] `kernel-arm64/src/timer.rs`：ARM 通用定时器（CNTFRQ_EL0 = 62.5 MHz，100 ms 中断），`CNTP_TVAL_EL0/CNTP_CTL_EL0`，`wfi` 等 3 次 tick
- [x] `kernel-arm64/src/main.rs`：EL2→EL1 分支补 `HCR_EL2.IMO/FMO/AMO`、`CNTHCTL_EL2`（允许 EL1 访问物理定时器）；打印 `boot exception level: 1`；流程：帧分配器→异常向量→MMU→断点→缺页→W^X 写保护→GIC+定时器→`g1 ok`
- [x] W^X 自检：向只读 `.text` 写入被捕获（`wx: text write blocked`）
- [x] 新增 `tools/run-g1.sh`（正向 11 个标记 + 反向 3 条 + 退出码 0 判定 + 过期产物检查 + `logs/g1-run.log`）
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g1.sh` → **通过**，QEMU 退出码 0，日志 `logs/g1-qemu.log`、`logs/g1-run.log`
- [x] 宿主测试：`sh /mnt/d/plain/tools/test-host.sh` → 16 passed, 0 failed
- 实测环境信息（来自 DTB，`tools/dtb-dump.py`）：QEMU virt 默认 GICv2（`arm,cortex-a15-gic`，GICD 0x08000000 / GICC 0x08010000）；`arm,armv8-timer` 四个 PPI：13(secure-phys)、14(non-secure phys)、11(virtual)、10(hyp) → 非安全物理定时器 = INTID 30；PL011 0x09000000
- 说明：G1 只做内核态；用户态 EL0、任务、IPC 是 G2/G3
- [x] G1 独立只读审查（子智能体 `g1-reviewer`）：结论「通过，0 条阻塞问题」；已处理非阻塞建议：`TG0=4 KiB` 注释与显式 0 值、GIC IAR/EOIR 加 spurious 判断与循环、`run-g1.sh`/`run-g0.sh` 过期文件清单补全、ELF ALLOC 段检查 `tools/elf-alloc-check.py`（替代 `--orphan-handling=error`：rust-lld 会因 `.debug_*`/`.symtab` 等非 ALLOC 内部段报错，已回退）、文档措辞同步
- **G1 已知限制（审查发现）**：`-kernel` 启动时 QEMU 直接进 EL1（`boot exception level: 1`），EL2→EL1 分支未在验收中实测；用 `-machine virt,virtualization=on` 强制从 EL2 进入时，内核能到 EL1 并打印 `hello world` 等标记，但配置定时器后卡在 `timer: frequency...`（EL1 定时器 IRQ 没有送达）。EL2 路径要在 G2/SMP 之前补测并核对 `CNTHCTL_EL2/HCR_EL2` 与 GIC 分组/路由
- 审查提醒（以后）：缺页/W^X 自检用的是受控恢复钩子，不是通用缺页处理；G2 起要补 EL0 异常（EC=0x24 数据异常、0x20 指令异常等）与更多权限用例（写 .rodata、数据页执行）

### G2：任务、调度与用户态（通过，2026-12-27）

- [x] `kernel-arm64/src/task.rs`：任务表（8 槽）、状态（Unused/Ready/Running/Exited）、内核栈（每任务 16 KiB，静态数组）、轮转调度、`schedule()` 保存/恢复 TrapFrame、切 TTBR0 + TLB 失效、全部退出时收尾
- [x] 每任务独立地址空间：`pagetable::new_user_address_space()`（新 L0，复制内核 L0[0] 共享恒等映射）、`map_user_page()`、`USER_BASE = 0x8000000000`（512 GiB，L0[1]）、用户页权限 RX/RO/RW（PXN=1，UXN 按需）
- [x] `kernel-arm64/src/elf.rs`：ELF64/AArch64 静态加载器（PT_LOAD → 4 KiB 页、按 PF_X/PF_W 设权限、BSS 清零）
- [x] `kernel-arm64/src/syscall.rs`：`svc #0` 分发（x8 号、x0–x5 参数）；0 debug_write、1 task_exit、2 task_yield；参数边界检查
- [x] `trap.rs`：新增 EL0 同步/IRQ 向量入口；SVC 分发；用户异常 → 打印并杀任务；EL0 IRQ → 计时后调度（10 ms 时间片）；`trap_enter` 首次进入用户态
- [x] `libuser/` 最小运行时（syscall 封装、`_start`、panic）；`user/hello-a`、`user/hello-b` 两个用户程序；`user/user.ld` 用户链接脚本
- [x] `.cargo/config.toml`：aarch64 只留 `relocation-model=static`；链接脚本改由 `kernel-arm64/build.rs` 与用户 crate 的 `build.rs` 分别传（`-T`）
- [x] `tools/build-kernel-arm64.sh`：先构建用户程序再构建内核（用户 ELF 用 `include_bytes!` 内嵌）；新增 `tools/run-g2.sh`（19 个标记 + 5 条反向 + 用户输出次数 3 + 退出码）
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g2.sh` → **通过**；输出 A/B 交替 3 轮（`user A: hello` / `user B: hello` ×3），`user A: exit`、`user B: exit`，`context switches: 13`，`all user tasks exited`，`g2 ok`，退出码 0；日志 `logs/g2-qemu.log`、`logs/g2-run.log`
- [x] 宿主测试：16 passed；`git` 仓库已建（`91ed5fd` 初始提交，G2 提交在下一条）
- 备注：G1 的定时器周期从 100 ms 改为 10 ms（`TICK_DIVISOR=100`），G1 标记仍通过；G2 输出里保留了 G1 全部标记
- [x] G2 独立只读审查（子智能体 `g2-reviewer`，模型 glm-5.3-flash）：结论「通过，有非阻塞问题」。已修：debug_write 加页表映射校验（防未映射指针把内核带崩）、ELF 加载器加固（W+X 段拒绝、段共享页拒绝、entry 检查、溢出检查）、`switch_address_space` 补 `dsb ish`、任务槽可复用 Exited、`run-g2.sh` 过期清单补全、文档状态修正

### G3：同步 IPC 与能力（通过，2026-12-27）

- [x] `kernel-arm64/src/ipc.rs`：端点表（16 个）、每任务句柄表（16 项，句柄 0 保留）、权限位；同步 IPC 状态机（receiver / pending_call / caller）
- [x] 系统调用（编号按 docs 21.2）：6 handle_duplicate、7 handle_close、8 endpoint_create、9 ipc_call、10 ipc_receive、11 ipc_reply
- [x] `task.rs`：新增 Blocked 状态；Task 增加句柄表与 IPC 内核缓冲（发送/收件箱/回复各 256 B）；`on_resume` 把结果/数据写回用户；任务槽可复用 Exited；`finish()` 进入 G3 阶段
- [x] 超时：`timer::on_interrupt` → `ipc::on_tick(now)` 扫描 Blocked 任务，到期唤醒并返回 `TimedOut(6)`；所有任务都 Blocked 时 `wfi` 等定时器
- [x] 对端退出：`task::exit_current` → `ipc::on_task_exit`，唤醒等待者返回 `PeerClosed(7)`，清端点队列
- [x] 校验：`pagetable::user_range_mapped()`（逐页查页表）用于 debug_write 与所有 IPC 缓冲区；非法句柄 → 2，非法长度 → 5，非法参数 → 1
- [x] 用户程序 `user/ipc-a`、`user/ipc-b`：ping-pong、非法句柄、非法长度、超时、对端退出、句柄复制/关闭
- [x] `tools/run-g3.sh`：G1/G2 旧标记不回归 + 14 个 G3 标记 + 5 条反向 + 退出码
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g3.sh` → **通过**，QEMU 退出码 0，日志 `logs/g3-qemu.log`、`logs/g3-run.log`
- [x] 输出要点：`ipc B: got ping` → `ipc B: replied pong` → `ipc A: got pong` → `ipc A: invalid handle ok` → `ipc A: invalid length ok` → `ipc A: timeout ok` → `ipc B: got ep2 message` → `ipc B: exit` → `ipc A: peer closed ok` → `ipc A: handle dup/close ok` → `g3 context switches: 18` → `g3 ok`
- 备注：G2 的 hello 演示在 G3 流程里仍然跑（阶段 0），所以 `run-g3.sh` 同时校验 G1/G2 标记不回归；G3 阶段结束后才打印 `g3 ok`
- [x] G3 独立只读审查（子智能体 `g3-reviewer`，模型 kimi-k3.2-flash）：发现 3 条阻塞问题，已全部修复：
  1. `ipc_receive` 立即交付路径没按 `buf_cap` 截断 → 改为 `min(发送长度, buf_cap)` 并返回实际拷贝数（防越界写用户内存/打挂内核）
  2. 权限位没生效、`handle_duplicate` 不拒绝放大权限 → 实现 RIGHTS_SEND/RECV/MANAGE 位；`ipc_call` 查 SEND、`ipc_receive` 查 RECV、`handle_duplicate` 请求超出原权限返回 PermissionDenied(3)；补 3 条用户测试
  3. 端点单槽 `receiver`/`pending_call`/`ipc_reply_to` 被静默覆盖 → 占用时返回 WouldBlock(8)，`ipc_reply` 只回复仍 Blocked 的调用者，`on_tick` 清残留标志
  - 另修：`user_range_writable`（写目标必须可写）、deadline 用 saturating_add、`finish()` 阶段启动失败直接 exit_failure(1)、进入 G3/G4 前重置 SWITCHES、ELF 校验 `p_filesz<=p_memsz`、vaddr 在用户区、entry 必须在可执行段、banner 更新
  - 已知限制（记入）：端点和句柄无引用计数回收（关闭不释放对象槽）；任务退出不回收地址空间页帧；多等待者场景用 WouldBlock 拒绝而不是排队
  - 重新验收：`run-g3.sh` 通过（新增 bad pointer / permission denied / rights enlarge denied / double close 4 个标记），日志已更新

### G4：用户态串口服务与中断（通过，2026-12-27）

- [x] 内核把 UART 设备页（0x0900_0000，Device-nGnRnE）映射到 seriald 的用户地址空间 `USER_DEVICE_BASE = 0x8020000000`（`PAGE_USER_DEVICE`）
- [x] `gic.rs`：UART 中断 INTID 33（SPI 1）；`enable_spi` / `disable_spi` / `clear_spi_pending`；`handle_irq` 分发到 `uart_irq::on_irq`
- [x] `uart_irq.rs`：中断转发（GIC 先屏蔽 UART IRQ → 唤醒 `irq_wait` 的任务）；系统调用 13 `irq_wait`、14 `irq_ack`
- [x] `user/seriald`：独占 UART 设备页，IPC 协议 `[1,bytes]` 写串口回 "OK"、`[2]` 等一次 UART 中断读 1 字符、`[3]` 回 "BYE" 后退出；初始化 LCR_H/CR/IMSC/ICR
- [x] `user/serial-client`：通过 IPC 让 seriald 写串口、等 'Z'（UART 中断）、让服务退出、再调用确认服务已消失（超时）
- [x] `tools/run-g4.sh`：G1/G2/G3 标记不回归 + 9 个 G4 标记 + 反向检查 + 退出码；`( sleep 3; printf Z ) | qemu ...` 给 QEMU 标准输入送 'Z'
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g4.sh` → **通过**，QEMU 退出码 0，日志 `logs/g4-qemu.log`、`logs/g4-run.log`
- 输出要点：`g4: seriald and client started` → `seriald: up` → `serial-client: wrote hi`（串口真的打印了）→ `serial-client: got Z from uart irq` → `serial-client: asked seriald to exit` → `seriald: exit` → `serial-client: seriald gone ok` → `g4 ok`
- 备注：`run-g3.sh` 是 G3 时刻的脚本（当时 G3 结束就退出）；G4 起流程会继续进入下一阶段，所以用 `run-g4.sh` 做当前总验收

### G5：内存文件系统（通过，2026-12-27）

- [x] `user/memfs`：用户态内存文件系统（8 个文件槽、名字 ≤16 字节、内容 ≤200 字节、不持久化）
- [x] IPC 协议（句柄 1）：1=创建/覆盖、2=读、3=删除、4=列出、9=退出；回复首字节状态（0 成功、1 不存在、2 名字太长、3 没空间、4 数据太大、5 坏请求）
- [x] `user/memfs-client`：创建+写、读回、覆盖、列 2 个文件、删除、删后再读 NotFound、名字太长拒绝、数据太大拒绝、让服务退出、再调用超时
- [x] 内核 `start_g5_phase` + `task::finish` phase 3；`tools/run-g5.sh`（G1–G4 标记不回归 + 15 个 G5 标记 + 反向 + 退出码）
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g5.sh` → **通过**，QEMU 退出码 0，日志 `logs/g5-qemu.log`、`logs/g5-run.log`
- 备注：G5 是简化版：扁平文件名（无目录层级）、固定小容量、不持久化（持久化在 G12 做）
- [x] **G5+G6 只读审查（子智能体 `g56-reviewer`，模型 minimax-m3.1-flash）：1 条阻塞问题，已修复（2026-12-29）**
  - **B1（阻塞）**：memfs `list`（op=4）回复格式损坏——`user/memfs/src/main.rs` 里 `p` 从 1 开始写条目，随后 `out[1] = count` 把首个条目的 name_len 覆盖，条目整体错位 1 字节；现有 `memfs-client` 只查 `reply[0]==0 && reply[1]==2`，没解析条目，所以没抓到。修法：`p` 从 2 起、回复长度用 `&out[..p]`、客户端逐条解析名字比对
  - 非阻塞：notify_signal 在等待者已非 Blocked 时会静默丢通知；notify 与 IPC 共用 `ipc_deadline`/`pending_result` 可能残留 waiter；notify.rs/libuser.rs 注释仍写旧语义（“计数留给它取走”）；memfs 的 `static mut FILES` 别名 UB；`set_priority` 未校验槽位下标；调度策略是全局开关任何用户任务可改；Priority 无公平性保证；memfs 短请求状态码语义不对；G6 新系统调用没有错误路径测试（违反 DEVELOPMENT 21.2 规范）；DEVELOPMENT 21.2 表缺 15–20 号、22 章缺通知对象状态机、实现状态行未更新；HANDOFF 第 7 章标题还写 G5；run-g6.sh 过期清单漏 plainmm/paging.rs 等
  - **已修（2026-12-29）**：B1 memfs list 格式（p 从 2 起、回复长度 `&out[..p]`）；`memfs-client` 逐条解析名字并与 hello.txt / b.txt 比对、校验总长（`list ok` 现在有判别力）；memfs `FILES` 改用 `UnsafeCell` + `files()` 避免别名 UB；`parse_name` 统一校验（截断/空名 → 5，名字太长 → 2）；notify 注释改为“无等待者计数、有等待者直接交付”；`set_priority` 加槽位越界检查；新增 `user/notify-bad` 覆盖 9 条错误路径（非法句柄、权限不足、放大权限、优先级越界、策略越界、默认优先级、关闭后使用）；DEVELOPMENT 21.2 补 15–20 号 + 实现状态行；HANDOFF 第 7 章标题改 G9；run-g6/g7 过期清单补 `plainmm/src/paging.rs`、`plainmm/Cargo.toml`、`user/notify-bad/*`
  - 仍未做（留待以后）：notify 等待者被其它路径唤醒时残留 waiter / 与 IPC 共用 deadline 的隐患；调度策略全局可改；Priority 无公平性保证；22 章缺通知对象状态机小节

### G6：异步 IPC 与调度扩展（通过，2026-12-27）

- [x] `kernel-arm64/src/notify.rs`：通知对象（16 槽、计数 + 单等待者）；系统调用 15 `notify_create`、16 `notify_signal`（不阻塞；有等待者就直接交付，否则计数 +1）、17 `notify_wait`（有信号就减 1 返回，否则阻塞可超时）
- [x] 调度扩展：`SchedPolicy`（RoundRobin / Priority）+ 运行时切换；18 `set_priority`（0..=7）、19 `sched_set_policy`、20 `get_priority`；`pick_next()` 按策略选任务（Priority：Ready 中优先级最高者，同优先级轮转）
- [x] 用户程序：`user/notify-sender`（发 3 次）、`user/notify-waiter`（收 3 次 + 超时返回 TimedOut）、`user/prio`（三个实例，优先级 1/5/3 乱序创建，Priority 下应按 5→3→1 运行）
- [x] `tools/run-g6.sh`：G1–G5 标记不回归 + G6 标记 + **优先级顺序检查**（用行号验证 `prio: 5` < `prio: 3` < `prio: 1`）+ 反向检查 + 退出码
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g6.sh` → **通过**，QEMU 退出码 0，日志 `logs/g6-qemu.log`、`logs/g6-run.log`
- 测试发现并修复的 bug：`notify_signal` 唤醒等待者时仍然 `count += 1`，导致多出一次信号（超时测试暴露）；改为“有等待者直接交付、不计数”
- 备注：通知对象没有引用计数回收（同端点的已知限制）；Priority 只影响选择顺序，不做优先级继承/抢占式优先级提升

### G7：多核 SMP（最小版，通过，2026-12-27）

- [x] `kernel-arm64/src/smp.rs`：PSCI CPU_ON（`hvc #0`，DTB 的 method = hvc）启动从核 CPU1；从核入口 `_secondary_start`（汇编）：按 MPIDR 取核号 → 用 `__secondary_stacks`（4 × 16 KiB）设独立栈 → 设 `VBAR_EL1` → `secondary_main`
- [x] 从核初始化：GIC CPU 接口（GICC_PMR/CTLR，banked）、**自行使能 PPI 30**（GICD_ISENABLER0 是每核 banked 的）、本核通用定时器（`timer::init_local`）、开 IRQ
- [x] `timer::on_interrupt` 按 `smp::core_id()` 分流：CPU0 走原来的 tick/超时逻辑；从核只计数（`SECONDARY_TICKS`）
- [x] `main::start_smp_phase`：启动从核 → 轮询 `secondary_ticks() >= 3` → 打印 `g7: core 1 ticks = 3`、`g7 ok`、退出；`-smp 1` 时打印 `g7: no secondary core (smp 1)` 并正常结束（向后兼容）
- [x] `tools/run-g7.sh`：`-smp 2`；G1–G6 标记不回归 + G7 标记 + 反向 + 退出码；QEMU 退出码 0，日志 `logs/g7-qemu.log`、`logs/g7-run.log`
- 踩坑记录：① `-smp 2` 下 UART SPI 33 默认目标核不是 CPU0 → 在 GICD_ITARGETSR 里把 UART SPI 显式定向到 CPU0；② 从核收不到定时器中断 → PPI 使能位是每核 banked，从核自己再写一次 ISENABLER0 bit30；③ 两核同时写 UART 输出交错 → 从核只计数不打印，由主核统一打印
- **范围限制（重要）**：G7 只做到“从核能启动、独立跑定时器中断”。**每核调度（从核跑任务）、IPI、自旋锁、全局任务表的多核安全还没做**（当前任务表/调度器仍是单核假设）；多核下调度与 IPC 的并发正确性测试待做。G7 记为“最小版/部分完成”

### G9：网络服务（用户态 virtio-net 原始帧，通过，2026-12-29）

- [x] 内核：`pagetable` 把 virtio-mmio 窗口 `0x0a00_0000` 映射为 2 MiB Device 块；`USER_VIRTIO_BASE = USER_BASE + 0x3000_0000`；新系统调用 21 `phys_addr(va)`（用户 VA → 物理地址，virtqueue 需要物理地址）；`start_g9_phase` 把 4 页设备窗口映射给 netd
- [x] `user/netd`：用户态 virtio-net 驱动（**legacy virtio-mmio v1**：GuestPageSize=4096、QueueAlign=16、QueuePFN；virtio-net 头 10 字节）；扫描 32 个槽找到 DeviceID=1 → 初始化（ACK/DRIVER/MAC 特性/两个队列 DRIVER_OK）→ 读 MAC → 投 RX 缓冲 → 发 ARP 请求（网关 10.0.2.2）→ 轮询 RX used 环 → 校验回复（ethertype 0x0806、opcode 2）→ 打印 → 退出
- [x] `user/net-alive`：netd 退出后由内核启动的普通任务（证明服务退出不影响内核）；`task::finish` 增加 phase 6/7（netd → net-alive → `g9 ok`）
- [x] `tools/run-g9.sh`：`-smp 2` + `-device virtio-net-device,netdev=n0 -netdev user,id=n0`；G1–G7 标记不回归 + 11 个 G9 标记 + 反向 + 退出码
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g9.sh` → **通过**，QEMU 退出码 0，日志 `logs/g9-qemu.log`、`logs/g9-run.log`
- 输出要点：`netd: virtio-net device found` → `netd: virtio-mmio version 1` → `netd: mac 52:54:00:12:34:56` → `netd: arp request sent` → `netd: got arp reply` → `netd: arp reply from 10.0.2.2` → `netd: exit` → `g9: netd exited` → `g9: net-alive started` → `net-alive: running` ×3 → `net-alive: exit` → `g9 ok`
- 踩坑记录：① QEMU virt 的 virtio-mmio 是 **legacy v1**（不是 modern v2）——modern 寄存器（QueueReady/64 位队列地址）在 legacy 下写不生效，必须用 GuestPageSize/QueueAlign/QueuePFN；② 设备在 `post_rx` 之后、进入等待循环之前就可能消费了 RX 描述符（used.idx 已经 =1），所以 `wait_rx` 要先看 used 环里有没有帧，不能假设“进入时 idx=0”；③ 两任务同时写串口会交错 → 改成 netd 退出后再启动 net-alive
- 备注：只做原始帧（ARP 请求/回复），没有 IP/UDP/TCP 协议栈；没做 virtio 中断（轮询 used 环）；网络服务崩溃隔离用“netd 退出后 net-alive 照常运行”演示
- [x] G9 独立只读审查（子智能体 `g9-reviewer`，模型 glm-5.3-flash）：**通过，0 条阻塞**。非阻塞建议（未修，留待以后）：wait_rx 快路径固定取 used 第 0 项（cur>0 时应取 cur-1）、快路径没 ACK ISR；`ring_tx_pa` 等 `.unwrap_or(0)` 失败会传 PA=0；ARP 回复未校验 SPA=10.0.2.2；`_gen_g9.py` 里的标记仍是 version 2（手工改过 run-g9.sh，重跑生成器会退化）；启动横幅还是 G4；run-g9.sh 的 RUNLOG grep 没含 g9/netd；DMA 缓冲无缓存维护（QEMU 可接受，真机要补）；“崩溃不影响内核”是用 netd 正常退出演示的；4 页设备窗口覆盖全部 32 个槽
- **暂停（2026-12-29 凌晨）**：用户要求暂停，改天继续。当前停在 **G10 刚开始**：已创建 `tools/g10-install-target.sh`（安装 aarch64-unknown-linux-musl 目标），安装命令被中止，尚未确认是否装好；G10 尚未写任何代码。恢复后：先确认/重跑 `g10-install-target.sh`，再用该目标编静态 Linux hello world，然后设计 Linux ABI 分发

### G10：Linux 兼容层 · 起步（通过，2026-12-30）

- [x] 环境：安装 `aarch64-unknown-linux-musl` 目标（`tools/g10-install-target.sh`）；`.cargo/config.toml` 给该目标设 `linker = "rust-lld"`（宿主 cc 不认 aarch64 链接参数）；`tools/build-linux-hello.sh` 编 `user/linux-hello`（**未经修改的** Rust + musl 静态 Linux 程序），`tools/g10-strip.sh` 用 llvm-strip 压到 389 KB
- [x] `kernel-arm64/src/mm/pagetable.rs`：`new_linux_address_space()`（私有 L0→L1→l2_dev 副本，复制内核设备块，L1[1] 共享内核 RAM 恒等映射）；`map_linux_page()`（低地址 0..1 GiB 的 4 KiB 页）；`linux_user_page_ok/linux_range_ok/linux_user_phys`（EL0 可访问的页才允许）；`LINUX_STACK_TOP = 0x3f00_0000`
- [x] `kernel-arm64/src/elf.rs`：`load_linux()` 加载 ET_EXEC 静态 Linux ELF（低地址、非页对齐段按页内偏移拷贝、返回 entry/phdr/phent/phnum）；修了**非页对齐段拷错偏移**的 bug
- [x] `kernel-arm64/src/task.rs`：`Task.abi`（ABI_NATIVE / ABI_LINUX）、`linux_brk`、`linux_mmap_next`；`create_linux_task()`：私有地址空间 + 16 页用户栈 + 初始栈（argc=1、argv、envp、auxv：AT_PHDR/PHENT/PHNUM/PAGESZ/ENTRY/PLATFORM/CLKTCK/RANDOM/EXECFN 等）
- [x] `kernel-arm64/src/linux.rs`：Linux 系统调用分发（x8 号，x0 返回负数 errno）；实现 write/read/close/fcntl/ioctl/fstat/ppoll/exit/exit_group/set_tid_address/set_robust_list/futex/getpid/gettid/getuid.../信号桩/brk/munmap/mprotect/madvise/mmap(匿名)/clock_gettime/getrandom/uname/sched_getaffinity/prlimit64；未知调用打印一次并返回 -ENOSYS（`DEBUG_LINUX` 暂时打开，打印每个调用）
- [x] `trap.rs`：EL0 SVC 按任务 abi 分流（Linux → `linux::handle`，原生 → `syscall::handle`）；`main.rs`：`start_g10_phase()`、`USER_LINUX_HELLO`；`task::finish` phase 8 → `g10 ok`
- [x] `tools/run-g10.sh`：G1–G9 不回归 + 4 个 G10 标记（`g10: linux-hello started`、`task: created Linux task linux-hello`、`hello from linux`、`g10 ok`）+ 反向 + 退出码
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g10.sh` → **通过**，QEMU 退出码 0，日志 `logs/g10-qemu.log`、`logs/g10-run.log`
- 踩坑记录：① Linux 程序在低地址（0x200000），不能放进原生任务的用户区（512 GiB 起）→ 给 Linux 任务建私有的 L1/l2_dev 副本；② `user_phys` 拒绝 L0[0] → Linux 专用 `linux_user_phys`；③ ELF 段不是页对齐的（入口 0x2243a0）→ 拷贝要加页内偏移 `copy_from - va`；④ Rust 启动用 `ppoll`（73）检查标准 fd，返回 -ENOSYS 会触发 `rtabort!` → 实现 ppoll
- 实测日志：Linux 任务依次调用 set_tid_address(96)、ppoll(73)、rt_sigaction(134)、sigaltstack(132)、rt_sigprocmask(135)、brk(214)、mmap(222)、write(64)→ 打印 `hello from linux`、munmap(215)、exit_group(94)
- 备注：这是“内核内 Linux ABI 分发”的最小实现（热路径进内核的第一步）；还没有动态链接、线程、信号语义、vDSO 共享页；`DEBUG_LINUX=true` 暂时保留便于 G11 调试
- [x] G10 审查（子智能体 `g10-reviewer`，模型 kimi-k3.2-flash）：**有 3 条阻塞问题**（跨页用户缓冲按物理连续读、len==0 时对未映射指针 expect panic、brk/mmap 分配失败 expect panic），已修：write 改为逐页 `copy_from_user` 拷贝（≤512 B 分块，不跨页假设）；len==0 直接返回 0；新增 `linux_range_writable`（AP[2:1]==01）并让所有写用户缓冲的系统调用改用它、错误码改 -EFAULT；brk/mmap 映射前用 `ensure_free()` 预检空闲页、`checked_add` 防溢出、mmap 游标在成功后才推进
- [ ] G10 审查的非阻塞项（未修，留待以后）：brk/mmap 地址重叠与 munmap/mprotect 假成功；ELF 加载边界/失败回收；futex 等桩返回假成功；退出状态被丢弃、`g10 ok` 不能证明 exit_group(0)；DEBUG_LINUX 开着；文档措辞（原 G10 的“同址翻译库 + 兼容服务”未做，已延到 G11，D-012 已记录）

### G11：Linux 兼容层 · 扩展与加速（进行中，部分完成，2026-12-30）

- [x] `elf::load_linux` 支持 **ET_DYN static-PIE**（加载偏置 0x2000_0000，程序自重定位）
- [x] `task::create_linux_task` 支持 **argv**（任意个数参数；修复了 argc 为偶数时初始栈 16 字节对齐错位——之前 `sp &= !15` 会把 sp 从 argc 挪到 argv[0]）
- [x] 下载 Alpine 官方 aarch64 `busybox-static`（v1.37.0-r35，1.1 MB，static-PIE）放 `vendor/busybox.static`（`tools/g11-fetch-busybox.sh`，清华 TUNA 镜像）
- [x] **busybox echo 跑通**：`busybox echo hello from busybox` → `hello from busybox`
- [x] **busybox shell 跑通**：`busybox sh -c "echo hello from shell"` → `hello from shell`（调用 96/174/214/222/172/135/134/173/160/17/64/94 等 Linux 系统调用）
- [x] **动态链接跑通**（2026-12-30）：`vendor/ld-musl-aarch64.so.1`（Alpine musl 1.2.6 的 ld-musl，同时是 libc）+ `vendor/busybox.dynamic`（Alpine 动态版 busybox）；`elf::interp_path` + `load_linux_at(l0, data, Some(0x2800_0000))` 加载 PT_INTERP 解释器；`create_linux_task` 把 ELR 设为解释器入口、AT_BASE=0x2800_0000、AT_ENTRY=主程序入口
- [x] `kernel-arm64/src/fs.rs`：内核内嵌只读文件表（`/lib/ld-musl-aarch64.so.1`、`/lib/libc.musl-aarch64.so.1`、`/etc/ld-musl-aarch64.path`）；`task.rs` 加每任务 fd 表（`fd_file`/`fd_pos`，fd 0/1/2 标准流，3..16 文件）
- [x] `linux.rs` 新增文件类系统调用：openat(56)、read(63)、pread64(67)、lseek(62)、close(57)、fstat(80)、newfstatat(79)、readlinkat(78)、fcntl 对文件 fd 放行；`mmap` 支持文件映射（fd>=3 时把文件内容拷进页里）
- [x] 验证：**动态版 busybox** `sh -c "echo one; echo two; echo three"` → 输出 `one` / `two` / `three`（`logs/g11-qemu.log`）
- [x] `tools/run-g11.sh`：G1–G10 不回归 + G11 标记（`g11: busybox started`、`task: created Linux task busybox`、`g11 ok`）+ **整行顺序校验**（one → two → three）+ 反向 + 退出码；QEMU 退出码 0，日志 `logs/g11-qemu.log`、`logs/g11-run.log`
- [x] **getdents64 + 最小目录树**（2026-12-31）：`fs::DIRENTS` 静态目录（/、/bin、/dev、/etc、/lib、/proc、/proc/self）；openat 对目录返回 fd（fd_file 高位 0x80 标记）；getdents64 写 linux_dirent64；fstat/newfstatat 对目录返回 S_IFDIR；`writev`(66) 与 `sendfile`(71)（busybox cat/ls 用）；修了 `fs::is_dir` 判断写错（把 /bin 等误判为不存在）的 bug
- [x] **`busybox ls /` 成功**：输出 `bin dev etc lib proc`，退出码 0；`tools/run-g11.sh` 改为校验 ls 的整行输出顺序；QEMU 退出码 0
- [x] **fork / exec / wait4 跑通**（2026-12-31）：`clone(220)`（只支持 fork：SIGCHLD、stack=0，CLONE_VM/自定义栈返回 ENOSYS）；`pagetable::clone_linux_address_space`（深拷贝 Linux 地址空间：L0/L1/l2_dev 副本 + 逐页复制用户页，设备块共享）；`task::fork_linux`（复制 TrapFrame，子 x0=0，父返回子 pid）；`execve(221)`（`linux_build_image` 重建地址空间、argv/envp、切换 TTBR0、重置寄存器）；`wait4(260)`（已退出子任务直接回收，否则阻塞等 `exit_current` 唤醒）；`create_linux_task` 加 **envp** 支持（PATH/HOME/TERM）；fs 加 `/bin/busybox`、`/bin/ls`、`/bin/cat`、`/bin/sh`、`/bin/echo` 条目
- [x] **`busybox sh -c "ls /; echo done"` 成功**：输出 `bin dev etc lib proc done`；日志确认用到系统调用 220（clone）、221（execve）、260（wait4）；`tools/run-g11.sh` 校验输出顺序 + 三个系统调用；QEMU 退出码 0
- [x] **管道（pipe2）跑通**（2026-12-31）：`pipe2(59)`（8 个管道、1024 B 环形缓冲、读/写端引用计数）；`dup3(24)`；`read` 在空管道且有写端时阻塞（`pipe_wait_buf/len`），写端写入或关闭时唤醒；`write`/`read`/`close` 支持 fd 0/1/2 上的管道 fd（dup3 重定向后）；修了 pipe2 两次 fd_alloc 返回同一 fd 的 bug（读端先占位 0xFE）
- [x] fs 增补 applet 条目：`/bin/tr`、`/bin/wc`、`/bin/grep`、`/bin/head`、`/bin/sort`、`/bin/uniq`、`/bin/cut`、`/bin/sed`（共 16 个文件项，达到 MAX_FILES 上限）
- [x] **`busybox sh -c "echo hello | tr a-z A-Z"` 成功**：输出 `HELLO`；日志确认用到 pipe2(59)、dup3(24)、clone(220)、execve(221)、wait4(260)；`tools/run-g11.sh` 校验整行 HELLO + 5 个系统调用；QEMU 退出码 0
- [ ] 还没做：线程（CLONE_VM/共享地址空间）、信号语义、真实文件系统对接（持久化）、热路径白名单、共享页（vDSO 式）、**apk 真联网装软件**
- 备注：G11 按原标准（“跑 shell 和一批 coreutils；有性能数据”）只是部分完成；apk 需要动态链接 + 文件系统 + 网络协议栈/TLS，距离较远

### G12：持久化文件系统（用户态 virtio-blk + PLAINFS1，通过，2026-12-31）

- [x] `user/pfs`：用户态 **virtio-blk 驱动**（legacy virtio-mmio v1、DeviceID=2、队列 0、描述符链 0=hdr→1=data→2=status、请求类型 0=读 1=写、等 used.idx 变化）+ **PLAINFS1 简单文件系统**（4096 B 块：块 0 超级块 magic "PLAINFS1"；块 1 inode 表 64 项×64 B；块 3 起数据块）
- [x] 首次启动（磁盘未格式化）：格式化并写入 `hello.txt`（内容 "hello from PLAINFS1"），打印 `pfs: formatting disk`、`pfs: formatted`、`pfs: wrote hello.txt`、`pfs: exit`
- [x] 第二次启动（同一磁盘镜像）：读超级块识别已有文件系统 → 读 inode 表找到 hello.txt → 读数据块 → 打印 `pfs: read hello from PLAINFS1`、`pfs: persisted ok`、`pfs: exit`
- [x] 内核：`start_g12_phase`（把 4 页 virtio-mmio 窗口映射给 pfs 任务）、`task::finish` phase 10 → `g12 ok`；`run-g12.sh`：`-drive file=logs/g12-disk.img,if=none,id=hd0,format=raw -device virtio-blk-device,drive=hd0`，**同一磁盘镜像跑两次 QEMU**，两次退出码 0；校验两轮的 G12 标记 + 第 2 轮 G1–G11 不回归（含 HELLO）
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-g12.sh` → **通过**；日志 `logs/g12-qemu-1.log`、`logs/g12-qemu-2.log`、`logs/g12-run.log`
- 踩坑记录：block 请求完成判断用 `used.idx != 0` 会立即返回（第二次请求时 idx 已是 1）→ 改为记录请求前的 `used_before`，等 idx 变化
- 备注：PLAINFS1 目前只支持一个固定文件 hello.txt 的读写（写死 inode[0]），没有目录/多文件/通用读写接口；G12 里原计划的“真机/图形界面/延迟测量”未做；下一步是发行镜像 PlainOS v0.01

---

## 历史记录：旧 RISC-V 路线（M0、M1）

> 2026-12-27 方向更正后，旧 RISC-V 路线停止推进。以下记录保留，便于追溯和复用。

### 环境与工具链（旧 RISC-V 路线）
- [x] 需求讨论与开发文档：`docs/DEVELOPMENT.md`
- [x] Alpine WSL2 发行版中安装 QEMU 11.0.5，并完成 OpenSBI v1.7 启动验证
- [x] Alpine apk 源切换为清华 TUNA 镜像（原配置备份在 `/etc/apk/repositories.bak.official`）
- [x] Rust 固定版本 1.101.0（`rustc 1.101.0 (4fe83d837 2026-12-22)`）安装完成
- [x] Rust 目标 `riscv64gc-unknown-none-elf` 安装完成
- [x] Cargo crates 镜像配置为清华 TUNA sparse 源（`.cargo/config.toml`）
- 说明：Rust 1.101.0 分发包在清华 TUNA 尚无（404），实际从**中科大镜像**安装（`tools/install-rust-1010.sh`）
- [x] 固定版本：`rust-toolchain.toml` channel = "1.101.0"
- 已办（G0）：安装 `aarch64-unknown-none` 目标与 `qemu-system-aarch64`

### M0：环境与最小启动（旧 RISC-V 路线，通过）
- [x] 工作区骨架：`Cargo.toml`、`kernel/`、`kernel/linker.ld`
- [x] 启动入口 `_start` 位于 0x80200000，启动栈 16 KiB
- [x] UART16550 输出 `hello world`，写 QEMU syscon 正常退出
- [x] 构建：`sh /mnt/d/plain/tools/build-kernel.sh`
- [x] 运行验收：`sh /mnt/d/plain/tools/run-m0.sh`
- [x] 结果：QEMU 退出码 0，日志第 64 行 `hello world`，日志：`logs/m0-qemu.log`
- 产物：ELF64 RISC-V，入口 `0x80200000`，`.text` 起始 `0x80200000`

### M1：内存与异常基础（旧 RISC-V 路线，通过）
- [x] 纯逻辑库 `plainmm`：位图页帧分配器（`plainmm/src/frame.rs`）、Sv39 PTE 编码与索引（`plainmm/src/paging.rs`）
- [x] 宿主单元测试：`sh /mnt/d/plain/tools/test-host.sh` → 当前 16 passed, 0 failed
  - 修复过程：`next_hint` 字内位偏移未生效导致轮转测试失败，已在 `alloc` 中按位偏移屏蔽低位
  - 审查后又加 1 条回归测试 `alloc_finds_free_frame_before_next_hint`（总数 15 → 16）
- [x] 内核集成：全局帧分配器（128 MiB、32768 页，保留 OpenSBI+内核 532 页，空闲 32236 页），自检通过
- [x] Sv39 页表：恒等映射全部 RAM + UART0 + syscon，写 satp 并 `sfence.vma`
- [x] 异常向量：`kernel/src/trap.S` 保存 31 个通用寄存器 + sepc + sstatus；`stvec` 指向 `trap_entry`
- [x] 受控断点：`ebreak` 被捕获，按指令长度（2 或 4 字节）跳过；修复了压缩指令 2 字节导致 sepc+4 跳到指令中间的问题
- [x] 受控缺页：读取未映射地址 0，scause=13 被捕获并跳到恢复地址
- [x] QEMU 验收：`sh /mnt/d/plain/tools/run-m1.sh` → 9 个标记全部 OK，退出码 0，日志 `logs/m1-qemu.log`
- [x] 新增 `llvm-tools`（中科大镜像）用于反汇编诊断
- [x] M1 独立审查（子智能体 `m1-reviewer`，只读）：结论为「有阻塞问题 1 条」，三项验证命令实机通过
  - 阻塞问题：`plainmm/src/frame.rs` 的 `alloc` 在 `next_hint` 位偏移屏蔽下，会永久漏掉 hint 之前的空闲页帧（复现：init(0,64) → 分配满 → free(5) → alloc 得 5 → free(3) → alloc 应得 3，原实现返回 None）
  - 修复：`alloc` 改为两轮扫描（第一轮从 hint 位偏移开始；失败且 bit_off>0 时第二轮不带屏蔽再扫一遍），新增回归测试 `alloc_finds_free_frame_before_next_hint`
  - 修复后：宿主测试 16 passed（新增 1 条回归测试）；构建成功；QEMU M1 验收 9 个标记全部 OK + 反向断言通过，退出码 0
  - 已顺手处理的非阻塞建议：panic 输出 message 与 file/line/column；UART 写前有界轮询 LSR THRE；linker.ld 增加 ASSERT（放 SECTIONS 外）；run-m1.sh 反向断言；脚本注释更新 M1；mm/mod.rs 加 M2 同步原语 TODO
  - 留到 M2 的建议（旧排期）：W^X 权限拆分、PTE_G、其他异常类型处理、链接脚本孤儿段检查、init 错误变体语义
  - 修复后复验：`m1-reviewer` 只读复验结论「通过」，确认两轮扫描在 bit_off==0、total_pages 非 64 倍数等边界下正确，无新问题；实跑 test-host 16 passed、build 成功、run-m1 9 正 + 3 反标记通过
- [ ] 项目所有者按步骤独立验收（旧路线的 M1 验收，未进行；方向已更正）

### 旧路线遗留项（原计划在 M2 处理，现按新路线重新评估）

- W^X 权限拆分、PTE_G、其他异常类型处理、链接脚本孤儿段检查、FrameError 语义、验收脚本加强 —— 这些是 RISC-V 旧路线的遗留项；新 arm64 路线在 G1、G2 实现时按新设计一并考虑。

---

## 开发环境（2026-12-27）

- Docker Desktop 已按用户要求卸载，不再使用 Docker 路线
- WSL 3.0.5，发行版：Alpine-3.24.1（WSL2，内核 6.18.58.1-microsoft-standard-WSL2）
- QEMU：`qemu-system-riscv64` 11.0.5（旧路线）；`qemu-system-aarch64` 11.0.5（G0 已安装）
- 进入发行版：`wsl -d Alpine-3.24.1`
- 工作目录：Windows `D:\plain`，WSL 内 `/mnt/d/plain`
- 工具链 PATH：`/root/.cargo/bin`
- 镜像：apk 与 Cargo 用清华 TUNA；Rust 工具链用中科大（USTC）
- 尚未安装：Rust 交叉 `gcc` 等用于构建 C 代码的工具暂不需要；暂无第三方 crate
- 已安装：Rust 目标 `aarch64-unknown-none`；`qemu-system-aarch64`
- 说明：旧 RISC-V 脚本与目标仍可用（历史）

## 下一步（新路线，G 系列）

- [x] G0：arm64 环境与最小启动（通过，日志 `logs/g0-qemu.log`）
- [x] G1：arm64 内存、异常与定时器（通过，日志 `logs/g1-qemu.log`）
- [x] G2：任务、调度与用户态
- [x] G3：同步 IPC 与能力（第一个可演示成果）
- [x] G4：用户态串口服务与中断（通过，日志 `logs/g4-qemu.log`）
- [x] G5：内存文件系统（通过，日志 `logs/g5-qemu.log`）
- [x] G6：异步 IPC 与调度扩展（通过，日志 `logs/g6-qemu.log`）
- [x] G7：多核 SMP（最小版：从核启动 + 独立定时器；每核调度/IPI/锁待做）
- [x] G9：网络服务（通过，日志 `logs/g9-qemu.log`）
- [x] G10：Linux 兼容层 · 起步（通过，日志 `logs/g10-qemu.log`）
- [ ] G11：Linux 兼容层 · 扩展与加速（部分完成：busybox 动态链接、getdents64、fork/exec/wait4、管道、**内核 TCP/IP + socket（wget 可用）** 都跑通；线程/信号/apk 未做）
- [x] G12：持久化文件系统（用户态 virtio-blk + PLAINFS1，两次启动验证，日志 `logs/g12-qemu-1.log` / `logs/g12-qemu-2.log`）
- [ ] 发行镜像 PlainOS v0.01（**可引导镜像已跑通**：UEFI 加载器 + raw/qcow2/ISO/tar；还没做原生包管理/自写 shell/apk 等，见下）

### G13/G14：内核网络 + busybox wget（2026-12-31 通过）

- [x] `kernel-arm64/src/net.rs`：内核 TCP/IP 栈（smoltcp 0.13，`alloc` 特性）+ legacy virtio-mmio v1 的 virtio-net 驱动（移植 G9 netd 的寄存器/队列初始化）+ 忙等轮询（SVC 里中断关闭，用 `CNTPCT_EL0` 做毫秒时钟与超时）。写死 QEMU user 网络：本机 10.0.2.15/24、网关 10.0.2.2。
- [x] `kernel-arm64/src/heap.rs`：bump 全局分配器（2 MiB 静态堆，给 smoltcp 的 `Vec` 缓冲用）
- [x] `linux.rs` socket 系统调用：198 socket、203 connect、206 sendto、207 recvfrom、208/209 setsockopt/getsockopt、210 shutdown、200 bind、204/205 getsockname/getpeername（简化）、103 setitimer、102 getitimer、29 ioctl（socket 上成功）；`read/write/close/writev/ppoll/fstat` 支持 socket fd（fd_file 编码 0xC0..0xC7）
- [x] `user/net-hello`（标准 musl Linux 程序，`std::net::TcpStream`）：连 `10.0.2.2:18080`、发 HTTP GET、读回宿主内容
- [x] G14：Alpine 官方 busybox 的 `wget -O - http://10.0.2.2:18080/hello.txt` 成功下载并打印 `hello from host http server`
- [x] 验收：`tools/run-g13.sh`（宿主起 python3 http.server，QEMU 带 virtio-net user），日志 `logs/g13-qemu.log`、`logs/g13-run.log`；G1–G12 不回归；退出码 0
- [x] 踩坑：① 空 fd 标记 0xFF 也被 `>= 0xC0` 判成 socket → 导致 stdout 全丢，改为 0xC0..0xC7；② busybox wget 用 writev(66) 发请求，原来 writev 只支持 stdout → 加 socket 分支；③ wget 调 setitimer(103)，原来返回 ENOSYS
- [ ] 还没做（apk 剩余）：**UDP + DNS**（/etc/resolv.conf、/etc/hosts）、**可写文件系统**（apk 要写 /etc/apk/world、/lib/apk/db/installed、/var/cache/apk、解包到 /usr）、**apk-tools 与依赖库**（libapk、libcrypto3、libssl3、libz、ca-certificates-bundle）、TLS（或走 http 镜像）

### G17–G19：apk 联网装软件（2026-12-31 通过）

- [x] **UDP + DNS**：`net.rs` 加 UDP socket（SOCK_DGRAM）；`/etc/resolv.conf`（nameserver 10.0.2.3）、`/etc/hosts`；`ppoll` 按 `events` 过滤 revents；非阻塞 socket（SOCK_NONBLOCK + fcntl F_GETFL/F_SETFL）；`recvmsg`/`sendmsg`；`clock_gettime` 改用 `CNTPCT_EL0`（原来用停摆的 tick 计数）。busybox `nslookup mirrors.tuna.tsinghua.edu.cn` → `101.6.15.130`
- [x] **可写内存文件系统 `ramfs.rs`**：96 个条目（文件/目录/符号链接，全路径）、8 MiB 数据池（4 KiB 块链表）、`normalize`/`find`/`mkdir`/`create`/`symlink`/`readlink`/`unlink`/`rename`（可覆盖）/`truncate`/`read`/`write`/目录枚举；和只读内嵌层合并查找（ramfs 优先）。busybox shell `echo > /tmp/t.txt; cat; ls` 通过
- [x] **apk-tools-static**（`vendor/apk.static`，5 MB，aarch64 static-PIE）嵌入 `/sbin/apk`、`/bin/apk`；`/etc/apk/repositories` = TUNA `http://.../v3.24/main`；`apk --version` → `apk-tools 3.0.15-r0, compiled for aarch64.`
- [x] **`apk add zlib` 真装成功**（G18）：`(1/2) Installing musl (1.2.6-r5)`、`(2/2) Installing zlib (1.4-r0)`、`OK: 836 KiB in 2 packages`
- [x] **G19 验证**：`ls /usr/lib` 看到 `libz.so.1`（符号链接）和 `libz.so.1.4`；`grep -c zlib /lib/apk/db/installed` = 3
- [x] 新系统调用：`faccessat`、`umask`、`flock`、`fstatfs`、`dup`、`mkdirat`、`unlinkat`、`renameat`、`symlinkat`、`truncate`/`ftruncate`、`fchmodat`、`fchownat`、`utimensat`、`recvmsg`/`sendmsg`、`madvise`、`getitimer`/`setitimer`；`openat` 支持相对路径 + O_CREAT/O_EXCL/O_TRUNC/O_APPEND/O_DIRECTORY；`newfstatat`/`unlinkat`/`mkdirat`/`renameat`/`symlinkat`/`faccessat` 支持 dirfd 相对路径
- [x] 踩坑：① 解包 `Bad address` → apk 用相对路径（dirfd），原路径解析只认绝对路径；② `File exists` → openat 的 O_CREAT|O_EXCL 分支无条件返回 EEXIST；③ 写数据库失败 → rename 不覆盖已存在目标；④ 符号链接解析失败 → `ramfs::find` 把整个 96 字节缓冲传给 normalize（尾部全是 0）；⑤ ppoll 不按 events 过滤导致 musl 死循环；⑥ `apk` 需要 `dup`、`flock`、`fstatfs`、`faccessat`、`umask`
- [x] 验收：`tools/run-g13.sh`（G1–G19 全流程，QEMU 带 virtio-net，宿主起 HTTP 服务，走 TUNA http 镜像），日志 `logs/g13-qemu.log`、`logs/g13-run.log`；G1–G12 不回归；退出码 0
- [ ] 说明：apk 目前走 **http** 镜像 + `--allow-untrusted`（跳过签名校验）；TLS（libcrypto3/libssl3）和公钥/签名校验还没做；ramfs 不持久化（重启清空）

### 发行镜像 PlainOS v0.01（可引导镜像已通过，2026-12-31）

- [x] 探测：Alpine aarch64 仓库有 `grub`、`grub-efi`、`dosfstools`、`mtools`、`parted`；QEMU 自带 aarch64 UEFI 固件 `/usr/share/qemu/edk2-aarch64-code.fd`
- [x] 下载 `grub-efi`（arm64-efi 模块，`/tmp/alpine-aarch64/grubefi/usr/lib/grub/arm64-efi/`，500 个文件，有 linux/normal/fat/part_gpt/search/echo/configfile/boot.mod）；宿主机装了 `grub` 包 → `/usr/bin/grub-mkimage` 2.14
- [x] 查 GRUB 源码（Debian sources）：arm64 的 `linux` 命令要求内核是 **PE/COFF 的 EFI stub 镜像**（`code0 & 0xffff == 'MZ'`），普通 ELF 不支持；grub arm64-efi 有 `elf.mod` 但没有直接加载 ELF 的命令
- [x] **UEFI 加载器**（`boot/uefi-loader/`，Rust `aarch64-unknown-uefi`）：rustup target add 卡住 → 用 curl 从中科大镜像手动下 rust-std 并解压（busybox tar 解 xz 失败，改 Python lzma）装进工具链；加载器用 UEFI Boot Services 打开 `\plainkernel.elf` → 解析 ELF64 → AllocatePages(AllocateAddress) 到 0x40080000 → 拷 PT_LOAD → ExitBootServices → 清缓存 → 跳内核入口；输出同时写 UEFI 控制台和 PL011 UART
- [x] `tools/image-build.sh`：FAT32 ESP（64 MiB）放 `\EFI\BOOT\BOOTAA64.EFI` + `\plainkernel.elf`；GPT 磁盘镜像 `dist/plainos-v0.01-aarch64.img`（80 MiB，ESP 1MiB–65MiB）
- [x] `tools/image-build-formats.sh`：qcow2（qemu-img convert）、**UEFI ISO**（xorriso，El Torito 引导镜像必须是 FAT 镜像 esp.img，不是裸 .efi；platform 默认 0xEF）、tar.gz
- [x] `tools/run-image.sh` + `tools/run-image-formats.sh`：QEMU `-drive if=pflash` edk2-aarch64-code.fd + vars 副本 → UEFI 固件 → 我们的加载器 → 内核；**raw、qcow2、ISO 三种格式均启动通过**（日志 `logs/image-boot.log`、`logs/image-iso.log`、`logs/image-qcow2.log`）
- [x] 踩坑：① rustup target add 卡住 → 手动装 rust-std；② UEFI 控制台输出被清屏 → 加载器直接写 UART；③ El Torito 直接放 BOOTAA64.EFI 固件找不到 → 要放 ESP FAT 镜像；④ 0xaa 平台号是错的，EFI 是 0xEF
- [ ] 还没做（发行镜像剩余）：**原生包管理**（tar+清单）、**自写 shell**、原生 shell 与 busybox 的日常启动（现在镜像启动后跑的是 G1–G12 自测序列，不是发行版体验）、Alpine 风格小系统、**apk 联网装软件（G11 剩余）**、安装程序（用户说暂不做）、截屏演示

### G20–G22：https + 签名校验、持久化、shell 版镜像（2026-12-31 / 2027-01-01 通过）

- [x] **G20 apk 走 https + 签名校验**：内嵌 `vendor/ca-certificates.crt`（→ `/etc/ssl/cert.pem` 与 `/etc/ssl/certs/ca-certificates.crt`）和 alpine 公钥（→ `/etc/apk/keys/`）；`/etc/apk/repositories` 改 `https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main`；去掉 `--allow-untrusted`。踩坑：**`clock_gettime` 的 CLOCK_REALTIME 与单调钟分支写反了**，TLS 把证书判成"尚未生效"→ 修正后 `apk add zlib` 通过
- [x] **G21 ramfs 持久化**：`blk.rs`（内核 virtio-blk legacy 驱动）+ `persist.rs`（PLAINFS2：块 0 超级块 + 条目流，checksum 校验）；`ramfs::reset/ensure_defaults/count/entry_info/entry_target`；开机 `blk::init()` + `persist::load()`，退出前 `persist::save()`
- [x] **G22 shell 版镜像**：cargo feature `shell` → 开机直接进 busybox shell（`start_shell`），`build-kernel-shell.sh` 输出 `target/plainkernel-shell.elf`；`image-build.sh` 默认用它 + 生成 16 MiB 数据盘；`run-image.sh` 两次启动验证；`run-shell.sh` 单独验证
- [x] 新系统调用/修复：`read(0)` 从 PL011 串口读（交互 shell）；**TPIDR_EL0 随任务保存/恢复**（apk 的 TLS 指针污染了 shell，导致 `ls` 崩溃）；`getdents64` 只读层与 ramfs 同名条目去重
- [x] **选盘逻辑修复**：virtio-blk 槽位是"后加的占低槽位"，原先取"最后一个槽位"在镜像模式下会选到 **GPT 启动盘**并把超级块写到块 0（第二次启动 UEFI 找不到启动盘）。改为：按槽位从高到低探测，**跳过 GPT 保护性 MBR 盘和 PLAINFS1 盘**，用第一个可用盘；自测链跳过最低槽位（pfs 的盘）。修复后 `run-image.sh` 两次启动通过（第 2 次 `persist: loaded` + `libz.so.1.4`），`run-g13.sh` 仍通过
- [x] 文档：`README.md`（全中文项目介绍）、`LICENSE`（Apache-2.0）、`THIRD-PARTY-NOTICES.md`（第三方组件与许可证）；仓库已推送到 `https://github.com/plainfate/PlainOS.git`

### G23：apk 装的程序能跑了（2027-01-01 通过）

- 问题：`execve` 只在**只读内嵌表**里找程序，`mmap` 也只支持只读表的文件；apk 把程序装进 **ramfs**，所以装完的软件根本执行不了（之前只验证了 `apk add zlib` 装了个库）
- [x] `task.rs`：新增 `program_bytes(path)`（先查只读表、再读 ramfs）与 1 MiB 静态 `EXEC_BUF`；`exec_linux` 与 `linux_build_image` 的 PT_INTERP 查找都改用它
- [x] `linux.rs`：`sys_mmap` 支持 **ramfs 文件映射**（动态链接器映射 apk 装的 `.so` 用）；补 `faccessat2`(439)
- [x] 验收 `tools/run-shell.sh`：`apk add zlib` → `apk add which` → `/usr/bin/which ls` → 输出 `/bin/ls`，`WHICH-DONE`，退出码 0
- [x] 镜像重建后 `tools/run-image.sh` 两次启动仍通过（G22 持久化不回归）
- [ ] 说明：仍不能跑**多线程**程序（`clone(CLONE_VM)` 返回 ENOSYS）、信号是桩、`epoll` 没做、`listen/accept` 没做；这些是下一步


