//! G6：异步通知等待方——等 3 次通知，再测一次超时。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut i = 0;
    while i < 3 {
        match notify_wait(1, 1000) {
            Ok(()) => {}
            Err(_) => {
                debug_write(b"notify-waiter: wait FAILED\n");
            }
        }
        i += 1;
    }
    debug_write(b"notify-waiter: got 3\n");

    // 已经没有信号了：带超时等待应返回 TimedOut(6)
    match notify_wait(1, 2) {
        Err(6) => {
            debug_write(b"notify-waiter: timeout ok\n");
        }
        _ => {
            debug_write(b"notify-waiter: timeout FAILED\n");
        }
    }

    debug_write(b"notify-waiter: exit\n");
    task_exit(0);
}
