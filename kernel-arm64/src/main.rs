//! plainkernel arm64 内核（当前到 G5：内存文件系统）。
//!
//! G1 在 G0（arm64 最小启动）的基础上增加：
//! - 物理页帧分配器（复用 `plainmm`）初始化与自检；
//! - arm64 页表（4 KiB 页、4 级页表）与 MMU，按段设置权限（W^X）；
//! - 异常向量（`VBAR_EL1`）：受控断点与受控缺页测试；
//! - GICv2 + 通用定时器中断。
//! G2：任务控制块、内核栈、上下文切换、轮转调度、每任务地址空间、EL0、svc、ELF 加载。
//! G3：句柄表、端点、同步 IPC（ipc_call/receive/reply、超时、对端退出）。
//! G4：用户态串口服务 seriald + UART 中断转发（irq_wait/irq_ack）。
//! G5：用户态内存文件系统 memfs。

#![no_std]
#![no_main]

extern crate alloc;

mod blk;
mod console;
mod elf;
mod fs;
mod gic;
mod heap;
mod ipc;
mod linux;
mod mm;
mod net;
mod notify;
mod persist;
mod ramfs;
mod smp;
mod syscall;
mod task;
mod timer;
mod trap;
mod uart_irq;

use core::arch::global_asm;

// arm64 启动入口：QEMU 的 virt 机器把控制权交给 _start。
// 如果从 EL2 进来就先降到 EL1；然后设置启动栈、清零 .bss，进入 kernel_main。
global_asm!(
    r#"
    .section .text.entry
    .globl _start
_start:
    // 读当前异常级别：CurrentEL[3:2]
    mrs x0, CurrentEL
    lsr x0, x0, #2
    cmp x0, #2
    b.ne 1f

    // EL2 -> EL1：允许 EL1 使用 AArch64；把 IRQ/FIQ/SError 路由给 EL1；
    // 允许 EL1 访问物理定时器（G1 需要）
    movz x0, #0x8000, lsl #16   // HCR_EL2.RW = 1
    orr x0, x0, #0x38           // IMO | FMO | AMO
    msr hcr_el2, x0
    mov x0, #3                  // CNTHCTL_EL2.EL1PCTEN | EL1PCEN
    msr cnthctl_el2, x0
    msr cntvoff_el2, xzr
    mov x0, #0x3c5              // SPSR_EL2：EL1h，屏蔽中断
    msr spsr_el2, x0
    adr x0, 1f
    msr elr_el2, x0
    eret

1:
    // 允许 EL1 访问浮点/SIMD（G1 用不到，先放开，避免以后踩坑）
    mov x0, #(3 << 20)          // CPACR_EL1.FPEN = 0b11
    msr cpacr_el1, x0
    isb

    // 设置内核启动栈（向下增长，16 字节对齐）
    ldr x0, =BOOT_STACK_TOP
    mov sp, x0

    // 清零 .bss
    ldr x0, =__bss_start
    ldr x1, =__bss_end
2:
    cmp x0, x1
    b.hs 3f
    str xzr, [x0], #8
    b 2b
3:

    bl kernel_main

    // kernel_main 不会返回；如果返回了就停住
4:
    wfe
    b 4b

    .section .bss
    .align 4
BOOT_STACK:
    .space 4096 * 16
BOOT_STACK_TOP:
    "#
);

fn current_el() -> u64 {
    let v: u64;
    // SAFETY: 只读系统寄存器。
    unsafe { core::arch::asm!("mrs {}, CurrentEL", out(reg) v, options(nostack, nomem)) };
    (v >> 2) & 3
}

