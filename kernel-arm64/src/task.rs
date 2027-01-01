//! G2/G3：任务、调度、句柄表与阻塞态（arm64）。
//!
//! - 每任务：独立 L0 地址空间、16 KiB 内核栈、TrapFrame 现场、句柄表；
//! - 轮转调度：`schedule()` 保存当前任务内核 SP，选下一个 Ready 任务，切 TTBR0；
//! - G3：Blocked 状态（IPC 阻塞/超时），句柄表（端点能力），阶段收尾（G2 → G3）。

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::console;
use crate::mm::pagetable;
use crate::trap::TrapFrame;
use plainmm::frame::PAGE_SIZE;

pub const MAX_TASKS: usize = 8;
const KSTACK_SIZE: usize = 16 * 1024;
const USER_STACK_PAGES: usize = 4;

/// 每任务句柄表大小（句柄 0 保留为无效）。
pub const MAX_HANDLES: usize = 16;
/// IPC 消息最大长度（字节）。
pub const MAX_MSG: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Unused,
    Ready,
    Running,
    Blocked,
    Exited,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HandleKind {
    Free,
    Endpoint,
    Notification,
}

#[derive(Clone, Copy)]
pub struct HandleEntry {
    pub kind: HandleKind,
    pub obj: usize,
    pub rights: u32,
}

impl HandleEntry {
    pub const EMPTY: HandleEntry = HandleEntry {
        kind: HandleKind::Free,
        obj: 0,
        rights: 0,
    };
}

/// 权限位（G3）：send=调用方、recv=接收方；manage 预留（复制不要求 MANAGE，只看已有权限位）。
pub const RIGHTS_SEND: u32 = 1;
pub const RIGHTS_RECV: u32 = 2;
pub const RIGHTS_MANAGE: u32 = 4;
/// 全部权限。
pub const RIGHTS_ALL: u32 = 0xF;

/// G6：调度策略（多策略接口：两套实现，运行时可切换）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SchedPolicy {
    RoundRobin,
    Priority,
}

/// 默认优先级（0..=7，数值越大越优先）。
pub const DEFAULT_PRIORITY: u32 = 1;
/// 最大优先级。
pub const MAX_PRIORITY: u32 = 7;

/// G10：任务使用的 ABI（原生 plainkernel 系统调用 / Linux 系统调用）。
pub const ABI_NATIVE: u8 = 0;
pub const ABI_LINUX: u8 = 1;

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Task {
    pub state: TaskState,
    /// 任务不在运行时，它的 TrapFrame 指针（内核栈顶下方 272 字节）。
    pub kernel_sp: usize,
    pub kstack_top: usize,
    /// 任务地址空间的 L0 物理地址（写 TTBR0_EL1）。
    pub l0: usize,
    pub entry: usize,
    pub name: &'static str,
    /// G6：任务优先级（Priority 策略用）。
    pub priority: u32,
    /// 每任务句柄表（能力）。
    pub handles: [HandleEntry; MAX_HANDLES],

    // ---- G3：同步 IPC 状态 ----
    pub ipc_send: [u8; MAX_MSG],
    pub ipc_send_len: usize,
    pub ipc_recv_ptr: usize,
    pub ipc_recv_cap: usize,
    pub ipc_inbox: [u8; MAX_MSG],
    pub ipc_inbox_len: usize,
    pub ipc_inbox_ready: bool,
    /// 收到消息后，回复给哪个任务（usize::MAX = 没有）。
    pub ipc_reply_to: usize,
    pub ipc_reply_buf: [u8; MAX_MSG],
    pub ipc_reply_len: usize,
    pub ipc_reply_ready: bool,
    /// 阻塞超时的 tick 期限（0 = 不超时）。
    pub ipc_deadline: u64,
    /// 被唤醒时要写回 TrapFrame 的 (x0, x1)。
    pub pending_result: Option<(u64, u64)>,

    // ---- G10：Linux 兼容层 ----
    /// 0 = 原生 ABI，1 = Linux ABI（svc 分发走 linux::handle）。
    pub abi: u8,
    /// Linux 任务 brk 当前值（0 = 未初始化）。
    pub linux_brk: usize,
    /// Linux 任务匿名 mmap 的下一个空闲地址。
    pub linux_mmap_next: usize,
    /// G11：Linux 任务的 fd 表（最多 16 个 fd）。0xFF = 未使用；0/1/2 = 标准输入输出。
    pub fd_file: [u8; 16],
    /// G16：每个 fd 的打开标志（bit0 = O_APPEND，bit1 = 非阻塞）
    pub fd_flags: [u8; 16],
    pub fd_pos: [usize; 16],
    /// G11：父任务槽位（fork 用；usize::MAX = 没有父任务）。
    pub linux_parent: usize,
    /// G11：退出码（wait4 用）。
    pub linux_exit_code: i32,
    /// G11：是否有退出状态可被父任务回收。
    pub linux_exited: bool,
    /// G11：是否正阻塞在 wait4（等待子任务退出）。
    pub linux_waiting: bool,
    /// G11：wait4 的 wstatus 用户指针（0 = 没有）。
    pub linux_wait_status_ptr: usize,
    /// G11：阻塞在管道读上时：用户缓冲区指针和长度（usize::MAX = 没在等）。
    pub pipe_wait_buf: usize,
    pub pipe_wait_len: usize,
    /// G22：用户态线程指针寄存器 TPIDR_EL0（musl 的 TLS 用）。上下文切换时必须保存/恢复，
    /// 否则 apk 之类的程序改了它，切回别的任务就会崩溃。
    pub tpidr: u64,
}

