/* QEMU virt 平台的 UART16550 串口地址。M0 只用来输出启动日志。 */
pub const UART0_BASE: usize = 0x1000_0000;

/* QEMU virt 的测试结束设备（syscon-poweroff 兼容），写入 0x5555 让 QEMU 正常退出。 */
pub const SYSCON_BASE: usize = 0x0010_0000;
pub const SYSCON_FINISHER_PASS: u32 = 0x5555;
pub const SYSCON_FINISHER_FAIL: u32 = 0x3333;

/// 向 UART16550 发送一个字节。
///
/// # Safety
/// 仅在内核已在 QEMU virt 平台运行、串口 MMIO 地址固定为 UART0_BASE 时安全。
#[inline]
unsafe fn uart_put_byte(byte: u8) {
    // 轮询 UART 的 LSR 寄存器（偏移 5）的 THRE 位（bit 5），有界等待避免串口故障时死锁
    let lsr = (UART0_BASE + 5) as *const u8;
    let mut spins = 0u32;
    while (core::ptr::read_volatile(lsr) & 0x20) == 0 {
        spins += 1;
        if spins > 100_000 {
            break;
        }
    }
    core::ptr::write_volatile(UART0_BASE as *mut u8, byte);
}

/// 输出一段字节到串口。
pub fn write_bytes(bytes: &[u8]) {
    for &b in bytes {
        // SAFETY: UART0_BASE 是 QEMU virt 的固定串口地址，字节写是合法的 MMIO 操作。
        unsafe { uart_put_byte(b) };
    }
}

/// 输出字符串并换行。
pub fn write_line(s: &str) {
    write_bytes(s.as_bytes());
    write_bytes(b"\n");
}

/// 把格式化参数输出到串口（供 panic 等场景使用）。
pub fn write_fmt(args: core::fmt::Arguments) {
    use core::fmt::Write;
    let _ = ConsoleWriter.write_fmt(args);
}

struct ConsoleWriter;

impl core::fmt::Write for ConsoleWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        write_bytes(s.as_bytes());
        Ok(())
    }
}

/// 以十进制输出一个无符号 64 位整数。
pub fn write_u64(mut value: u64) {
    if value == 0 {
        write_bytes(b"0");
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    while value > 0 {
        i -= 1;
        buf[i] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    write_bytes(&buf[i..]);
}

/// 以十六进制输出一个 64 位整数（带 0x 前缀，至少 1 位）。
pub fn write_hex(value: u64) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    write_bytes(b"0x");
    let mut started = false;
    for shift in (0..16).rev() {
        let digit = ((value >> (shift * 4)) & 0xf) as usize;
        if digit != 0 || started || shift == 0 {
            started = true;
            write_bytes(&[HEX[digit]]);
        }
    }
}

/// 通知 QEMU 测试失败并退出模拟器。
pub fn exit_qemu_fail() -> ! {
    // SAFETY: QEMU virt 的 syscon 测试设备固定映射在 0x100000，写 0x3333 表示失败。
    unsafe {
        core::ptr::write_volatile(SYSCON_BASE as *mut u32, SYSCON_FINISHER_FAIL);
    }
    loop {
        core::hint::spin_loop();
    }
}

/// 通知 QEMU 测试结束并退出模拟器。
pub fn exit_qemu() -> ! {
    // SAFETY: QEMU virt 的 syscon 测试设备固定映射在 0x100000，写 0x5555 会结束模拟。
    unsafe {
        core::ptr::write_volatile(SYSCON_BASE as *mut u32, SYSCON_FINISHER_PASS);
    }
    loop {
        core::hint::spin_loop();
    }
}
