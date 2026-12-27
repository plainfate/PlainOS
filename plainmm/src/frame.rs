//! 物理页帧分配器（位图实现）。
//!
//! 设计目标：简单、可测试、不依赖堆。分配器管理一段连续的物理页帧，
//! 用一个位图记录每一页是否已使用（1 = 已用）。它不负责页表、不负责清零，
//! 只回答“哪一页是空闲的”以及“这一页可以还回来了吗”。

/// 一页的大小：4 KiB，与 Sv39 页表的基本页大小一致。
pub const PAGE_SIZE: usize = 4096;

/// 页帧分配器的错误类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// 传入的页帧号不在分配器管理的范围内。
    OutOfRange,
    /// 释放了一个本来就空闲的页帧（重复释放）。
    DoubleFree,
    /// 页帧数量超过了位图容量。
    TooManyPages,
    /// 还没有初始化（没有可用页帧）。
    NotInitialized,
}

/// 位图页帧分配器。
///
/// 泛型参数 `WORDS` 是位图的 `u64` 字数，容量为 `WORDS * 64` 个页帧。
/// 例如 128 MiB 内存对应 32768 页，需要 512 个 `u64`。
pub struct FrameAllocator<const WORDS: usize> {
    /// 位图：第 i 位为 1 表示 `base_pfn + i` 已使用。
    bitmap: [u64; WORDS],
    /// 管理的第一个页帧号。
    base_pfn: usize,
    /// 管理的页帧总数。
    total_pages: usize,
    /// 下一次分配从哪个页帧开始扫描（轮转，避免总是从头找）。
    next_hint: usize,
    /// 当前空闲页帧数。
    free_count: usize,
}

impl<const WORDS: usize> FrameAllocator<WORDS> {
    /// 创建一个未初始化的分配器。`init` 之前不能分配任何页帧。
    pub const fn new() -> Self {
        Self {
            bitmap: [0; WORDS],
            base_pfn: 0,
            total_pages: 0,
            next_hint: 0,
            free_count: 0,
        }
    }

    /// 初始化分配器，管理从 `base_pfn` 开始的 `total_pages` 个页帧。
    ///
    /// 初始化后所有页帧都是空闲的，调用方需要自己把内核镜像、固件等区域
    /// 用 `mark_range_used` 标记为已用。
    pub fn init(&mut self, base_pfn: usize, total_pages: usize) -> Result<(), FrameError> {
        if total_pages == 0 {
            return Err(FrameError::NotInitialized);
        }
        if total_pages > WORDS.saturating_mul(64) {
            return Err(FrameError::TooManyPages);
        }
        // 溢出保护：base_pfn + total_pages 不能超过 usize 能表示的范围
        if base_pfn.checked_add(total_pages).is_none() {
            return Err(FrameError::OutOfRange);
        }
        self.bitmap = [0; WORDS];
        self.base_pfn = base_pfn;
        self.total_pages = total_pages;
        self.next_hint = 0;
        self.free_count = total_pages;
        Ok(())
    }

    /// 分配一个页帧，返回它的页帧号（PFN）。没有空闲页帧时返回 `None`。
    pub fn alloc(&mut self) -> Option<usize> {
        if self.total_pages == 0 || self.free_count == 0 {
            return None;
        }
        let start_word = self.next_hint / 64;
        let bit_off = self.next_hint % 64;

        // 第一轮：从 next_hint 的位偏移开始扫描，保持轮转语义。
        if let Some(pfn) = self.scan_from(start_word, Some(bit_off)) {
            return Some(pfn);
        }
        // 第一轮把起始字里 hint 之前的位屏蔽掉了。如果空闲页恰好都在这些位里，
        // 第一轮会返回 None；这里不带屏蔽再扫一遍，避免永久漏帧。
        if bit_off > 0 {
            if let Some(pfn) = self.scan_from(start_word, None) {
                return Some(pfn);
            }
        }
        None
    }

