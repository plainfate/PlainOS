//! G7：多核 SMP 的最小实现（arm64，QEMU virt，PSCI）。
//!
//! 范围（第一版）：
//! - 用 PSCI CPU_ON（HVC 调用，DTB 里 method = "hvc"）启动从核（CPU1）；
//! - 每个核有独立的启动栈；从核设置自己的 VBAR_EL1、GIC CPU 接口、定时器；
//! - 从核进入空闲循环（wfi），每次定时器中断计数并打印；
//! - 主核（CPU0）在 G6 之后启动从核并等待它跑起来。
//!
//! 还没有：从核上的任务调度（全局任务表仍假设单核）、IPI、锁。

use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::console;

/// 最大核数。
pub const MAX_CORES: usize = 4;
/// 从核栈大小。
const SECONDARY_STACK_SIZE: usize = 16 * 1024;

static SECONDARY_READY: AtomicBool = AtomicBool::new(false);
static SECONDARY_TICKS: AtomicU64 = AtomicU64::new(0);

/// 当前核编号：MPIDR_EL1.Aff0（QEMU virt 上 CPU0 = 0，CPU1 = 1）。
pub fn core_id() -> usize {
    let v: u64;
    // SAFETY: 只读系统寄存器。
    unsafe { asm!("mrs {}, mpidr_el1", out(reg) v, options(nostack, nomem)) };
    (v & 0xff) as usize
}

global_asm!(
    r#"
    .section .text, "ax"
    .balign 4
    .global _secondary_start
_secondary_start:
    // PSCI CPU_ON 进入这里：x0 = context_id（这里传核号）
    // 还没开 MMU，地址都是物理地址（恒等）。
    mrs x1, mpidr_el1
    and x1, x1, #0xff            // x1 = 核号
    adrp x2, __secondary_stacks
    add x2, x2, :lo12:__secondary_stacks
    add x3, x1, #1               // (核号 + 1) * 16 KiB
    lsl x3, x3, #14
    add x2, x2, x3               // 栈顶
    mov sp, x2

    // 设 VBAR_EL1 指向内核的异常向量表
    adrp x2, vectors
    add x2, x2, :lo12:vectors
    msr vbar_el1, x2
    isb

    bl secondary_main

    // 不应返回
1:
    wfe
    b 1b

    .section .bss
    .balign 16
    .global __secondary_stacks
__secondary_stacks:
    .space 16384 * 4
    "#
);

/// 从核主函数（由 `_secondary_start` 调用）。
#[no_mangle]
pub extern "C" fn secondary_main() -> ! {
    let core = core_id();
    // GIC CPU 接口（banked）：放行优先级、打开 Group1
    // SAFETY: QEMU virt 固定 GIC 地址；该核的 GICC 是 banked 的。
    unsafe {
        core::ptr::write_volatile((0x0801_0004usize) as *mut u32, 0xFF); // GICC_PMR
        core::ptr::write_volatile((0x0801_0000usize) as *mut u32, 1); // GICC_CTLR
        // G7：PPI/SGI 的使能位（GICD_ISENABLER0）是每核 banked 的，从核要自己再开一次定时器 INTID 30
        core::ptr::write_volatile((0x0800_0100usize) as *mut u32, 1 << 30);
        core::arch::asm!("dsb sy", options(nostack, nomem));
    }
    // 本核的定时器（CNTP_* 是每核独立的）
    crate::timer::init_local();
    // 打开 IRQ
    // SAFETY: VBAR_EL1 已设置，异常向量可用。
    unsafe { asm!("msr daifclr, #2", options(nostack, nomem)) };

    SECONDARY_READY.store(true, Ordering::SeqCst);
    console::write_bytes(b"core ");
    console::write_u64(core as u64);
    console::write_bytes(b": up\n");

    // 从核只计数、不打印：UART 没有锁，两核同时写会交错。
    // 主核轮询 SECONDARY_TICKS 后统一打印结果。
    loop {
        // SAFETY: 等定时器中断（IRQ 已打开）。
        unsafe { asm!("wfi", options(nostack, nomem)) };
    }
}

/// 从核的定时器中断处理：计数（由 timer::on_interrupt 调用）。
pub fn on_secondary_tick() {
    SECONDARY_TICKS.fetch_add(1, Ordering::Relaxed);
}

/// 从核已经启动并跑了多少次定时器中断。
pub fn secondary_ticks() -> u64 {
    SECONDARY_TICKS.load(Ordering::Relaxed)
}

/// 用 PSCI CPU_ON 启动 CPU1（entry = `_secondary_start`，context_id = 1）。
pub fn start_secondary(core: usize) -> bool {
    extern "C" {
        fn _secondary_start();
    }
    let entry = _secondary_start as usize as u64;
    let result: u64;
    // SAFETY: PSCI CPU_ON 通过 HVC 调用（DTB method = hvc）；参数：x1=target MPIDR(核号)，
    // x2=入口地址（物理地址，恒等映射），x3=context_id。
    unsafe {
        asm!(
            "hvc #0",
            inout("x0") 0xC400_0003u64 => result,
            in("x1") core as u64,
            in("x2") entry,
            in("x3") core as u64,
            options(nostack, nomem),
        );
    }
    result == 0
}
