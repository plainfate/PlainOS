//! arm64 异常向量与异常处理（G1）。
//!
//! G1 需要处理：
//! - `brk #0` 断点：跳过该指令，继续执行（受控断点测试）；
//! - 数据异常（缺页）：测试时把 ELR 改成恢复地址，其它情况打印诊断并停机；
//! - IRQ：交给 GIC 处理（定时器）。
//!
//! 还没有用户态（EL0）异常处理，G2 再做。

use core::arch::asm;
use core::arch::global_asm;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::console;

/// 保存的寄存器现场：x0–x30、ELR_EL1、SPSR_EL1、SP_EL0。
/// 布局必须与下方汇编里的偏移一致（共 272 字节）。
#[repr(C)]
pub struct TrapFrame {
    pub regs: [u64; 31],
    pub elr: u64,
    pub spsr: u64,
    pub sp_el0: u64,
}

/// 缺页测试的恢复地址：非 0 时，数据异常处理器把 ELR 改成它。
pub static PAGE_FAULT_RECOVERY: AtomicUsize = AtomicUsize::new(0);
/// 缺页是否被捕获过（测试用）。
pub static PAGE_FAULT_CAUGHT: AtomicBool = AtomicBool::new(false);
/// IRQ 次数（统计用）。
pub static IRQ_COUNT: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    /// 汇编里定义的异常向量表。
    static vectors: u8;
}

