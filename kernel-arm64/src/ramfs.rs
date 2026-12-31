//! G16：可写内存文件系统（ramfs）——给 apk 写配置、数据库、缓存和解包用。
//!
//! 设计目标：简单、够用。没有持久化（重启清空），全部在内存里：
//! - 固定 96 个条目（文件/目录/符号链接），路径存全路径（最多 96 字节）；
//! - 文件内容按 4 KiB 块链表存放，块从 8 MiB 的静态池里分配/回收；
//! - 目录就是“路径是 dir + '/' 开头、且后面没有别的 '/'”的条目。
//!
//! 和内核只读内嵌文件表（fs.rs）是两层：查找时先查 ramfs，再退回只读表。
//! fd_file 编码：ramfs 文件用 0x20..0x7F（96 个），见 linux.rs。

use core::cell::UnsafeCell;

/// 最多几个条目（文件 + 目录 + 符号链接）。
pub const MAX_ENTRIES: usize = 96;
/// 路径 / 符号链接目标的最大长度。
pub const PATH_MAX: usize = 96;
/// 数据块数量（每块 4 KiB）→ 8 MiB。
pub const MAX_CHUNKS: usize = 2048;
const CHUNK: usize = 4096;
const NIL: u16 = 0xFFFF;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    None,
    File,
    Dir,
    Symlink,
}

#[derive(Clone, Copy)]
pub struct Entry {
    pub kind: Kind,
    path: [u8; PATH_MAX],
    plen: u16,
    first: u16,
    pub size: u32,
    pub mode: u16,
    target: [u8; PATH_MAX],
    tlen: u16,
}

const EMPTY: Entry = Entry {
    kind: Kind::None,
    path: [0; PATH_MAX],
    plen: 0,
    first: NIL,
    size: 0,
    mode: 0,
    target: [0; PATH_MAX],
    tlen: 0,
};

struct EntryTable(UnsafeCell<[Entry; MAX_ENTRIES]>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for EntryTable {}
static ENTRIES: EntryTable = EntryTable(UnsafeCell::new([EMPTY; MAX_ENTRIES]));

struct ChunkMeta(UnsafeCell<[u16; MAX_CHUNKS]>);
unsafe impl Sync for ChunkMeta {}
static CHUNK_NEXT: ChunkMeta = ChunkMeta(UnsafeCell::new([NIL; MAX_CHUNKS]));

struct DataPool(UnsafeCell<[[u8; CHUNK]; MAX_CHUNKS]>);
unsafe impl Sync for DataPool {}
static DATA: DataPool = DataPool(UnsafeCell::new([[0u8; CHUNK]; MAX_CHUNKS]));

struct State(UnsafeCell<(u16, u16)>); // (free_head, never_used)
unsafe impl Sync for State {}
static STATE: State = State(UnsafeCell::new((NIL, 0)));

fn entries() -> &'static mut [Entry; MAX_ENTRIES] {
    // SAFETY: 单核。
    unsafe { &mut *ENTRIES.0.get() }
}
fn chunk_next() -> &'static mut [u16; MAX_CHUNKS] {
    // SAFETY: 单核。
    unsafe { &mut *CHUNK_NEXT.0.get() }
}
fn data() -> &'static mut [[u8; CHUNK]; MAX_CHUNKS] {
    // SAFETY: 单核。
    unsafe { &mut *DATA.0.get() }
}
fn state() -> &'static mut (u16, u16) {
    // SAFETY: 单核。
    unsafe { &mut *STATE.0.get() }
}

fn alloc_chunk() -> Option<u16> {
    let st = state();
    if st.0 != NIL {
        let c = st.0;
        st.0 = chunk_next()[c as usize];
        chunk_next()[c as usize] = NIL;
        return Some(c);
    }
    if (st.1 as usize) < MAX_CHUNKS {
        let c = st.1;
        st.1 += 1;
        chunk_next()[c as usize] = NIL;
        return Some(c);
    }
    None
}

