# plainkernel 交接文档

> 交接日期：2026-12-27  
> 当前阶段：**方向已更正为“通用微内核”（arm64 先行、x86_64 随后，长期目标是运行现成的 Linux 程序）**；文档 v0.3；**G0–G22 已完成并通过验收**（G1–G21 由 `tools/run-g13.sh` 全流程验收；G22 由 `tools/run-shell.sh`、`tools/run-image.sh` 验收）；**apk 联网装软件已跑通**（https 镜像 + 签名校验 + 持久化）；**发行镜像 PlainOS v0.01 已能 UEFI 启动并直接进 busybox shell**（镜像模式下的持久化盘选盘逻辑还有一个已知问题，见 `PROGRESS.md` 的 G22 记录）  
> 读者：接手本项目的下一位模型 / 开发者  
> 配套文档：`docs/DEVELOPMENT.md`（v0.3，27 章 + 附录）、`docs/DECISIONS.md`（已确认决策 D-001 至 D-007）、`PROGRESS.md`（进度与验证记录）、`README.md`（全中文项目介绍）、`THIRD-PARTY-NOTICES.md`（第三方组件与许可证）  
> git 远程：`origin` = `https://github.com/plainfate/PlainOS.git`，分支 `main`（已推送）

---

## 1. 一句话说明

**plainkernel** 是一个用 Rust 从零写的**通用微内核**。内核只保留调度、内存、IPC、能力、异常这些机制，驱动、文件系统、网络协议都放到用户态。**arm64 先行，x86_64 随后**（先在 QEMU 模拟器上）；长期目标是**能运行现成的 Linux 程序**——通过用户态兼容层，加上三项加速：同址翻译库、热路径系统调用进内核、共享页（vDSO 式）。

项目所有者不是专业人士，靠“日志 + 命令”自己验收。你的工作方式是：AI 主力写代码，项目所有者独立验证。

> **重要：方向已改。** 旧版交接文档写的是“面向小型嵌入式设备、RISC-V 微内核”。2026-12-27 用户明确说真实目标是**通用内核**，于是文档全部改写，旧 RISC-V 路线的 M0、M1 保留为历史（见附录 A），旧 M2–M8 排期作废，新路线用 **G 系列**里程碑。不要再按旧文档的 RISC-V 计划推进。

---

## 2. 当前状态

| 项目 | 状态 |
|---|---|
| 项目名 | plainkernel |
| 语言 | Rust，固定 1.101.0 |
| 定位 | **通用微内核**（2026-12-27 更正） |
| 目标架构 | **arm64 先行，x86_64 随后**（QEMU 模拟器） |
| 长期目标 | 能运行现成的 Linux 程序（用户态兼容层 + 三项加速） |
| 已完成（旧 RISC-V 路线） | M0（最小启动）、M1（内存与异常基础），16 宿主测试通过，QEMU 9 标记通过 |
| 已完成（新 arm64 路线） | **G0–G10**：最小启动、内存/异常/定时器、任务/调度/用户态、同步 IPC 与能力、用户态串口服务与中断、内存文件系统、异步通知与优先级调度、多核 SMP（最小版）、网络服务（virtio-net 原始帧）、Linux 兼容层起步（静态 Linux hello world） |
| 当前正在做 | G11（进行中，部分完成）：动态链接（PT_INTERP + ld-musl + 内嵌只读文件表）已跑通；getdents64/clone/execve、apk 待做 |
| 下一步 | **G11 剩余**：动态链接（PT_INTERP）、openat/read/getdents64/clone/execve 等系统调用、文件系统、apk 联网装软件；然后 G12 与发行镜像 |
| 旧路线状态 | M0、M1 记录保留；旧 M2 及以后排期作废；RISC-V 专用代码先保留，不再作为验收对象 |

### 验证结果（旧 RISC-V 路线，交接时实测，仍可复现）

- 宿主单元测试：**16 passed, 0 failed**
- QEMU M1 验收（RISC-V）：**9 个正向标记全部 OK，3 条反向断言正常，退出码 0**
- 日志：`logs/m1-qemu.log`
- M1 独立审查：子智能体 `m1-reviewer` 发现 1 条阻塞问题，已修复，复验结论「通过」