/// 内核主函数（G1）。
#[no_mangle]
pub extern "C" fn kernel_main() -> ! {
    console::write_line("hello world");
    console::write_line("plainkernel: arm64 G4 (serial service, irq forwarding)");
    console::write_bytes(b"boot exception level: ");
    console::write_u64(current_el());
    console::write_bytes(b"\n");

    // 1. 页帧分配器：初始化 + 自检（复用 plainmm）
    mm::init();
    mm::selftest();

    // 2. 异常向量
    trap::install();
    console::write_line("trap vector: installed");

    // 3. arm64 页表 + 启用 MMU（按段设置权限）
    mm::pagetable::enable();
    console::write_line("paging: enabled (arm64, 4KiB, 4-level)");

    // 4. 受控断点：应被异常向量捕获并返回
    // SAFETY: brk #0 触发断点异常，由 el1_sync_handler 把 ELR 加 4 后返回。
    unsafe {
        core::arch::asm!("brk #0", options(nostack));
    }
    console::write_line("trap: breakpoint ok");

    // 5. 受控缺页：读取未映射地址应被捕获并跳到恢复地址
    mm::pagetable::page_fault_test();

    // 5b. W^X 自检：向只读 .text 写入应被拒绝
    mm::pagetable::write_protect_test();

    // 6. GIC + 通用定时器中断
    gic::init();
    timer::init();
    trap::enable_irqs();
    timer::wait_ticks(3);
    console::write_bytes(b"timer: ticks = ");
    console::write_u64(timer::ticks());
    console::write_bytes(b"\n");
    console::write_line("timer: irq ok");

    console::write_line("g1 ok");

    // G22：发行镜像模式 —— 开机直接进 busybox shell（不跑 G1–G19 自测链）
    if cfg!(feature = "shell") {
        start_shell();
    }

    // 7. G2：创建两个用户态任务，轮转调度它们（用户程序内嵌在核心里）
    task::init();
    ipc::init();
    let _a = task::create_user_task(USER_HELLO_A, "A");
    let _b = task::create_user_task(USER_HELLO_B, "B");
    console::write_line("tasks: created 2 user tasks");
    task::start();
}

/// G22：是不是“发行镜像 shell 模式”（由 cargo feature `shell` 决定）。
pub fn shell_mode() -> bool {
    cfg!(feature = "shell")
}

/// G22：发行镜像的启动流程 —— 建文件系统、初始化网络、起 busybox shell。
fn start_shell() -> ! {
    task::init();
    ipc::init();
    heap::init();
    init_g11_fs();
    net::init();
    console::write_line("");
    console::write_line("PlainOS v0.01 (aarch64) - plainkernel");
    console::write_line("type 'help' for busybox commands, 'exit' to shut down");
    console::write_line("");
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "shell",
        &[b"busybox", b"sh"],
        G11_ENVP,
    );
    task::start();
}

/// 用户程序 A（静态 aarch64 ELF，由 tools/build-kernel-arm64.sh 先构建）。
static USER_HELLO_A: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-hello-a");
/// 用户程序 B。
static USER_HELLO_B: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-hello-b");

/// G3 用户程序 A（IPC 测试）。
static USER_IPC_A: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-ipc-a");
/// G3 用户程序 B（IPC 测试）。
static USER_IPC_B: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-ipc-b");

/// G4 串口服务（seriald）。
static USER_SERIALD: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-seriald");
/// G4 串口客户端（测试程序）。
static USER_SERIAL_CLIENT: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-serial-client");

/// G5 内存文件系统服务。
static USER_MEMFS: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-memfs");
/// G5 内存文件系统客户端。
static USER_MEMFS_CLIENT: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-memfs-client");

/// G6：异步通知发送方 / 等待方 / 优先级测试程序。
static USER_NOTIFY_SENDER: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-notify-sender");
static USER_NOTIFY_WAITER: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-notify-waiter");
static USER_NOTIFY_BAD: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-notify-bad");
static USER_PRIO: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-prio");

/// G9：用户态 virtio-net 驱动 + 网络服务退出后仍运行的普通任务。
static USER_NETD: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-netd");
static USER_NET_ALIVE: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-net-alive");

/// G10：未经修改的静态 Linux 程序（aarch64 musl，strip 过）。
static USER_LINUX_HELLO: &[u8] =
    include_bytes!("../../target/aarch64-unknown-linux-musl/release/linux-hello.stripped");

/// G10 阶段：创建一个 Linux 任务，运行静态 Linux hello world。
pub fn start_g10_phase() -> bool {
    let _t = task::create_linux_task(USER_LINUX_HELLO, "linux-hello", &[b"linux-hello"], &[]);
    console::write_line("g10: linux-hello started");
    true
}