fn free_chain(mut c: u16) {
    let st = state();
    while c != NIL {
        let n = chunk_next()[c as usize];
        chunk_next()[c as usize] = st.0;
        st.0 = c;
        c = n;
    }
}

/// 初始化：清空表并建好常用目录。
pub fn init() {
    reset();
    ensure_defaults();
}

/// G21：清空所有条目与数据块（持久化加载前用）。
pub fn reset() {
    for e in entries().iter_mut() {
        *e = EMPTY;
    }
    *state() = (NIL, 0);
}

/// G21：补齐默认目录与 apk 数据库文件（幂等）。
pub fn ensure_defaults() {
    for d in [
        "/", "/bin", "/dev", "/etc", "/lib", "/proc", "/tmp", "/usr", "/var",
        "/etc/apk", "/etc/apk/keys", "/lib/apk", "/lib/apk/db", "/var/cache", "/var/cache/apk",
        "/var/log", "/var/lib",
        "/usr/bin", "/usr/lib", "/usr/share", "/usr/share/apk",
    ] {
        mkdir(d.as_bytes());
    }
    // apk 要读的数据库文件：先建空文件，让 apk 自己往里写
    for f in ["/lib/apk/db/installed", "/etc/apk/world"] {
        if let Some(i) = create(f.as_bytes(), 0o644) {
            let _ = i;
        }
    }
    if let Some(i) = create(b"/etc/apk/arch", 0o644) {
        if stat(i).map(|s| s.1).unwrap_or(0) == 0 {
            write(i, 0, b"aarch64\n");
        }
    }
}

/// G21：条目总数（给持久化遍历用）。
pub fn count() -> usize {
    entries().iter().filter(|e| e.kind != Kind::None).count()
}

/// G21：第 i 个条目（按表顺序）的信息：类型、路径、权限、大小。
pub fn entry_info(i: usize) -> Option<(Kind, &'static [u8], u16, u32)> {
    let e = &entries()[i];
    if e.kind == Kind::None {
        return None;
    }
    Some((e.kind, &e.path[..e.plen as usize], e.mode, e.size))
}

/// G21：第 i 个条目的符号链接目标（非符号链接返回空）。
pub fn entry_target(i: usize) -> &'static [u8] {
    let e = &entries()[i];
    if e.kind == Kind::Symlink {
        &e.target[..e.tlen as usize]
    } else {
        &[]
    }
}

/// 规范化路径：必须是绝对路径；折叠 "//"、"."、".."。
pub fn normalize(path: &[u8], out: &mut [u8; PATH_MAX]) -> Option<usize> {
    if path.is_empty() || path[0] != b'/' {
        return None;
    }
    let mut starts = [0u16; 16];
    let mut depth = 0usize;
    let mut olen = 0usize;
    let mut i = 0usize;
    while i < path.len() {
        while i < path.len() && path[i] == b'/' {
            i += 1;
        }
        if i >= path.len() {
            break;
        }
        let s = i;
        while i < path.len() && path[i] != b'/' {
            i += 1;
        }
        let comp = &path[s..i];
        if comp == b"." {
            continue;
        }
        if comp == b".." {
            if depth > 0 {
                depth -= 1;
                olen = starts[depth] as usize;
            }
            continue;
        }
        if depth >= 16 || olen + 1 + comp.len() > PATH_MAX {
            return None;
        }
        starts[depth] = olen as u16;
        out[olen] = b'/';
        olen += 1;
        out[olen..olen + comp.len()].copy_from_slice(comp);
        olen += comp.len();
        depth += 1;
    }
    if olen == 0 {
        out[0] = b'/';
        olen = 1;
    }
    Some(olen)
}

/// 查条目（不跟随符号链接）。
pub fn find_raw(path: &[u8]) -> Option<usize> {
    for (i, e) in entries().iter().enumerate() {
        if e.kind != Kind::None && &e.path[..e.plen as usize] == path {
            return Some(i);
        }
    }
    None
}

