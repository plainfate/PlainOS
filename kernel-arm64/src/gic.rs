//! GICv2（QEMU virt：GICD 0x0800_0000、GICC 0x0801_0000）的最小驱动（G1）。
//!
//! 只做一件事：让 EL1 的物理定时器中断（INTID 30 = 非安全物理定时器 PPI 14）能送到内核。

use core::ptr::{read_volatile, write_volatile};

const GICD_BASE: usize = 0x0800_0000;
const GICC_BASE: usize = 0x0801_0000;

const GICD_CTLR: usize = 0x000;
const GICD_ISENABLER0: usize = 0x100;
const GICD_IPRIORITYR: usize = 0x400;
const GICC_CTLR: usize = 0x000;
const GICC_PMR: usize = 0x004;
const GICC_IAR: usize = 0x00C;
const GICC_EOIR: usize = 0x010;

/// 非安全物理定时器中断：PPI 14 → INTID 16 + 14 = 30。
pub const TIMER_IRQ: u32 = 30;

#[inline]
fn reg(addr: usize) -> *mut u32 {
    addr as *mut u32
}

/// 初始化 GICv2，并打开定时器中断（INTID 30）。
pub fn init() {
    // SAFETY: 这些是 QEMU virt 固定的 GIC MMIO 地址。
    unsafe {
        // 先关掉 distributor
        write_volatile(reg(GICD_BASE + GICD_CTLR), 0);

        // 中断优先级：数值越小优先级越高；给定时器一个中等优先级
        let prio = (GICD_BASE + GICD_IPRIORITYR + TIMER_IRQ as usize) as *mut u8;
        write_volatile(prio, 0x80);

        // 使能 INTID 30（ISENABLER0 的 bit 30）
        write_volatile(reg(GICD_BASE + GICD_ISENABLER0), 1 << TIMER_IRQ);

        // CPU 接口：放行所有优先级、打开 Group 1
        write_volatile(reg(GICC_BASE + GICC_PMR), 0xFF);
        write_volatile(reg(GICC_BASE + GICC_CTLR), 1);

        // 打开 distributor（Group 1）
        write_volatile(reg(GICD_BASE + GICD_CTLR), 1);

        core::arch::asm!("dsb sy", options(nostack, nomem));
    }
}

/// 处理一次 IRQ：读 IAR 得到中断号，交给对应处理，再写 EOIR 确认。
/// 循环处理，直到 IAR 返回 1023（spurious，无待处理中断）。
pub fn handle_irq() {
    // SAFETY: GIC MMIO 地址固定；IRQ 处理程序在中断关闭的状态下运行。
    unsafe {
        loop {
            let iar = read_volatile(reg(GICC_BASE + GICC_IAR));
            let intid = iar & 0x3FF;
            if intid >= 0x3FF {
                // spurious：不写 EOIR
                break;
            }

            if intid == TIMER_IRQ {
                crate::timer::on_interrupt();
            }

            // 写回 EOIR（保留原来的 CPU 号位）
            write_volatile(reg(GICC_BASE + GICC_EOIR), iar);
        }
    }
}
