//! G21：ramfs 的持久化（把内存文件系统存到磁盘，下次开机读回来）。
//!
//! 盘上的布局（块大小 4096）：
//! - 块 0：超级块
//!   - 0..8   magic = "PLAINFS2"
//!   - 8..12  version = 1
//!   - 12..16 entry_count
//!   - 16..20 stream_len（条目流的总字节数）
//!   - 20..24 checksum（条目流字节和）
//! - 块 1 起：条目流，每条：
//!   - kind u8（1=文件 2=目录 3=符号链接）
//!   - mode u16
//!   - path_len u16
//!   - target_len u16
//!   - data_len u32
//!   - path[path_len]、target[target_len]、data[data_len]
//!
//! 保存时机：每次 `apk` 之类改完文件后由内核在退出前调用 `save()`；
//! 加载时机：`ramfs::init()` 之后调用 `load()`（没有盘或没有超级块就跳过）。

use core::cell::UnsafeCell;

use crate::blk::{self, BLOCK_SIZE};
use crate::console;
use crate::ramfs::{self, Kind};

const MAGIC: &[u8; 8] = b"PLAINFS2";
const VERSION: u32 = 1;
/// 最多用多少块（16 MiB 盘 = 4096 块，留出超级块）。
const MAX_BLOCKS: usize = 4096;

#[repr(align(4096))]
struct Buf([u8; BLOCK_SIZE]);

struct BufCell(UnsafeCell<Buf>);
// SAFETY: 单核；只在保存/加载路径里访问。
unsafe impl Sync for BufCell {}
static BUF: BufCell = BufCell(UnsafeCell::new(Buf([0; BLOCK_SIZE])));

fn buf() -> &'static mut [u8; BLOCK_SIZE] {
    // SAFETY: 单核。
    unsafe { &mut (*BUF.0.get()).0 }
}

struct Stream {
    len: usize,
    block: usize,
    checksum: u32,
}

/// 往条目流里追加字节：先写进缓冲，满了就写一个块。
struct Writer {
    buf: [u8; BLOCK_SIZE],
    len: usize,
    block: usize,
    checksum: u32,
    failed: bool,
}

impl Writer {
    fn new() -> Self {
        Writer {
            buf: [0; BLOCK_SIZE],
            len: 0,
            block: 1, // 块 0 是超级块
            checksum: 0,
            failed: false,
        }
    }

    fn push(&mut self, data: &[u8]) {
        for &b in data {
            if self.len == BLOCK_SIZE {
                if !self.flush() {
                    return;
                }
            }
            self.buf[self.len] = b;
            self.len += 1;
            self.checksum = self.checksum.wrapping_add(b as u32);
        }
    }

    fn flush(&mut self) -> bool {
        if self.len == 0 {
            return true;
        }
        for b in self.buf[self.len..].iter_mut() {
            *b = 0;
        }
        let ok = blk::write_block(self.block, &self.buf);
        self.block += 1;
        self.len = 0;
        if !ok {
            self.failed = true;
        }
        ok
    }

    fn finish(&mut self) -> bool {
        if self.failed {
            return false;
        }
        if self.len > 0 {
            self.flush()
        } else {
            true
        }
    }
}

/// 把 ramfs 的当前内容保存到磁盘。返回是否成功。
pub fn save() -> bool {
    if !blk::is_up() {
        return false;
    }
    let n = ramfs::count();
    let mut w = Writer::new();
    let mut saved = 0usize;
    for i in 0..n {
        let (kind, path, mode, size) = match ramfs::entry_info(i) {
            Some(v) => v,
            None => continue,
        };
        let k = match kind {
            Kind::File => 1u8,
            Kind::Dir => 2u8,
            Kind::Symlink => 3u8,
            _ => continue,
        };
        let target = ramfs::entry_target(i);
        let data_len = if kind == Kind::File { size } else { 0 };
        w.push(&[k]);
        w.push(&(mode as u16).to_le_bytes());
        w.push(&(path.len() as u16).to_le_bytes());
        w.push(&(target.len() as u16).to_le_bytes());
        w.push(&data_len.to_le_bytes());
        w.push(path);
        w.push(target);
        // 文件数据：按 1 KiB 分块读出再写进流
        if kind == Kind::File {
            let mut off = 0u32;
            let mut tmp = [0u8; 1024];
            while off < size {
                let want = core::cmp::min(1024u32, size - off) as usize;
                let got = ramfs::read(i, off, &mut tmp[..want]);
                if got == 0 {
                    break;
                }
                w.push(&tmp[..got]);
                off += got as u32;
            }
        }
        saved += 1;
    }
    if !w.finish() {
        console::write_line("persist: write failed");
        return false;
    }
    let stream_len = w.block * BLOCK_SIZE - BLOCK_SIZE - (BLOCK_SIZE - w.len);
    let checksum = w.checksum;
    // 超级块
    let sb = buf();
    for b in sb.iter_mut() {
        *b = 0;
    }
    sb[0..8].copy_from_slice(MAGIC);
    sb[8..12].copy_from_slice(&VERSION.to_le_bytes());
    sb[12..16].copy_from_slice(&(saved as u32).to_le_bytes());
    sb[16..20].copy_from_slice(&(stream_len as u32).to_le_bytes());
    sb[20..24].copy_from_slice(&checksum.to_le_bytes());
    let ok = blk::write_block(0, sb);
    if ok {
        console::write_bytes(b"persist: saved ");
        console::write_u64(saved as u64);
        console::write_bytes(b" entries, ");
        console::write_u64(stream_len as u64);
        console::write_bytes(b" bytes\n");
    } else {
        console::write_line("persist: superblock write failed");
    }
    ok
}

