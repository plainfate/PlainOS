//! plainkernel 用户态运行时库 libuser（G2 最小版）。
//!
//! 提供系统调用封装（arm64：x8 调用号，x0–x5 参数，x0 返回，x1 错误码）、
//! 程序入口 `_start` 和 panic 处理。

#![no_std]

use core::arch::asm;

/// 系统调用：返回 (x0, x1)。
#[inline]
fn syscall(num: usize, a0: usize, a1: usize) -> (usize, usize) {
    let ret: usize;
    let err: usize;
    // SAFETY: 内核保存/恢复所有寄存器；svc #0 进入内核。
    unsafe {
        asm!(
            "svc #0",
            in("x8") num,
            inlateout("x0") a0 => ret,
            inlateout("x1") a1 => err,
            options(nostack),
        );
    }
    (ret, err)
}

/// 调试输出：把 bytes 写给内核的调试控制台。返回写入字节数。
pub fn debug_write(bytes: &[u8]) -> usize {
    let (ret, err) = syscall(0, bytes.as_ptr() as usize, bytes.len());
    if err != 0 {
        usize::MAX
    } else {
        ret
    }
}

/// 主动让出 CPU。
pub fn task_yield() {
    let _ = syscall(2, 0, 0);
}

/// 结束当前任务。
pub fn task_exit(code: usize) -> ! {
    loop {
        let _ = syscall(1, code, 0);
    }
}

extern "C" {
    /// 用户程序自己的 main（由各用户程序提供）。
    fn main() -> !;
}

/// 用户程序入口：内核把 ELR 设到这里。
#[no_mangle]
#[link_section = ".text.entry"]
pub extern "C" fn _start() -> ! {
    // SAFETY: 内核已设置好用户栈（SP_EL0）并映射了代码/数据页。
    unsafe { main() }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    let _ = debug_write(b"user panic\n");
    task_exit(1);
}
