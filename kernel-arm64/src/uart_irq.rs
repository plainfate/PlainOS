//! G4：把 UART 中断转给用户态 seriald（irq_wait / irq_ack）。
//!
//! 流程：GIC 收到 UART 中断（INTID 33）→ 内核先屏蔽这个中断 → 唤醒阻塞在 irq_wait 的任务；
//! 用户态 seriald 读走 UART 数据、清设备中断 → 调 irq_ack（清 GIC pending + 重新使能）→
//! 继续等下一次中断。

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::task::{self, TaskState};
use crate::trap::TrapFrame;

const NONE: usize = usize::MAX;

static WAITER: AtomicUsize = AtomicUsize::new(NONE);
/// 中断先到了、但还没有任务在等：记下来，等它调用 irq_wait 时立刻返回。
static PENDING: AtomicBool = AtomicBool::new(false);

/// 由 GIC 的 IRQ 处理调用：屏蔽 UART IRQ，唤醒等待它的任务。
pub fn on_irq() {
    crate::gic::disable_spi(crate::gic::UART_IRQ);
    let w = WAITER.swap(NONE, Ordering::SeqCst);
    if w != NONE {
        let t = task::task_at(w);
        if t.state == TaskState::Blocked {
            t.state = TaskState::Ready;
            t.pending_result = Some((0, 0));
            t.ipc_deadline = 0;
        } else {
            PENDING.store(true, Ordering::SeqCst);
        }
    } else {
        PENDING.store(true, Ordering::SeqCst);
    }
}

/// 13 irq_wait(intid)：阻塞直到中断到达。
pub fn sys_irq_wait(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    if frame.regs[0] as u32 != crate::gic::UART_IRQ {
        frame.regs[0] = u64::MAX;
        frame.regs[1] = 1; // InvalidArgument：G4 只转发 UART 中断
        return false;
    }
    let w = WAITER.load(Ordering::SeqCst);
    if w != NONE && w != cur {
        frame.regs[0] = u64::MAX;
        frame.regs[1] = 8; // WouldBlock：同一时间只允许一个等待者
        return false;
    }
    if PENDING.swap(false, Ordering::SeqCst) {
        frame.regs[0] = 0;
        frame.regs[1] = 0;
        return false;
    }
    WAITER.store(cur, Ordering::SeqCst);
    let t = task::task_at(cur);
    t.state = TaskState::Blocked;
    t.ipc_deadline = 0;
    true
}

/// 14 irq_ack(intid)：清 pending、重新打开该中断。
pub fn sys_irq_ack(frame: &mut TrapFrame) -> bool {
    if frame.regs[0] as u32 != crate::gic::UART_IRQ {
        frame.regs[0] = u64::MAX;
        frame.regs[1] = 1;
        return false;
    }
    crate::gic::clear_spi_pending(crate::gic::UART_IRQ);
    crate::gic::enable_spi(crate::gic::UART_IRQ);
    frame.regs[0] = 0;
    frame.regs[1] = 0;
    false
}

/// 任务退出时：如果它是 UART 中断的等待者，把等待槽清掉。
pub fn on_task_exit(slot: usize) {
    if WAITER.load(Ordering::SeqCst) == slot {
        WAITER.store(NONE, Ordering::SeqCst);
    }
}
