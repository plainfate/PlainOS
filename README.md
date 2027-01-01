# PlainOS（plainkernel）

**用 Rust 从零写的通用微内核。arm64 先行，长期目标是能运行现成的 Linux 程序。**

- 许可证：[Apache-2.0](LICENSE)
- 当前版本：**PlainOS v0.01（开发中）**
- 开发平台：QEMU `virt`（aarch64）+ UEFI 固件
- 文档语言：中文；代码注释与提交说明均为中文

> 本仓库包含内核、用户态服务、Linux 兼容层、可引导镜像和全部验收脚本。
> 第三方组件的许可证与出处见 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。

---

## 一、这是什么

PlainOS 是一个**微内核**操作系统：

- 内核只保留**调度、内存、IPC、能力、异常**这些机制；
- 驱动、文件系统、网络协议栈、串口服务都放到**用户态**（或兼容层里）；
- 通过一个 **Linux 兼容层**，让**未经修改的 Alpine Linux 程序**（busybox、apk 等）直接跑起来。

现在已经做到的（都在 QEMU 里验证过，日志在 `logs/`）：

| 能力 | 说明 |
|---|---|
| 最小启动 | aarch64，进 EL1，开 MMU，异常向量，GIC + 定时器 |
| 任务与调度 | 内核栈、上下文切换、轮转调度、优先级调度、每任务地址空间 |
| 同步 IPC | 端点（endpoint）、句柄（capability）、超时、对端退出 |
| 异步通知 | notification 对象、等待/发送 |
| 用户态服务 | 串口服务 `seriald`、内存文件系统 `memfs`、网络服务 `netd`、持久化文件系统 `pfs` |
| 多核 SMP | 从核启动 + 独立定时器（最小版） |
| Linux 兼容层 | ELF 加载（静态 + 动态 musl）、`fork/exec/wait4`、管道、`getdents64`、`read/write/writev` 等几十个系统调用 |
| **内核 TCP/IP** | 内核里的 smoltcp + virtio-net 驱动，Linux socket 系统调用（`socket/connect/sendto/recvfrom/recvmsg/ppoll` 等） |
| **DNS** | UDP socket + `/etc/resolv.conf`；busybox `nslookup` 可解析域名 |
| **可写文件系统** | 内存文件系统 `ramfs`（文件、目录、符号链接、重命名、截断，8 MiB 数据池） |
| **apk 联网装软件** | Alpine 官方 `apk-tools-static` 走 **https** 镜像（TUNA）+ **签名校验**，`apk add zlib` 成功 |
| **apk 装的程序能跑** | 装在 ramfs 里的可执行文件可以直接 `execve` 运行：`apk add which` → `/usr/bin/which ls` → `/bin/ls`；动态链接的 `.so` 也能通过 `mmap` 加载 |
| **持久化** | ramfs 可存盘到第二块 virtio-blk，下次开机恢复（第二次启动能看到上次装的文件） |
| 可引导镜像 | UEFI 加载器 + GPT/ESP 磁盘镜像（raw / qcow2 / UEFI ISO / tar.gz） |

> 现在的镜像（`dist/`）里的内核是 **shell 版**：开机直接进 busybox shell，
> 可以 `ls`、`apk add` 装软件。

---

## 二、目录结构

```
kernel-arm64/        内核（aarch64）：
  src/main.rs          启动入口、阶段链、G 系列测试
  src/mm/              物理页分配、arm64 页表
  src/task.rs          任务、调度、上下文切换
  src/ipc.rs           同步 IPC 端点
  src/notify.rs        异步通知
  src/syscall.rs       原生系统调用
  src/linux.rs         Linux ABI 系统调用（socket、文件、进程……）
  src/net.rs           内核 TCP/IP（smoltcp）+ virtio-net 驱动
  src/fs.rs            只读内嵌文件表
  src/ramfs.rs         可写内存文件系统
  src/persist.rs       ramfs 的磁盘持久化（PLAINFS2）
  src/blk.rs           内核 virtio-blk 驱动
  src/heap.rs          内核堆分配器
  src/console.rs       PL011 串口
  src/trap.rs / gic.rs / timer.rs / smp.rs / elf.rs / ramfs.rs ...
kernel/              早期通用内核 crate（历史）
plainmm/             物理页帧分配器（内核与用户态共用）
libuser/             用户态库（原生 ABI）
user/                用户态程序：seriald、memfs、netd、pfs、hello、ipc、prio ...
boot/uefi-loader/    UEFI 加载器（Rust，aarch64-unknown-uefi）
vendor/              第三方二进制：busybox、ld-musl、apk.static、CA 证书、alpine 公钥
dist/                可引导镜像产物（raw / qcow2 / ISO / tar.gz / 数据盘）
docs/                开发文档（DEVELOPMENT.md）、决策记录（DECISIONS.md）、交接文档（HANDOFF.md）
logs/                验收日志（每次运行都留档）
tools/               构建与验收脚本
PROGRESS.md          进度与验证记录（最详细的流水账）
```

---

## 三、怎么构建、怎么跑

> 以下命令都在 **Alpine Linux（WSL 里）** 的 `/mnt/d/plain` 下执行。
> 需要：Rust 1.101（`aarch64-unknown-none`、`aarch64-unknown-linux-musl`、`aarch64-unknown-uefi` 目标）、
> `qemu-system-aarch64`、`qemu-img`、`xorriso`、`mtools`、`dosfstools`、`parted`。

### 1. 构建内核 + 用户程序

