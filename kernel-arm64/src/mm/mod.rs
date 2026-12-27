//! 内核内存管理（G1）：物理页帧分配器接入（复用 plainmm）。
//!
//! 纯逻辑（位图、分配/释放）在 `plainmm` crate 里；这里只做硬件相关的事：
//! 初始化全局分配器、保留内核镜像区域。

pub mod pagetable;

use core::cell::UnsafeCell;
use plainmm::frame::{FrameAllocator, FrameError, PAGE_SIZE};

use crate::console;

/// QEMU virt 机器的 RAM 起始地址（G1 先写死，后续从设备树读取）。
pub const RAM_BASE: usize = 0x4000_0000;
/// QEMU virt 机器的 RAM 大小，与 `-m 128M` 对应。
pub const RAM_SIZE: usize = 128 * 1024 * 1024;

/// 位图字数：128 MiB / 4 KiB / 64 = 512。
const WORDS: usize = RAM_SIZE / PAGE_SIZE / 64;

/// 全局页帧分配器。G1 是单核，且分配器只在初始化/页表构建期间使用。
struct GlobalAlloc(UnsafeCell<FrameAllocator<WORDS>>);

// SAFETY: G1 是单核，分配器只在初始化阶段和页表构建期间被访问；
// 此时还没有多任务。（G2 引入调度后要换成真正的同步原语。）
unsafe impl Sync for GlobalAlloc {}

static FRAME_ALLOC: GlobalAlloc = GlobalAlloc(UnsafeCell::new(FrameAllocator::new()));

extern "C" {
    /// 链接脚本定义的符号：内核镜像结束地址（页对齐）。
    static _kernel_end: u8;
}

/// 内核镜像结束地址（物理地址，恒等映射下也是虚拟地址）。
pub fn kernel_end() -> usize {
    core::ptr::addr_of!(_kernel_end) as usize
}

fn with_alloc<R>(f: impl FnOnce(&mut FrameAllocator<WORDS>) -> R) -> R {
    // SAFETY: 单核、未开中断，且不会在闭包内部重入本函数。
    let alloc = unsafe { &mut *FRAME_ALLOC.0.get() };
    f(alloc)
}

/// 初始化页帧分配器，并把 [RAM_BASE, kernel_end) 标记为已用。
pub fn init() {
    let start_pfn = RAM_BASE >> 12;
    let total_pages = RAM_SIZE >> 12;

    with_alloc(|a| a.init(start_pfn, total_pages)).expect("页帧分配器初始化失败");

    let end_pfn = (kernel_end() + PAGE_SIZE - 1) >> 12;
    let reserved = end_pfn - start_pfn;
    with_alloc(|a| a.mark_range_used(start_pfn, reserved)).expect("保留内核区域失败");

    console::write_line("frame allocator: initialized");
    console::write_bytes(b"  total pages: ");
    console::write_u64(total_pages as u64);
    console::write_bytes(b"\n  reserved pages (kernel): ");
    console::write_u64(reserved as u64);
    console::write_bytes(b"\n  free pages: ");
    console::write_u64(free_pages() as u64);
    console::write_bytes(b"\n");
}

/// 分配一个物理页帧，返回页帧号（PFN）。失败返回 `None`。
pub fn alloc_page() -> Option<usize> {
    with_alloc(|a| a.alloc())
}

/// 归还一个物理页帧。
pub fn free_page(pfn: usize) -> Result<(), FrameError> {
    with_alloc(|a| a.free(pfn))
}

/// 当前空闲页帧数。
pub fn free_pages() -> usize {
    with_alloc(|a| a.free_count())
}

/// 分配器自检：分配、释放、重复释放、越界释放。
///
/// 任何一项不符合预期都直接 panic（panic 会打印诊断并让 QEMU 以失败码退出）。
pub fn selftest() {
    let before = free_pages();

    let pfn = alloc_page().expect("自检失败：分配页帧返回 None");
    assert!(pfn >= (RAM_BASE >> 12) && pfn < ((RAM_BASE + RAM_SIZE) >> 12));
    assert_eq!(free_pages(), before - 1, "自检失败：分配后空闲数不对");

    free_page(pfn).expect("自检失败：释放刚分配的页帧失败");
    assert_eq!(free_pages(), before, "自检失败：释放后空闲数没恢复");

    match free_page(pfn) {
        Err(FrameError::DoubleFree) => {}
        _ => panic!("自检失败：重复释放没有被检测出来"),
    }

    match free_page(0) {
        Err(FrameError::OutOfRange) => {}
        _ => panic!("自检失败：越界页帧没有被拒绝"),
    }

    assert_eq!(free_pages(), before, "自检失败：错误路径改变了空闲页帧数");
    console::write_line("frame allocator: selftest ok");
}
