//! arm64 页表（4 KiB 页、4 级页表、48 位 VA）与 MMU 启用（G1）。
//!
//! 恒等映射：
//! - 128 MiB RAM（0x4000_0000 起）：4 KiB 页，按段设置权限（.text 只读可执行、
//!   .rodata 只读、其余可读写不可执行）；
//! - GIC（0x0800_0000，2 MiB 块）与 PL011 UART（0x0900_0000，2 MiB 块）：Device-nGnRnE。
//!
//! 页表页从 `mm::alloc_page` 拿（恒等映射下物理地址 = 虚拟地址）。
//! 还没有用户地址空间（G2 再做）。

use core::arch::asm;
use core::ptr::addr_of;

use crate::console;
use crate::mm::{self, RAM_BASE, RAM_SIZE};
use plainmm::frame::PAGE_SIZE;

/// bits[1:0] = 0b11：L0–L2 是“表描述符”，L3 是“页描述符”。
const DESC_TABLE_OR_PAGE: u64 = 3;
/// bits[1:0] = 0b01：L1–L2 的块描述符（这里用 2 MiB 块）。
const DESC_BLOCK: u64 = 1;

/// Access Flag：不置 AF 会触发访问标志异常。
const AF: u64 = 1 << 10;
/// 内部共享（Inner Shareable）。
const SH_INNER: u64 = 3 << 8;
/// MAIR AttrIndx 0 = Device-nGnRnE。
const ATTR_DEVICE: u64 = 0 << 2;
/// MAIR AttrIndx 1 = Normal memory, write-back。
const ATTR_NORMAL: u64 = 1 << 2;

/// EL1 可读写（EL0 无权限）。
const AP_RW_EL1: u64 = 0 << 6;
/// EL1 只读（EL0 无权限）。
const AP_RO_EL1: u64 = 2 << 6;

/// 特权态不可执行（EL1 的 XN）。
const PXN: u64 = 1 << 53;
/// 用户态不可执行（EL0 的 XN）。
const UXN: u64 = 1 << 54;

/// 普通数据页：可读写、不可执行。
const PAGE_RW: u64 = AF | SH_INNER | ATTR_NORMAL | AP_RW_EL1 | PXN | UXN;
/// 只读数据页：只读、不可执行。
const PAGE_RO: u64 = AF | SH_INNER | ATTR_NORMAL | AP_RO_EL1 | PXN | UXN;
/// 代码页：只读、EL1 可执行（PXN = 0），EL0 不可执行。
const PAGE_RX: u64 = AF | SH_INNER | ATTR_NORMAL | AP_RO_EL1 | UXN;
/// 设备块：Device-nGnRnE、可读写、不可执行。
const BLOCK_DEVICE: u64 = AF | SH_INNER | ATTR_DEVICE | AP_RW_EL1 | PXN | UXN;

extern "C" {
    static __text_start: u8;
    static __text_end: u8;
    static __rodata_start: u8;
    static __rodata_end: u8;
    static __data_start: u8;
    static __data_end: u8;
    static __bss_start: u8;
    static __bss_end: u8;
}

/// 分配一个清零的页表页，返回它的物理地址（恒等映射下也是虚拟地址）。
fn alloc_zeroed_page() -> usize {
    let pfn = mm::alloc_page().expect("页表构建失败：物理页帧耗尽");
    let pa = pfn << 12;
    // SAFETY: pfn 来自页帧分配器，是 RAM 内一个 4 KiB 对齐且未使用的页。
    unsafe {
        core::ptr::write_bytes(pa as *mut u8, 0, PAGE_SIZE);
    }
    pa
}

#[inline]
fn read_entry(table: usize, index: usize) -> u64 {
    // SAFETY: table 是有效的页表页，index < 512。
    unsafe { core::ptr::read_volatile((table as *const u64).add(index)) }
}

#[inline]
fn write_entry(table: usize, index: usize, value: u64) {
    // SAFETY: table 是有效的页表页，index < 512。
    unsafe { core::ptr::write_volatile((table as *mut u64).add(index), value) }
}

