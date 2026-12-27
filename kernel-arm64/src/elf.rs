//! 最小 ELF64 加载器（G2）：把静态链接的 aarch64 用户程序装进任务地址空间。
//!
//! 只接受：ELF64、小端、EM_AARCH64(183)、PT_LOAD 段。
//! 不处理动态链接（G10 以后的 Linux 兼容层再说）。

use crate::mm::pagetable;

/// ELF 解析/加载失败的原因（给诊断日志用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfError {
    TooSmall,
    BadMagic,
    NotElf64,
    NotLittleEndian,
    NotAArch64,
    BadProgramHeaders,
    NoLoadableSegments,
    WritableExecutable,
    Overlap,
    BadEntry,
}

impl ElfError {
    pub fn as_str(self) -> &'static str {
        match self {
            ElfError::TooSmall => "file too small",
            ElfError::BadMagic => "bad ELF magic",
            ElfError::NotElf64 => "not ELF64",
            ElfError::NotLittleEndian => "not little-endian",
            ElfError::NotAArch64 => "not aarch64 (EM_AARCH64=183)",
            ElfError::BadProgramHeaders => "bad program headers",
            ElfError::NoLoadableSegments => "no PT_LOAD segments",
            ElfError::WritableExecutable => "segment is both writable and executable",
            ElfError::Overlap => "PT_LOAD segments overlap on the same page",
            ElfError::BadEntry => "entry point not inside a loaded segment",
        }
    }
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7],
    ])
}

const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

/// 加载 ELF 到 `l0` 地址空间，返回入口地址。
pub fn load(l0: usize, data: &[u8]) -> Result<usize, ElfError> {
    if data.len() < 64 {
        return Err(ElfError::TooSmall);
    }
    if &data[0..4] != b"\x7fELF" {
        return Err(ElfError::BadMagic);
    }
    if data[4] != 2 {
        return Err(ElfError::NotElf64);
    }
    if data[5] != 1 {
        return Err(ElfError::NotLittleEndian);
    }
    if u16le(data, 18) != 183 {
        return Err(ElfError::NotAArch64);
    }

    let entry = u64le(data, 24) as usize;
    let phoff = u64le(data, 32) as usize;
    let phentsize = u16le(data, 54) as usize;
    let phnum = u16le(data, 56) as usize;

    if phentsize < 56 || phoff.checked_add(phentsize.saturating_mul(phnum)).map_or(true, |e| e > data.len()) {
        return Err(ElfError::BadProgramHeaders);
    }

    let mut loaded = 0usize;
    let mut entry_ok = false;
    for i in 0..phnum {
        let ph = phoff + i * phentsize;
        let p_type = u32le(data, ph);
        if p_type != PT_LOAD {
            continue;
        }
        let p_flags = u32le(data, ph + 4);
        let p_offset = u64le(data, ph + 8) as usize;
        let p_vaddr = u64le(data, ph + 16) as usize;
        let p_filesz = u64le(data, ph + 32) as usize;
        let p_memsz = u64le(data, ph + 40) as usize;

        if p_memsz == 0 {
            continue;
        }
        if (p_flags & PF_W != 0) && (p_flags & PF_X != 0) {
            // 不允许可写又可执行的段（W^X）
            return Err(ElfError::WritableExecutable);
        }
        if p_offset.checked_add(p_filesz).map_or(true, |e| e > data.len()) {
            return Err(ElfError::BadProgramHeaders);
        }
        if p_filesz > p_memsz {
            return Err(ElfError::BadProgramHeaders);
        }
        if p_vaddr < pagetable::USER_BASE
            || p_vaddr
                .checked_add(p_memsz)
                .map_or(true, |e| e > pagetable::USER_BASE + pagetable::USER_SPACE_SIZE)
        {
            return Err(ElfError::BadProgramHeaders);
        }
        let seg_end = match p_vaddr.checked_add(p_memsz) {
            Some(e) => e,
            None => return Err(ElfError::BadProgramHeaders),
        };
        if (p_flags & PF_X != 0) && entry >= p_vaddr && entry < seg_end {
            entry_ok = true;
        }

        let flags = if p_flags & PF_X != 0 {
            pagetable::PAGE_USER_RX
        } else if p_flags & PF_W != 0 {
            pagetable::PAGE_USER_RW
        } else {
            pagetable::PAGE_USER_RO
        };

        let page_start = p_vaddr & !0xfff;
        let page_end = match seg_end.checked_add(0xfff) {
            Some(e) => e & !0xfff,
            None => return Err(ElfError::BadProgramHeaders),
        };
        let mut va = page_start;
        while va < page_end {
            if pagetable::user_page_mapped(l0, va) {
                // 两个段落在同一页上：权限会打架，拒绝
                return Err(ElfError::Overlap);
            }
            let pa = pagetable::alloc_user_page();
            // 这一段文件内容在这个页里的部分
            let copy_from = core::cmp::max(va, p_vaddr);
            let copy_to = core::cmp::min(va + 4096, p_vaddr + p_filesz);
            if copy_to > copy_from {
                let n = copy_to - copy_from;
                let src = p_offset + (copy_from - p_vaddr);
                // SAFETY: pa 是新分配的 4 KiB 页；n ≤ 4096 且源在 data 范围内。
                unsafe {
                    core::ptr::copy_nonoverlapping(data.as_ptr().add(src), pa as *mut u8, n);
                }
            }
            pagetable::map_user_page(l0, va, pa, flags);
            va += 4096;
        }
        loaded += 1;
    }

    if loaded == 0 {
        return Err(ElfError::NoLoadableSegments);
    }
    if !entry_ok {
        return Err(ElfError::BadEntry);
    }
    Ok(entry)
}