impl Task {
    pub const EMPTY: Task = Task {
        state: TaskState::Unused,
        kernel_sp: 0,
        kstack_top: 0,
        l0: 0,
        entry: 0,
        name: "",
        priority: DEFAULT_PRIORITY,
        handles: [HandleEntry::EMPTY; MAX_HANDLES],
        ipc_send: [0; MAX_MSG],
        ipc_send_len: 0,
        ipc_recv_ptr: 0,
        ipc_recv_cap: 0,
        ipc_inbox: [0; MAX_MSG],
        ipc_inbox_len: 0,
        ipc_inbox_ready: false,
        ipc_reply_to: usize::MAX,
        ipc_reply_buf: [0; MAX_MSG],
        ipc_reply_len: 0,
        ipc_reply_ready: false,
        ipc_deadline: 0,
        pending_result: None,
        abi: ABI_NATIVE,
        linux_brk: 0,
        linux_mmap_next: 0,
        fd_file: [0xFF; 16],
        fd_flags: [0; 16],
        fd_pos: [0; 16],
        linux_parent: usize::MAX,
        linux_exit_code: 0,
        linux_exited: false,
        linux_waiting: false,
        linux_wait_status_ptr: 0,
        pipe_wait_buf: usize::MAX,
        pipe_wait_len: 0,
        tpidr: 0,
    };
}

#[repr(align(16))]
struct KernelStack([u8; KSTACK_SIZE]);

struct TaskTable(UnsafeCell<[Task; MAX_TASKS]>);
// SAFETY: 单核；任务表只在关中断的异常/调度路径里访问。
unsafe impl Sync for TaskTable {}

struct StackTable(UnsafeCell<[KernelStack; MAX_TASKS]>);
// SAFETY: 同上；每个 slot 的内核栈只被它自己的任务使用。
unsafe impl Sync for StackTable {}

static TASKS: TaskTable = TaskTable(UnsafeCell::new([Task::EMPTY; MAX_TASKS]));
static KSTACKS: StackTable =
    StackTable(UnsafeCell::new([const { KernelStack([0; KSTACK_SIZE]) }; MAX_TASKS]));

static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);
static SWITCHES: AtomicUsize = AtomicUsize::new(0);
/// 测试阶段：0 = G2 hello 演示；1 = G3 IPC 演示；2 = G4 串口服务；3 = G5 内存文件系统；4 = 结束。
static PHASE: AtomicUsize = AtomicUsize::new(0);
/// G6：当前调度策略（0 = RoundRobin，1 = Priority）。
static POLICY: AtomicUsize = AtomicUsize::new(0);

/// 设置调度策略（0 = RoundRobin，1 = Priority）；非法值返回 false。
pub fn set_policy(p: usize) -> bool {
    if p > 1 {
        return false;
    }
    POLICY.store(p, Ordering::Relaxed);
    true
}

/// 当前调度策略。
pub fn get_policy() -> usize {
    POLICY.load(Ordering::Relaxed)
}

/// 设置任务优先级（0..=7）；非法值返回 false。
pub fn set_priority(slot: usize, prio: u32) -> bool {
    if slot >= MAX_TASKS || prio > MAX_PRIORITY {
        return false;
    }
    task_at(slot).priority = prio;
    true
}

pub fn tasks_mut() -> &'static mut [Task; MAX_TASKS] {
    // SAFETY: 单核，所有访问都在关中断的异常/调度路径里。
    unsafe { &mut *TASKS.0.get() }
}

/// 取某个任务槽位的可变引用。
pub fn task_at(slot: usize) -> &'static mut Task {
    &mut tasks_mut()[slot]
}

pub fn current_slot() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

pub fn current_l0() -> usize {
    let c = current_slot();
    if c == usize::MAX {
        pagetable::kernel_l0()
    } else {
        task_at(c).l0
    }
}

/// 初始化任务表（在创建任务之前调用）。
pub fn init() {
    CURRENT.store(usize::MAX, Ordering::Relaxed);
    SWITCHES.store(0, Ordering::Relaxed);
    PHASE.store(0, Ordering::Relaxed);
    POLICY.store(0, Ordering::Relaxed);
}

