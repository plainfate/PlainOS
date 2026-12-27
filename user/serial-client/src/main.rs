//! G4：串口服务客户端（测试程序）。
//! 通过 IPC 让 seriald 写串口、等一次 UART 中断读字符、然后让服务退出并确认对端消失。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut buf = [0u8; 64];

    // 1. 让 seriald 写一串文字到串口
    match ipc_call(1, b"\x01serial-client: wrote hi\n", &mut buf, 1000) {
        Ok(n) if n == 2 && &buf[..2] == b"OK" => {
            debug_write(b"serial-client: wrote hi\n")
        }
        _ => debug_write(b"serial-client: write FAILED\n"),
    };

    // 2. 等 UART 中断（run-g4.sh 会往 QEMU 标准输入送一个 'Z'）
    match ipc_call(1, &[2], &mut buf, 3000) {
        Ok(n) if n == 1 && buf[0] == b'Z' => {
            debug_write(b"serial-client: got Z from uart irq\n")
        }
        _ => debug_write(b"serial-client: read FAILED\n"),
    };

    // 3. 让 seriald 退出
    match ipc_call(1, &[3], &mut buf, 1000) {
        Ok(_) => debug_write(b"serial-client: asked seriald to exit\n"),
        _ => debug_write(b"serial-client: quit FAILED\n"),
    };

    // 4. 服务已退出：再调用应超时（没有接收者），内核和其他任务不受影响
    match ipc_call(1, &[1, b'x'], &mut buf, 2) {
        Err(6) => debug_write(b"serial-client: seriald gone ok\n"),
        _ => debug_write(b"serial-client: gone FAILED\n"),
    };

    debug_write(b"serial-client: exit\n");
    task_exit(0);
}
