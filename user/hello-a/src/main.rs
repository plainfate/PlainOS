//! G2 用户程序 A：打印、让出 CPU、退出。

#![no_std]
#![no_main]

use libuser::{debug_write, task_exit, task_yield};

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut i = 0;
    while i < 3 {
        debug_write(b"user A: hello\n");
        task_yield();
        i += 1;
    }
    debug_write(b"user A: exit\n");
    task_exit(0);
}