    /// 从 `start_word` 开始扫描位图，找到一个空闲位就标记并返回页帧号。
    ///
    /// `first_word_mask_bits` 为 `Some(n)` 时，起始字中低于第 n 位的位本次不检查
    /// （用于第一轮从 next_hint 的位偏移开始）。
    fn scan_from(&mut self, start_word: usize, first_word_mask_bits: Option<usize>) -> Option<usize> {
        let words = self.words();

        for offset in 0..words {
            let wi = (start_word + offset) % words;
            let mut word = self.bitmap[wi];

            // 最后一个字里超出 total_pages 的位视为已用，避免分配越界页帧
            let valid_bits = self.total_pages - wi * 64;
            if valid_bits < 64 {
                word |= !0u64 << valid_bits;
            }
            if offset == 0 {
                if let Some(bit_off) = first_word_mask_bits {
                    if bit_off > 0 {
                        word |= (1u64 << bit_off) - 1;
                    }
                }
            }
            if word == u64::MAX {
                continue;
            }

            let bit = (!word).trailing_zeros() as usize;
            self.bitmap[wi] |= 1u64 << bit;
            let idx = wi * 64 + bit;
            self.free_count -= 1;
            self.next_hint = (idx + 1) % self.total_pages;
            return Some(self.base_pfn + idx);
        }
        None
    }

    /// 归还一个页帧。重复释放返回 `DoubleFree`。
    pub fn free(&mut self, pfn: usize) -> Result<(), FrameError> {
        let idx = self.index_of(pfn)?;
        let (wi, bit) = (idx / 64, idx % 64);
        if self.bitmap[wi] & (1u64 << bit) == 0 {
            return Err(FrameError::DoubleFree);
        }
        self.bitmap[wi] &= !(1u64 << bit);
        self.free_count += 1;
        Ok(())
    }

    /// 把一个页帧标记为已用（用于保留内核镜像、固件等区域）。
    ///
    /// 对已经标记为已用的页帧再次调用是安全的（幂等）。
    pub fn mark_used(&mut self, pfn: usize) -> Result<(), FrameError> {
        let idx = self.index_of(pfn)?;
        let (wi, bit) = (idx / 64, idx % 64);
        if self.bitmap[wi] & (1u64 << bit) == 0 {
            self.bitmap[wi] |= 1u64 << bit;
            self.free_count -= 1;
        }
        Ok(())
    }

    /// 把一段连续的页帧标记为已用。
    pub fn mark_range_used(&mut self, start_pfn: usize, count: usize) -> Result<(), FrameError> {
        if count == 0 {
            return Ok(());
        }
        let end = start_pfn.checked_add(count).ok_or(FrameError::OutOfRange)?;
        let range_end = self.base_pfn.checked_add(self.total_pages).ok_or(FrameError::OutOfRange)?;
        if start_pfn < self.base_pfn || end > range_end {
            return Err(FrameError::OutOfRange);
        }
        for pfn in start_pfn..end {
            self.mark_used(pfn)?;
        }
        Ok(())
    }

    /// 查询一个页帧是否已被使用。
    pub fn is_used(&self, pfn: usize) -> Result<bool, FrameError> {
        let idx = self.index_of(pfn)?;
        Ok(self.bitmap[idx / 64] & (1u64 << (idx % 64)) != 0)
    }

    /// 当前空闲页帧数。
    pub fn free_count(&self) -> usize {
        self.free_count
    }

    /// 管理的页帧总数。
    pub fn total_pages(&self) -> usize {
        self.total_pages
    }

    /// 管理的第一个页帧号。
    pub fn base_pfn(&self) -> usize {
        self.base_pfn
    }

    /// 位图使用的字数。
    fn words(&self) -> usize {
        (self.total_pages + 63) / 64
    }