global_asm!(
    r#"
    .section .text.vectors, "ax"
    .balign 0x800
    .global vectors
vectors:
    // Current EL with SP0（我们不用 SP0，出现就是意外）
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry

    // Current EL with SPx（内核自己：EL1h）
    .balign 0x80
    b el1_sync_entry
    .balign 0x80
    b el1_irq_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry

    // Lower EL using AArch64（用户态：G2）
    .balign 0x80
    b el0_sync_entry
    .balign 0x80
    b el0_irq_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry

    // Lower EL using AArch32（不用）
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry
    .balign 0x80
    b trap_bad_entry

    .section .text, "ax"

    // 保存现场：栈上 272 字节 = x0–x30（248）+ elr(8) + spsr(8) + sp_el0(8)
    .macro SAVE_REGS
        sub sp, sp, #272
        stp x0, x1, [sp, #0]
        stp x2, x3, [sp, #16]
        stp x4, x5, [sp, #32]
        stp x6, x7, [sp, #48]
        stp x8, x9, [sp, #64]
        stp x10, x11, [sp, #80]
        stp x12, x13, [sp, #96]
        stp x14, x15, [sp, #112]
        stp x16, x17, [sp, #128]
        stp x18, x19, [sp, #144]
        stp x20, x21, [sp, #160]
        stp x22, x23, [sp, #176]
        stp x24, x25, [sp, #192]
        stp x26, x27, [sp, #208]
        stp x28, x29, [sp, #224]
        str x30, [sp, #240]
        mrs x0, elr_el1
        str x0, [sp, #248]
        mrs x0, spsr_el1
        str x0, [sp, #256]
        mrs x0, sp_el0
        str x0, [sp, #264]
        mov x0, sp
    .endm

    .macro RESTORE_REGS
        ldr x0, [sp, #248]
        msr elr_el1, x0
        ldr x0, [sp, #256]
        msr spsr_el1, x0
        ldr x0, [sp, #264]
        msr sp_el0, x0
        ldr x30, [sp, #240]
        ldp x0, x1, [sp, #0]
        ldp x2, x3, [sp, #16]
        ldp x4, x5, [sp, #32]
        ldp x6, x7, [sp, #48]
        ldp x8, x9, [sp, #64]
        ldp x10, x11, [sp, #80]
        ldp x12, x13, [sp, #96]
        ldp x14, x15, [sp, #112]
        ldp x16, x17, [sp, #128]
        ldp x18, x19, [sp, #144]
        ldp x20, x21, [sp, #160]
        ldp x22, x23, [sp, #176]
        ldp x24, x25, [sp, #192]
        ldp x26, x27, [sp, #208]
        ldp x28, x29, [sp, #224]
        add sp, sp, #272
        eret
    .endm

    .balign 4
el1_sync_entry:
    SAVE_REGS
    bl el1_sync_handler
    RESTORE_REGS

    .balign 4
el1_irq_entry:
    SAVE_REGS
    bl el1_irq_handler
    RESTORE_REGS

    .balign 4
trap_bad_entry:
    SAVE_REGS
    bl trap_bad_handler
    RESTORE_REGS

    // 用户态（EL0）同步异常：svc 系统调用或用户异常
    .balign 4
el0_sync_entry:
    SAVE_REGS
    bl el0_sync_handler
    mov sp, x0
    RESTORE_REGS

    // 用户态 IRQ：定时器抢占 → 调度
    .balign 4
el0_irq_entry:
    SAVE_REGS
    bl el0_irq_handler
    mov sp, x0
    RESTORE_REGS

    // 第一次进入用户态：x0 = TrapFrame 指针（G2 task::start 调用）
    .balign 4
    .global trap_enter
trap_enter:
    mov sp, x0
    RESTORE_REGS
    "#
);

/// 安装异常向量表（`VBAR_EL1`）。
pub fn install() {
    let vbar = core::ptr::addr_of!(vectors) as u64;
    // SAFETY: vectors 是 2 KiB 对齐的异常向量表，已链接进内核 .text。
    unsafe {
        asm!("msr vbar_el1, {0}", in(reg) vbar, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
    }
}

/// 打开 IRQ（清 DAIF 的 I 位）。
pub fn enable_irqs() {
    // SAFETY: 异常向量已经安装，IRQ 处理程序会保存/恢复现场。
    unsafe {
        asm!("msr daifclr, #2", options(nostack, nomem));
    }
}

/// 读系统寄存器，供诊断使用。
fn read_esr() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, esr_el1", out(reg) v, options(nostack, nomem)) };
    v
}
fn read_far() -> u64 {
    let v: u64;
    unsafe { asm!("mrs {}, far_el1", out(reg) v, options(nostack, nomem)) };
    v
}

fn print_diag(what: &str, esr: u64, far: u64, elr: u64) {
    console::write_bytes(b"trap: ");
    console::write_bytes(what.as_bytes());
    console::write_bytes(b"  esr=");
    console::write_hex(esr);
    console::write_bytes(b" far=");
    console::write_hex(far);
    console::write_bytes(b" elr=");
    console::write_hex(elr);
    console::write_bytes(b"\n");
}

/// EL1（SPx）同步异常。
#[no_mangle]
pub extern "C" fn el1_sync_handler(frame: &mut TrapFrame) {
    let esr = read_esr();
    let far = read_far();
    let ec = (esr >> 26) & 0x3f;

    match ec {
        // BRK 指令（brk #0）：跳过这条 4 字节指令
        0x3c => {
            frame.elr += 4;
        }
        // 同 EL 的数据异常（缺页）
        0x25 => {
            let recovery = PAGE_FAULT_RECOVERY.swap(0, Ordering::SeqCst);
            if recovery != 0 {
                PAGE_FAULT_CAUGHT.store(true, Ordering::SeqCst);
                frame.elr = recovery as u64;
                console::write_line("trap: page fault caught");
            } else {
                print_diag("data abort (kernel)", esr, far, frame.elr);
                console::exit_failure(1);
            }
        }
        _ => {
            print_diag("unexpected sync exception", esr, far, frame.elr);
            console::exit_failure(1);
        }
    }
}

/// EL1（SPx）IRQ：交给 GIC。
#[no_mangle]
pub extern "C" fn el1_irq_handler(_frame: &mut TrapFrame) {
    IRQ_COUNT.fetch_add(1, Ordering::SeqCst);
    crate::gic::handle_irq();
}

/// 其它向量（SP0、EL0、FIQ、SError 等）：G1 还没有处理，打印诊断并停机。
#[no_mangle]
pub extern "C" fn trap_bad_handler(frame: &mut TrapFrame) -> ! {
    let esr = read_esr();
    let far = read_far();
    print_diag("unexpected exception (bad vector)", esr, far, frame.elr);
    console::exit_failure(1);
}

// ---------------------------------------------------------------------------
// G2：用户态（EL0）异常处理
// ---------------------------------------------------------------------------

extern "C" {
    /// 汇编里：把 sp 设为给定 TrapFrame 并恢复现场 eret（不返回）。
    pub fn trap_enter(frame: *mut TrapFrame) -> !;
}

/// 进入给定 TrapFrame 对应的任务（第一次进入用户态用）。
pub fn enter_frame(frame: *mut TrapFrame) -> ! {
    // SAFETY: 调用者保证 frame 指向一个有效的 TrapFrame。
    unsafe { trap_enter(frame) }
}

/// EL0 同步异常：svc 系统调用，或用户程序自己出错。
#[no_mangle]
pub extern "C" fn el0_sync_handler(frame: *mut TrapFrame) -> *mut TrapFrame {
    // SAFETY: frame 是 SAVE_REGS 刚在当前任务内核栈上建好的 TrapFrame。
    let f = unsafe { &mut *frame };
    let esr = read_esr();
    let ec = (esr >> 26) & 0x3f;

    match ec {
        // SVC from AArch64：系统调用
        0x15 => {
            let cur = crate::task::current_slot();
            let is_linux = crate::task::task_at(cur).abi == crate::task::ABI_LINUX;
            let need_switch = if is_linux {
                crate::linux::handle(f)
            } else {
                crate::syscall::handle(f)
            };
            if need_switch {
                crate::task::schedule(frame)
            } else {
                frame
            }
        }
        _ => {
            print_diag("user exception", esr, read_far(), f.elr);
            console::write_bytes(b"user task fault: ");
            console::write_line(crate::task::current_name());
            crate::task::exit_current();
            crate::task::schedule(frame)
        }
    }
}

/// EL0 IRQ：处理中断后轮转调度（时间片抢占）。
#[no_mangle]
pub extern "C" fn el0_irq_handler(frame: *mut TrapFrame) -> *mut TrapFrame {
    IRQ_COUNT.fetch_add(1, Ordering::SeqCst);
    crate::gic::handle_irq();
    crate::task::schedule(frame)
}
