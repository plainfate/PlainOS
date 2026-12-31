//! G11：内核堆分配器（bump 分配器）——smoltcp 的 alloc 特性需要。
//!
//! 用一块静态数组（BSS）当堆，只分配不回收（bump）。对内核里的少量网络对象够用。

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::addr_of_mut;

/// 堆大小 2 MiB。
const HEAP_SIZE: usize = 2 * 1024 * 1024;

#[repr(align(16))]
struct Heap([u8; HEAP_SIZE]);

struct HeapCell(UnsafeCell<Heap>);
// SAFETY: 单核；分配器只在系统调用/中断路径里使用（不会重入）。
unsafe impl Sync for HeapCell {}

static HEAP: HeapCell = HeapCell(UnsafeCell::new(Heap([0; HEAP_SIZE])));
static mut NEXT: usize = 0;

struct BumpAlloc;

unsafe impl GlobalAlloc for BumpAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let base = HEAP.0.get() as *mut u8 as usize;
        let align = core::cmp::max(layout.align(), 16);
        let mut cur = NEXT;
        if cur == 0 {
            cur = base;
        }
        let aligned = (cur + align - 1) & !(align - 1);
        let end = aligned + layout.size();
        if end > base + HEAP_SIZE {
            return core::ptr::null_mut();
        }
        NEXT = end;
        aligned as *mut u8
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
        // bump 分配器：不回收
    }
}

#[global_allocator]
static ALLOC: BumpAlloc = BumpAlloc;

/// 初始化堆（清零指针）。
pub fn init() {
    // SAFETY: 单核初始化路径。
    unsafe {
        NEXT = 0;
    }
}

/// 堆已用字节数（诊断用）。
pub fn used() -> usize {
    // SAFETY: 单核。
    unsafe {
        let base = HEAP.0.get() as *mut u8 as usize;
        if NEXT == 0 { 0 } else { NEXT - base }
    }
}