新路线（arm64）**G0–G10 已通过，G11 部分完成**：最新验收 `tools/run-g11.sh`（G1–G11 标记不回归 + 反向检查 + 退出码 0，日志 `logs/g11-qemu.log`、`logs/g11-run.log`）。G11 目前跑到 busybox 的 shell（静态与动态版都通），getdents64/clone/execve 与 apk 未做。

---

## 3. 环境与进入方式

- 主机：Windows（工作目录 `D:\plain`）
- 运行环境：WSL2 发行版 `Alpine-3.24.1`（WSL 3.0.5）
- WSL 内工作目录：`/mnt/d/plain`
- 进入发行版：`wsl -d Alpine-3.24.1`
- 工具链 PATH：`/root/.cargo/bin`（所有脚本里已 export）

### 旧 RISC-V 的三条验证命令（仍可用，属历史路线）

```powershell
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/test-host.sh
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/build-kernel.sh
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/run-m1.sh
```

### 新路线（arm64）验证命令（G11 部分完成）

```powershell
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/build-kernel-arm64.sh
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/run-g11.sh
```

环境已装好：Rust 目标 `aarch64-unknown-none`；`qemu-system-aarch64` 11.0.5；脚本 `tools/g0-install.sh`。
G0 采用 QEMU 直接加载 ELF（`-kernel`）+ 半主机（semihosting）退出，不需要 UEFI 固件。
`tools/run-g0.sh` 保留为“能启动”的冒烟测试（只查 `hello world` + 退出码）。

### 镜像源（务必保持）

用户在中国大陆，要求**一切走国内镜像**：

| 用途 | 镜像 | 配置位置 |
|---|---|---|
| Alpine apk | 清华 TUNA | `/etc/apk/repositories`（原配置备份在 `/etc/apk/repositories.bak.official`） |
| Cargo crates | 清华 TUNA sparse | `.cargo/config.toml` |
| Rust 工具链 | 中科大 USTC | `tools/install-rust-1010.sh` 里的环境变量；`/etc/profile.d/rust-mirror.sh` |

**重要坑**：Rust `1.101.0` 的分发包在清华 TUNA 还没有（404），所以 Rust 工具链实际用的是中科大镜像。以后安装 Rust 组件（如 `aarch64-unknown-none` 目标）要设置：

```sh
export RUSTUP_DIST_SERVER=https://mirrors.ustc.edu.cn/rust-static
export RUSTUP_UPDATE_ROOT=https://mirrors.ustc.edu.cn/rust-static/rustup
```

### 已经装了什么

- QEMU：`qemu-system-riscv64` 11.0.5（旧路线，自带 OpenSBI v1.7 固件）；`qemu-system-aarch64` 11.0.5（G0 已安装）
- Rust：`rustc 1.101.0 (4fe83d837 2026-12-22)`，目标 `riscv64gc-unknown-none-elf`（旧路线）、`aarch64-unknown-none`（G0 已安装）
- `llvm-tools`（反汇编用）
- 构建基础包 `build-base`（gcc 等）

### 没有装 / 已移除

- **Docker Desktop 已按用户要求卸载**，不要重新安装或回到 Docker 路线。
- 没有装任何第三方 crate（目前只用 `core`）。
- 没有装 Rust 交叉 gcc 等 C 工具链（目前不需要）。

---

## 4. 工作区文件地图

