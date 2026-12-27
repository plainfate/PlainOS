//! Sv39 页表：把内核 RAM 与必要的 MMIO 区域做恒等映射，然后启用分页。
//!
//! M1 的简化：整个 128 MiB RAM 都按 4 KiB 页恒等映射，权限统一为内核可读写执行。
//! 后续阶段会按区域细分权限（例如 .rodata 只读、用户页加 U 位等）。

use crate::console;
use crate::mm::{self, RAM_BASE, RAM_SIZE};
use plainmm::paging::*;

/// 一个 Sv39 页表页：512 个 64 位页表项，4 KiB 对齐。
#[repr(C, align(4096))]
pub struct PageTable {
    entries: [u64; 512],
}

/// 分配一个清零的页表页，返回可写引用。
///
/// 因为当前是恒等映射（物理地址 = 虚拟地址），直接用物理地址当指针。
fn alloc_zeroed_table() -> &'static mut PageTable {
    let pfn = mm::alloc_page().expect("页表构建失败：物理页帧耗尽");
    let pa = pfn << PAGE_SHIFT;
    // SAFETY: pfn 来自页帧分配器，保证是 RAM 内一个 4 KiB 对齐且未使用的页。
    unsafe {
        core::ptr::write_bytes(pa as *mut u8, 0, PAGE_SIZE);
        &mut *(pa as *mut PageTable)
    }
}

/// 建立内核页表：恒等映射全部 RAM、UART0 和 syscon 测试设备，然后写 satp 启用分页。
pub fn enable() {
    let root = alloc_zeroed_table();

    // 1. 恒等映射全部 RAM（内核代码、数据、栈、帧分配器位图都在这里）
    let pages = RAM_SIZE / PAGE_SIZE;
    for i in 0..pages {
        let pa = RAM_BASE + i * PAGE_SIZE;
        map_page(root, pa, pa, PTE_KERNEL_RWX);
    }

    // 2. 映射串口和测试结束设备（只需要读写，不需要执行）
    map_page(root, crate::console::UART0_BASE, crate::console::UART0_BASE, PTE_KERNEL_RW);
    map_page(root, crate::console::SYSCON_BASE, crate::console::SYSCON_BASE, PTE_KERNEL_RW);

    let root_pa = root as *const PageTable as usize;
    let satp = satp_sv39(root_pa >> PAGE_SHIFT);

    // SAFETY: 页表已经建立完毕；开启分页后所有当前执行和访问的地址都在恒等映射里。
    unsafe {
        core::arch::asm!(
            "csrw satp, {satp}",
            "sfence.vma",
            satp = in(reg) satp,
            options(nostack),
        );
    }
}

/// 在三级页表中建立一条 4 KiB 页映射。中间页表不存在时按需分配并清零。
fn map_page(root: &mut PageTable, va: usize, pa: usize, flags: u64) {
    let mut table: &mut PageTable = root;

    // 第 2 级（根）和第 1 级：只建立指向下一级页表的非叶子项
    for level in (1..=2).rev() {
        let idx = pte_index(va, level);
        let entry = table.entries[idx];
        if !pte_is_valid(entry) {
            let next = alloc_zeroed_table();
            table.entries[idx] = pte_from_paddr(next as *const PageTable as usize, PTE_V);
            table = next;
        } else {
            let next_pa = pte_to_paddr(entry);
            // SAFETY: 该页表项由本函数创建，指向一个有效的页表页。
            table = unsafe { &mut *(next_pa as *mut PageTable) };
        }
    }

    // 第 0 级：写入叶子项，置 A/D 位避免硬件因未访问位触发页错误
    let idx = pte_index(va, 0);
    table.entries[idx] = pte_from_paddr(pa, flags | PTE_V | PTE_A | PTE_D);
}

/// 受控缺页测试：读取未映射的地址 0，确认页表真的生效、异常能被捕获并恢复。
pub fn page_fault_test() {
    use core::sync::atomic::Ordering;

    crate::trap::PAGE_FAULT_CAUGHT.store(false, Ordering::SeqCst);

    // SAFETY: 故意读取未映射地址触发加载页错误；trap 处理器会把 sepc 改成标签 2 的地址，
    // 从而跳过这条故障指令继续执行。这是受控测试，只在 M1 自检里使用。
    unsafe {
        core::arch::asm!(
            "la t1, 2f",
            "la t2, {recovery}",
            "sd t1, 0(t2)",
            "li t0, 0",
            "ld t0, 0(t0)",
            "2:",
            recovery = sym crate::trap::PAGE_FAULT_RECOVERY,
            out("t0") _,
            out("t1") _,
            out("t2") _,
            options(nostack),
        );
    }

    if crate::trap::PAGE_FAULT_CAUGHT.load(Ordering::SeqCst) {
        console::write_line("page fault test: ok");
    } else {
        console::write_line("page fault test: FAILED (没有触发缺页)");
        console::exit_qemu_fail();
    }
}