/// G11：Alpine 官方 aarch64 busybox-static（static-PIE，未经修改）。
static USER_BUSYBOX: &[u8] = include_bytes!("../../vendor/busybox.static");
/// G11：动态链接版的 busybox（需要 ld-musl 解释器）。
static USER_BUSYBOX_DYN: &[u8] = include_bytes!("../../vendor/busybox.dynamic");
/// G11：Alpine 的 musl 动态链接器（ld-musl-aarch64.so.1，同时是 libc）。
static LD_MUSL: &[u8] = include_bytes!("../../vendor/ld-musl-aarch64.so.1");

/// G17：Alpine 官方 apk-tools-static（aarch64 静态链接，5 MB）。
static USER_APK_STATIC: &[u8] = include_bytes!("../../vendor/apk.static");

/// G17 阶段：运行 apk-tools-static 的 `--version`（先验证能启动，再谈联网装包）。
pub fn start_g17_phase() -> bool {
    let _t = task::create_linux_task(
        USER_APK_STATIC,
        "apk",
        &[b"apk", b"--version"],
        G11_ENVP,
    );
    console::write_line("g17: apk --version started");
    true
}

/// G18 阶段：真正联网装软件 —— `apk add --allow-untrusted zlib`。
/// （先跳过签名校验：/etc/apk/keys 还没放进去；仓库走 TUNA 的 http 镜像）
pub fn start_g18_phase() -> bool {
    let _t = task::create_linux_task(
        USER_APK_STATIC,
        "apk",
        &[b"apk", b"add", b"--no-cache", b"zlib"],
        G11_ENVP,
    );
    console::write_line("g18: apk add zlib started");
    true
}

/// G20 阶段（持久化检查）：在 apk 之前先列 /usr/lib —— 第二次启动时这里应该
/// 已经有上次 apk 装好的 libz（证明 ramfs 从磁盘恢复）。
pub fn start_g20_phase() -> bool {
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "persist-check",
        &[
            b"busybox",
            b"sh",
            b"-c",
            b"ls /usr/lib; if [ -e /usr/lib/libz.so.1.4 ]; then echo PERSIST-OK; else echo PERSIST-MISSING; fi",
        ],
        G11_ENVP,
    );
    console::write_line("g20: persist check started");
    true
}

/// G19 阶段：验证 apk 装好的文件真的在 —— 列 /usr/lib、看数据库里有没有 zlib。
pub fn start_g19_phase() -> bool {
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "verify",
        &[
            b"busybox",
            b"sh",
            b"-c",
            b"cat /etc/apk/repositories; echo ---; ls /usr/lib; grep -c zlib /lib/apk/db/installed",
        ],
        G11_ENVP,
    );
    console::write_line("g19: verify installed files started");
    true
}

/// G20：apk 签名校验用的公钥（alpine-keys 2.6-r0）与 CA 证书（ca-certificates-bundle）。
static APK_KEY_616AE350: &[u8] =
    include_bytes!("../../vendor/apk-keys/alpine-devel@lists.alpinelinux.org-616ae350.rsa.pub");
static APK_KEY_58199DCC: &[u8] =
    include_bytes!("../../vendor/apk-keys/alpine-devel@lists.alpinelinux.org-58199dcc.rsa.pub");
static CA_BUNDLE: &[u8] = include_bytes!("../../vendor/ca-certificates.crt");