```text
D:\plain\
├── Cargo.toml                 # workspace：members = ["kernel", "kernel-arm64", "plainmm"]
├── Cargo.lock
├── rust-toolchain.toml        # channel = "1.101.0"
├── .cargo/config.toml         # riscv 与 aarch64 两套 target rustflags + crates 清华镜像
├── PROGRESS.md                # 进度与验证记录（已更新为新方向）
├── docs/
│   ├── DEVELOPMENT.md         # 开发文档 v0.3（通用微内核，27 章 + 附录）
│   ├── DECISIONS.md           # 已确认决策 D-001 至 D-007（新）
│   └── HANDOFF.md             # 本文件
├── kernel/                    # 旧 RISC-V 内核代码（保留，不再作为新路线验收对象）
│   ├── Cargo.toml
│   ├── linker.ld
│   └── src/
│       ├── main.rs
│       ├── console.rs
│       ├── trap.rs
│       ├── trap.S
│       └── mm/
│           ├── mod.rs
│           └── pagetable.rs
├── kernel-arm64/              # 新路线 arm64 内核（G2：任务、调度与用户态）
│   ├── Cargo.toml             # 包名 plainkernel-aarch64
│   ├── linker.ld              # BASE_ADDRESS = 0x40080000
│   └── src/
│       ├── main.rs            # _start（EL2→EL1 兼容）、kernel_main（G1 流程）
│       ├── console.rs         # PL011 UART、semihosting 退出
│       ├── trap.rs            # VBAR_EL1 异常向量、TrapFrame、BRK/数据异常/IRQ
│       ├── gic.rs             # GICv2 最小驱动（INTID 30 定时器中断）
│       ├── timer.rs           # ARM 通用定时器（100 ms 中断）
│       ├── task.rs            # 任务表、内核栈、轮转调度、地址空间切换
│       ├── elf.rs             # ELF64/AArch64 静态加载器
│       ├── syscall.rs         # svc 系统调用分发（debug_write/task_exit/task_yield）
│       ├── build.rs           # 传 -Tkernel-arm64/linker.ld
│       └── mm/
│           ├── mod.rs         # 页帧分配器（复用 plainmm）
│           └── pagetable.rs   # arm64 4 级页表、MMU、W^X 自检
├── libuser/                   # 用户态运行时（G2 最小版：syscall 封装、_start、panic）
├── user/                      # 用户程序（hello-a、hello-b）与 user.ld
├── plainmm/                   # 纯逻辑库（可复用）
│   └── src/
│       ├── lib.rs
│       ├── frame.rs           # 位图页帧分配器（复用）
│       └── paging.rs          # Sv39 PTE 编码（RISC-V 专用，旧路线）
├── tools/
│   ├── build-kernel.sh        # 旧 RISC-V 构建
│   ├── test-host.sh           # 宿主单元测试
│   ├── run-m0.sh              # 旧 M0 验收
│   ├── run-m1.sh              # 旧 M1 验收
│   ├── g0-env-check.sh        # G0 环境检查
│   ├── g0-install.sh          # 安装 aarch64 目标与 qemu-system-aarch64
│   ├── build-kernel-arm64.sh  # G0 arm64 构建
│   ├── run-g0.sh              # G0 验收（QEMU aarch64）
│   ├── run-g1.sh              # G1 验收（QEMU aarch64）
│   ├── run-g2.sh              # G2 验收（QEMU aarch64）
│   ├── g1-env-probe.sh        # G1 环境探测（dump DTB）
│   ├── dtb-dump.py            # DTB 简易解析（G1 探测用）
│   ├── setup-alpine-mirror.sh
│   └── install-rust-1010.sh
├── logs/
│   ├── m0-qemu.log
│   ├── m1-qemu.log
│   ├── g0-qemu.log            # G0 验收日志（历史）
│   ├── g0-run.log
│   ├── g1-qemu.log            # G1 验收日志
│   ├── g1-run.log
│   ├── g2-qemu.log            # G2 验收日志
│   └── g2-run.log
└── target/                    # 构建产物（不必提交）
```

新路线（arm64）已有 G0、G1、G2 的代码（`kernel-arm64/`、`libuser/`、`user/`）。

---

## 5. 已实现内容（旧 RISC-V 路线，接手必读的教训）

### 5.1 旧路线内存布局（RISC-V，历史）

| 项 | 值 |
|---|---|
| RAM 起始 | `0x8000_0000`（`mm::RAM_BASE`） |
| RAM 大小 | 128 MiB（QEMU `-m 128M`） |
| 内核加载地址 | `0x8020_0000` |
| UART0 | `0x1000_0000` |
| syscon 测试设备 | `0x0010_0000` |
| 页大小 | 4 KiB |
| 保留页 | 532 页 |
| 空闲页 | 32236 页 |

