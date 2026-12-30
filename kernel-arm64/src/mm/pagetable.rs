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
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::console;
use crate::mm::{self, RAM_BASE, RAM_SIZE};
use plainmm::frame::PAGE_SIZE;

/// 内核页表根（L0）的物理地址。任务地址空间要复制它的 L0[0]（共享内核映射）。
static KERNEL_L0: AtomicUsize = AtomicUsize::new(0);

/// 读内核页表根（G2 任务地址空间用）。
pub fn kernel_l0() -> usize {
    KERNEL_L0.load(Ordering::Relaxed)
}

/// 用户虚拟地址的起点：512 GiB → L0 索引 1（内核恒等映射占 L0[0]，互不冲突）。
pub const USER_BASE: usize = 0x0000_0080_0000_0000;
/// 用户地址空间大小（1 GiB，留给以后扩展）。
pub const USER_SPACE_SIZE: usize = 0x4000_0000;
/// 用户栈顶（在用户地址空间内，离 USER_BASE 256 MiB 处）。
pub const USER_STACK_TOP: usize = USER_BASE + 0x1000_0000;
/// G4：串口设备页在用户地址空间里的位置（USER_BASE + 512 MiB）。
pub const USER_DEVICE_BASE: usize = USER_BASE + 0x2000_0000;
/// G9：virtio-mmio 设备窗口在用户地址空间里的位置（USER_BASE + 768 MiB，4 页 = 32 个槽）。
pub const USER_VIRTIO_BASE: usize = USER_BASE + 0x3000_0000;
/// G9：virtio-mmio 的物理基址（QEMU virt 的 32 个槽，每个 0x200）。
pub const VIRTIO_MMIO_BASE: usize = 0x0a00_0000;
/// G10：Linux 程序的用户栈顶（0x3f00_0000，在 L1[0] 的私有 l2_dev 表里）。
pub const LINUX_STACK_TOP: usize = 0x3f00_0000;

/// 用户可读写（EL0 可访问）。
const AP_USER_RW: u64 = 1 << 6;
/// 用户只读（EL0 可读）。
const AP_USER_RO: u64 = 3 << 6;

/// 用户代码页：EL0 可执行、只读；EL1 不可执行（PXN=1）。
pub const PAGE_USER_RX: u64 = AF | SH_INNER | ATTR_NORMAL | AP_USER_RO | PXN;
/// 用户数据页：EL0 可读写、不可执行。
pub const PAGE_USER_RW: u64 = AF | SH_INNER | ATTR_NORMAL | AP_USER_RW | PXN | UXN;
/// 用户只读页：EL0 只读、不可执行。
pub const PAGE_USER_RO: u64 = AF | SH_INNER | ATTR_NORMAL | AP_USER_RO | PXN | UXN;
/// 用户设备页（G4）：Device-nGnRnE、EL0 可读写、不可执行。
pub const PAGE_USER_DEVICE: u64 = AF | SH_INNER | ATTR_DEVICE | AP_USER_RW | PXN | UXN;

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
    // G9：virtio-mmio 设备窗口（0x0a00_0000 起 2 MiB 块，覆盖 32 个槽）
    write_entry(l2_dev, 0x0a00_0000 >> 21, 0x0a00_0000u64 | BLOCK_DEVICE | DESC_BLOCK);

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

    // 记下内核页表根：G2 给每个任务新建 L0 时要复制 L0[0]（共享内核恒等映射）
    KERNEL_L0.store(l0, Ordering::Relaxed);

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
            "adrp x2, {recovery}",
            "add x2, x2, :lo12:{recovery}",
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
            "adrp x2, {recovery}",
            "add x2, x2, :lo12:{recovery}",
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

// ---------------------------------------------------------------------------
// G2：每任务独立地址空间
// ---------------------------------------------------------------------------

/// 新建一个任务地址空间：分配新的 L0，并复制内核的 L0[0]（共享内核恒等映射）。
/// 其余项为 0（用户地址从 `USER_BASE` = L0 索引 1 开始）。
pub fn new_user_address_space() -> usize {
    let l0 = alloc_zeroed_page();
    write_entry(l0, 0, read_entry(kernel_l0(), 0));
    l0
}