/// 切换地址空间（写 TTBR0_EL1 并刷新 TLB）。
fn switch_address_space(l0: usize) {
    // SAFETY: l0 是有效的 L0 页表；切换后当前内核代码/栈仍通过共享的 L0[0] 映射可访问。
    unsafe {
        core::arch::asm!("msr ttbr0_el1, {0}", in(reg) l0 as u64, options(nostack, nomem));
        core::arch::asm!("isb", options(nostack, nomem));
        core::arch::asm!("dsb ish", options(nostack, nomem));
        core::arch::asm!("tlbi vmalle1", options(nostack, nomem));
        core::arch::asm!("dsb ish", options(nostack, nomem));
        core::arch::asm!("isb", options(nostack, nomem));
    }
}

// ---------------------------------------------------------------------------
// 句柄表（能力）
// ---------------------------------------------------------------------------

pub fn handle_lookup(slot: usize, handle: usize) -> Option<HandleEntry> {
    if handle == 0 || handle >= MAX_HANDLES {
        return None;
    }
    let e = task_at(slot).handles[handle];
    if e.kind == HandleKind::Free {
        None
    } else {
        Some(e)
    }
}

pub fn handle_alloc(slot: usize) -> Option<usize> {
    for h in 1..MAX_HANDLES {
        if task_at(slot).handles[h].kind == HandleKind::Free {
            return Some(h);
        }
    }
    None
}

pub fn handle_install(slot: usize, handle: usize, kind: HandleKind, obj: usize, rights: u32) {
    if handle == 0 || handle >= MAX_HANDLES {
        return;
    }
    task_at(slot).handles[handle] = HandleEntry { kind, obj, rights };
}

pub fn handle_close(slot: usize, handle: usize) -> bool {
    if handle == 0 || handle >= MAX_HANDLES {
        return false;
    }
    let t = task_at(slot);
    if t.handles[handle].kind == HandleKind::Free {
        return false;
    }
    t.handles[handle] = HandleEntry::EMPTY;
    true
}

// ---------------------------------------------------------------------------
// 任务创建
// ---------------------------------------------------------------------------

/// 新建一个用户任务：建地址空间、加载 ELF、分配用户栈、准备初始 TrapFrame。
/// 返回任务槽位号。
pub fn create_user_task(elf: &[u8], name: &'static str) -> usize {
    let tasks = tasks_mut();
    // 可复用 Unused 或已退出的槽位（G3 起任务槽可回收）
    let slot = tasks
        .iter()
        .position(|t| t.state == TaskState::Unused || t.state == TaskState::Exited)
        .expect("任务表已满");

    let l0 = pagetable::new_user_address_space();
    let entry = match crate::elf::load(l0, elf) {
        Ok(e) => e,
        Err(err) => {
            console::write_bytes(b"task: ELF load failed: ");
            console::write_line(err.as_str());
            console::exit_failure(1);
        }
    };

    // 用户栈：USER_STACK_TOP 下面 4 页，RW、不可执行
    for i in 0..USER_STACK_PAGES {
        let va = pagetable::USER_STACK_TOP - (i + 1) * PAGE_SIZE;
        let pa = pagetable::alloc_user_page();
        pagetable::map_user_page(l0, va, pa, pagetable::PAGE_USER_RW);
    }

    // 内核栈来自静态数组
    let kstack_base = unsafe { (*KSTACKS.0.get())[slot].0.as_ptr() as usize };
    let kstack_top = kstack_base + KSTACK_SIZE;

    // 初始 TrapFrame：ELR = 程序入口，SPSR = 0（EL0t，DAIF 全开），SP_EL0 = 用户栈顶
    let frame_ptr = (kstack_top - core::mem::size_of::<TrapFrame>()) as *mut TrapFrame;
    // SAFETY: 该内核栈区属于这个新任务，还没被使用。
    unsafe {
        core::ptr::write_bytes(frame_ptr as *mut u8, 0, core::mem::size_of::<TrapFrame>());
        let f = &mut *frame_ptr;
        f.elr = entry as u64;
        f.spsr = 0;
        f.sp_el0 = pagetable::USER_STACK_TOP as u64;
    }

    let mut t = Task::EMPTY;
    t.state = TaskState::Ready;
    t.kernel_sp = frame_ptr as usize;
    t.kstack_top = kstack_top;
    t.l0 = l0;
    t.entry = entry;
    t.name = name;
    tasks[slot] = t;

    console::write_bytes(b"task: created ");
    console::write_bytes(name.as_bytes());
    console::write_bytes(b" (slot ");
    console::write_u64(slot as u64);
    console::write_bytes(b", entry ");
    console::write_hex(entry as u64);
    console::write_bytes(b")\n");

    slot
}

// ---------------------------------------------------------------------------
// G10：Linux 任务
// ---------------------------------------------------------------------------

/// 写一段字节到 Linux 任务的用户地址（逐字节翻译物理页，避免跨页假设）。
fn linux_write(l0: usize, va: usize, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        let pa = pagetable::linux_user_phys(l0, va + i).expect("Linux 栈/字符串地址没有映射");
        // SAFETY: pa 是映射在用户地址上的物理页（内核恒等映射可写）。
        unsafe { *(pa as *mut u8) = b };
    }
}

fn linux_write_u64(l0: usize, va: usize, v: u64) {
    linux_write(l0, va, &v.to_le_bytes());
}