### 5.2 页帧分配器（`plainmm/src/frame.rs`，**可复用**）

- `FrameAllocator<const WORDS: usize>`，位图 1 = 已用；128 MiB 用 `WORDS = 512`。
- 方法：`new()`（const）、`init(base_pfn, total_pages)`、`alloc()`、`free(pfn)`、`mark_used(pfn)`、`mark_range_used(start, count)`、`is_used(pfn)`、`free_count()`、`total_pages()`、`base_pfn()`。
- `alloc()` 是**两轮扫描**：第一轮从 `next_hint` 的位偏移开始（轮转语义）；失败且 `bit_off > 0` 时第二轮不带屏蔽再扫一遍，避免漏掉 hint 之前的空闲页。**这是审查发现并修复过的 bug，不要改回单轮屏蔽扫描。**
- 错误：`OutOfRange`、`DoubleFree`、`TooManyPages`、`NotInitialized`。

### 5.3 旧路线其余部分（RISC-V 专用，保留为历史）

- `plainmm/src/paging.rs`：Sv39 PTE 编码与索引（RISC-V 专用）。
- `kernel/src/mm/pagetable.rs`：Sv39 页表、恒等映射 128 MiB RAM + UART0 + syscon、`satp`、`sfence.vma`。
- `kernel/src/trap.rs` / `trap.S`：`stvec` 异常入口、断点与加载缺页测试。
- `kernel/src/console.rs`：UART16550 输出、QEMU syscon 退出。
- 教训：压缩指令下 `ebreak` 长度判断（低 2 位 `0b11` 才是 4 字节）——RISC-V 专用。
- 教训（通用）：验收脚本“正向标记 + 反向断言 + 退出码”；构建失败后不要跑旧二进制。

### 5.4 新路线（arm64）已完成 G0–G10，G11 部分完成

见 `docs/DEVELOPMENT.md` 第 15 章 G 系列。