/// 从磁盘读回 ramfs。返回是否成功（没有盘/没有超级块都返回 false，ramfs 保持默认内容）。
pub fn load() -> bool {
    if !blk::is_up() {
        return false;
    }
    let sb = buf();
    if !blk::read_block(0, sb) {
        return false;
    }
    if &sb[0..8] != MAGIC {
        return false;
    }
    let version = u32::from_le_bytes([sb[8], sb[9], sb[10], sb[11]]);
    let entry_count = u32::from_le_bytes([sb[12], sb[13], sb[14], sb[15]]) as usize;
    let stream_len = u32::from_le_bytes([sb[16], sb[17], sb[18], sb[19]]) as usize;
    let checksum = u32::from_le_bytes([sb[20], sb[21], sb[22], sb[23]]);
    if version != VERSION || entry_count > 4096 || stream_len > MAX_BLOCKS * BLOCK_SIZE {
        return false;
    }
    // 清空 ramfs，再按条目流重建
    ramfs::reset();
    let mut r = Reader::new();
    let mut ok = true;
    let mut sum = 0u32;
    for _ in 0..entry_count {
        let mut hdr = [0u8; 11];
        if !r.read_exact(&mut hdr, &mut sum) {
            ok = false;
            break;
        }
        let k = hdr[0];
        let mode = u16::from_le_bytes([hdr[1], hdr[2]]);
        let path_len = u16::from_le_bytes([hdr[3], hdr[4]]) as usize;
        let target_len = u16::from_le_bytes([hdr[5], hdr[6]]) as usize;
        let data_len = u32::from_le_bytes([hdr[7], hdr[8], hdr[9], hdr[10]]) as usize;
        let mut path = [0u8; 256];
        let mut target = [0u8; 256];
        if path_len > 255 || target_len > 255 {
            ok = false;
            break;
        }
        if !r.read_exact(&mut path[..path_len], &mut sum) || !r.read_exact(&mut target[..target_len], &mut sum) {
            ok = false;
            break;
        }
        match k {
            1 => {
                if let Some(idx) = ramfs::create(&path[..path_len], mode) {
                    let mut off = 0usize;
                    let mut tmp = [0u8; 1024];
                    while off < data_len {
                        let want = core::cmp::min(1024, data_len - off);
                        if !r.read_exact(&mut tmp[..want], &mut sum) {
                            ok = false;
                            break;
                        }
                        ramfs::write(idx, off as u32, &tmp[..want]);
                        off += want;
                    }
                } else {
                    ok = false;
                }
            }
            2 => {
                let _ = ramfs::mkdir(&path[..path_len]);
            }
            3 => {
                let _ = ramfs::symlink(&target[..target_len], &path[..path_len]);
            }
            _ => {
                ok = false;
            }
        }
        if !ok {
            break;
        }
    }
    let _ = stream_len;
    if sum != checksum {
        console::write_line("persist: checksum mismatch");
        return false;
    }
    // 默认目录再补一遍（防止存档里缺）
    ramfs::ensure_defaults();
    if ok {
        console::write_bytes(b"persist: loaded ");
        console::write_u64(entry_count as u64);
        console::write_bytes(b" entries\n");
    } else {
        console::write_line("persist: load incomplete");
    }
    ok
}

/// 从条目流里按字节读（跨块）。
struct Reader {
    buf: [u8; BLOCK_SIZE],
    pos: usize,
    len: usize,
    block: usize,
}

impl Reader {
    fn new() -> Self {
        Reader {
            buf: [0; BLOCK_SIZE],
            pos: 0,
            len: 0,
            block: 1,
        }
    }

    fn next_block(&mut self) -> bool {
        if !blk::read_block(self.block, &mut self.buf) {
            return false;
        }
        self.block += 1;
        self.pos = 0;
        self.len = BLOCK_SIZE;
        true
    }

    fn read_exact(&mut self, out: &mut [u8], sum: &mut u32) -> bool {
        let mut off = 0usize;
        while off < out.len() {
            if self.pos == self.len {
                if !self.next_block() {
                    return false;
                }
            }
            let n = core::cmp::min(out.len() - off, self.len - self.pos);
            out[off..off + n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
            *sum = sum.wrapping_add(out[off..off + n].iter().fold(0u32, |a, &b| a.wrapping_add(b as u32)));
            self.pos += n;
            off += n;
        }
        true
    }
}

/// 给编译用的占位（防止未用告警）。
pub fn _unused() {
    let _ = Stream {
        len: 0,
        block: 0,
        checksum: 0,
    };
}