/// G11：注册内嵌只读文件表（给动态链接器/程序用）。
fn init_g11_fs() {
    crate::ramfs::init();
    // G21：如果存在持久化盘（第二块 virtio-blk），尝试把上次保存的 ramfs 读回来
    if crate::blk::init() {
        if !crate::persist::load() {
            console::write_line("persist: no saved state (fresh ramfs)");
        }
    }
    fs::init(&[
        fs::FileEntry { path: "/lib/ld-musl-aarch64.so.1", data: LD_MUSL },
        fs::FileEntry { path: "/lib/libc.musl-aarch64.so.1", data: LD_MUSL },
        fs::FileEntry { path: "/etc/ld-musl-aarch64.path", data: b"/lib\n" },
        fs::FileEntry { path: "/etc/resolv.conf", data: b"nameserver 10.0.2.3\n" },
        fs::FileEntry { path: "/etc/hosts", data: b"127.0.0.1 localhost\n10.0.2.2 host\n" },
        fs::FileEntry {
            path: "/etc/apk/repositories",
            data: b"https://mirrors.tuna.tsinghua.edu.cn/alpine/v3.24/main\n",
        },
        fs::FileEntry {
            path: "/etc/apk/keys/alpine-devel@lists.alpinelinux.org-616ae350.rsa.pub",
            data: APK_KEY_616AE350,
        },
        fs::FileEntry {
            path: "/etc/apk/keys/alpine-devel@lists.alpinelinux.org-58199dcc.rsa.pub",
            data: APK_KEY_58199DCC,
        },
        fs::FileEntry {
            path: "/etc/ssl/certs/ca-certificates.crt",
            data: CA_BUNDLE,
        },
        fs::FileEntry {
            path: "/etc/ssl/cert.pem",
            data: CA_BUNDLE,
        },
        fs::FileEntry { path: "/sbin/apk", data: USER_APK_STATIC },
        fs::FileEntry { path: "/bin/apk", data: USER_APK_STATIC },
        fs::FileEntry { path: "/bin/busybox", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/ls", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/cat", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/sh", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/echo", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/tr", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/wc", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/grep", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/head", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/sort", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/uniq", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/cut", data: USER_BUSYBOX_DYN },
        fs::FileEntry { path: "/bin/sed", data: USER_BUSYBOX_DYN },
    ]);
}

/// G11：给 Linux 程序的环境变量（PATH 让 shell 能找到 applet）。
const G11_ENVP: &[&[u8]] = &[b"PATH=/bin:/sbin:/usr/bin:/usr/sbin", b"HOME=/", b"TERM=dumb"];

/// G11 阶段：运行真正的 busybox（static-PIE）—— `busybox echo hello from busybox`。
pub fn start_g11_phase() -> bool {
    init_g11_fs();
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "busybox",
        &[b"busybox", b"sh", b"-c", b"echo hello | tr a-z A-Z"],
        G11_ENVP,
    );
    console::write_line("g11: busybox started");
    true
}

/// G6 阶段一：异步通知（一个通知对象，两个任务共享）。
pub fn start_g6_phase() -> bool {
    use task::HandleKind;

    let n = match notify::create_notify() {
        Some(n) => n,
        None => return false,
    };
    let s = task::create_user_task(USER_NOTIFY_SENDER, "notify-sender");
    task::handle_install(s, 1, HandleKind::Notification, n, task::RIGHTS_ALL);
    let w = task::create_user_task(USER_NOTIFY_WAITER, "notify-waiter");
    task::handle_install(w, 1, HandleKind::Notification, n, task::RIGHTS_ALL);
    let b = task::create_user_task(USER_NOTIFY_BAD, "notify-bad");
    task::handle_install(b, 1, HandleKind::Notification, n, task::RIGHTS_ALL);
    console::write_line("g6: notify tasks started");
    true
}

/// G6 阶段二：优先级调度（切到 Priority 策略，按乱序创建 1/5/3 三个优先级任务）。
pub fn start_g6_prio_phase() -> bool {
    if !task::set_policy(1) {
        return false;
    }
    for p in [1u32, 5, 3] {
        let t = task::create_user_task(USER_PRIO, "prio");
        task::set_priority(t, p);
    }
    console::write_line("g6: priority policy started");
    true
}

/// G7 阶段：用 PSCI 启动从核（CPU1），等它跑定时器中断后打印结果。
/// 返回 true 表示已经进入下一阶段（G9 的任务已就绪）；false 表示没有从核（单核运行）该收尾了。
pub fn start_smp_phase() -> bool {
    console::write_line("g7: starting secondary core");
    if !smp::start_secondary(1) {
        // -smp 1 时没有从核：记录并正常结束（向后兼容单核运行）
        console::write_line("g7: no secondary core (smp 1)");
        return false;
    }
    let mut spins = 0u64;
    while smp::secondary_ticks() < 3 && spins < 500_000_000 {
        spins += 1;
        core::hint::spin_loop();
    }
    console::write_bytes(b"g7: core 1 ticks = ");
    console::write_u64(smp::secondary_ticks());
    console::write_bytes(b"\n");
    if smp::secondary_ticks() >= 3 {
        console::write_line("g7 ok");
        return start_g9_phase();
    }
    console::write_line("g7: FAILED (secondary core did not tick)");
    console::exit_failure(1);
}