- **G0**：QEMU `virt`（cortex-a72）+ `-kernel` 加载 ELF，入口 `0x40080000`，PL011 UART 输出，semihosting `SYS_EXIT` 退出（x0=0x18，x1 指向参数块 `[0x20026, exit_status]`）。
- **G1**（2026-12-27 通过）：`kernel-arm64/src/mm/`（复用 `plainmm::FrameAllocator`，128 MiB=32768 页，保留内核 152 页，空闲 32616 页）；arm64 4 级页表、4 KiB 页、48 位 VA，恒等映射 128 MiB RAM（.text 只读可执行 / .rodata 只读 / 其余 RW XN）＋ GIC/UART 用 2 MiB 块 Device-nGnRnE；`VBAR_EL1` 异常向量；BRK 跳过、数据异常受控恢复、W^X 写保护自检；GICv2（GICD 0x08000000 / GICC 0x08010000）＋ 通用定时器（62.5 MHz，100 ms，INTID 30），`wfi` 等到 3 次 tick。日志 `logs/g1-qemu.log`。
- 实测：`boot exception level: 1`（QEMU 直接以 EL1 启动；代码仍保留 EL2→EL1 分支）。
- **G2**（2026-12-27 通过）：任务表 8 槽、每任务 16 KiB 内核栈（静态数组）、TrapFrame 现场、轮转调度（10 ms 时间片）、每任务 L0（复制内核 L0[0] 共享恒等映射，用户区从 0x8000000000 = L0[1] 起）、ELF64 静态加载、EL0 用户态、`svc #0` 系统调用（debug_write/task_exit/task_yield）、libuser、两个用户程序 A/B 交替输出 3 轮后退出（`context switches: 13`）。日志 `logs/g2-qemu.log`。
- **G3**（2026-12-27 通过）：句柄表（每任务 16 项、权限位 SEND/RECV/MANAGE）、端点表、同步 IPC（ipc_call/receive/reply）、阻塞与唤醒、超时、PeerClosed；`user/ipc-a`、`user/ipc-b` 测试；G3 审查发现 3 条阻塞问题已修（buf_cap 截断、权限检查、单槽覆盖 → WouldBlock）。
- **G4**（2026-12-27 通过）：UART 设备页映射给 seriald（USER_DEVICE_BASE 0x8020000000）、GIC UART INTID 33、irq_wait/irq_ack 中断转发、`user/seriald`（IPC 写串口/等中断读字符/退出）、`user/serial-client`；`( sleep 3; printf Z ) | qemu ...` 注入 'Z' 验证 UART 中断。日志 `logs/g4-qemu.log`。
- **G5**（2026-12-27 通过）：`user/memfs`（8 槽、名字 ≤16 B、内容 ≤200 B、不持久化）、`user/memfs-client`；IPC 协议 1=创建/覆盖、2=读、3=删除、4=列出、9=退出；日志 `logs/g5-qemu.log`。
- **G6**（2026-12-27 通过）：`notify.rs` 通知对象（16 槽、计数+等待者）；系统调用 15 notify_create / 16 notify_signal / 17 notify_wait、18 set_priority / 19 sched_set_policy / 20 get_priority；调度策略 RoundRobin/Priority 可切换；`user/notify-sender`、`user/notify-waiter`、`user/prio`；`run-g6.sh` 校验优先级顺序 5→3→1。日志 `logs/g6-qemu.log`。
- **G7**（2026-12-27 通过，最小版）：`smp.rs` PSCI CPU_ON（`hvc #0`）启动 CPU1，`_secondary_start` 设独立栈 + VBAR + GIC CPU 接口 + 自行使能 PPI 30 + 本核定时器；从核只计数不打印，主核轮询后打印 `g7: core 1 ticks = 3` / `g7 ok`。`run-g7.sh` 用 `-smp 2`。**范围限制：每核调度、IPI、自旋锁、任务表多核安全还没做**。
- **G9**（2026-12-29 通过）：`user/netd` 用户态 virtio-net 驱动（QEMU virt 的 virtio-mmio 是 legacy v1：GuestPageSize/QueueAlign/QueuePFN，virtio-net 头 10 字节）；扫描槽找 DeviceID=1 → 两个队列 → 发 ARP 请求网关 10.0.2.2 → 收到回复；`user/net-alive` 在 netd 退出后运行证明内核不受影响；新系统调用 21 `phys_addr(va)`；`tools/run-g9.sh` 加 `-device virtio-net-device,netdev=n0 -netdev user,id=n0`。日志 `logs/g9-qemu.log`。
- **G10**（2026-12-30 通过）：`kernel-arm64/src/linux.rs` Linux ABI 分发（x8 号、x0 返回负数 errno）：write/exit_group/ppoll/rt_sigaction/brk/mmap/getrandom 等最小集；`pagetable::new_linux_address_space`（私有 L0→L1→l2_dev 副本，低地址用户区）、`map_linux_page`；`elf::load_linux`；`task::create_linux_task`（16 页用户栈 + argc/argv/envp/auxv）；`user/linux-hello` 是未经修改的 aarch64 musl 静态 Rust 程序（`tools/build-linux-hello.sh` + `g10-strip.sh`）。验收日志 `logs/g10-qemu.log`。
- **下一步 G11**：Linux 兼容层 · 扩展与加速（动态链接、线程、信号、常用系统调用、热路径白名单、共享页；目标：跑 busybox、apk 装软件）。
- **G1 独立审查**（子智能体 `g1-reviewer`，只读）：通过，0 阻塞；非阻塞建议已处理。**已知限制**：`-kernel` 启动时 QEMU 直接进 EL1，EL2→EL1 分支未实测；用 `-machine virt,virtualization=on` 从 EL2 进入时，能打印到 `timer: frequency...` 但 EL1 定时器 IRQ 没送达，G2/SMP 前要补测并核对 `CNTHCTL_EL2/HCR_EL2` 与 GIC 分组/路由。

---

## 6. 已确认的决定与用户偏好（不要违背）

