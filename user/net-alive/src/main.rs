//! G9：网络服务退出后仍能正常运行的普通任务（证明内核不受影响）。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut i = 0;
    while i < 3 {
        debug_write(b"net-alive: running\n");
        task_yield();
        i += 1;
    }
    debug_write(b"net-alive: exit\n");
    task_exit(0);
}