/// 取（或分配）下一级页表。
fn next_table(table: usize, index: usize) -> usize {
    let e = read_entry(table, index);
    if (e & 3) == DESC_TABLE_OR_PAGE {
        // 已是表描述符：低 48 位里取物理地址（4 KiB 对齐）
        (e & 0x0000_FFFF_FFFF_F000) as usize
    } else {
        let next = alloc_zeroed_page();
        write_entry(table, index, (next as u64) | DESC_TABLE_OR_PAGE);
        next
    }
}

/// 把用户页映射进任务的 L0 地址空间（4 KiB 页）。
///
/// 只允许 `USER_BASE` 起的用户区（L0 索引 ≥ 1）——L0[0] 是共享的内核恒等映射。
pub fn map_user_page(l0: usize, va: usize, pa: usize, flags: u64) {
    let i0 = (va >> 39) & 0x1ff;
    let i1 = (va >> 30) & 0x1ff;
    let i2 = (va >> 21) & 0x1ff;
    let i3 = (va >> 12) & 0x1ff;
    assert!(i0 != 0, "用户地址不能落在内核共享的 L0[0] 区间");

    let l1 = next_table(l0, i0);
    let l2 = next_table(l1, i1);
    let l3 = next_table(l2, i2);
    write_entry(l3, i3, (pa as u64) | flags | DESC_TABLE_OR_PAGE);
}

/// 判断一个用户地址范围是否落在用户区（只做边界检查；是否映射由页表决定）。
pub fn user_range_ok(ptr: usize, len: usize) -> bool {
    ptr >= USER_BASE
        && ptr < USER_BASE + USER_SPACE_SIZE
        && len <= USER_SPACE_SIZE
        && ptr.checked_add(len).is_some_and(|end| end <= USER_BASE + USER_SPACE_SIZE)
}

/// 分配一个清零的用户页（物理页），返回物理地址。
pub fn alloc_user_page() -> usize {
    let pfn = mm::alloc_page().expect("用户页分配失败：物理页帧耗尽");
    let pa = pfn << 12;
    // SAFETY: pfn 来自页帧分配器，是 RAM 内 4 KiB 对齐的空闲页。
    unsafe { core::ptr::write_bytes(pa as *mut u8, 0, PAGE_SIZE) };
    pa
}

/// 取用户虚拟页的末级描述符（没映射返回 None）。
fn leaf_entry(l0: usize, va: usize) -> Option<u64> {
    let i0 = (va >> 39) & 0x1ff;
    if i0 == 0 {
        return None;
    }
    let mut table = l0;
    for shift in [39usize, 30, 21] {
        let e = read_entry(table, (va >> shift) & 0x1ff);
        if (e & 3) != DESC_TABLE_OR_PAGE {
            return None;
        }
        table = (e & 0x0000_FFFF_FFFF_F000) as usize;
    }
    let e = read_entry(table, (va >> 12) & 0x1ff);
    if (e & 3) == DESC_TABLE_OR_PAGE && (e & 1) != 0 {
        Some(e)
    } else {
        None
    }
}

/// 某一个用户虚拟页是否已映射（遍历 L0→L3 看末级是不是有效页描述符）。
pub fn user_page_mapped(l0: usize, va: usize) -> bool {
    leaf_entry(l0, va).is_some()
}

/// 某一个用户虚拟页是否可写（末级 AP[2:1] = 01 → EL0/EL1 可写）。
pub fn user_page_writable(l0: usize, va: usize) -> bool {
    leaf_entry(l0, va).is_some_and(|e| ((e >> 6) & 3) == 1)
}

/// 确认 [ptr, ptr+len) 的每一页都已映射在用户区（G2 审查后加的校验，
/// 防止未映射的用户指针让内核触发数据异常而死机）。
pub fn user_range_mapped(l0: usize, ptr: usize, len: usize) -> bool {
    if !user_range_ok(ptr, len) {
        return false;
    }
    if len == 0 {
        return true;
    }
    let end = ptr + len;
    let mut va = ptr & !0xfff;
    while va < end {
        if !user_page_mapped(l0, va) {
            return false;
        }
        va += PAGE_SIZE;
    }
    true
}

