//! G2–G4 系统调用分发（arm64：x8 = 调用号，x0–x5 参数，x0 返回，x1 错误码）。
//!
//! 已实现（编号与 docs/DEVELOPMENT.md 21.2 的初始表一致）：
//! - 0 debug_write、1 task_exit、2 task_yield；
//! - 6 handle_duplicate、7 handle_close、8 endpoint_create；
//! - 9 ipc_call、10 ipc_receive、11 ipc_reply；
//! - 13 irq_wait、14 irq_ack（G4：UART 中断转发给 seriald）。

use crate::console;
use crate::ipc;
use crate::mm::pagetable;
use crate::task;
use crate::trap::TrapFrame;

/// 处理一次系统调用。返回 true 表示需要重新调度（调用方会调用 `task::schedule`）。
pub fn handle(frame: &mut TrapFrame) -> bool {
    let num = frame.regs[8];
    match num {
        0 => {
            let ptr = frame.regs[0] as usize;
            let len = frame.regs[1] as usize;
            let l0 = task::current_l0();
            if len > 4096
                || !pagetable::user_range_ok(ptr, len)
                || !pagetable::user_range_mapped(l0, ptr, len)
            {
                frame.regs[0] = u64::MAX;
                frame.regs[1] = ipc::E_INVALID_ARGUMENT;
                return false;
            }
            // SAFETY: 页表映射校验通过：这段内存确实映射在用户区且可读。
            let bytes = unsafe { core::slice::from_raw_parts(ptr as *const u8, len) };
            console::write_bytes(bytes);
            frame.regs[0] = len as u64;
            frame.regs[1] = 0;
            false
        }
        1 => {
            // task_exit(code)
            frame.regs[0] = 0;
            frame.regs[1] = 0;
            task::exit_current();
            true
        }
        2 => {
            // task_yield()
            frame.regs[0] = 0;
            frame.regs[1] = 0;
            true
        }
        6 => ipc::sys_handle_duplicate(frame),
        7 => ipc::sys_handle_close(frame),
        8 => ipc::sys_endpoint_create(frame),
        9 => ipc::sys_ipc_call(frame),
        10 => ipc::sys_ipc_receive(frame),
        11 => ipc::sys_ipc_reply(frame),
        13 => crate::uart_irq::sys_irq_wait(frame),
        14 => crate::uart_irq::sys_irq_ack(frame),
        15 => crate::notify::sys_notify_create(frame),
        16 => crate::notify::sys_notify_signal(frame),
        17 => crate::notify::sys_notify_wait(frame),
        18 => {
            // set_priority(prio)：设置当前任务优先级
            let prio = frame.regs[0] as u32;
            if task::set_priority(task::current_slot(), prio) {
                frame.regs[0] = 0;
                frame.regs[1] = 0;
            } else {
                frame.regs[0] = u64::MAX;
                frame.regs[1] = ipc::E_INVALID_ARGUMENT;
            }
            false
        }
        19 => {
            // sched_set_policy(policy)：0 = RoundRobin，1 = Priority
            let p = frame.regs[0] as usize;
            if task::set_policy(p) {
                frame.regs[0] = 0;
                frame.regs[1] = 0;
            } else {
                frame.regs[0] = u64::MAX;
                frame.regs[1] = ipc::E_INVALID_ARGUMENT;
            }
            false
        }
        20 => {
            // get_priority() → 当前任务优先级
            frame.regs[0] = task::task_at(task::current_slot()).priority as u64;
            frame.regs[1] = 0;
            false
        }
        21 => {
            // G9 phys_addr(va)：用户虚拟地址 → 物理地址（virtio 队列要用物理地址）
            let va = frame.regs[0] as usize;
            match pagetable::user_phys(task::current_l0(), va) {
                Some(pa) => {
                    frame.regs[0] = pa as u64;
                    frame.regs[1] = 0;
                }
                None => {
                    frame.regs[0] = u64::MAX;
                    frame.regs[1] = ipc::E_INVALID_ARGUMENT;
                }
            }
            false
        }
        _ => {
            frame.regs[0] = u64::MAX;
            frame.regs[1] = ipc::E_NOT_SUPPORTED;
            false
        }
    }
}
