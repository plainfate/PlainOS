//! G2 的最小系统调用集合（arm64：x8 = 调用号，x0–x5 参数，x0 返回，x1 错误码）。
//!
//! 目前只有三个：
//! - 0 `debug_write(ptr, len)`：开发期调试输出；
//! - 1 `task_exit(code)`：结束当前任务；
//! - 2 `task_yield()`：主动让出 CPU。

use crate::console;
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
            if len > 4096 || !pagetable::user_range_ok(ptr, len) {
                frame.regs[0] = u64::MAX;
                frame.regs[1] = 1; // InvalidArgument
                return false;
            }
            // SAFETY: 范围检查通过（在用户区内）；该内存已由用户页表映射。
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
        _ => {
            frame.regs[0] = u64::MAX;
            frame.regs[1] = 9; // NotSupported
            false
        }
    }
}
