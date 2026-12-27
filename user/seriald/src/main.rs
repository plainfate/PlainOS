//! G4：用户态串口服务 seriald。
//!
//! 独占 UART 设备页（映射在 USER_DEVICE_BASE），通过 IPC 给其他任务提供串口读写；
//! UART 中断由内核经 irq_wait/irq_ack 转发。
//!
//! 协议（发给句柄 1）：
//!   [1, bytes...] → 写到串口，回复 "OK"
//!   [2]           → 等一次 UART 中断，读 1 个字符，回复该字符
//!   [3]           → 回复 "BYE" 后退出

#![no_std]
#![no_main]

use core::ptr::{read_volatile, write_volatile};
use libuser::*;

/// 用户地址空间里的 UART 设备页（与内核 pagetable::USER_DEVICE_BASE 一致）。
const UART: usize = 0x0000_0080_2000_0000;

const DR: usize = 0x00;
const FR: usize = 0x18;
const LCRH: usize = 0x2c;
const CR: usize = 0x30;
const IMSC: usize = 0x38;
const ICR: usize = 0x44;

fn uart_init() {
    // SAFETY: UART 设备页由内核映射给本任务（Device 内存）。
    unsafe {
        write_volatile((UART + CR) as *mut u32, 0);
        write_volatile((UART + LCRH) as *mut u32, 0x70); // 8N1 + FIFO
        write_volatile((UART + CR) as *mut u32, 0x301); // UARTEN | TXE | RXE
        write_volatile((UART + IMSC) as *mut u32, 0x50); // RXIM | RTIM（接收超时中断，单字节也能触发）
        write_volatile((UART + ICR) as *mut u32, 0x10); // 清 RXIC
    }
}

fn uart_put(byte: u8) {
    // SAFETY: 同上；轮询 FR.TXFF 有界等待。
    unsafe {
        let mut spins = 0u32;
        while (read_volatile((UART + FR) as *const u32) & (1 << 5)) != 0 {
            spins += 1;
            if spins > 1_000_000 {
                break;
            }
        }
        write_volatile((UART + DR) as *mut u32, byte as u32);
    }
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    uart_init();
    debug_write(b"seriald: up\n");

    let mut buf = [0u8; 256];
    loop {
        let n = match ipc_receive(1, &mut buf, 0) {
            Ok(n) => n,
            Err(_) => task_exit(1),
        };
        if n == 0 {
            continue;
        }
        match buf[0] {
            1 => {
                for &b in &buf[1..n] {
                    uart_put(b);
                }
                let _ = ipc_reply(0, b"OK");
            }
            2 => {
                irq_wait(33);
                // SAFETY: UART 设备页；先看 FR.RXFE（bit 4 = 1 表示接收 FIFO 空），有数据才读 DR。
                let c = unsafe {
                    let fr = read_volatile((UART + FR) as *const u32);
                    if (fr & (1 << 4)) != 0 {
                        write_volatile((UART + ICR) as *mut u32, 0x10);
                        irq_ack(33);
                        let _ = ipc_reply(0, &[0xff]);
                        continue;
                    }
                    let c = read_volatile((UART + DR) as *const u32) as u8;
                    write_volatile((UART + ICR) as *mut u32, 0x10);
                    c
                };
                irq_ack(33);
                let _ = ipc_reply(0, &[c]);
            }
            3 => {
                let _ = ipc_reply(0, b"BYE");
                debug_write(b"seriald: exit\n");
                task_exit(0);
            }
            _ => {
                let _ = ipc_reply(0, b"ERR");
            }
        }
    }
}