/// G9 阶段：把 virtio-mmio 设备窗口（4 页）映射给 netd，启动 netd。
pub fn start_g9_phase() -> bool {
    use crate::mm::pagetable;

    let t = task::create_user_task(USER_NETD, "netd");
    for i in 0..4usize {
        pagetable::map_user_page(
            task::task_at(t).l0,
            pagetable::USER_VIRTIO_BASE + i * 4096,
            pagetable::VIRTIO_MMIO_BASE + i * 4096,
            pagetable::PAGE_USER_DEVICE,
        );
    }
    console::write_line("g9: netd started");
    true
}

/// G9 第二阶段：netd 退出之后启动普通任务 net-alive（证明服务退出不影响内核）。
pub fn start_g9_alive_phase() -> bool {
    let _a = task::create_user_task(USER_NET_ALIVE, "net-alive");
    console::write_line("g9: net-alive started");
    true
}

/// G12：用户态 virtio-blk 驱动 + 持久化文件系统（PLAINFS1）。
static USER_PFS: &[u8] =
    include_bytes!("../../target/aarch64-unknown-none/release/user-pfs");

/// G12 阶段：把 virtio-mmio 窗口映射给 pfs 并启动它。
pub fn start_g12_phase() -> bool {
    use crate::mm::pagetable;

    let t = task::create_user_task(USER_PFS, "pfs");
    for i in 0..4usize {
        pagetable::map_user_page(
            task::task_at(t).l0,
            pagetable::USER_VIRTIO_BASE + i * 4096,
            pagetable::VIRTIO_MMIO_BASE + i * 4096,
            pagetable::PAGE_USER_DEVICE,
        );
    }
    console::write_line("g12: pfs started");
    true
}

/// G13（G11 收尾）：Linux 网络测试程序（aarch64 musl 静态，strip 过）。
static USER_NET_HELLO: &[u8] =
    include_bytes!("../../target/aarch64-unknown-linux-musl/release/net-hello.stripped");

/// G13 阶段：初始化内核网络（virtio-net + smoltcp），启动 Linux 网络测试程序。
pub fn start_g13_phase() -> bool {
    crate::heap::init();
    if !crate::net::init() {
        console::write_line("g13: net init failed");
        return false;
    }
    let _t = task::create_linux_task(
        USER_NET_HELLO,
        "net-hello",
        &[b"net-hello"],
        G11_ENVP,
    );
    console::write_line("g13: net-hello started");
    true
}

/// G14 阶段：用 Alpine 官方 busybox 的 wget 走内核 TCP/IP 拉取宿主 HTTP 文件
/// （验证“真正的发行版工具”能用我们的 socket，而不只是自写测试程序）。
pub fn start_g14_phase() -> bool {
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "wget",
        &[
            b"busybox",
            b"wget",
            b"-O",
            b"-",
            b"http://10.0.2.2:18080/hello.txt",
        ],
        G11_ENVP,
    );
    console::write_line("g14: busybox wget started");
    true
}

/// G15 阶段：用 busybox 的 nslookup 测试 DNS（UDP → 10.0.2.3）。
pub fn start_g15_phase() -> bool {
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "nslookup",
        &[
            b"busybox",
            b"nslookup",
            b"mirrors.tuna.tsinghua.edu.cn",
        ],
        G11_ENVP,
    );
    console::write_line("g15: busybox nslookup started");
    true
}