```sh
sh tools/build-kernel-arm64.sh      # 自测链版内核（G1–G19）
sh tools/build-kernel-shell.sh      # 发行镜像版内核（开机进 busybox shell）
```

### 2. 跑验收

```sh
sh tools/run-g0.sh                  # … G0–G12 各自一个脚本（run-g1.sh … run-g12.sh）
sh tools/run-g13.sh                 # G13–G21：网络 + DNS + ramfs + apk + 持久化（两次启动）
sh tools/run-shell.sh               # shell 版内核：开机进 shell、apk add zlib
```

### 3. 做镜像

```sh
sh tools/image-build-loader.sh      # 构建 UEFI 加载器
sh tools/image-build.sh             # GPT + ESP 磁盘镜像（含 shell 版内核 + 16 MiB 数据盘）
sh tools/image-build-formats.sh     # qcow2 / UEFI ISO / tar.gz
sh tools/run-image.sh               # QEMU + UEFI 固件启动镜像（两次：装软件 + 验证持久化）
```

### 4. 自己启动镜像

```sh
qemu-system-aarch64 -machine virt -cpu cortex-a72 -m 256M -smp 2 \
  -drive if=pflash,format=raw,unit=0,readonly=on,file=/usr/share/qemu/edk2-aarch64-code.fd \
  -drive if=pflash,format=raw,unit=1,file=vars.fd \
  -drive file=plainos-v0.01-aarch64.img,format=raw,if=none,id=hd0 \
  -device virtio-blk-device,drive=hd0 \
  -drive file=plainos-v0.01-aarch64-data.img,format=raw,if=none,id=hd1 \
  -device virtio-blk-device,drive=hd1 \
  -device virtio-net-device,netdev=n0 -netdev user,id=n0 \
  -nographic
```

启动后直接进 busybox shell，可以敲 `ls`、`apk add zlib` 等命令，`exit` 关机并保存状态。

---

## 四、验收方式

每个里程碑都有独立脚本（`tools/run-g*.sh`），判定标准是：

1. **日志 + 命令 + 退出码**：脚本检查日志里的关键标记，QEMU 退出码必须是 0；
2. **反向检查**：日志里不能出现 `kernel panic`、`FAILED`、`user task fault` 等故障标记；
3. **不回归**：跑新里程碑时，之前所有里程碑的关键标记必须仍然出现。

最近一次全流程验收（`tools/run-g13.sh`）通过了 G1–G21 的全部标记，日志在
`logs/g13-qemu.log`、`logs/g13-persist.log`、`logs/g13-run.log`。

---

## 五、Linux 兼容层是怎么做的

- **ABI**：aarch64 Linux 系统调用号，调用号在 `x8`，参数在 `x0–x5`，返回值在 `x0`（负数是 `-errno`）。
- **ELF**：静态 ELF 直接加载；动态 ELF 会加载 `PT_INTERP`（`/lib/ld-musl-aarch64.so.1`）到固定地址。
- **文件系统**：只读内嵌表（busybox、ld-musl、CA 证书、公钥…）+ 可写 `ramfs`，两层合并查找。
- **网络**：内核里的 smoltcp 协议栈，socket fd 走普通 Linux socket 系统调用。
- **TLS**：`apk.static` 自带 OpenSSL 3.5，内核提供 `/etc/ssl/cert.pem`（Mozilla CA 包）与 `getrandom`。
- **签名校验**：`/etc/apk/keys/` 里放 Alpine 官方公钥，`apk add` 不加 `--allow-untrusted`。

---

## 六、已知限制（如实说明）

- **线程（CLONE_VM）与完整信号语义**还没做；目前只支持单线程进程。
- **`ramfs` 是内存文件系统**，靠 `persist` 存盘恢复；重启后只有保存过的那份状态。
- **多核 SMP 是最小版**：只做了从核启动和独立定时器，每核调度 / IPI / 锁还没做。
- **x86_64 移植**还没开始（按计划排在后面）。
- **没有自写 shell**（用 busybox），**没有安装程序**（暂不做）。
- 网络配置写死 QEMU user 网络的默认值（10.0.2.15 / 网关 10.0.2.2 / DNS 10.0.2.3）。
- 持久化盘的选择靠"跳过 GPT 启动盘和 PLAINFS1 盘、用剩下的那块"来识别；
  如果机器上有多块数据盘，只会用其中一块。

---

## 七、许可证与第三方组件

本项目以 **Apache License 2.0** 发布，全文见 [LICENSE](LICENSE)。

仓库里 `vendor/` 目录下是**第三方二进制**（未修改原样收录），它们各自遵循自己的许可证，
**不适用本项目的 Apache-2.0**。清单、出处与许可证全文链接见
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)。

其中需要特别注意的是：

- **busybox**、**apk-tools** 是 **GPL-2.0-only**；
- **musl**、**alpine-keys** 是 **MIT**；
- **ca-certificates-bundle** 是 **MPL-2.0 AND MIT**；
- **smoltcp**（Rust crate）是 **0BSD**。

如果你要再分发本仓库（尤其是带 `vendor/` 的二进制），请遵守上述许可证的条款。

---

## 八、更多文档

- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)：开发文档（架构、原则、里程碑、接口）
- [docs/DECISIONS.md](docs/DECISIONS.md)：已确认的关键决策
- [docs/HANDOFF.md](docs/HANDOFF.md)：交接文档（给下一位接手的人）
- [PROGRESS.md](PROGRESS.md)：最详细的进度与验证记录
- [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)：第三方组件与许可证
