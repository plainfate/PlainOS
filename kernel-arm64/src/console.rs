//! G0 的串口输出：QEMU arm64 virt 的 PL011 UART（地址 0x0900_0000）。
//! G0 只用于内核启动日志；正式串口服务在用户态（G4）。

/// QEMU virt 平台的 PL011 UART 基址。
pub const UART0_BASE: usize = 0x0900_0000;

/// 数据寄存器（写入一个字节）。
const UART_DR: usize = 0x00;
/// 标志寄存器：TXFF = bit 5（发送 FIFO 满）。
const UART_FR: usize = 0x18;
const UART_FR_TXFF: u32 = 1 << 5;
/// 标志寄存器：RXFE = bit 4（接收 FIFO 空）。
const UART_FR_RXFE: u32 = 1 << 4;

/// G22：从串口读一个字节（非阻塞）。没有数据返回 None。
pub fn read_byte() -> Option<u8> {
    // SAFETY: UART0_BASE 是 QEMU virt 的固定串口地址，读 MMIO 是合法的。
    unsafe {
        let fr = core::ptr::read_volatile((UART0_BASE + UART_FR) as *const u32);
        if fr & UART_FR_RXFE != 0 {
            None
        } else {
            Some((core::ptr::read_volatile((UART0_BASE + UART_DR) as *const u32) & 0xff) as u8)
        }
    }
}

/// 向 PL011 发送一个字节。
///
/// # Safety
/// 仅在内核已在 QEMU virt 平台运行、串口 MMIO 地址固定为 UART0_BASE 时安全。
#[inline]
unsafe fn uart_put_byte(byte: u8) {
    // 轮询 FR.TXFF：有界等待，避免串口故障时死锁
    let fr = (UART0_BASE + UART_FR) as *const u32;
    let mut spins = 0u32;
    while (core::ptr::read_volatile(fr) & UART_FR_TXFF) != 0 {
        spins += 1;
        if spins > 1_000_000 {
            break;
        }
    }
    core::ptr::write_volatile((UART0_BASE + UART_DR) as *mut u32, byte as u32);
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

/// 通过 ARM 半主机调用（semihosting）让 QEMU 以退出码 0 结束。
///
/// 需要 QEMU 参数 `-semihosting-config enable=on,target=native`。
/// QEMU 的 AArch64 约定：x0 = 调用号（SYS_EXIT 0x18），x1 指向参数块 [reason, exit_status]。
pub fn exit_success() -> ! {
    semihost_exit(0)
}

/// 通过 ARM 半主机调用（semihosting）让 QEMU 以指定退出码结束（非 0 表示失败）。
pub fn exit_failure(code: u64) -> ! {
    semihost_exit(code)
}

/// SYS_EXIT (0x18) 的 AArch64 入口：x1 指向参数块
/// `[ADP_Stopped_ApplicationExit (0x20026), exit_status]`。
fn semihost_exit(code: u64) -> ! {
    let block: [u64; 2] = [0x20026, code];
    // SAFETY: QEMU 已启用 semihosting；block 在本次调用期间有效；hlt #0xf000 是 AArch64 半主机入口。
    unsafe {
        core::arch::asm!(
            "hlt #0xf000",
            in("x0") 0x18usize,
            in("x1") block.as_ptr() as usize,
            options(nostack),
        );
    }
    loop {
        core::hint::spin_loop();
    }
}
