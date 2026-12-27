//! G6：异步通知发送方——发 3 次通知（不等待回复）。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut i = 0;
    while i < 3 {
        if notify_signal(1).is_err() {
            debug_write(b"notify-sender: signal FAILED\n");
        }
        task_yield();
        i += 1;
    }
    debug_write(b"notify-sender: sent 3\n");
    task_exit(0);
}