/// 新建一个 Linux 任务：低地址私有页表、加载静态 Linux ELF、映射用户栈、布置
/// `argc/argv/envp/auxv` 初始栈，返回任务槽位号。
/// 在给定的 Linux 地址空间 `l0` 里装好一个 ELF（含 PT_INTERP 解释器）、映射用户栈、
/// 布置 `argc/argv/envp/auxv`。返回 (入口地址, 初始 sp)。失败返回 None。
/// G23：从 ramfs 读一个文件的全部内容到静态缓冲（execve 用）。
/// 只支持普通文件；超过缓冲大小返回 None。
const EXEC_BUF_SIZE: usize = 1024 * 1024;
#[repr(align(16))]
struct ExecBuf([u8; EXEC_BUF_SIZE]);
struct ExecBufCell(UnsafeCell<ExecBuf>);
// SAFETY: 单核；只在 execve 路径里用。
unsafe impl Sync for ExecBufCell {}
static EXEC_BUF: ExecBufCell = ExecBufCell(UnsafeCell::new(ExecBuf([0; EXEC_BUF_SIZE])));

/// 取一个可执行文件的内容：先查只读内嵌表，再查可写 ramfs（apk 装进去的）。
fn program_bytes(path: &[u8]) -> Option<&'static [u8]> {
    if let Some(f) = crate::fs::lookup(path) {
        return Some(f.data);
    }
    // ramfs：规范化路径后按条目读
    let mut norm = [0u8; crate::ramfs::PATH_MAX];
    let n = crate::ramfs::normalize(path, &mut norm)?;
    let idx = crate::ramfs::find(&norm[..n])?;
    let (kind, size, _mode) = crate::ramfs::stat(idx)?;
    if kind != crate::ramfs::Kind::File || size as usize > EXEC_BUF_SIZE {
        return None;
    }
    let buf = unsafe { &mut (*EXEC_BUF.0.get()).0 };
    let got = crate::ramfs::read(idx, 0, &mut buf[..size as usize]);
    if got != size as usize {
        return None;
    }
    Some(&buf[..got])
}

/// `create_linux_task` 与 `execve` 共用。
pub fn linux_build_image(
    l0: usize,
    elf: &[u8],
    argv: &[&[u8]],
    envp: &[&[u8]],
) -> Option<(usize, usize)> {
    let info = match crate::elf::load_linux(l0, elf) {
        Ok(i) => i,
        Err(err) => {
            console::write_bytes(b"task: Linux ELF load failed: ");
            console::write_line(err.as_str());
            return None;
        }
    };

    // G11：动态链接 —— 有 PT_INTERP 就把解释器（ld-musl）也装进地址空间。
    let mut interp: Option<crate::elf::LinuxElfInfo> = None;
    if let Some(p) = crate::elf::interp_path(elf) {
        // G23：解释器也支持从 ramfs 读（主 ELF 已经加载完，复用缓冲是安全的）
        let data = match program_bytes(p) {
            Some(d) => d,
            None => {
                console::write_bytes(b"task: PT_INTERP not found in fs: ");
                console::write_line(core::str::from_utf8(p).unwrap_or("?"));
                return None;
            }
        };
        match crate::elf::load_linux_at(l0, data, Some(0x2800_0000)) {
            Ok(i) => interp = Some(i),
            Err(err) => {
                console::write_bytes(b"task: interp ELF load failed: ");
                console::write_line(err.as_str());
                return None;
            }
        }
    }
    // 最终入口：有解释器就跳到解释器入口（ld-musl 会去跑主程序）
    let jump_entry = interp.map(|i| i.entry).unwrap_or(info.entry);
    let at_base = interp.map(|i| i.bias).unwrap_or(0);

    // 用户栈：LINUX_STACK_TOP 下面 16 页，RW、不可执行
    for i in 0..16usize {
        let va = pagetable::LINUX_STACK_TOP - (i + 1) * PAGE_SIZE;
        let pa = pagetable::alloc_user_page();
        pagetable::map_linux_page(l0, va, pa, pagetable::PAGE_USER_RW);
    }

    // ---- 初始栈：argc / argv / envp / auxv ----
    let mut sp = pagetable::LINUX_STACK_TOP;

    // 字符串（从栈顶往下放）：argv 的每个参数
    let mut argv_ptrs = [0usize; 8];
    let argc = core::cmp::min(argv.len(), argv_ptrs.len());
    for i in (0..argc).rev() {
        let arg = argv[i];
        sp -= arg.len() + 1;
        linux_write(l0, sp, arg);
        linux_write(l0, sp + arg.len(), &[0u8]);
        argv_ptrs[i] = sp;
    }
    let execfn_ptr = argv_ptrs[0];
    // G11：环境变量字符串（envp 的每个 "KEY=VALUE"）
    let mut env_ptrs = [0usize; 8];
    let envc = core::cmp::min(envp.len(), env_ptrs.len());
    for i in (0..envc).rev() {
        let e = envp[i];
        sp -= e.len() + 1;
        linux_write(l0, sp, e);
        linux_write(l0, sp + e.len(), &[0u8]);
        env_ptrs[i] = sp;
    }
    let platform = b"aarch64\0";
    sp -= platform.len();
    linux_write(l0, sp, platform);
    let platform_ptr = sp;
    // 16 字节“随机”数（AT_RANDOM：musl 用它做 stack canary）
    sp -= 16;
    let random_ptr = sp;
    let rnd: [u8; 16] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88,
                         0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xf0, 0x0d];
    linux_write(l0, random_ptr, &rnd);

    // auxv（16 字节一对：type, value），最后一项 AT_NULL
    let auxv: [(usize, usize); 19] = [
        (3, info.phdr),      // AT_PHDR
        (4, info.phent),     // AT_PHENT
        (5, info.phnum),     // AT_PHNUM
        (6, PAGE_SIZE),      // AT_PAGESZ
        (7, at_base),        // AT_BASE（解释器加载偏置）
        (8, 0),              // AT_FLAGS
        (9, info.entry),     // AT_ENTRY
        (11, 0),             // AT_UID
        (12, 0),             // AT_EUID
        (13, 0),             // AT_GID
        (14, 0),             // AT_EGID
        (15, platform_ptr),  // AT_PLATFORM
        (16, 0),             // AT_HWCAP
        (17, 100),           // AT_CLKTCK
        (23, 0),             // AT_SECURE
        (25, random_ptr),    // AT_RANDOM
        (26, 0),             // AT_HWCAP2
        (31, execfn_ptr),    // AT_EXECFN
        (0, 0),              // AT_NULL
    ];
    sp &= !15usize;
    // 保证最终 sp（指向 argc）16 字节对齐：auxv 之后是 3 + argc + envc 个 8 字节字，
    // (argc + envc) 为偶数时要在 auxv 上面多留 8 字节。
    if (argc + envc) % 2 == 0 {
        sp -= 8;
    }
    sp -= auxv.len() * 16;
    for (i, (k, v)) in auxv.iter().enumerate() {
        linux_write_u64(l0, sp + i * 16, *k as u64);
        linux_write_u64(l0, sp + i * 16 + 8, *v as u64);
    }
    // envp：指针数组 + NULL
    sp -= 8;
    linux_write_u64(l0, sp, 0);
    for i in (0..envc).rev() {
        sp -= 8;
        linux_write_u64(l0, sp, env_ptrs[i] as u64);
    }
    // argv：指针数组 + NULL
    sp -= 8;
    linux_write_u64(l0, sp, 0);
    for i in (0..argc).rev() {
        sp -= 8;
        linux_write_u64(l0, sp, argv_ptrs[i] as u64);
    }
    // argc
    sp -= 8;
    linux_write_u64(l0, sp, argc as u64);

    Some((jump_entry, sp))
}