/// 查条目（跟随最后一级符号链接，最多 8 层）。
pub fn find(path: &[u8]) -> Option<usize> {
    let mut cur = [0u8; PATH_MAX];
    if path.len() > PATH_MAX {
        return None;
    }
    cur[..path.len()].copy_from_slice(path);
    let mut cur_len = path.len();
    for _ in 0..8 {
        let idx = find_raw(&cur[..cur_len])?;
        let e = entries()[idx];
        if e.kind != Kind::Symlink {
            return Some(idx);
        }
        // 拼出目标：绝对路径直接用，相对路径相对当前目录
        let tgt = &e.target[..e.tlen as usize];
        let mut buf = [0u8; PATH_MAX];
        let blen;
        if !tgt.is_empty() && tgt[0] == b'/' {
            if tgt.len() > PATH_MAX {
                return None;
            }
            buf[..tgt.len()].copy_from_slice(tgt);
            blen = tgt.len();
        } else {
            // 目录部分
            let mut slash = 0usize;
            for k in 0..cur_len {
                if cur[k] == b'/' {
                    slash = k;
                }
            }
            if slash + 1 + tgt.len() > PATH_MAX {
                return None;
            }
            buf[..slash + 1].copy_from_slice(&cur[..slash + 1]);
            buf[slash + 1..slash + 1 + tgt.len()].copy_from_slice(tgt);
            blen = slash + 1 + tgt.len();
        }
        let mut norm = [0u8; PATH_MAX];
        // 注意：只规范化有效的 blen 字节，不能把缓冲尾部的 0 当成路径的一部分
        let n = match normalize(&buf[..blen], &mut norm) {
            Some(n) => n,
            None => {
                return None;
            }
        };
        cur[..n].copy_from_slice(&norm[..n]);
        cur_len = n;
    }
    None
}

fn alloc_entry() -> Option<usize> {
    entries().iter().position(|e| e.kind == Kind::None)
}

fn set_path(e: &mut Entry, path: &[u8]) {
    let n = core::cmp::min(path.len(), PATH_MAX);
    e.path[..n].copy_from_slice(&path[..n]);
    e.plen = n as u16;
}

/// 父目录路径（用于“父目录必须存在”的检查）。
fn parent_of(path: &[u8]) -> &[u8] {
    let mut slash = 0usize;
    for i in 0..path.len() {
        if path[i] == b'/' {
            slash = i;
        }
    }
    if slash == 0 {
        b"/"
    } else {
        &path[..slash]
    }
}

fn parent_exists(path: &[u8]) -> bool {
    let p = parent_of(path);
    if p == b"/" {
        return true;
    }
    match find(p) {
        Some(i) => entries()[i].kind == Kind::Dir,
        None => crate::fs::is_dir(p),
    }
}

/// 这个路径是不是目录（ramfs 或只读层）。
pub fn is_dir(path: &[u8]) -> bool {
    match find(path) {
        Some(i) => entries()[i].kind == Kind::Dir,
        None => crate::fs::is_dir(path),
    }
}

/// 建目录（父目录必须存在；已存在则成功）。
pub fn mkdir(path: &[u8]) -> i64 {
    if path == b"/" {
        return 0;
    }
    if find_raw(path).is_some() {
        return 0;
    }
    if !parent_exists(path) {
        return -2; // ENOENT
    }
    match alloc_entry() {
        Some(i) => {
            let e = &mut entries()[i];
            *e = EMPTY;
            e.kind = Kind::Dir;
            e.mode = 0o755;
            set_path(e, path);
            0
        }
        None => -28, // ENOSPC
    }
}

/// 创建文件（O_CREAT）。已存在则返回它的索引。
pub fn create(path: &[u8], mode: u16) -> Option<usize> {
    if let Some(i) = find_raw(path) {
        if entries()[i].kind == Kind::File {
            return Some(i);
        }
        return None;
    }
    if !parent_exists(path) {
        return None;
    }
    let i = alloc_entry()?;
    let e = &mut entries()[i];
    *e = EMPTY;
    e.kind = Kind::File;
    e.mode = mode & 0o7777;
    set_path(e, path);
    Some(i)
}

