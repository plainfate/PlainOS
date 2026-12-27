//! G6：优先级调度测试程序（三个实例，内核给它们不同的优先级）。
//! 打印自己的优先级后退出；Priority 策略下应按优先级从高到低运行。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let p = get_priority();
    if p == 5 {
        debug_write(b"prio: 5\n");
    } else if p == 3 {
        debug_write(b"prio: 3\n");
    } else if p == 1 {
        debug_write(b"prio: 1\n");
    } else {
        debug_write(b"prio: unexpected\n");
    }
    task_exit(0);
}