/// 确认 [ptr, ptr+len) 每一页都已映射并且可写（G3 审查：防止向只读页写导致内核数据异常）。
pub fn user_range_writable(l0: usize, ptr: usize, len: usize) -> bool {
    if !user_range_ok(ptr, len) {
        return false;
    }
    if len == 0 {
        return true;
    }
    let end = ptr + len;
    let mut va = ptr & !0xfff;
    while va < end {
        if !user_page_writable(l0, va) {
            return false;
        }
        va += PAGE_SIZE;
    }
    true
}

/// G9：把用户虚拟地址翻译成物理地址（取末级页描述符的 PA + 页内偏移）。
pub fn user_phys(l0: usize, va: usize) -> Option<usize> {
    leaf_entry(l0, va).map(|e| ((e & 0x0000_FFFF_FFFF_F000) as usize) | (va & 0xfff))
}

// ---------------------------------------------------------------------------
// G10：Linux 兼容层的低地址地址空间
// ---------------------------------------------------------------------------

/// 新建一个 Linux 任务的地址空间：L0[0] → 私有的 L1 → 私有的 l2_dev 副本
/// （复制内核的设备块映射，其余项空着给 Linux 程序用低地址），L1[1] 共享内核的 RAM 恒等映射。
pub fn new_linux_address_space() -> usize {
    let l0 = alloc_zeroed_page();
    let l1 = alloc_zeroed_page();
    let l2_dev = alloc_zeroed_page();

    // 内核 L1 的表项（L0[0] → L1）
    let k_l0 = kernel_l0();
    let k_l1 = (read_entry(k_l0, 0) & 0x0000_FFFF_FFFF_F000) as usize;
    let k_l2_dev = (read_entry(k_l1, 0) & 0x0000_FFFF_FFFF_F000) as usize;

    // 复制内核 l2_dev 的设备块（GIC/UART/virtio），其余项保持 0
    for i in 0..512 {
        write_entry(l2_dev, i, read_entry(k_l2_dev, i));
    }
    write_entry(l1, 0, (l2_dev as u64) | DESC_TABLE_OR_PAGE);
    write_entry(l1, 1, read_entry(k_l1, 1));
    write_entry(l0, 0, (l1 as u64) | DESC_TABLE_OR_PAGE);
    l0
}

/// G11：fork 用 —— 深拷贝一个 Linux 地址空间（用户页逐页复制；设备块共享内核原映射）。
/// 内存不足时返回 None（不 panic）。
pub fn clone_linux_address_space(src_l0: usize) -> Option<usize> {
    if mm::free_pages() < 16 {
        return None;
    }
    let l0 = alloc_zeroed_page();
    let l1 = alloc_zeroed_page();
    let l2_dev = alloc_zeroed_page();

    let src_l1 = (read_entry(src_l0, 0) & 0x0000_FFFF_FFFF_F000) as usize;
    let src_l2 = (read_entry(src_l1, 0) & 0x0000_FFFF_FFFF_F000) as usize;
    for i in 0..512 {
        let e = read_entry(src_l2, i);
        if e == 0 {
            continue;
        }
        if (e & 3) == DESC_BLOCK {
            // 设备块：共享内核设备映射（EL0 不可访问）
            write_entry(l2_dev, i, e);
            continue;
        }
        if (e & 3) != DESC_TABLE_OR_PAGE {
            continue;
        }
        // L3 表：深拷贝每个有效页
        let src_l3 = (e & 0x0000_FFFF_FFFF_F000) as usize;
        let dst_l3 = alloc_zeroed_page();
        write_entry(l2_dev, i, (dst_l3 as u64) | DESC_TABLE_OR_PAGE);
        for j in 0..512 {
            let pe = read_entry(src_l3, j);
            if (pe & 3) != DESC_TABLE_OR_PAGE {
                continue;
            }
            let src_pa = (pe & 0x0000_FFFF_FFFF_F000) as usize;
            let dst_pa = alloc_user_page();
            // SAFETY: src_pa 是已映射的用户页；dst_pa 是新分配的 4 KiB 页。
            unsafe {
                core::ptr::copy_nonoverlapping(src_pa as *const u8, dst_pa as *mut u8, PAGE_SIZE);
            }
            write_entry(dst_l3, j, (dst_pa as u64) | (pe & 0xfff));
        }
    }
    write_entry(l1, 0, (l2_dev as u64) | DESC_TABLE_OR_PAGE);
    write_entry(l1, 1, read_entry(src_l1, 1));
    write_entry(l0, 0, (l1 as u64) | DESC_TABLE_OR_PAGE);
    Some(l0)
}