/// 建符号链接。
pub fn symlink(target: &[u8], path: &[u8]) -> i64 {
    if find_raw(path).is_some() {
        return -17; // EEXIST
    }
    if !parent_exists(path) {
        return -2;
    }
    match alloc_entry() {
        Some(i) => {
            let e = &mut entries()[i];
            *e = EMPTY;
            e.kind = Kind::Symlink;
            e.mode = 0o777;
            let n = core::cmp::min(target.len(), PATH_MAX);
            e.target[..n].copy_from_slice(&target[..n]);
            e.tlen = n as u16;
            set_path(e, path);
            0
        }
        None => -28,
    }
}

/// 读符号链接目标。
pub fn readlink(path: &[u8]) -> Option<&'static [u8]> {
    let i = find_raw(path)?;
    let e = &entries()[i];
    if e.kind != Kind::Symlink {
        return None;
    }
    Some(&e.target[..e.tlen as usize])
}

/// 删除文件或空目录（不跟随符号链接）。
pub fn unlink(path: &[u8], rmdir: bool) -> i64 {
    let i = match find_raw(path) {
        Some(i) => i,
        None => return -2,
    };
    let kind = entries()[i].kind;
    if rmdir {
        if kind != Kind::Dir {
            return -20; // ENOTDIR
        }
        // 目录必须为空
        if dir_count(path) > 0 {
            return -39; // ENOTEMPTY
        }
    } else if kind == Kind::Dir {
        return -21; // EISDIR
    }
    let e = &mut entries()[i];
    if e.kind == Kind::File {
        free_chain(e.first);
    }
    *e = EMPTY;
    0
}

/// 重命名。
pub fn rename(old: &[u8], new: &[u8]) -> i64 {
    let i = match find_raw(old) {
        Some(i) => i,
        None => return -2,
    };
    if let Some(ti) = find_raw(new) {
        if ti == i {
            return 0; // 自己改自己名字：不用动
        }
        // 目标已存在：文件覆盖（先删掉旧的），目录不覆盖
        if entries()[ti].kind == Kind::Dir {
            return -21; // EISDIR
        }
        let e = &mut entries()[ti];
        if e.kind == Kind::File {
            free_chain(e.first);
        }
        *e = EMPTY;
    }
    if !parent_exists(new) {
        return -2;
    }
    let mut e = entries()[i];
    set_path(&mut e, new);
    entries()[i] = e;
    0
}

/// 截断文件到 len 字节。
pub fn truncate(idx: usize, len: u32) {
    let e = &mut entries()[idx];
    if e.kind != Kind::File {
        return;
    }
    // 释放超出 len 的块
    if len == 0 {
        free_chain(e.first);
        e.first = NIL;
        e.size = 0;
        return;
    }
    // 遍历到第 len/CHUNK 块，保留它（可能部分保留），释放后面的链
    let mut cur = e.first;
    let mut n = 0u32;
    let mut prev = NIL;
    while cur != NIL && n < len {
        let next = chunk_next()[cur as usize];
        if n + CHUNK as u32 > len {
            // 这个块保留（可能只保留一部分），释放后面的
            free_chain(next);
            chunk_next()[cur as usize] = NIL;
            break;
        }
        prev = cur;
        cur = next;
        n += CHUNK as u32;
    }
    let _ = prev;
    e.size = len;
}

/// 读文件（返回读到的字节数）。
pub fn read(idx: usize, off: u32, buf: &mut [u8]) -> usize {
    let e = entries()[idx];
    if e.kind != Kind::File || off >= e.size {
        return 0;
    }
    let want = core::cmp::min(buf.len() as u32, e.size - off) as usize;
    let mut got = 0usize;
    let mut chunk_no = off / CHUNK as u32;
    let mut in_chunk = (off % CHUNK as u32) as usize;
    let mut cur = e.first;
    let mut k = 0u32;
    while k < chunk_no && cur != NIL {
        cur = chunk_next()[cur as usize];
        k += 1;
    }
    while got < want && cur != NIL {
        let d = &data()[cur as usize];
        let n = core::cmp::min(want - got, CHUNK - in_chunk);
        buf[got..got + n].copy_from_slice(&d[in_chunk..in_chunk + n]);
        got += n;
        in_chunk = 0;
        cur = chunk_next()[cur as usize];
    }
    let _ = &mut chunk_no;
    got
}