/// 新建一个 Linux 任务：低地址私有页表、加载静态 Linux ELF、映射用户栈、布置
/// `argc/argv/envp/auxv` 初始栈，返回任务槽位号。
pub fn create_linux_task(
    elf: &[u8],
    name: &'static str,
    argv: &[&[u8]],
    envp: &[&[u8]],
) -> usize {
    let tasks = tasks_mut();
    let slot = tasks
        .iter()
        .position(|t| t.state == TaskState::Unused || t.state == TaskState::Exited)
        .expect("任务表已满");

    let l0 = pagetable::new_linux_address_space();
    let (jump_entry, sp) = match linux_build_image(l0, elf, argv, envp) {
        Some(v) => v,
        None => console::exit_failure(1),
    };

    // 内核栈来自静态数组
    let kstack_base = unsafe { (*KSTACKS.0.get())[slot].0.as_ptr() as usize };
    let kstack_top = kstack_base + KSTACK_SIZE;

    let frame_ptr = (kstack_top - core::mem::size_of::<TrapFrame>()) as *mut TrapFrame;
    // SAFETY: 该内核栈区属于这个新任务，还没被使用。
    unsafe {
        core::ptr::write_bytes(frame_ptr as *mut u8, 0, core::mem::size_of::<TrapFrame>());
        let f = &mut *frame_ptr;
        f.elr = jump_entry as u64;
        f.spsr = 0;
        f.sp_el0 = sp as u64;
    }

    let mut t = Task::EMPTY;
    t.state = TaskState::Ready;
    t.kernel_sp = frame_ptr as usize;
    t.kstack_top = kstack_top;
    t.l0 = l0;
    t.entry = jump_entry;
    t.name = name;
    t.abi = ABI_LINUX;
    t.linux_brk = 0x3000_0000;
    t.linux_mmap_next = 0x3800_0000;
    tasks[slot] = t;

    console::write_bytes(b"task: created Linux task ");
    console::write_bytes(name.as_bytes());
    console::write_bytes(b" (slot ");
    console::write_u64(slot as u64);
    console::write_bytes(b", entry ");
    console::write_hex(jump_entry as u64);
    console::write_bytes(b", sp ");
    console::write_hex(sp as u64);
    console::write_bytes(b")\n");

    slot
}

