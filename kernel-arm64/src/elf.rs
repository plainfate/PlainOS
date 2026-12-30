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
                // 段不是页对齐的（如入口 0x2243a0）：数据要拷到页内偏移 (copy_from - va) 处。
                let dst_off = copy_from - va;
                // SAFETY: pa 是新分配的 4 KiB 页；dst_off + n ≤ 4096 且源在 data 范围内。
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        data.as_ptr().add(src),
                        (pa + dst_off) as *mut u8,
                        n,
                    );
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

// ---------------------------------------------------------------------------
// G10：Linux ELF 加载（ET_EXEC 静态程序，低地址 0x200000 起）
// ---------------------------------------------------------------------------

/// Linux ELF 加载结果：入口、程序头地址（AT_PHDR 用）、程序头大小/数量。
#[derive(Clone, Copy)]
pub struct LinuxElfInfo {
    pub entry: usize,
    pub phdr: usize,
    pub phent: usize,
    pub phnum: usize,
    /// G11：加载偏置（ET_DYN 用；AT_BASE 用）。
    pub bias: usize,
}

/// 找 PT_INTERP（动态链接器的路径，比如 /lib/ld-musl-aarch64.so.1）。
pub fn interp_path(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 64 || &data[0..4] != b"\x7fELF" {
        return None;
    }
    let phoff = u64le(data, 32) as usize;
    let phentsize = u16le(data, 54) as usize;
    let phnum = u16le(data, 56) as usize;
    if phentsize < 56 {
        return None;
    }
    for i in 0..phnum {
        let ph = phoff.checked_add(i * phentsize)?;
        if ph + 56 > data.len() {
            return None;
        }
        if u32le(data, ph) == 3 {
            // PT_INTERP
            let off = u64le(data, ph + 8) as usize;
            let sz = u64le(data, ph + 32) as usize;
            if off.checked_add(sz)? > data.len() || sz == 0 {
                return None;
            }
            let mut end = off + sz;
            while end > off && data[end - 1] == 0 {
                end -= 1;
            }
            return Some(&data[off..end]);
        }
    }
    None
}

/// 加载一个 Linux ELF（ET_EXEC / ET_DYN）到 Linux 任务的地址空间。
/// `fixed_bias` 为 Some 时用指定偏置（动态链接器用它）；None 时 ET_DYN 用 0x2000_0000。
pub fn load_linux_at(l0: usize, data: &[u8], fixed_bias: Option<usize>) -> Result<LinuxElfInfo, ElfError> {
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

    let e_type = u16le(data, 16);
    // ET_DYN(3) → 加载偏置 0x2000_0000；ET_EXEC(2) → 0
    let bias: usize = if let Some(b) = fixed_bias {
        b
    } else if e_type == 3 {
        0x2000_0000
    } else {
        0
    };
    let entry = u64le(data, 24) as usize + bias;
    let phoff = u64le(data, 32) as usize;
    let phentsize = u16le(data, 54) as usize;
    let phnum = u16le(data, 56) as usize;

    if phentsize < 56
        || phnum == 0
        || phoff
            .checked_add(phentsize.saturating_mul(phnum))
            .map_or(true, |e| e > data.len())
    {
        return Err(ElfError::BadProgramHeaders);
    }

    let mut loaded = 0usize;
    let mut entry_ok = false;
    let mut phdr_addr = 0usize;

    for i in 0..phnum {
        let ph = phoff + i * phentsize;
        let p_type = u32le(data, ph);
        if p_type != PT_LOAD {
            continue;
        }
        let p_flags = u32le(data, ph + 4);
        let p_offset = u64le(data, ph + 8) as usize;
        let p_vaddr = u64le(data, ph + 16) as usize + bias;
        let p_filesz = u64le(data, ph + 32) as usize;
        let p_memsz = u64le(data, ph + 40) as usize;

        if p_memsz == 0 {
            continue;
        }
        if (p_flags & PF_W != 0) && (p_flags & PF_X != 0) {
            return Err(ElfError::WritableExecutable);
        }
        if p_filesz > p_memsz
            || p_offset.checked_add(p_filesz).map_or(true, |e| e > data.len())
            || p_vaddr.checked_add(p_memsz).is_none()
        {
            return Err(ElfError::BadProgramHeaders);
        }

        // 程序头本身在哪个段的映射范围内（AT_PHDR）
        if phoff >= p_offset && phoff < p_offset + p_filesz {
            phdr_addr = p_vaddr + (phoff - p_offset);
        }

        let seg_end = p_vaddr + p_memsz;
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
        let page_end = (seg_end + 0xfff) & !0xfff;
        let mut va = page_start;
        while va < page_end {
            if pagetable::linux_user_page_ok(l0, va) {
                return Err(ElfError::Overlap);
            }
            let pa = pagetable::alloc_user_page();
            let copy_from = core::cmp::max(va, p_vaddr);
            let copy_to = core::cmp::min(va + 4096, p_vaddr + p_filesz);
            if copy_to > copy_from {
                let n = copy_to - copy_from;
                let src = p_offset + (copy_from - p_vaddr);
                // 段不是页对齐的（如入口 0x2243a0）：数据要拷到页内偏移 (copy_from - va) 处。
                let dst_off = copy_from - va;
                // SAFETY: pa 是新分配的 4 KiB 页；dst_off + n ≤ 4096 且源在 data 范围内。
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        data.as_ptr().add(src),
                        (pa + dst_off) as *mut u8,
                        n,
                    );
                }
            }
            pagetable::map_linux_page(l0, va, pa, flags);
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
    if phdr_addr == 0 {
        return Err(ElfError::BadProgramHeaders);
    }
    Ok(LinuxElfInfo {
        entry,
        phdr: phdr_addr,
        phent: phentsize,
        phnum,
        bias,
    })
}

/// 加载一个 Linux ELF（默认偏置）。
pub fn load_linux(l0: usize, data: &[u8]) -> Result<LinuxElfInfo, ElfError> {
    load_linux_at(l0, data, None)
}