    /// 把页帧号换算成位图下标，并检查范围。
    fn index_of(&self, pfn: usize) -> Result<usize, FrameError> {
        if self.total_pages == 0 {
            return Err(FrameError::NotInitialized);
        }
        if pfn < self.base_pfn {
            return Err(FrameError::OutOfRange);
        }
        let idx = pfn - self.base_pfn;
        if idx >= self.total_pages {
            return Err(FrameError::OutOfRange);
        }
        Ok(idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_returns_base_then_next() {
        let mut a = FrameAllocator::<4>::new();
        a.init(0x80000, 8).unwrap();
        assert_eq!(a.free_count(), 8);
        assert_eq!(a.alloc(), Some(0x80000));
        assert_eq!(a.alloc(), Some(0x80001));
        assert_eq!(a.free_count(), 6);
    }

    #[test]
    fn free_returns_frame_and_double_free_is_error() {
        let mut a = FrameAllocator::<4>::new();
        a.init(100, 4).unwrap();
        let p = a.alloc().unwrap();
        assert!(a.is_used(p).unwrap());
        a.free(p).unwrap();
        assert!(!a.is_used(p).unwrap());
        assert_eq!(a.free(p), Err(FrameError::DoubleFree));
    }

    #[test]
    fn out_of_range_is_rejected() {
        let mut a = FrameAllocator::<4>::new();
        a.init(100, 4).unwrap();
        assert_eq!(a.free(99), Err(FrameError::OutOfRange));
        assert_eq!(a.free(104), Err(FrameError::OutOfRange));
        assert_eq!(a.mark_used(1000), Err(FrameError::OutOfRange));
    }

    #[test]
    fn alloc_until_exhausted_returns_none() {
        let mut a = FrameAllocator::<1>::new();
        a.init(0, 5).unwrap();
        for _ in 0..5 {
            assert!(a.alloc().is_some());
        }
        assert_eq!(a.alloc(), None);
        assert_eq!(a.free_count(), 0);
    }

    #[test]
    fn mark_used_is_idempotent_and_reduces_free_count_once() {
        let mut a = FrameAllocator::<4>::new();
        a.init(0, 16).unwrap();
        a.mark_used(3).unwrap();
        a.mark_used(3).unwrap();
        assert_eq!(a.free_count(), 15);
        assert!(a.is_used(3).unwrap());
    }

    #[test]
    fn mark_range_used_rejects_partial_out_of_range() {
        let mut a = FrameAllocator::<4>::new();
        a.init(0, 8).unwrap();
        assert_eq!(a.mark_range_used(6, 4), Err(FrameError::OutOfRange));
        assert_eq!(a.free_count(), 8);
        a.mark_range_used(6, 2).unwrap();
        assert_eq!(a.free_count(), 6);
    }

    #[test]
    fn too_many_pages_for_bitmap_is_rejected() {
        let mut a = FrameAllocator::<1>::new();
        assert_eq!(a.init(0, 65), Err(FrameError::TooManyPages));
        assert!(a.init(0, 64).is_ok());
    }

    #[test]
    fn alloc_wraps_around_and_skips_used_pages() {
        let mut a = FrameAllocator::<1>::new();
        a.init(10, 4).unwrap();
        assert_eq!(a.alloc(), Some(10));
        assert_eq!(a.alloc(), Some(11));
        a.free(10).unwrap();
        // 从 12 开始扫，绕回后找到 10
        assert_eq!(a.alloc(), Some(12));
        assert_eq!(a.alloc(), Some(13));
        assert_eq!(a.alloc(), Some(10));
        assert_eq!(a.alloc(), None);
    }

    #[test]
    fn uninitialized_allocator_does_not_allocate() {
        let mut a = FrameAllocator::<2>::new();
        assert_eq!(a.alloc(), None);
        assert_eq!(a.free(0), Err(FrameError::NotInitialized));
    }

    #[test]
    fn alloc_finds_free_frame_before_next_hint() {
        // 回归测试：空闲页在 next_hint 之前时，不能被永久漏掉。
        let mut a = FrameAllocator::<1>::new();
        a.init(0, 64).unwrap();
        for _ in 0..64 {
            assert!(a.alloc().is_some());
        }
        assert_eq!(a.alloc(), None);

        a.free(5).unwrap();
        assert_eq!(a.alloc(), Some(5)); // next_hint 变为 6
        a.free(3).unwrap(); // 3 在 hint=6 之前
        assert_eq!(a.alloc(), Some(3));
        assert_eq!(a.alloc(), None);
        assert_eq!(a.free_count(), 0);
    }
}
