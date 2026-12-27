//! G2：任务与调度（arm64）。
//!
//! 设计：
//! - 每个任务有自己的 L0 页表（复制内核 L0[0] 共享内核恒等映射，用户区从 USER_BASE 开始）；
//! - 每个任务有 16 KiB 内核栈（静态数组，位于内核 .bss，恒等映射）；
//! - 任务不在运行时，完整的 CPU 现场（TrapFrame）保存在它的内核栈顶下方 272 字节；
//! - 轮转调度：`schedule()` 保存当前任务的内核 SP，选下一个 Ready 任务，切换 TTBR0，
//!   返回下一个任务的 TrapFrame 指针（汇编负责 `mov sp, x0; RESTORE_REGS; eret`）。

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::console;
use crate::mm::pagetable;
use crate::trap::TrapFrame;
use plainmm::frame::PAGE_SIZE;

pub const MAX_TASKS: usize = 8;
const KSTACK_SIZE: usize = 16 * 1024;
const USER_STACK_PAGES: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Unused,
    Ready,
    Running,
    Exited,
}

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
}

impl Task {
    const EMPTY: Task = Task {
        state: TaskState::Unused,
        kernel_sp: 0,
        kstack_top: 0,
        l0: 0,
        entry: 0,
        name: "",
    };
}

#[repr(align(16))]
struct KernelStack([u8; KSTACK_SIZE]);

struct TaskTable(UnsafeCell<[Task; MAX_TASKS]>);
// SAFETY: G2 单核；任务表只在异常处理/调度路径（关中断）里访问。
unsafe impl Sync for TaskTable {}

struct StackTable(UnsafeCell<[KernelStack; MAX_TASKS]>);
// SAFETY: 同上；每个 slot 的内核栈只被它自己的任务使用。
unsafe impl Sync for StackTable {}

static TASKS: TaskTable = TaskTable(UnsafeCell::new([Task::EMPTY; MAX_TASKS]));
static KSTACKS: StackTable = StackTable(UnsafeCell::new([const { KernelStack([0; KSTACK_SIZE]) }; MAX_TASKS]));

static CURRENT: AtomicUsize = AtomicUsize::new(usize::MAX);
static SWITCHES: AtomicUsize = AtomicUsize::new(0);

fn tasks() -> &'static mut [Task; MAX_TASKS] {
    // SAFETY: 单核，所有访问都在关中断的异常/调度路径里。
    unsafe { &mut *TASKS.0.get() }
}

/// 初始化任务表（在创建任务之前调用；当前只是清零计数）。
pub fn init() {
    CURRENT.store(usize::MAX, Ordering::Relaxed);
    SWITCHES.store(0, Ordering::Relaxed);
}

/// 切换地址空间（写 TTBR0_EL1 并刷新 TLB）。
fn switch_address_space(l0: usize) {
    // SAFETY: l0 是一个有效的 L0 页表；切换后当前内核代码/栈仍然通过共享的 L0[0] 映射可访问。
    unsafe {
        core::arch::asm!("msr ttbr0_el1, {0}", in(reg) l0 as u64, options(nostack, nomem));
        core::arch::asm!("isb", options(nostack, nomem));
        core::arch::asm!("tlbi vmalle1", options(nostack, nomem));
        core::arch::asm!("dsb ish", options(nostack, nomem));
        core::arch::asm!("isb", options(nostack, nomem));
    }
}

/// 新建一个用户任务：建地址空间、加载 ELF、分配用户栈、准备初始 TrapFrame。
/// 返回任务槽位号。
pub fn create_user_task(elf: &[u8], name: &'static str) -> usize {
    let tasks = tasks();
    let slot = tasks
        .iter()
        .position(|t| t.state == TaskState::Unused)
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

    tasks[slot] = Task {
        state: TaskState::Ready,
        kernel_sp: frame_ptr as usize,
        kstack_top,
        l0,
        entry,
        name,
    };

    console::write_bytes(b"task: created ");
    console::write_bytes(name.as_bytes());
    console::write_bytes(b" (slot ");
    console::write_u64(slot as u64);
    console::write_bytes(b", entry ");
    console::write_hex(entry as u64);
    console::write_bytes(b")\n");

    slot
}

/// 调度：保存当前任务现场（kernel_sp），选下一个 Ready 任务，切换地址空间。
/// 返回下一个任务要恢复的 TrapFrame 指针。
pub fn schedule(current_frame: *mut TrapFrame) -> *mut TrapFrame {
    let tasks = tasks();
    let cur = CURRENT.load(Ordering::Relaxed);

    if cur != usize::MAX {
        tasks[cur].kernel_sp = current_frame as usize;
        if tasks[cur].state == TaskState::Running {
            tasks[cur].state = TaskState::Ready;
        }
    }

    let start = if cur == usize::MAX { 0 } else { (cur + 1) % MAX_TASKS };
    let mut next = usize::MAX;
    for k in 0..MAX_TASKS {
        let i = (start + k) % MAX_TASKS;
        if tasks[i].state == TaskState::Ready {
            next = i;
            break;
        }
    }

    if next == usize::MAX {
        let alive = tasks
            .iter()
            .any(|t| t.state == TaskState::Ready || t.state == TaskState::Running);
        if !alive {
            finish();
        }
        panic!("调度器：没有可运行的任务，但还有任务存活");
    }

    if next != cur {
        SWITCHES.fetch_add(1, Ordering::Relaxed);
    }
    tasks[next].state = TaskState::Running;
    CURRENT.store(next, Ordering::Relaxed);
    switch_address_space(tasks[next].l0);

    tasks[next].kernel_sp as *mut TrapFrame
}

/// 所有任务都退出后的收尾：打印 G2 标记并让 QEMU 正常退出。
fn finish() -> ! {
    console::write_bytes(b"context switches: ");
    console::write_u64(SWITCHES.load(Ordering::Relaxed) as u64);
    console::write_bytes(b"\n");
    console::write_line("all user tasks exited");
    console::write_line("g2 ok");
    console::exit_success();
}

/// 第一次进入用户态：选第一个 Ready 任务，切地址空间，恢复现场并 eret。
pub fn start() -> ! {
    let tasks = tasks();
    let first = tasks
        .iter()
        .position(|t| t.state == TaskState::Ready)
        .expect("没有可运行的任务");
    tasks[first].state = TaskState::Running;
    CURRENT.store(first, Ordering::Relaxed);
    switch_address_space(tasks[first].l0);

    console::write_line("tasks: switching to user mode");
    // kernel_sp 指向该任务内核栈上的有效 TrapFrame；trap_enter 恢复它并 eret 到 EL0。
    crate::trap::enter_frame(tasks[first].kernel_sp as *mut TrapFrame)
}

/// 当前任务退出（由 task_exit 系统调用调用）。调用后要立刻 schedule。
pub fn exit_current() {
    let cur = CURRENT.load(Ordering::Relaxed);
    if cur != usize::MAX {
        tasks()[cur].state = TaskState::Exited;
    }
}

/// 当前任务名（诊断用）。
pub fn current_name() -> &'static str {
    let cur = CURRENT.load(Ordering::Relaxed);
    if cur == usize::MAX {
        "none"
    } else {
        tasks()[cur].name
    }
}