// ---------------------------------------------------------------------------
// 调度
// ---------------------------------------------------------------------------

/// 从 `start` 开始按当前策略选下一个 Ready 任务（没有返回 usize::MAX）。
/// - RoundRobin：从 start 起第一个 Ready；
/// - Priority：Ready 里优先级最高的（同优先级从 start 起轮转）。
fn pick_next(start: usize) -> usize {
    if get_policy() == 0 {
        for k in 0..MAX_TASKS {
            let i = (start + k) % MAX_TASKS;
            if task_at(i).state == TaskState::Ready {
                return i;
            }
        }
        return usize::MAX;
    }
    // Priority
    let mut max_prio = 0u32;
    let mut any = false;
    for i in 0..MAX_TASKS {
        if task_at(i).state == TaskState::Ready {
            if !any || task_at(i).priority > max_prio {
                max_prio = task_at(i).priority;
                any = true;
            }
        }
    }
    if !any {
        return usize::MAX;
    }
    for k in 0..MAX_TASKS {
        let i = (start + k) % MAX_TASKS;
        if task_at(i).state == TaskState::Ready && task_at(i).priority == max_prio {
            return i;
        }
    }
    usize::MAX
}

/// 读用户态线程指针寄存器 TPIDR_EL0。
fn read_tpidr() -> u64 {
    let v: u64;
    // SAFETY: 读系统寄存器不影响内存。
    unsafe {
        core::arch::asm!("mrs {}, tpidr_el0", out(reg) v, options(nostack, nomem));
    }
    v
}

/// 写用户态线程指针寄存器 TPIDR_EL0。
fn write_tpidr(v: u64) {
    // SAFETY: 只影响 EL0 读到的线程指针，且我们只在切换任务时改它。
    unsafe {
        core::arch::asm!("msr tpidr_el0, {}", in(reg) v, options(nostack, nomem));
    }
}

/// 调度：保存当前任务现场（kernel_sp），选下一个 Ready 任务，切换地址空间。
/// 返回下一个任务要恢复的 TrapFrame 指针。
pub fn schedule(current_frame: *mut TrapFrame) -> *mut TrapFrame {
    let cur0 = CURRENT.load(Ordering::Relaxed);
    if cur0 != usize::MAX {
        let t = task_at(cur0);
        t.kernel_sp = current_frame as usize;
        // G22：保存用户态线程指针（TPIDR_EL0），否则切到别的任务会带错 TLS
        t.tpidr = read_tpidr();
        if t.state == TaskState::Running {
            t.state = TaskState::Ready;
        }
    }

    loop {
        let cur = CURRENT.load(Ordering::Relaxed);
        let start = if cur == usize::MAX { 0 } else { (cur + 1) % MAX_TASKS };
        let next = pick_next(start);

        if next != usize::MAX {
            if next != cur {
                SWITCHES.fetch_add(1, Ordering::Relaxed);
            }
            task_at(next).state = TaskState::Running;
            CURRENT.store(next, Ordering::Relaxed);
            switch_address_space(task_at(next).l0);
            on_resume(next);
            // G22：恢复这个任务的用户态线程指针（TPIDR_EL0）
            write_tpidr(task_at(next).tpidr);
            return task_at(next).kernel_sp as *mut TrapFrame;
        }

        // 没有 Ready 的任务：看看还有没有活着的
        let alive = (0..MAX_TASKS).any(|i| {
            matches!(
                task_at(i).state,
                TaskState::Ready | TaskState::Running | TaskState::Blocked
            )
        });
        if !alive {
            if finish() {
                continue; // 新阶段的任务已经就绪
            }
        }

        // 有 Blocked 任务：开中断等定时器（超时会把任务唤醒成 Ready）
        // SAFETY: 异常向量已安装；等待期间到来的 IRQ 由 el1_irq_handler 处理。
        unsafe {
            core::arch::asm!("msr daifclr, #2", options(nostack, nomem));
            core::arch::asm!("wfi", options(nostack, nomem));
            core::arch::asm!("msr daifset, #2", options(nostack, nomem));
        }
    }
}

/// 任务被恢复运行前：把挂起的结果写进它的 TrapFrame，或把 IPC 数据拷进用户缓冲区。
/// 此时 TTBR0 已经切到这个任务的地址空间，可以访问它的用户内存。
pub fn on_resume(slot: usize) {
    let t = task_at(slot);
    let f = t.kernel_sp as *mut TrapFrame;

    if t.ipc_inbox_ready {
        t.ipc_inbox_ready = false;
        let n = core::cmp::min(t.ipc_inbox_len, t.ipc_recv_cap);
        // SAFETY: ipc_recv_ptr 是调用 ipc_receive 时校验过的用户缓冲区。
        unsafe {
            core::ptr::copy_nonoverlapping(t.ipc_inbox.as_ptr(), t.ipc_recv_ptr as *mut u8, n);
            (*f).regs[0] = n as u64;
            (*f).regs[1] = 0;
        }
    }

    if t.ipc_reply_ready {
        t.ipc_reply_ready = false;
        let n = core::cmp::min(t.ipc_reply_len, t.ipc_recv_cap);
        // SAFETY: ipc_recv_ptr 是调用 ipc_call 时校验过的用户缓冲区。
        unsafe {
            core::ptr::copy_nonoverlapping(t.ipc_reply_buf.as_ptr(), t.ipc_recv_ptr as *mut u8, n);
            (*f).regs[0] = n as u64;
            (*f).regs[1] = 0;
        }
    }

    if let Some((r0, r1)) = t.pending_result.take() {
        // SAFETY: f 是该任务有效的 TrapFrame。
        unsafe {
            (*f).regs[0] = r0;
            (*f).regs[1] = r1;
        }
    }
}

