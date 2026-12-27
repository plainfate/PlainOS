//! ARM 通用定时器（EL1 物理定时器）与中断计数（G1；G2 起 10 ms 时间片）。
//!
//! QEMU virt 上定时器中断号是 INTID 30（见 gic.rs）。

use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::console;

/// 已经收到的定时器中断次数。
static TICKS: AtomicU64 = AtomicU64::new(0);
/// 时间片：频率的 1/100（62.5 MHz → 10 ms）。
const TICK_DIVISOR: u64 = 100;

fn cntfrq() -> u64 {
    let v: u64;
    // SAFETY: 只读系统寄存器 CNTFRQ_EL0。
    unsafe { asm!("mrs {}, cntfrq_el0", out(reg) v, options(nostack, nomem)) };
    v
}

/// 配置定时器：每 10 ms 一次中断（G2 起作为调度时间片）。
pub fn init() {
    let freq = cntfrq();
    if freq == 0 {
        console::write_line("timer: CNTFRQ_EL0 is 0 (unexpected)");
        console::exit_failure(1);
    }
    let interval = freq / TICK_DIVISOR;
    console::write_bytes(b"timer: frequency ");
    console::write_u64(freq);
    console::write_bytes(b" Hz, interval ");
    console::write_u64(interval);
    console::write_bytes(b" ticks\n");

    // SAFETY: 写 CNTP_TVAL_EL0 / CNTP_CTL_EL0 配置 EL1 物理定时器。
    unsafe {
        asm!("msr cntp_tval_el0, {0}", in(reg) interval, options(nostack, nomem));
        // ENABLE = 1，IMASK = 0（允许中断）
        asm!("msr cntp_ctl_el0, {0}", in(reg) 1u64, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
    }
}

/// G7：只装填本核的定时器（从核用；不打印）。
pub fn init_local() {
    let freq = cntfrq();
    let interval = freq / TICK_DIVISOR;
    // SAFETY: 写本核的 CNTP_TVAL_EL0 / CNTP_CTL_EL0。
    unsafe {
        asm!("msr cntp_tval_el0, {0}", in(reg) interval, options(nostack, nomem));
        asm!("msr cntp_ctl_el0, {0}", in(reg) 1u64, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
    }
}

/// 定时器中断处理：重新装填定时器并计数。
pub fn on_interrupt() {
    let freq = cntfrq();
    let interval = freq / TICK_DIVISOR;
    // SAFETY: 在 IRQ 处理程序里写定时器寄存器。
    unsafe {
        asm!("msr cntp_tval_el0, {0}", in(reg) interval, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
    }
    if crate::smp::core_id() == 0 {
        let now = TICKS.fetch_add(1, Ordering::SeqCst) + 1;
        // G3：超时唤醒（把到期的 Blocked 任务变成 Ready）
        crate::ipc::on_tick(now);
    } else {
        // G7：从核只计数（还没有从核调度）
        crate::smp::on_secondary_tick();
    }
}

/// 当前已收到的定时器中断次数。
pub fn ticks() -> u64 {
    TICKS.load(Ordering::SeqCst)
}

/// 等到定时器中断次数达到 `target`（用 `wfi` 等中断唤醒）。
pub fn wait_ticks(target: u64) {
    while ticks() < target {
        // SAFETY: 等中断；IRQ 已打开（见 main）。
        unsafe { asm!("wfi", options(nostack, nomem)) };
    }
}