/// 把 Linux 用户页映射进低地址区（L0[0] → 私有 L1 → 私有 l2_dev 副本，4 KiB 页）。
pub fn map_linux_page(l0: usize, va: usize, pa: usize, flags: u64) {
    let i0 = (va >> 39) & 0x1ff;
    let i1 = (va >> 30) & 0x1ff;
    let i2 = (va >> 21) & 0x1ff;
    let i3 = (va >> 12) & 0x1ff;
    assert!(i0 == 0 && i1 == 0, "Linux 低地址映射只支持 0..1GiB");

    let l1 = (read_entry(l0, 0) & 0x0000_FFFF_FFFF_F000) as usize;
    let l2 = next_table(l1, 0);
    // 安全：l2 里如果已经是块描述符（内核设备块，如 GIC/UART/virtio），不能覆盖它。
    let existing = read_entry(l2, i2);
    assert!(
        (existing & 3) == 0 || (existing & 3) == DESC_TABLE_OR_PAGE,
        "Linux 映射不能覆盖内核设备块"
    );
    let l3 = next_table(l2, i2);
    write_entry(l3, i3, (pa as u64) | flags | DESC_TABLE_OR_PAGE);
}

/// 不看 L0 索引、直接走页表取末级描述符（Linux 任务低地址用）。
fn leaf_entry_any(l0: usize, va: usize) -> Option<u64> {
    let mut table = l0;
    for shift in [39usize, 30, 21] {
        let e = read_entry(table, (va >> shift) & 0x1ff);
        if (e & 3) != DESC_TABLE_OR_PAGE {
            return None;
        }
        table = (e & 0x0000_FFFF_FFFF_F000) as usize;
    }
    let e = read_entry(table, (va >> 12) & 0x1ff);
    if (e & 3) == DESC_TABLE_OR_PAGE && (e & 1) != 0 {
        Some(e)
    } else {
        None
    }
}

/// Linux 用户页是否可被 EL0 访问（AP[1] = 1）。
pub fn linux_user_page_ok(l0: usize, va: usize) -> bool {
    leaf_entry_any(l0, va).is_some_and(|e| ((e >> 6) & 1) == 1)
}

/// G10：Linux 任务（低地址）的用户虚拟地址 → 物理地址。
pub fn linux_user_phys(l0: usize, va: usize) -> Option<usize> {
    leaf_entry_any(l0, va).map(|e| ((e & 0x0000_FFFF_FFFF_F000) as usize) | (va & 0xfff))
}

/// Linux 用户地址范围是否全部已映射且 EL0 可访问。
pub fn linux_range_ok(l0: usize, ptr: usize, len: usize) -> bool {
    if len == 0 {
        return true;
    }
    let end = match ptr.checked_add(len) {
        Some(e) => e,
        None => return false,
    };
    let mut va = ptr & !0xfff;
    while va < end {
        if !linux_user_page_ok(l0, va) {
            return false;
        }
        va += PAGE_SIZE;
    }
    true
}

/// Linux 用户页是否可写（AP[2:1] = 01 → EL0/EL1 可写）。
pub fn linux_user_page_writable(l0: usize, va: usize) -> bool {
    leaf_entry_any(l0, va).is_some_and(|e| ((e >> 6) & 3) == 1)
}

/// Linux 用户地址范围是否全部已映射且可写。
pub fn linux_range_writable(l0: usize, ptr: usize, len: usize) -> bool {
    if len == 0 {
        return true;
    }
    let end = match ptr.checked_add(len) {
        Some(e) => e,
        None => return false,
    };
    let mut va = ptr & !0xfff;
    while va < end {
        if !linux_user_page_writable(l0, va) {
            return false;
        }
        va += PAGE_SIZE;
    }
    true
}

/// 给 Linux 任务建一个页表里的页（用于 brk/mmap）：返回映射用的物理页地址。
pub fn linux_map_new_page(l0: usize, va: usize, flags: u64) -> usize {
    let pa = alloc_user_page();
    map_linux_page(l0, va, pa, flags);
    pa
}
