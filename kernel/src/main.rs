//! plainkernel 的最小可启动内核（M1：内存与异常基础）。
//!
//! M1 在 M0 的基础上增加：
//! - 物理页帧分配器初始化与自检；
//! - Sv39 页表：恒等映射 RAM 与 MMIO，启用分页；
//! - 异常向量：受控断点与受控缺页测试。
//! 还没有多任务、用户态、IPC 等微内核功能。

#![no_std]
#![no_main]

mod console;
mod mm;
mod trap;

use core::arch::global_asm;

// 启动入口：OpenSBI 跳到 _start（链接脚本把它放在 0x80200000）。
// 准备启动栈、清零 .bss，然后进入 Rust 的 kernel_main。
global_asm!(
    r#"
    .section .text.entry
    .globl _start
_start:
    // 设置内核启动栈，栈向下增长，按 16 字节对齐
    la sp, BOOT_STACK_TOP

    // 清零 .bss（全局变量、页帧分配器位图、启动栈都依赖它）
    la t0, __bss_start
    la t1, __bss_end
1:
    bgeu t0, t1, 2f
    sd zero, 0(t0)
    addi t0, t0, 8
    j 1b
2:

    call kernel_main
    // kernel_main 不会返回；如果返回了就在这里停住
3:
    j 3b

    .section .bss
    .align 4
BOOT_STACK:
    .space 4096 * 16
BOOT_STACK_TOP:
    "#
);

/// 内核主函数。
#[no_mangle]
extern "C" fn kernel_main() -> ! {
    console::write_line("hello world");

    // 1. 页帧分配器：初始化 + 自检
    mm::init();
    mm::selftest();

    // 2. 异常向量
    trap::install();
    console::write_line("trap vector: installed");

    // 3. Sv39 页表：恒等映射后启用分页
    mm::pagetable::enable();
    console::write_line("paging: enabled (Sv39)");

    // 4. 受控断点：应被异常向量捕获并返回
    // SAFETY: ebreak 触发断点异常，由 trap_handler 把 sepc 加 4 后返回。
    unsafe {
        core::arch::asm!("ebreak", options(nostack));
    }

    // 5. 受控缺页：读取未映射地址应被捕获并跳到恢复地址
    mm::pagetable::page_fault_test();

    console::write_line("m1 ok");
    console::exit_qemu();
}

/// 发生 panic 时输出原因并让 QEMU 以失败码退出，避免带着损坏状态继续运行。
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    console::write_fmt(format_args!("kernel panic: {}\n", info.message()));
    if let Some(location) = info.location() {
        console::write_bytes(b"  at ");
        console::write_bytes(location.file().as_bytes());
        console::write_bytes(b" line ");
        console::write_u64(location.line() as u64);
        console::write_bytes(b" column ");
        console::write_u64(location.column() as u64);
        console::write_bytes(b"\n");
    }
    console::exit_qemu_fail();
}