**2026-12-27 方向更正（新）：**

- 定位：**通用微内核**（不再是“面向小型嵌入式设备”）
- 内核形态：继续走**微内核**
- 架构：**arm64 先行，x86_64 随后**；开发平台马上改到 arm64 模拟器
- 长期目标：**能运行现成的 Linux 程序**
- Linux 兼容：**用户态兼容层 + 三项加速** —— ① 同址翻译库（住进 Linux 程序地址空间）② 热路径系统调用进内核 ③ 共享页（vDSO 式）
- **旧限制放开**：单核优先、不做图形界面、不做多用户、只跑 QEMU 模拟器、不做持久化文件系统等不再禁止
- **旧代码**：能用的先留着
- **里程碑**：改用 G 系列（G0 起）；旧 M0、M1 记录保留，旧 M2–M8 排期作废
- **先改文档，再开工**（文档已完成）

**通用偏好（不变）：**

- 微内核；Rust；调度第一版只做简单轮转；IPC 第一版先做同步消息
- 文件系统、网络、串口服务都放用户态
- 低延迟为主，**不是硬实时**；具体数字测了再定
- 许可证 Apache-2.0，**当前不公开**
- 中文文档、中文代码注释
- 项目名 plainkernel；启动日志 `hello world`
- 每 1-2 周一个里程碑；AI 建议、所有者拍板；验收证据用日志加命令
- **协作规则**：可以让多个模型分工，但**每个模型最多只能开一个子智能体**；审查类子智能体只读、不改代码
- **不要使用 DeepSeek-V4.1-Flash-China 模型**（用户明确禁用）
- 向用户提问**必须用聊天框工具**（`ask_user_question`），且语言要**通俗易懂**（用户不是专业人士）
- 每完成一个阶段更新 `PROGRESS.md`
- 改动要可追溯、关键结论要有证据、关键部分要特别标注

---

## 7. 下一步：G11 剩余（动态链接 / 文件系统 / apk，arm64）

1. 用户态 memfs：目录、文件创建、打开、读写、关闭、删除。
2. 通过 IPC 提供文件操作协议。
3. 不持久化（持久化在 G12 做）。

**待决事项**（详见 `docs/DEVELOPMENT.md` 第 17 章）：arm64 启动方式（UEFI 固件 vs QEMU 直接加载）、x86_64 移植时间（暂定 G8）、Linux 兼容层先支持哪些程序、热路径白名单（等测量数据）等。

---

## 8. 已知陷阱与注意事项