/// G16 阶段：可写 ramfs —— busybox shell 写文件、读回来、列目录。
pub fn start_g16_phase() -> bool {
    let _t = task::create_linux_task(
        USER_BUSYBOX_DYN,
        "ramfs-sh",
        &[
            b"busybox",
            b"sh",
            b"-c",
            b"echo ramfs-write-ok > /tmp/t.txt; cat /tmp/t.txt; ls /tmp",
        ],
        G11_ENVP,
    );
    console::write_line("g16: ramfs write test started");
    true
}

/// G5 阶段：建端点、启动 memfs 和它的客户端。
pub fn start_g5_phase() -> bool {
    use task::HandleKind;

    let ep = match ipc::create_endpoint() {
        Some(e) => e,
        None => return false,
    };

    let s = task::create_user_task(USER_MEMFS, "memfs");
    task::handle_install(s, 1, HandleKind::Endpoint, ep, task::RIGHTS_ALL);

    let c = task::create_user_task(USER_MEMFS_CLIENT, "memfs-client");
    task::handle_install(c, 1, HandleKind::Endpoint, ep, task::RIGHTS_ALL);

    console::write_line("g5: memfs and client started");
    true
}

/// G4 阶段：把 UART 设备页映射给 seriald、建端点、启动 seriald 和客户端。
pub fn start_g4_phase() -> bool {
    use crate::mm::pagetable;
    use task::HandleKind;

    let ep = match ipc::create_endpoint() {
        Some(e) => e,
        None => return false,
    };

    let s = task::create_user_task(USER_SERIALD, "seriald");
    task::handle_install(s, 1, HandleKind::Endpoint, ep, task::RIGHTS_ALL);
    pagetable::map_user_page(
        task::task_at(s).l0,
        pagetable::USER_DEVICE_BASE,
        console::UART0_BASE,
        pagetable::PAGE_USER_DEVICE,
    );

    let c = task::create_user_task(USER_SERIAL_CLIENT, "serial-client");
    task::handle_install(c, 1, HandleKind::Endpoint, ep, task::RIGHTS_ALL);

    // 打开 UART 的 GIC 中断线（seriald 会用 irq_wait 等它）
    gic::enable_spi(gic::UART_IRQ);

    console::write_line("g4: seriald and client started");
    true
}

/// G3 阶段：建三个端点、建两个 IPC 测试任务，并把句柄装进它们的句柄表。
/// 由 `task::finish()` 在 G2 阶段结束后调用。
pub fn start_g3_phase() -> bool {
    use task::HandleKind;

    let ep1 = match ipc::create_endpoint() {
        Some(e) => e,
        None => return false,
    };
    let ep2 = match ipc::create_endpoint() {
        Some(e) => e,
        None => return false,
    };
    let ep3 = match ipc::create_endpoint() {
        Some(e) => e,
        None => return false,
    };

    // A：句柄 1 → ep1（ping-pong）、2 → ep2（对端退出）、3 → ep3（超时）
    let a = task::create_user_task(USER_IPC_A, "ipc-A");
    task::handle_install(a, 1, HandleKind::Endpoint, ep1, task::RIGHTS_ALL);
    task::handle_install(a, 2, HandleKind::Endpoint, ep2, task::RIGHTS_ALL);
    task::handle_install(a, 3, HandleKind::Endpoint, ep3, task::RIGHTS_ALL);

    // B：句柄 1 → ep1、2 → ep2
    let b = task::create_user_task(USER_IPC_B, "ipc-B");
    task::handle_install(b, 1, HandleKind::Endpoint, ep1, task::RIGHTS_ALL);
    task::handle_install(b, 2, HandleKind::Endpoint, ep2, task::RIGHTS_ALL);

    console::write_line("ipc: endpoints created; ipc tasks started");
    true
}

/// 发生 panic 时输出原因并让 QEMU 以失败码退出，避免带着损坏状态继续运行。
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    console::write_fmt(format_args!("kernel panic: {}\n", info.message()));
    if let Some(location) = info.location() {
        console::write_bytes(b"  at ");
        console::write_bytes(location.file().as_bytes());
        console::write_bytes(b" line ");
        console::write_u64(location.line() as u64);
        console::write_bytes(b" column ");
        console::write_u64(location.column() as u64);
        console::write_bytes(b"\n");
    }
    console::exit_failure(1);
}
