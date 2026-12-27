//! G3 用户程序 A：同步 IPC 测试。
//! 正常 ping-pong、非法句柄、非法长度、超时、对端退出、句柄复制/关闭。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut buf = [0u8; 64];

    // 1. 正常路径：ping → pong
    match ipc_call(1, b"ping", &mut buf, 1000) {
        Ok(n) if n == 4 && &buf[..4] == b"pong" => debug_write(b"ipc A: got pong\n"),
        _ => debug_write(b"ipc A: ping-pong FAILED\n"),
    };

    // 2. 非法句柄
    match ipc_call(99, b"x", &mut buf, 0) {
        Err(2) => debug_write(b"ipc A: invalid handle ok\n"),
        _ => debug_write(b"ipc A: invalid handle FAILED\n"),
    };

    // 3. 非法长度（发送长度 > 消息上限）
    let big = [0u8; 512];
    match ipc_call(1, &big, &mut buf, 0) {
        Err(5) => debug_write(b"ipc A: invalid length ok\n"),
        _ => debug_write(b"ipc A: invalid length FAILED\n"),
    };

    // 4. 超时（端点 3 没有接收者）
    match ipc_call(3, b"wait", &mut buf, 2) {
        Err(6) => debug_write(b"ipc A: timeout ok\n"),
        _ => debug_write(b"ipc A: timeout FAILED\n"),
    };

    // 5. 对端退出（端点 2：B 收到消息后直接退出，不回复）
    match ipc_call(2, b"x", &mut buf, 1000) {
        Err(7) => debug_write(b"ipc A: peer closed ok\n"),
        _ => debug_write(b"ipc A: peer closed FAILED\n"),
    };

    // 6. 句柄复制与关闭
    match handle_duplicate(1, 0) {
        Ok(nh) => match handle_close(nh) {
            Ok(()) => debug_write(b"ipc A: handle dup/close ok\n"),
            Err(_) => debug_write(b"ipc A: handle close FAILED\n"),
        },
        Err(_) => debug_write(b"ipc A: handle dup FAILED\n"),
    };

    debug_write(b"ipc A: exit\n");
    task_exit(0);
}