1. **不要用 Docker**：已卸载，用户明确要求不用。直接用 `wsl -d Alpine-3.24.1`。
2. **不要动 WSL 发行版**（`Alpine-3.24.1` 和它的数据）。
3. **镜像**：清华没有 Rust 1.101.0 分发包；Rust 工具链/组件走中科大；apk 和 crates 走清华。
4. **`.cargo/config.toml` 的 rustflags 是 target 级**（`[target.riscv64gc-unknown-none-elf]` 与 `[target.aarch64-unknown-none]`），不要放回 `[build]`（否则宿主 `cargo test` 会失败）。
5. **`ASSERT` 必须在 SECTIONS 外面**（旧链接脚本教训）。
6. **不要改 `FrameAllocator::alloc` 的两轮扫描逻辑**（审查修过的 bug）。
7. 改动内核后**先构建再运行**；构建失败时运行脚本可能跑旧二进制并“通过”，要检查构建退出码。
8. `cargo test` 在宿主上跑 `plainmm` 时用的是 `x86_64-unknown-linux-musl` 目标（Alpine 宿主），脚本已指定。
9. 在 PowerShell 里调用 WSL 时，复杂 `sh -c '...'` 引号容易被吞；**复杂命令写成脚本文件放到 `tools/` 再执行**。
10. 旧文档的 RISC-V 约定（Sv39、satp、SBI、PLIC、ecall、`a0`/`a7` 等）**只属于旧路线**；新路线按 `docs/DEVELOPMENT.md` 的 arm64 约定。
11. **QEMU AArch64 半主机**：`SYS_EXIT`（0x18）的调用号在 x0，x1 指向参数块 `[0x20026, exit_status]`（不是 x16 直接放 0x20026）；用错会报 `Unsupported SemiHosting SWI` 或退出码不对。QEMU 参数要加 `-semihosting-config enable=on,target=native`。
12. **arm64 异常向量**：`VBAR_EL1` 要求 2 KiB 对齐，16 个入口各 128 字节；向量表在 `.text.vectors`（被链接脚本 `*(.text .text.*)` 收进 `.text`）。改向量表后别丢掉它。
13. **GIC/定时器（QEMU virt 默认 GICv2）**：GICD 0x0800_0000、GICC 0x0801_0000；非安全物理定时器 INTID 30（PPI 14）；`CNTFRQ_EL0` = 62.5 MHz。DTB 探测脚本 `tools/g1-env-probe.sh` + `tools/dtb-dump.py`。
14. **W^X**：链接脚本各段按 4 KiB 页对齐；页表按 `__text_start/__text_end`、`__rodata_start/__rodata_end` 设权限。改链接脚本要保住这些符号和 ASSERT。
15. **MMU 开启前**：页表页从帧分配器拿（恒等映射下物理=虚拟）；`SCTLR_EL1.M/C/I` 打开后 `isb`。`_kernel_end` 现在页对齐（G1 已改）。
16. **孤儿段检查**：用 `tools/g1-elf-check.sh`（内含 `tools/elf-alloc-check.py`）检查带 ALLOC 的段是否只有 `.text/.rodata/.data/.bss`。不要加 `--orphan-handling=error`：rust-lld 会因 `.debug_*`、`.symtab` 等非 ALLOC 内部段报错（G1 试过，已回退）。
17. **GICv2 中断处理**：`handle_irq` 循环读 IAR 直到 1023（spurious，不写 EOIR）；每次只处理一个已 ACK 的中断。

---

## 9. 给接手者的开工清单

1. 读 `docs/DEVELOPMENT.md` 第 1–3 章（目标与架构）、第 15 章（G 系列里程碑）、第 26 章（远期）、第 27 章（Linux 兼容层设计）、附录 A（旧路线），以及 `PROGRESS.md`、`docs/DECISIONS.md`。
2. G0–G10 已完成，G11 部分完成（`logs/g11-qemu.log`：busybox echo / sh -c）。G11 剩余：动态链接、文件系统、apk。
3. 新路线环境已装好：`aarch64-unknown-none` 目标、`qemu-system-aarch64`。
4. 每阶段更新 `PROGRESS.md`；决策写 `docs/DECISIONS.md`。
5. 做完一个里程碑后找独立审查子智能体只读审查（每个模型最多一个子智能体），再请项目所有者按步骤验收。

---

## 10. 关键命令速查

### 新路线（arm64，G4）

```powershell
# 构建 arm64 内核
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/build-kernel-arm64.sh

# G4 总验收（G1–G4 标记 + 反向检查）
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/run-g11.sh

# G0 冒烟测试（只查 hello world + 退出码）
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/run-g0.sh
```

### 旧 RISC-V 路线（历史）

```powershell
# 进入 Alpine
wsl -d Alpine-3.24.1

# 宿主测试（16 个）
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/test-host.sh

# 构建内核（旧 RISC-V）
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/build-kernel.sh

# M1 验收（旧 RISC-V）
& 'C:\Program Files\WSL\wsl.exe' -d 'Alpine-3.24.1' -- sh /mnt/d/plain/tools/run-m1.sh
```

---

## 11. 当前未决事项（接手后可以问用户）

1. （用户已授权自动推进，不用问）下一步 G11：Linux 兼容层 · 扩展与加速。
2. Linux 兼容层先支持哪些程序、哪些系统调用？
3. 多核 SMP 的位置（暂定 G7）、x86_64 移植时间（暂定 G8）。
4. 图形界面、多用户、持久化文件系统何时开始（暂定 G12 以后）。
5. 项目何时公开？（当前暂不公开）
