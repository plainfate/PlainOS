//! plainmm：plainkernel 的内存管理纯逻辑库。
//!
//! 这个 crate 不依赖硬件，也不做任何特权操作，因此可以在宿主电脑上直接跑单元测试。
//! 内核 crate 会复用它，硬件相关的页表写入、satp 切换等留在内核里。
//!
//! 当前包含两部分：
//! - `frame`：以 4 KiB 页为单位的位图页帧分配器；
//! - `paging`：RISC-V Sv39 页表项（PTE）的编码、解码与索引计算。

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod frame;
pub mod paging;