/// 写文件（返回写入的字节数；空间不够时返回已写入的）。
pub fn write(idx: usize, off: u32, buf: &[u8]) -> usize {
    let e = &mut entries()[idx];
    if e.kind != Kind::File {
        return 0;
    }
    let mut written = 0usize;
    let mut chunk_no = off / CHUNK as u32;
    let mut in_chunk = (off % CHUNK as u32) as usize;
    // 走到第 chunk_no 块（不够就补块）
    let mut cur = e.first;
    let mut prev = NIL;
    let mut k = 0u32;
    while k < chunk_no {
        if cur == NIL {
            // 需要补一块
            match alloc_chunk() {
                Some(c) => {
                    if prev == NIL {
                        e.first = c;
                    } else {
                        chunk_next()[prev as usize] = c;
                    }
                    cur = c;
                }
                None => return written,
            }
        }
        prev = cur;
        cur = chunk_next()[cur as usize];
        k += 1;
    }
    // 现在 prev 是第 chunk_no-1 块，cur 是第 chunk_no 块（可能 NIL）
    while written < buf.len() {
        if cur == NIL {
            match alloc_chunk() {
                Some(c) => {
                    if prev == NIL {
                        e.first = c;
                    } else {
                        chunk_next()[prev as usize] = c;
                    }
                    cur = c;
                }
                None => break,
            }
        }
        let d = &mut data()[cur as usize];
        let n = core::cmp::min(buf.len() - written, CHUNK - in_chunk);
        d[in_chunk..in_chunk + n].copy_from_slice(&buf[written..written + n]);
        written += n;
        in_chunk = 0;
        prev = cur;
        cur = chunk_next()[cur as usize];
    }
    let end = off + written as u32;
    if end > e.size {
        e.size = end;
    }
    written
}

/// 取条目的路径（'static 切片，给目录 fd 表用）。
pub fn path_of(idx: usize) -> &'static [u8] {
    let e = &entries()[idx];
    &e.path[..e.plen as usize]
}

/// 取条目的信息（类型、大小、权限）。
pub fn stat(idx: usize) -> Option<(Kind, u32, u16)> {
    let e = &entries()[idx];
    if e.kind == Kind::None {
        return None;
    }
    Some((e.kind, e.size, e.mode))
}

/// 目录里的条目数（ramfs 自己的，不含只读层）。
pub fn dir_count(dir: &[u8]) -> usize {
    let mut n = 0;
    for e in entries().iter() {
        if e.kind == Kind::None {
            continue;
        }
        let p = &e.path[..e.plen as usize];
        if is_child(dir, p) {
            n += 1;
        }
    }
    n
}

/// 取目录第 idx 个条目（名字 + 类型）。
pub fn dir_entry(dir: &[u8], idx: usize) -> Option<(&'static [u8], Kind)> {
    let mut n = 0;
    for e in entries().iter() {
        if e.kind == Kind::None {
            continue;
        }
        let p = &e.path[..e.plen as usize];
        if is_child(dir, p) {
            if n == idx {
                let name_start = if dir == b"/" { 1 } else { dir.len() + 1 };
                return Some((&p[name_start..], e.kind));
            }
            n += 1;
        }
    }
    None
}

/// p 是不是 dir 的直接子项（dir 是 "/" 或 p 以 "dir/" 开头且后面没有 '/'）。
fn is_child(dir: &[u8], p: &[u8]) -> bool {
    if dir == b"/" {
        return p.len() > 1 && p[0] == b'/' && !p[1..].contains(&b'/');
    }
    if p.len() <= dir.len() + 1 {
        return false;
    }
    if &p[..dir.len()] != dir || p[dir.len()] != b'/' {
        return false;
    }
    !p[dir.len() + 1..].contains(&b'/')
}
