//! 异常/中断入口与处理（M1）。
//!
//! 安装 stvec 指向 `trap_entry`。入口保存全部通用寄存器，调用 Rust 处理器，
//! 处理完再恢复寄存器并 sret 返回。
//!
//! M1 只处理两种受控异常：
//! - 断点（scause = 3）：跳过 ebreak 继续执行；
//! - 加载页错误（scause = 13）：如果正处于受控缺页测试，跳到预设恢复地址。
//! 其他异常一律打印诊断并以失败码退出 QEMU，绝不假装没发生。

use core::arch::global_asm;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::console;

global_asm!(include_str!("trap.S"));

/// 陷阱帧：与 trap.S 里的保存布局严格对应（共 272 字节）。
#[repr(C)]
pub struct TrapFrame {
    /// x0..x31 的寄存器值（regs[0] 未使用，regs[2] 保存陷入前的 sp）。
    pub regs: [u64; 32],
    /// 陷入时的 sepc。
    pub sepc: u64,
    /// 陷入时的 sstatus。
    pub sstatus: u64,
}

extern "C" {
    fn trap_entry();
}

/// 受控缺页测试的恢复地址；0 表示当前没有进行缺页测试。
pub static PAGE_FAULT_RECOVERY: AtomicUsize = AtomicUsize::new(0);
/// 受控缺页测试是否真的触发了页错误。
pub static PAGE_FAULT_CAUGHT: AtomicBool = AtomicBool::new(false);

/// 安装异常向量（Direct 模式）。
pub fn install() {
    let f: unsafe extern "C" fn() = trap_entry;
    let addr = f as usize;
    // SAFETY: trap_entry 在 trap.S 里用 .balign 4 对齐，满足 stvec Direct 模式要求。
    unsafe {
        core::arch::asm!("csrw stvec, {addr}", addr = in(reg) addr, options(nostack));
    }
}

fn fail(scause: u64, sepc: u64, stval: u64) -> ! {
    console::write_bytes(b"  scause=");
    console::write_hex(scause);
    console::write_bytes(b"  sepc=");
    console::write_hex(sepc);
    console::write_bytes(b"  stval=");
    console::write_hex(stval);
    console::write_bytes(b"\n");
    console::exit_qemu_fail();
}

/// Rust 异常处理函数，由 trap.S 调用。
#[no_mangle]
extern "C" fn trap_handler(frame: &mut TrapFrame) {
    let scause: u64;
    let stval: u64;
    // SAFETY: 读取的是只读的 CSR，不会改变系统状态。
    unsafe {
        core::arch::asm!("csrr {}, scause", out(reg) scause, options(nostack));
        core::arch::asm!("csrr {}, stval", out(reg) stval, options(nostack));
    }

    let is_interrupt = (scause >> 63) != 0;
    let code = scause & !(1u64 << 63);

    if is_interrupt {
        console::write_line("trap: unexpected interrupt");
        fail(scause, frame.sepc, stval);
    }

    match code {
        3 => {
            // 断点异常：跳过触发 ebreak 的指令继续执行。
            // RISC-V 压缩扩展下指令可能是 2 字节，普通指令是 4 字节。
            // 低 2 位为 0b11 表示 4 字节指令，否则是 2 字节压缩指令。
            // SAFETY: sepc 指向当前已映射的可执行代码页，读取 2 字节是合法的。
            let instr = unsafe { core::ptr::read_volatile(frame.sepc as *const u16) };
            let len = if (instr & 0b11) == 0b11 { 4 } else { 2 };
            frame.sepc += len;
            console::write_line("trap: breakpoint ok");
        }
        13 => {
            // 加载页错误：只有在受控测试里才恢复，否则按故障处理。
            let recovery = PAGE_FAULT_RECOVERY.load(Ordering::SeqCst);
            if recovery != 0 {
                PAGE_FAULT_RECOVERY.store(0, Ordering::SeqCst);
                PAGE_FAULT_CAUGHT.store(true, Ordering::SeqCst);
                frame.sepc = recovery as u64;
                console::write_line("trap: page fault caught");
            } else {
                console::write_line("trap: unexpected load page fault");
                fail(scause, frame.sepc, stval);
            }
        }
        _ => {
            console::write_line("trap: unexpected exception");
            fail(scause, frame.sepc, stval);
        }
    }
}