/// 所有任务都退出后的收尾。返回 true 表示已经开始了下一阶段（有新任务就绪）。
fn finish() -> bool {
    // G22：发行镜像 shell 模式 —— 所有任务退出（用户敲了 exit）就保存 ramfs 并关机
    if crate::shell_mode() {
        console::write_line("shell: exit, saving state");
        crate::persist::save();
        console::exit_success();
    }
    let phase = PHASE.load(Ordering::Relaxed);
    if phase == 0 {
        console::write_bytes(b"context switches: ");
        console::write_u64(SWITCHES.load(Ordering::Relaxed) as u64);
        console::write_bytes(b"\n");
        console::write_line("all user tasks exited");
        console::write_line("g2 ok");
        PHASE.store(1, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g3_phase() {
            return true;
        }
        console::write_line("g3 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 1 {
        console::write_bytes(b"g3 context switches: ");
        console::write_u64(SWITCHES.load(Ordering::Relaxed) as u64);
        console::write_bytes(b"\n");
        console::write_line("all ipc tasks exited");
        console::write_line("g3 ok");
        PHASE.store(2, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g4_phase() {
            return true;
        }
        console::write_line("g4 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 2 {
        console::write_line("g4 ok");
        PHASE.store(3, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g5_phase() {
            return true;
        }
        console::write_line("g5 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 3 {
        console::write_line("g5 ok");
        PHASE.store(4, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        POLICY.store(0, Ordering::Relaxed);
        if crate::start_g6_phase() {
            return true;
        }
        console::write_line("g6 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 4 {
        console::write_line("notify ok");
        PHASE.store(5, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g6_prio_phase() {
            return true;
        }
        console::write_line("g6 prio phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 5 {
        console::write_line("g6 ok");
        PHASE.store(6, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_smp_phase() {
            return true;
        }
        console::exit_success();
    }
    if phase == 6 {
        console::write_line("g9: netd exited");
        PHASE.store(7, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g9_alive_phase() {
            return true;
        }
        console::exit_success();
    }
    if phase == 7 {
        console::write_line("g9 ok");
        PHASE.store(8, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g10_phase() {
            return true;
        }
        console::write_line("g10 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 8 {
        console::write_line("g10 ok");
        PHASE.store(9, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g11_phase() {
            return true;
        }
        console::write_line("g11 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 9 {
        console::write_line("g11 ok");
        PHASE.store(10, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g12_phase() {
            return true;
        }
        console::write_line("g12 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 10 {
        console::write_line("g12 ok");
        PHASE.store(11, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g13_phase() {
            return true;
        }
        console::write_line("g13 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 11 {
        console::write_line("g13 ok");
        PHASE.store(12, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g14_phase() {
            return true;
        }
        console::write_line("g14 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 12 {
        console::write_line("g14 ok");
        PHASE.store(13, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g15_phase() {
            return true;
        }
        console::write_line("g15 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 13 {
        console::write_line("g15 ok");
        PHASE.store(14, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g16_phase() {
            return true;
        }
        console::write_line("g16 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 14 {
        console::write_line("g16 ok");
        PHASE.store(15, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g17_phase() {
            return true;
        }
        console::write_line("g17 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 15 {
        console::write_line("g17 ok");
        PHASE.store(16, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g20_phase() {
            return true;
        }
        console::write_line("g20 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 16 {
        console::write_line("g20 ok");
        PHASE.store(17, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g18_phase() {
            return true;
        }
        console::write_line("g18 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 17 {
        console::write_line("g18 ok");
        PHASE.store(18, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        if crate::start_g19_phase() {
            return true;
        }
        console::write_line("g19 phase start FAILED");
        console::exit_failure(1);
    }
    if phase == 18 {
        console::write_line("g19 ok");
        PHASE.store(19, Ordering::Relaxed);
        CURRENT.store(usize::MAX, Ordering::Relaxed);
        SWITCHES.store(0, Ordering::Relaxed);
        // G21：把 ramfs 保存到持久化盘（没有持久化盘时什么都不做）
        crate::persist::save();
    }
    console::exit_success();
}

/// 第一次进入用户态：选第一个 Ready 任务，切地址空间，恢复现场并 eret。
pub fn start() -> ! {
    let first = (0..MAX_TASKS)
        .find(|&i| task_at(i).state == TaskState::Ready)
        .expect("没有可运行的任务");
    task_at(first).state = TaskState::Running;
    CURRENT.store(first, Ordering::Relaxed);
    switch_address_space(task_at(first).l0);
    on_resume(first);

    console::write_line("tasks: switching to user mode");
    crate::trap::enter_frame(task_at(first).kernel_sp as *mut TrapFrame)
}

/// 当前任务退出（由 task_exit 系统调用或用户异常调用）。调用后要立刻 schedule。
pub fn exit_current() {
    let cur = CURRENT.load(Ordering::Relaxed);
    if cur != usize::MAX {
        let t = task_at(cur);
        t.state = TaskState::Exited;
        t.linux_exited = true;
        crate::ipc::on_task_exit(cur);
        crate::uart_irq::on_task_exit(cur);
        // G11：唤醒在 wait4 里等这个子任务的父任务
        let parent = t.linux_parent;
        if parent != usize::MAX && parent < MAX_TASKS {
            let p = task_at(parent);
            if p.state == TaskState::Blocked && p.linux_waiting {
                // 把退出状态写到父任务的 wstatus 指针（父任务当前没在运行，用它的页表翻译）
                let wptr = p.linux_wait_status_ptr;
                if wptr != 0 {
                    let status: u32 = ((t.linux_exit_code & 0xff) as u32) << 8;
                    for i in 0..4 {
                        if let Some(pa) = pagetable::linux_user_phys(p.l0, wptr + i) {
                            // SAFETY: 父任务的用户页（内核恒等映射可写）。
                            unsafe { *(pa as *mut u8) = ((status >> (8 * i)) & 0xff) as u8 };
                        }
                    }
                }
                p.state = TaskState::Ready;
                p.pending_result = None;
                p.ipc_deadline = 0;
                p.linux_waiting = false;
                p.linux_wait_status_ptr = 0;
                p.pending_result = Some(((1000 + cur) as u64, 0));
            }
        }
    }
}

/// G11：fork —— 克隆当前 Linux 任务的地址空间和寄存器现场，返回子任务槽位（失败 None）。
pub fn fork_linux(frame: &mut TrapFrame) -> Option<usize> {
    let parent = CURRENT.load(Ordering::Relaxed);
    let tasks = tasks_mut();
    let slot = tasks
        .iter()
        .position(|t| t.state == TaskState::Unused || t.state == TaskState::Exited)?;
    let pl0 = tasks[parent].l0;
    let child_l0 = pagetable::clone_linux_address_space(pl0)?;

    let kstack_base = unsafe { (*KSTACKS.0.get())[slot].0.as_ptr() as usize };
    let kstack_top = kstack_base + KSTACK_SIZE;
    let frame_ptr = (kstack_top - core::mem::size_of::<TrapFrame>()) as *mut TrapFrame;
    // SAFETY: 该内核栈区属于这个新任务，还没被使用。
    unsafe {
        core::ptr::copy_nonoverlapping(
            frame as *const TrapFrame,
            frame_ptr,
            1,
        );
        // 子任务的返回值是 0
        (*frame_ptr).regs[0] = 0;
    }

    let mut c = tasks[parent];
    c.state = TaskState::Ready;
    c.kernel_sp = frame_ptr as usize;
    c.kstack_top = kstack_top;
    c.l0 = child_l0;
    c.linux_parent = parent;
    c.linux_exited = false;
    c.linux_exit_code = 0;
    c.pending_result = None;
    c.ipc_deadline = 0;
    tasks[slot] = c;

    Some(slot)
}

/// G11：execve —— 用新 ELF 替换当前任务镜像（同一任务、同一内核栈）。
/// 返回 0 成功；错误返回负 errno。
pub fn exec_linux(
    frame: &mut TrapFrame,
    path: &[u8],
    argv: &[&[u8]],
    envp: &[&[u8]],
) -> i64 {
    let cur = CURRENT.load(Ordering::Relaxed);
    // G23：execve 支持 ramfs 里的可执行文件（apk 装的程序）以及只读内嵌表里的
    let f = match program_bytes(path) {
        Some(d) => d,
        None => return -2, // ENOENT
    };
    let new_l0 = pagetable::new_linux_address_space();
    let (entry, sp) = match linux_build_image(new_l0, f, argv, envp) {
        Some(v) => v,
        None => return -8, // ENOEXEC
    };
    let t = task_at(cur);
    t.l0 = new_l0;
    t.entry = entry;
    t.linux_brk = 0x3000_0000;
    t.linux_mmap_next = 0x3800_0000;
    switch_address_space(new_l0);

    // 现场：从新程序入口开始（ELF 入口 / 解释器入口），清寄存器
    for r in frame.regs.iter_mut() {
        *r = 0;
    }
    frame.elr = entry as u64;
    frame.sp_el0 = sp as u64;
    frame.spsr = 0;
    0
}

/// 当前任务名（诊断用）。
pub fn current_name() -> &'static str {
    let cur = CURRENT.load(Ordering::Relaxed);
    if cur == usize::MAX {
        "none"
    } else {
        task_at(cur).name
    }
}
