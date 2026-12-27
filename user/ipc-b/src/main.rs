//! G3 用户程序 B：接收 ping、回复 pong；再收一条消息后直接退出（测试对端退出）。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut buf = [0u8; 64];

    match ipc_receive(1, &mut buf, 1000) {
        Ok(n) if n == 4 && &buf[..4] == b"ping" => debug_write(b"ipc B: got ping\n"),
        _ => debug_write(b"ipc B: receive FAILED\n"),
    };

    match ipc_reply(0, b"pong") {
        Ok(_) => debug_write(b"ipc B: replied pong\n"),
        Err(_) => debug_write(b"ipc B: reply FAILED\n"),
    };

    match ipc_receive(2, &mut buf, 1000) {
        Ok(_) => debug_write(b"ipc B: got ep2 message\n"),
        Err(_) => debug_write(b"ipc B: receive ep2 FAILED\n"),
    };

    debug_write(b"ipc B: exit\n");
    task_exit(0);
}
