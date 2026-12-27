//! RISC-V Sv39 页表项（PTE）的编码、解码与索引计算。
//!
//! Sv39 使用三级页表：每级 512 项，页大小 4 KiB，虚拟地址 39 位有效。
//! 这里只做纯计算，不访问真实页表内存，方便在宿主上测试。

/// 页大小：4 KiB。
pub const PAGE_SIZE: usize = 4096;
/// 页内偏移占用的位数。
pub const PAGE_SHIFT: usize = 12;
/// 每级页表的项数。
pub const ENTRIES_PER_TABLE: usize = 512;

/// 页表项有效位。
pub const PTE_V: u64 = 1 << 0;
/// 可读。
pub const PTE_R: u64 = 1 << 1;
/// 可写（必须同时置位 PTE_R）。
pub const PTE_W: u64 = 1 << 2;
/// 可执行。
pub const PTE_X: u64 = 1 << 3;
/// 用户态可访问。
pub const PTE_U: u64 = 1 << 4;
/// 全局映射。
pub const PTE_G: u64 = 1 << 5;
/// 已访问（硬件可能要求置位）。
pub const PTE_A: u64 = 1 << 6;
/// 已修改（写入过的页需要置位）。
pub const PTE_D: u64 = 1 << 7;

/// 内核代码/数据页的典型权限：读、写、执行。
pub const PTE_KERNEL_RWX: u64 = PTE_R | PTE_W | PTE_X;
/// 内核 MMIO 页的典型权限：读、写，不执行。
pub const PTE_KERNEL_RW: u64 = PTE_R | PTE_W;

/// Sv39 的 satp 模式字段值。
pub const SATP_MODE_SV39: usize = 8;

/// 由物理地址和权限位构造页表项。
pub fn pte_from_paddr(paddr: usize, flags: u64) -> u64 {
    (((paddr >> PAGE_SHIFT) as u64) << 10) | flags
}

/// 从页表项取出物理地址（去掉低 10 位权限和保留位）。
pub fn pte_to_paddr(pte: u64) -> usize {
    (((pte >> 10) & ((1u64 << 44) - 1)) as usize) << PAGE_SHIFT
}

/// 页表项是否有效。
pub fn pte_is_valid(pte: u64) -> bool {
    pte & PTE_V != 0
}

/// 页表项是否是叶子项（指向实际页面，而不是下一级页表）。
pub fn pte_is_leaf(pte: u64) -> bool {
    pte & (PTE_R | PTE_W | PTE_X) != 0
}

/// 取虚拟地址在指定级的页表索引（level 0、1、2）。
pub fn pte_index(va: usize, level: usize) -> usize {
    (va >> (PAGE_SHIFT + 9 * level)) & 0x1ff
}

/// 构造 Sv39 的 satp 值：模式 Sv39 + 根页表的物理页号。
pub fn satp_sv39(root_ppn: usize) -> usize {
    (SATP_MODE_SV39 << 60) | (root_ppn & ((1usize << 44) - 1))
}

/// 从 satp 值中取出模式字段。
pub fn satp_mode(satp: usize) -> usize {
    satp >> 60
}

/// 从 satp 值中取出根页表物理页号。
pub fn satp_root_ppn(satp: usize) -> usize {
    satp & ((1usize << 44) - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pte_roundtrip_keeps_paddr() {
        let pa = 0x8020_0000usize;
        let pte = pte_from_paddr(pa, PTE_V | PTE_KERNEL_RWX);
        assert_eq!(pte_to_paddr(pte), pa);
        assert!(pte_is_valid(pte));
        assert!(pte_is_leaf(pte));
    }

    #[test]
    fn branch_entry_is_not_leaf() {
        let pte = pte_from_paddr(0x8020_0000, PTE_V);
        assert!(pte_is_valid(pte));
        assert!(!pte_is_leaf(pte));
    }

    #[test]
    fn pte_index_matches_sv39_layout() {
        // 虚拟地址 0x8000_0000：vpn2=2, vpn1=0, vpn0=0
        let va = 0x8000_0000usize;
        assert_eq!(pte_index(va, 2), 2);
        assert_eq!(pte_index(va, 1), 0);
        assert_eq!(pte_index(va, 0), 0);

        // 0x8020_0000: vpn2=2, vpn1=1, vpn0=0
        let va = 0x8020_0000usize;
        assert_eq!(pte_index(va, 2), 2);
        assert_eq!(pte_index(va, 1), 1);
        assert_eq!(pte_index(va, 0), 0);

        // 0x1000_0000 (UART0): vpn2=0, vpn1=128, vpn0=0
        let va = 0x1000_0000usize;
        assert_eq!(pte_index(va, 2), 0);
        assert_eq!(pte_index(va, 1), 128);
        assert_eq!(pte_index(va, 0), 0);
    }

    #[test]
    fn satp_encodes_mode_and_ppn() {
        let root_ppn = 0x80200usize;
        let satp = satp_sv39(root_ppn);
        assert_eq!(satp_mode(satp), 8);
        assert_eq!(satp_root_ppn(satp), root_ppn);
        assert_eq!(satp >> 60, 8);
    }

    #[test]
    fn pte_flags_are_distinct_bits() {
        assert_eq!(PTE_V, 0x1);
        assert_eq!(PTE_R, 0x2);
        assert_eq!(PTE_W, 0x4);
        assert_eq!(PTE_X, 0x8);
        assert_eq!(PTE_U, 0x10);
        assert_eq!(PTE_A, 0x40);
        assert_eq!(PTE_D, 0x80);
        assert_eq!(PTE_KERNEL_RW, PTE_R | PTE_W);
        assert_eq!(PTE_KERNEL_RWX, PTE_R | PTE_W | PTE_X);
    }

    #[test]
    fn pte_to_paddr_masks_upper_bits() {
        // 页表项低 10 位是权限位，取物理地址时应被丢弃
        let pte = pte_from_paddr(0x1000, PTE_V | PTE_R | PTE_W) | 0x3ff;
        assert_eq!(pte_to_paddr(pte), 0x1000);
    }
}