/// 根据页地址选择权限：.text 可执行，.rodata 只读，其余可读写不可执行。
fn page_flags(pa: usize) -> u64 {
    let text_start = addr_of!(__text_start) as usize;
    let text_end = addr_of!(__text_end) as usize;
    let ro_start = addr_of!(__rodata_start) as usize;
    let ro_end = addr_of!(__rodata_end) as usize;

    if pa >= text_start && pa < text_end {
        PAGE_RX
    } else if pa >= ro_start && pa < ro_end {
        PAGE_RO
    } else {
        PAGE_RW
    }
}

/// 建立内核页表（恒等映射），然后写系统寄存器启用 MMU。
pub fn enable() {
    // 1. 分配各级页表页（全部清零）
    let l0 = alloc_zeroed_page();
    let l1 = alloc_zeroed_page();
    let l2_dev = alloc_zeroed_page();
    let l2_ram = alloc_zeroed_page();

    // 2. 连接页表：L0[0] → L1；L1[0] → 设备 L2，L1[1] → RAM L2
    write_entry(l0, 0, (l1 as u64) | DESC_TABLE_OR_PAGE);
    write_entry(l1, 0, (l2_dev as u64) | DESC_TABLE_OR_PAGE);
    write_entry(l1, 1, (l2_ram as u64) | DESC_TABLE_OR_PAGE);

    // 3. 设备：GIC 0x0800_0000 和 UART 0x0900_0000 各用 1 个 2 MiB 块
    //    （L1[0] 覆盖 0x0000_0000–0x3FFF_FFFF；2 MiB 块号 = 地址 >> 21）
    write_entry(l2_dev, 0x0800_0000 >> 21, 0x0800_0000u64 | BLOCK_DEVICE | DESC_BLOCK);
    write_entry(l2_dev, 0x0900_0000 >> 21, 0x0900_0000u64 | BLOCK_DEVICE | DESC_BLOCK);

    // 4. RAM：每 2 MiB 一个 L3 页表，每页按段设置权限
    let ram_pages = RAM_SIZE / PAGE_SIZE; // 32768
    for chunk in 0..(ram_pages / 512) {
        let l3 = alloc_zeroed_page();
        write_entry(l2_ram, chunk, (l3 as u64) | DESC_TABLE_OR_PAGE);
        for j in 0..512 {
            let pa = RAM_BASE + chunk * (2 * 1024 * 1024) + j * PAGE_SIZE;
            let desc = (pa as u64) | page_flags(pa) | DESC_TABLE_OR_PAGE;
            write_entry(l3, j, desc);
        }
    }

    // 5. 配置内存属性与地址翻译参数
    //    MAIR_EL1：Attr0 = 0x00（Device-nGnRnE），Attr1 = 0xFF（Normal WB）
    let mair: u64 = 0x0000_0000_0000_FF00;
    //    TCR_EL1：4 KiB 粒度、48 位 VA（T0SZ=16）、40 位 PA、TTBR1 暂不启用（EPD1=1）
    //    TG0[15:14]=00 表示 4 KiB 粒度（不写即为 0，这里显式写出 0 值便于对照手册）；
    //    TTBR1/T1SZ 等字段只是占位（EPD1=1，不会走 TTBR1 的页表遍历）。
    let tcr: u64 = 16
        | (1 << 8)   // IRGN0 = WB WA
        | (1 << 10)  // ORGN0 = WB WA
        | (3 << 12)  // SH0 = Inner Shareable
        | (0 << 14)  // TG0 = 4 KiB
        | (16 << 16) // T1SZ = 16
        | (1 << 23)  // EPD1 = 1（不用 TTBR1）
        | (1 << 24)  // IRGN1
        | (1 << 26)  // ORGN1
        | (3 << 28)  // SH1
        | (2 << 30)  // TG1 = 4 KiB
        | (2 << 32); // IPS = 40-bit

    // SAFETY: 页表已建好；接下来的系统寄存器写入只改变 MMU 状态，
    // 当前执行地址和栈都在恒等映射里。
    unsafe {
        asm!("msr mair_el1, {0}", in(reg) mair, options(nostack, nomem));
        asm!("msr tcr_el1, {0}", in(reg) tcr, options(nostack, nomem));
        asm!("msr ttbr0_el1, {0}", in(reg) l0 as u64, options(nostack, nomem));
        asm!("msr ttbr1_el1, {0}", in(reg) l0 as u64, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
        asm!("tlbi vmalle1", options(nostack, nomem));
        asm!("dsb ish", options(nostack, nomem));
        asm!("isb", options(nostack, nomem));

        // SCTLR_EL1：M（MMU）、C（数据缓存）、I（指令缓存）
        let mut sctlr: u64;
        asm!("mrs {0}, sctlr_el1", out(reg) sctlr, options(nostack, nomem));
        sctlr |= 1 | (1 << 2) | (1 << 12);
        asm!("msr sctlr_el1, {0}", in(reg) sctlr, options(nostack, nomem));
        asm!("isb", options(nostack, nomem));
    }

    // 读回确认 MMU 真的开了（M 位）
    let sctlr_after: u64;
    // SAFETY: 只读系统寄存器。
    unsafe { asm!("mrs {0}, sctlr_el1", out(reg) sctlr_after, options(nostack, nomem)) };
    console::write_bytes(b"  sctlr_el1.M = ");
    console::write_u64(sctlr_after & 1);
    console::write_bytes(b"\n");
}

/// 受控缺页测试：读取未映射的地址 0，确认 MMU 生效、异常能被捕获并恢复。
pub fn page_fault_test() {
    use core::sync::atomic::Ordering;

    crate::trap::PAGE_FAULT_CAUGHT.store(false, Ordering::SeqCst);

    // SAFETY: 故意读取未映射地址 0 触发数据异常；trap 处理器会把 ELR 改成标签 2 的地址，
    // 从而跳过这条故障指令继续执行。这是受控测试，只在 G1 自检里使用。
    unsafe {
        core::arch::asm!(
            "adr x1, 2f",
            "adr x2, {recovery}",
            "str x1, [x2]",
            "mov x0, #0",
            "ldr x0, [x0]",
            "2:",
            recovery = sym crate::trap::PAGE_FAULT_RECOVERY,
            out("x0") _,
            out("x1") _,
            out("x2") _,
            options(nostack),
        );
    }

    if crate::trap::PAGE_FAULT_CAUGHT.load(Ordering::SeqCst) {
        console::write_line("page fault test: ok");
    } else {
        console::write_line("page fault test: FAILED (没有触发缺页)");
        crate::console::exit_failure(1);
    }
}

/// W^X 自检：向只读的 .text 写一个字节，应触发权限异常并被捕获。
pub fn write_protect_test() {
    use core::sync::atomic::Ordering;

    crate::trap::PAGE_FAULT_CAUGHT.store(false, Ordering::SeqCst);

    let text = addr_of!(__text_start) as usize;

    // SAFETY: 故意向只读的 .text 写入触发数据异常；trap 处理器把 ELR 改成标签 2 的地址。
    unsafe {
        core::arch::asm!(
            "adr x1, 2f",
            "adr x2, {recovery}",
            "str x1, [x2]",
            "mov x0, #0",
            "str x0, [x3]",
            "2:",
            recovery = sym crate::trap::PAGE_FAULT_RECOVERY,
            in("x3") text,
            out("x0") _,
            out("x1") _,
            out("x2") _,
            options(nostack),
        );
    }

    if crate::trap::PAGE_FAULT_CAUGHT.load(Ordering::SeqCst) {
        console::write_line("wx: text write blocked");
    } else {
        console::write_line("wx: FAILED (.text is writable!)");
        crate::console::exit_failure(1);
    }
}

/// 读一个页表项（调试用，暂时未使用，保留给 G2）。
#[allow(dead_code)]
pub fn debug_entry(table: usize, index: usize) -> u64 {
    read_entry(table, index)
}
