//! G10：Linux ABI 兼容层（最小）。
//!
//! Linux 任务的系统调用约定（aarch64）：
//! - 调用号在 `x8`，参数在 `x0`–`x5`，返回值在 `x0`（负数是 `-errno`）。
//! 我们直接在内核里分发（“热路径进内核”的第一步）：Linux 程序用 `svc #0` 进来，
//! 这里按 Linux 的调用号处理，而不是 plainkernel 的原生调用号。
//!
//! 目前只实现了让静态 musl hello world 跑起来所需的最小集合；未知调用打印一次并返回 -ENOSYS。

use core::sync::atomic::{AtomicU64, Ordering};
use core::cell::UnsafeCell;

use crate::console;
use crate::fs;
use crate::mm::pagetable;
use crate::task;
use crate::task::TaskState;
use crate::trap::TrapFrame;

const ENOSYS: i64 = -38;
const EINVAL: i64 = -22;
const ENOMEM: i64 = -12;
const EBADF: i64 = -9;
const ENOTTY: i64 = -25;
const ENOENT: i64 = -2;
const EPERM: i64 = -1;
const EFAULT: i64 = -14;
const EAGAIN: i64 = -11;
const EAFNOSUPPORT: i64 = -97;
const EOPNOTSUPP: i64 = -95;
const ENOTSOCK: i64 = -88;
const ENOTCONN: i64 = -107;
const EISCONN: i64 = -106;
const EINPROGRESS: i64 = -115;
const ECONNRESET: i64 = -104;
const ENFILE: i64 = -23;
const ENETUNREACH: i64 = -101;

/// 已报告过“未实现”的调用号位图（最多 1024 个）。
static REPORTED: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
/// 调试开关：打印每个 Linux 系统调用（G10 调通前打开）。
const DEBUG_LINUX: bool = true;

fn report_unknown(nr: u64) {
    let idx = (nr / 64) as usize;
    if idx < REPORTED.len() {
        let bit = 1u64 << (nr % 64);
        if REPORTED[idx].fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            console::write_bytes(b"linux: unimplemented syscall ");
            console::write_u64(nr);
            console::write_bytes(b"\n");
        }
    }
}

fn l0_of_current() -> usize {
    task::task_at(task::current_slot()).l0
}

fn check_buf(l0: usize, ptr: usize, len: usize) -> bool {
    pagetable::linux_range_ok(l0, ptr, len)
}

/// 读一个用户指针数组（argv/envp）：最多 8 项，每项 ≤127 字节。返回项数。
fn read_str_array(
    l0: usize,
    ptr: usize,
    bufs: &mut [[u8; 128]; 8],
    lens: &mut [usize; 8],
) -> usize {
    if ptr == 0 {
        return 0;
    }
    let mut count = 0usize;
    while count < 8 {
        let mut raw = [0u8; 8];
        if !copy_from_user(l0, ptr + count * 8, &mut raw) {
            break;
        }
        let p = u64::from_le_bytes(raw) as usize;
        if p == 0 {
            break;
        }
        let mut i = 0usize;
        while i < 127 {
            let pa = match pagetable::linux_user_phys(l0, p + i) {
                Some(pa) => pa,
                None => break,
            };
            // SAFETY: pa 是已映射的用户页。
            let b = unsafe { *(pa as *const u8) };
            if b == 0 {
                break;
            }
            bufs[count][i] = b;
            i += 1;
        }
        lens[count] = i;
        count += 1;
    }
    count
}

/// 从用户内存读一个以 NUL 结尾的路径（最多 255 字节）。返回长度（不含 NUL）。
fn read_user_path(l0: usize, ptr: usize, out: &mut [u8; 256]) -> Option<usize> {
    let mut i = 0usize;
    while i < out.len() {
        let pa = pagetable::linux_user_phys(l0, ptr + i)?;
        // SAFETY: pa 是已映射的用户页（逐页翻译）。
        let b = unsafe { *(pa as *const u8) };
        if b == 0 {
            return Some(i);
        }
        out[i] = b;
        i += 1;
    }
    None
}

/// 分配一个 fd（3..16）。
/// G16：读用户路径并规范化成绝对路径（返回规范化缓冲和长度）。
fn read_path_abs(l0: usize, ptr: usize) -> Option<([u8; 96], usize)> {
    let mut path = [0u8; 256];
    let n = read_user_path(l0, ptr, &mut path)?;
    let mut norm = [0u8; 96];
    let m = crate::ramfs::normalize(&path[..n], &mut norm)?;
    Some((norm, m))
}

/// G16：读用户路径并规范化成绝对路径，支持相对路径（相对 `dirfd`；AT_FDCWD=-100 当 "/"）。
/// apk 解包时大量使用相对路径（相对已打开的目录 fd）。
fn read_path_at(l0: usize, dirfd: i64, ptr: usize) -> Option<([u8; 96], usize)> {
    let mut path = [0u8; 256];
    let n = read_user_path(l0, ptr, &mut path)?;
    let mut full = [0u8; 256];
    let flen;
    if n > 0 && path[0] == b'/' {
        full[..n].copy_from_slice(&path[..n]);
        flen = n;
    } else {
        let base: &[u8] = if dirfd == -100 {
            b"/"
        } else if dirfd >= 3 && dirfd < 16 {
            let dfi = task::task_at(task::current_slot()).fd_file[dirfd as usize];
            if is_dir_fd(dfi) {
                dir_path(dfi).unwrap_or(b"/")
            } else {
                b"/"
            }
        } else {
            b"/"
        };
        let need = base.len() + 1 + n;
        if need > full.len() {
            return None;
        }
        full[..base.len()].copy_from_slice(base);
        full[base.len()] = b'/';
        full[base.len() + 1..need].copy_from_slice(&path[..n]);
        flen = need;
    }
    let mut norm = [0u8; 96];
    let m = crate::ramfs::normalize(&full[..flen], &mut norm)?;
    Some((norm, m))
}

fn fd_alloc(t: &mut task::Task) -> Option<usize> {
    for fd in 3..16usize {
        if t.fd_file[fd] == 0xFF {
            return Some(fd);
        }
    }
    None
}

/// 往用户内存写一个 aarch64 的 `struct stat`（128 字节）。
fn write_stat(l0: usize, buf: usize, mode: u32, size: u64) {
    let mut st = [0u8; 128];
    st[16..20].copy_from_slice(&mode.to_le_bytes());
    st[20..24].copy_from_slice(&1u32.to_le_bytes()); // st_nlink
    st[48..56].copy_from_slice(&size.to_le_bytes());
    st[56..60].copy_from_slice(&4096u32.to_le_bytes()); // st_blksize
    write_user(l0, buf, &st);
}

/// G11：内嵌目录路径表（fd_file 的高位 0x80 用来标记“这是目录”：0x80..0xBF）。
/// G16：后面追加了 ramfs 里要用到的目录（/tmp、/usr、/var 等）。
const DIR_PATHS: &[&[u8]] = &[
    b"/", b"/bin", b"/dev", b"/etc", b"/lib", b"/proc", b"/proc/self",
    b"/tmp", b"/usr", b"/usr/bin", b"/usr/lib", b"/usr/share", b"/usr/share/apk",
    b"/var", b"/var/cache", b"/var/cache/apk", b"/etc/apk", b"/etc/apk/keys",
    b"/etc/ssl", b"/etc/ssl/certs", b"/lib/apk", b"/lib/apk/db", b"/usr/share/apk/keys",
];

fn dir_index(path: &[u8]) -> Option<usize> {
    DIR_PATHS.iter().position(|p| *p == path)
}

/// G16：动态目录表（ramfs 里的目录，比如 /tmp、/var/cache/apk）。
/// 目录 fd 的编码是 0x80 | (DIR_PATHS.len() + 动态槽号)，最多 64 个目录槽。
struct DirTable(UnsafeCell<[&'static [u8]; 44]>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for DirTable {}
static DIR_TABLE: DirTable = DirTable(UnsafeCell::new([b""; 44]));

fn dir_table() -> &'static mut [&'static [u8]; 44] {
    // SAFETY: 单核。
    unsafe { &mut *DIR_TABLE.0.get() }
}

/// 给目录路径分配/查找目录槽。返回 fd_file 编码（0x80 | idx）。
fn dir_slot_for(path: &[u8]) -> Option<u8> {
    if let Some(i) = DIR_PATHS.iter().position(|p| *p == path) {
        return Some(0x80 | i as u8);
    }
    // ramfs 里的目录：路径要 'static（用 ramfs 条目自己的存储）
    let ridx = crate::ramfs::find(path)?;
    let sp = crate::ramfs::path_of(ridx);
    let t = dir_table();
    for (i, p) in t.iter().enumerate() {
        if !p.is_empty() && *p == sp {
            return Some(0x80 | (DIR_PATHS.len() + i) as u8);
        }
    }
    for (i, p) in t.iter_mut().enumerate() {
        if p.is_empty() {
            *p = sp;
            return Some(0x80 | (DIR_PATHS.len() + i) as u8);
        }
    }
    None
}

/// 路径的父目录（"/a/b" → "/a"，"/a" → "/"）。
fn parent_of_path(p: &[u8]) -> &[u8] {
    let mut slash = 0usize;
    for i in 0..p.len() {
        if p[i] == b'/' {
            slash = i;
        }
    }
    if slash == 0 {
        b"/"
    } else {
        &p[..slash]
    }
}

/// 由目录 fd 的 fd_file 取目录路径。
fn dir_path(fi: u8) -> Option<&'static [u8]> {
    let idx = (fi & 0x3f) as usize;
    if idx < DIR_PATHS.len() {
        Some(DIR_PATHS[idx])
    } else {
        let j = idx - DIR_PATHS.len();
        let t = dir_table();
        if j < t.len() && !t[j].is_empty() {
            Some(t[j])
        } else {
            None
        }
    }
}

fn is_dir_fd(fi: u8) -> bool {
    fi >= 0x80 && fi < 0xC0
}

/// G11：socket fd 的 fd_file 编码是 0xC0..0xC7（见 net.rs）；0xFF 是“空 fd”，不算。
fn is_sock_fd(fi: u8) -> bool {
    fi >= crate::net::SOCK_FD_BASE && fi < crate::net::SOCK_FD_BASE + 8
}

/// 写一个 linux_dirent64（d_ino、d_off、d_reclen、d_type、名字、NUL，8 字节对齐）。
fn write_dirent(l0: usize, buf: usize, ino: u64, off: i64, dtype: u8, name: &[u8]) -> usize {
    let reclen = (19 + name.len() + 1 + 7) & !7;
    let mut rec = [0u8; 280];
    rec[0..8].copy_from_slice(&ino.to_le_bytes());
    rec[8..16].copy_from_slice(&off.to_le_bytes());
    rec[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
    rec[18] = dtype;
    rec[19..19 + name.len()].copy_from_slice(name);
    write_user(l0, buf, &rec[..reclen]);
    reclen
}

/// G11：socket 写（把用户缓冲分块拷进内核，再交给 net::tcp_send）。
fn sock_write(fi: u8, l0: usize, buf: usize, len: usize) -> i64 {
    if len > 65536 || !check_buf(l0, buf, len) {
        return EFAULT;
    }
    let mut off = 0usize;
    let mut total = 0usize;
    while off < len {
        let n = core::cmp::min(len - off, 1024);
        let mut tmp = [0u8; 1024];
        if !copy_from_user(l0, buf + off, &mut tmp[..n]) {
            return if total > 0 { total as i64 } else { EFAULT };
        }
        let r = crate::net::sock_send(fi, &tmp[..n]);
        if r < 0 {
            return if total > 0 { total as i64 } else { r };
        }
        if r == 0 {
            break;
        }
        total += r as usize;
        off += r as usize;
    }
    total as i64
}

/// G16：写可写 ramfs 文件（处理 O_APPEND 和文件位置）。
/// 注意：不能限制 len 的大小——apk 解包时是整块写大文件的（几百 KB）。
fn ramfs_write(fi: u8, cur: usize, l0: usize, buf: usize, len: usize, fd: usize) -> i64 {
    if !check_buf(l0, buf, len) {
        return EFAULT;
    }
    let idx = (fi - RAMFS_FD_BASE) as usize;
    let t = task::task_at(cur);
    let append = t.fd_flags[fd] & 1 != 0;
    let mut off = if append {
        match crate::ramfs::stat(idx) {
            Some((_, size, _)) => size,
            None => return EBADF,
        }
    } else {
        t.fd_pos[fd] as u32
    };
    let mut done = 0usize;
    while done < len {
        let n = core::cmp::min(len - done, 1024);
        let mut tmp = [0u8; 1024];
        if !copy_from_user(l0, buf + done, &mut tmp[..n]) {
            return if done > 0 { done as i64 } else { EFAULT };
        }
        let w = crate::ramfs::write(idx, off, &tmp[..n]);
        done += w;
        off += w as u32;
        if w < n {
            break;
        }
    }
    t.fd_pos[fd] = off as usize;
    done as i64
}

/// G11：带目的地址的 socket 写（UDP sendto 用）。
fn sock_write_to(fi: u8, l0: usize, buf: usize, len: usize, ip: [u8; 4], port: u16) -> i64 {
    if len > 65536 || !check_buf(l0, buf, len) {
        return EFAULT;
    }
    let mut off = 0usize;
    let mut total = 0usize;
    while off < len {
        let n = core::cmp::min(len - off, 1024);
        let mut tmp = [0u8; 1024];
        if !copy_from_user(l0, buf + off, &mut tmp[..n]) {
            return if total > 0 { total as i64 } else { EFAULT };
        }
        let r = crate::net::sock_send_dest(fi, ip, port, &tmp[..n]);
        if r < 0 {
            return if total > 0 { total as i64 } else { r };
        }
        if r == 0 {
            break;
        }
        total += r as usize;
        off += r as usize;
    }
    total as i64
}

/// G11：socket 读（从 net::tcp_recv 拿到数据，再写进用户缓冲）。`nb` = 非阻塞。
fn sock_read(fi: u8, l0: usize, buf: usize, len: usize, nb: bool) -> i64 {
    if len == 0 {
        return 0;
    }
    if !check_buf_writable(l0, buf, len) {
        return EFAULT;
    }
    let n = core::cmp::min(len, 1024);
    let mut tmp = [0u8; 1024];
    let r = if nb {
        crate::net::sock_recv_nb(fi, &mut tmp[..n])
    } else {
        crate::net::sock_recv(fi, &mut tmp[..n])
    };
    if r > 0 {
        write_user(l0, buf, &tmp[..r as usize]);
    }
    r
}

/// G11：读用户给的 sockaddr_in（16 字节：family u16、port BE、addr 4 字节、8 字节零）。
fn read_sockaddr_in(l0: usize, ptr: usize, len: usize) -> Option<([u8; 4], u16)> {
    if ptr == 0 || len < 8 || !check_buf(l0, ptr, 8) {
        return None;
    }
    let mut raw = [0u8; 8];
    if !copy_from_user(l0, ptr, &mut raw) {
        return None;
    }
    let family = u16::from_le_bytes([raw[0], raw[1]]);
    if family != 2 {
        return None; // 只支持 AF_INET
    }
    let port = u16::from_be_bytes([raw[2], raw[3]]);
    Some(([raw[4], raw[5], raw[6], raw[7]], port))
}

/// G11：一个 pollfd 现在是否就绪。返回 revents 位（POLLIN=1、POLLOUT=4、POLLHUP=0x10）。
fn pollfd_ready(cur: usize, fd: i64) -> u16 {
    let t = task::task_at(cur);
    let fi = if fd >= 0 && fd < 16 {
        t.fd_file[fd as usize]
    } else {
        0xFF
    };
    if is_sock_fd(fi) {
        let mut rev = 0u16;
        if crate::net::tcp_readable(fi) {
            rev |= 1;
        }
        if crate::net::tcp_writable(fi) {
            rev |= 4;
        }
        rev
    } else if is_pipe_fd(fi) {
        let pid = ((fi - PIPE_FD_BASE) >> 1) as usize;
        let p = &pipes()[pid];
        if (fi & 1) == 1 {
            if p.readers == 0 {
                0x10
            } else if p.len < PIPE_BUF_SIZE {
                4
            } else {
                0
            }
        } else if p.len > 0 {
            1
        } else if p.writers == 0 {
            0x10
        } else {
            0
        }
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// G11：管道（pipe2）——给 busybox shell 的 "cmd | cmd" 用
// ---------------------------------------------------------------------------

/// fd_file 里管道 fd 的编码：0xE0 | (id << 1) | is_write（G16 起从 0x40 挪到 0xE0，
/// 把 0x20..0x7F 让给可写 ramfs 文件）。
const PIPE_FD_BASE: u8 = 0xE0;
const PIPE_FD_END: u8 = 0xF0;
const MAX_PIPES: usize = 8;
const PIPE_BUF_SIZE: usize = 1024;

/// G16：可写 ramfs 文件的 fd_file 编码：0x20..0x7F（96 个，对应 ramfs 条目号 0..95）。
const RAMFS_FD_BASE: u8 = 0x20;
const RAMFS_FD_COUNT: usize = 96;

#[derive(Clone, Copy)]
struct Pipe {
    buf: [u8; PIPE_BUF_SIZE],
    head: usize,
    len: usize,
    readers: u8,
    writers: u8,
    /// 阻塞等数据的任务槽位（usize::MAX = 没有）。
    waiter: usize,
}

impl Pipe {
    const EMPTY: Pipe = Pipe {
        buf: [0; PIPE_BUF_SIZE],
        head: 0,
        len: 0,
        readers: 0,
        writers: 0,
        waiter: usize::MAX,
    };
}

struct PipeTable(UnsafeCell<[Pipe; MAX_PIPES]>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for PipeTable {}

static PIPES: PipeTable = PipeTable(UnsafeCell::new([Pipe::EMPTY; MAX_PIPES]));

fn pipes() -> &'static mut [Pipe; MAX_PIPES] {
    // SAFETY: 单核；系统调用路径独占访问。
    unsafe { &mut *PIPES.0.get() }
}

fn is_pipe_fd(fi: u8) -> bool {
    fi >= PIPE_FD_BASE && fi < PIPE_FD_END
}

/// G16：这个 fd_file 是不是可写 ramfs 文件（0x20..0x7F）。
fn is_ramfs_fd(fi: u8) -> bool {
    fi >= RAMFS_FD_BASE && fi < RAMFS_FD_BASE + RAMFS_FD_COUNT as u8
}

/// 从管道读数据到用户缓冲（尽量多读），返回读到的字节数。
fn pipe_read_into(pid: usize, l0: usize, buf: usize, len: usize) -> usize {
    let p = &mut pipes()[pid];
    let n = core::cmp::min(len, p.len);
    for i in 0..n {
        let b = p.buf[(p.head + i) % PIPE_BUF_SIZE];
        write_user(l0, buf + i, &[b]);
    }
    p.head = (p.head + n) % PIPE_BUF_SIZE;
    p.len -= n;
    n
}

/// 写管道；返回写入字节数（空间满时可能少于 len）。
fn pipe_write_from(pid: usize, l0: usize, buf: usize, len: usize) -> usize {
    let p = &mut pipes()[pid];
    let space = PIPE_BUF_SIZE - p.len;
    let n = core::cmp::min(len, space);
    for i in 0..n {
        let mut b = [0u8; 1];
        if let Some(pa) = pagetable::linux_user_phys(l0, buf + i) {
            // SAFETY: pa 是已映射的用户页。
            b[0] = unsafe { *(pa as *const u8) };
        }
        let tail = (p.head + p.len) % PIPE_BUF_SIZE;
        p.buf[tail] = b[0];
        p.len += 1;
    }
    // 唤醒等数据的任务：把数据直接写进它的用户缓冲
    let w = p.waiter;
    if w != usize::MAX && p.len > 0 {
        let wt = task::task_at(w);
        if wt.state == TaskState::Blocked {
            let wn = core::cmp::min(p.len, wt.pipe_wait_len);
            let got = pipe_read_into(pid, wt.l0, wt.pipe_wait_buf, wn);
            wt.pipe_wait_buf = usize::MAX;
            wt.state = TaskState::Ready;
            wt.pending_result = Some((got as u64, 0));
        }
        p.waiter = usize::MAX;
    }
    n
}

/// 写目标必须可写（G10 审查：只查 EL0 可读会绕过用户页只读保护）。
fn check_buf_writable(l0: usize, ptr: usize, len: usize) -> bool {
    pagetable::linux_range_writable(l0, ptr, len)
}

/// 从 Linux 用户内存逐页拷贝到内核缓冲（跨页时物理页不一定连续，不能直接切片）。
/// 返回 false 表示某页没有映射（调用方返回 -EFAULT，而不是 panic）。
fn copy_from_user(l0: usize, ptr: usize, dst: &mut [u8]) -> bool {
    let mut off = 0usize;
    while off < dst.len() {
        let va = ptr + off;
        let pa = match pagetable::linux_user_phys(l0, va) {
            Some(p) => p,
            None => return false,
        };
        let n = core::cmp::min(dst.len() - off, 4096 - (va & 0xfff));
        // SAFETY: pa 是已映射的用户页（调用前已 check_buf 确认 EL0 可访问）。
        unsafe {
            core::ptr::copy_nonoverlapping(pa as *const u8, dst.as_mut_ptr().add(off), n);
        }
        off += n;
    }
    true
}

/// 空闲物理页够不够再映射 `pages` 个用户页（还要留出页表页）。
fn ensure_free(pages: usize) -> bool {
    let need = pages + pages / 512 + 8;
    crate::mm::free_pages() >= need
}

fn write_user(l0: usize, ptr: usize, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        if let Some(pa) = pagetable::linux_user_phys(l0, ptr + i) {
            // SAFETY: 已通过 check_buf 确认映射。
            unsafe { *(pa as *mut u8) = b };
        }
    }
}

fn write_u64_user(l0: usize, ptr: usize, v: u64) {
    write_user(l0, ptr, &v.to_le_bytes());
}

/// 处理一次来自 Linux 任务的系统调用。返回 true 表示需要重新调度。
pub fn handle(frame: &mut TrapFrame) -> bool {
    let nr = frame.regs[8];
    let cur = task::current_slot();
    let l0 = l0_of_current();
    if DEBUG_LINUX {
        console::write_bytes(b"linux: syscall ");
        console::write_u64(nr);
        console::write_bytes(b" a0=");
        console::write_hex(frame.regs[0]);
        console::write_bytes(b" a1=");
        console::write_hex(frame.regs[1]);
        console::write_bytes(b" a2=");
        console::write_hex(frame.regs[2]);
        console::write_bytes(b"\n");
    }

    let ret: i64 = match nr {
        // ---- 基本 I/O ----
        64 => {
            // write(fd, buf, len)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let len = frame.regs[2] as usize;
            let fi0 = if fd >= 0 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if is_sock_fd(fi0) {
                sock_write(fi0, l0, buf, len)
            } else if is_ramfs_fd(fi0) {
                ramfs_write(fi0, cur, l0, buf, len, fd as usize)
            } else {
            let is_pipe_w = fd >= 0 && fd < 16 && {
                let fi = task::task_at(cur).fd_file[fd as usize];
                is_pipe_fd(fi) && (fi & 1) == 1
            };
            if is_pipe_w {
                if len > 4096 || !check_buf(l0, buf, len) {
                    EFAULT
                } else {
                    let fi = task::task_at(cur).fd_file[fd as usize];
                    let pid = ((fi - PIPE_FD_BASE) >> 1) as usize;
                    pipe_write_from(pid, l0, buf, len) as i64
                }
            } else if fd == 0 {
                EBADF
            } else if fd != 1 && fd != 2 {
                EBADF
            } else if len == 0 {
                // Linux 允许 len=0 时 buf 是任意值（不检查指针）
                0
            } else if len > 4096 || !check_buf(l0, buf, len) {
                EFAULT
            } else {
                // 逐段拷贝（每次最多 512 字节，省内核栈），跨页时物理页不连续也没问题
                let mut off = 0usize;
                let mut ok = true;
                while off < len {
                    let n = core::cmp::min(len - off, 512);
                    let mut tmp = [0u8; 512];
                    if !copy_from_user(l0, buf + off, &mut tmp[..n]) {
                        ok = false;
                        break;
                    }
                    console::write_bytes(&tmp[..n]);
                    off += n;
                }
                if ok { len as i64 } else { EFAULT }
            }
            }
        }
        63 => {
            // read(fd, buf, len)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let len = frame.regs[2] as usize;
            let pipe_fi = if fd >= 0 && fd < 16 { task::task_at(cur).fd_file[fd as usize] } else { 0xFF };
            if is_sock_fd(pipe_fi) {
                let nb = fd >= 3 && fd < 16 && (task::task_at(cur).fd_flags[fd as usize] & 2) != 0;
                sock_read(pipe_fi, l0, buf, len, nb)
            } else if is_pipe_fd(pipe_fi) && (pipe_fi & 1) == 0 {
                // 管道读端
                if !check_buf_writable(l0, buf, len) {
                    EFAULT
                } else {
                    let pid = ((pipe_fi - PIPE_FD_BASE) >> 1) as usize;
                    let p = &mut pipes()[pid];
                    if p.len > 0 {
                        pipe_read_into(pid, l0, buf, len) as i64
                    } else if p.writers == 0 {
                        0 // 所有写端关闭：EOF
                    } else {
                        // 阻塞等写端送数据
                        p.waiter = cur;
                        let t = task::task_at(cur);
                        t.pipe_wait_buf = buf;
                        t.pipe_wait_len = len;
                        t.state = TaskState::Blocked;
                        frame.regs[0] = 0;
                        return true;
                    }
                }
            } else {
            if fd < 3 || fd >= 16 || !check_buf_writable(l0, buf, len) {
                if fd == 0 {
                    // G22：标准输入 = PL011 串口（给镜像里的交互 shell 用）。
                    // 阻塞轮询直到读到至少 1 个字节；回显，'\r' 换成 '\n'。
                    if len == 0 {
                        0
                    } else {
                        let mut n = 0usize;
                        loop {
                            if let Some(b) = console::read_byte() {
                                let c = if b == b'\r' { b'\n' } else { b };
                                write_user(l0, buf + n, &[c]);
                                console::write_bytes(&[c]);
                                n += 1;
                                if n >= len || c == b'\n' {
                                    break;
                                }
                            } else {
                                core::hint::spin_loop();
                            }
                        }
                        n as i64
                    }
                } else {
                    EBADF
                }
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[fd as usize];
                if fi == 0xFF {
                    EBADF
                } else if is_ramfs_fd(fi) {
                    // G16：可写 ramfs 文件
                    let idx = (fi - RAMFS_FD_BASE) as usize;
                    let mut pos = t.fd_pos[fd as usize];
                    let mut done = 0usize;
                    while done < len {
                        let n = core::cmp::min(len - done, 1024);
                        let mut tmp = [0u8; 1024];
                        let got = crate::ramfs::read(idx, pos as u32, &mut tmp[..n]);
                        if got == 0 {
                            break;
                        }
                        write_user(l0, buf + done, &tmp[..got]);
                        pos += got;
                        done += got;
                        if got < n {
                            break;
                        }
                    }
                    t.fd_pos[fd as usize] = pos;
                    done as i64
                } else if let Some(f) = fs::by_index(fi as usize) {
                    let pos = t.fd_pos[fd as usize];
                    if pos >= f.data.len() {
                        0
                    } else {
                        let n = core::cmp::min(len, f.data.len() - pos);
                        write_user(l0, buf, &f.data[pos..pos + n]);
                        t.fd_pos[fd as usize] = pos + n;
                        n as i64
                    }
                } else {
                    EBADF
                }
            }
            }
        }
        66 => {
            // writev(fd, iov, iovcnt)：每项是 (base u64, len u64)
            let fd = frame.regs[0] as i64;
            let iov = frame.regs[1] as usize;
            let iovcnt = frame.regs[2] as usize;
            let fi0 = if fd >= 0 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if is_sock_fd(fi0) {
                // busybox wget 用 writev 发 HTTP 请求：逐项写进 socket
                if iovcnt > 16 {
                    EINVAL
                } else {
                    let mut total = 0i64;
                    let mut err = 0i64;
                    for i in 0..iovcnt {
                        let ent = iov + i * 16;
                        let mut raw = [0u8; 16];
                        if !check_buf(l0, ent, 16) || !copy_from_user(l0, ent, &mut raw) {
                            err = EFAULT;
                            break;
                        }
                        let base = u64::from_le_bytes([
                            raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                        ]) as usize;
                        let len = u64::from_le_bytes([
                            raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15],
                        ]) as usize;
                        if len == 0 {
                            continue;
                        }
                        let r = sock_write(fi0, l0, base, len);
                        if r < 0 {
                            if total == 0 {
                                err = r;
                            }
                            break;
                        }
                        total += r;
                    }
                    if err != 0 {
                        err
                    } else {
                        total
                    }
                }
            } else if fd != 1 && fd != 2 {
                EBADF
            } else if iovcnt > 16 {
                EINVAL
            } else {
                let mut total = 0usize;
                let mut ok = true;
                for i in 0..iovcnt {
                    let ent = iov + i * 16;
                    let mut raw = [0u8; 16];
                    if !check_buf(l0, ent, 16) || !copy_from_user(l0, ent, &mut raw) {
                        ok = false;
                        break;
                    }
                    let base = u64::from_le_bytes([
                        raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                    ]) as usize;
                    let len = u64::from_le_bytes([
                        raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15],
                    ]) as usize;
                    let mut off = 0usize;
                    while off < len {
                        let n = core::cmp::min(len - off, 512);
                        let mut tmp = [0u8; 512];
                        if !check_buf(l0, base + off, n) || !copy_from_user(l0, base + off, &mut tmp[..n]) {
                            ok = false;
                            break;
                        }
                        console::write_bytes(&tmp[..n]);
                        off += n;
                        total += n;
                    }
                    if !ok {
                        break;
                    }
                }
                if ok { total as i64 } else { EFAULT }
            }
        }
        67 => {
            // pread64(fd, buf, count, offset)：从 offset 读，不改变文件位置
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let len = frame.regs[2] as usize;
            let off = frame.regs[3] as usize;
            if fd < 3 || fd >= 16 || !check_buf_writable(l0, buf, len) {
                EBADF
            } else {
                let fi = task::task_at(cur).fd_file[fd as usize];
                if fi == 0xFF {
                    EBADF
                } else if let Some(f) = fs::by_index(fi as usize) {
                    if off >= f.data.len() {
                        0
                    } else {
                        let n = core::cmp::min(len, f.data.len() - off);
                        write_user(l0, buf, &f.data[off..off + n]);
                        n as i64
                    }
                } else {
                    EBADF
                }
            }
        }
        71 => {
            // sendfile(out_fd, in_fd, offset_ptr, count)：从内嵌文件拷到串口
            let out_fd = frame.regs[0] as i64;
            let in_fd = frame.regs[1] as i64;
            let count = frame.regs[3] as usize;
            if out_fd != 1 && out_fd != 2 {
                EBADF
            } else if in_fd < 3 || in_fd >= 16 {
                EBADF
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[in_fd as usize];
                if fi == 0xFF || is_dir_fd(fi) {
                    EBADF
                } else if let Some(f) = fs::by_index(fi as usize) {
                    let pos = t.fd_pos[in_fd as usize];
                    let n = core::cmp::min(count, f.data.len().saturating_sub(pos));
                    console::write_bytes(&f.data[pos..pos + n]);
                    t.fd_pos[in_fd as usize] = pos + n;
                    n as i64
                } else {
                    EBADF
                }
            }
        }
        62 => {
            // lseek(fd, offset, whence)
            let fd = frame.regs[0] as i64;
            let off = frame.regs[1] as i64;
            let whence = frame.regs[2] as usize;
            if fd < 3 || fd >= 16 {
                EBADF
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[fd as usize];
                if fi == 0xFF {
                    EBADF
                } else {
                    let size = if is_ramfs_fd(fi) {
                        let idx = (fi - RAMFS_FD_BASE) as usize;
                        crate::ramfs::stat(idx).map(|(_, sz, _)| sz as i64).unwrap_or(0)
                    } else {
                        fs::by_index(fi as usize).map(|f| f.data.len()).unwrap_or(0) as i64
                    };
                    let base = match whence {
                        0 => 0,
                        1 => t.fd_pos[fd as usize] as i64,
                        2 => size,
                        _ => {
                            frame.regs[0] = EINVAL as u64;
                            return false;
                        }
                    };
                    let newpos = base + off;
                    if newpos < 0 {
                        EINVAL
                    } else {
                        t.fd_pos[fd as usize] = newpos as usize;
                        newpos
                    }
                }
            }
        }
        57 => {
            // close(fd)
            let fd = frame.regs[0] as i64;
            if fd >= 0 && fd < 16 && task::task_at(cur).fd_file[fd as usize] != 0xFF {
                let t = task::task_at(cur);
                let fi = t.fd_file[fd as usize];
                if is_pipe_fd(fi) {
                    let pid = ((fi - PIPE_FD_BASE) >> 1) as usize;
                    let p = &mut pipes()[pid];
                    if (fi & 1) == 1 {
                        p.writers = p.writers.saturating_sub(1);
                        if p.writers == 0 {
                            // 写端全关：唤醒等读的任务（EOF）
                            let w = p.waiter;
                            if w != usize::MAX {
                                let wt = task::task_at(w);
                                if wt.state == TaskState::Blocked {
                                    wt.pipe_wait_buf = usize::MAX;
                                    wt.state = TaskState::Ready;
                                    wt.pending_result = Some((0, 0));
                                }
                                p.waiter = usize::MAX;
                            }
                        }
                    } else {
                        p.readers = p.readers.saturating_sub(1);
                    }
                } else if is_sock_fd(fi) {
                    crate::net::sock_free(fi);
                }
                t.fd_file[fd as usize] = 0xFF;
                t.fd_flags[fd as usize] = 0;
                t.fd_pos[fd as usize] = 0;
                0
            } else if (0..=2).contains(&fd) {
                0
            } else {
                EBADF
            }
        }
        59 => {
            // pipe2(pipefd[2], flags)
            let ptr = frame.regs[0] as usize;
            if !check_buf_writable(l0, ptr, 8) {
                EFAULT
            } else {
                let mut id = usize::MAX;
                for i in 0..MAX_PIPES {
                    let p = pipes()[i];
                    if p.readers == 0 && p.writers == 0 && p.len == 0 {
                        id = i;
                        break;
                    }
                }
                if id == usize::MAX {
                    ENOMEM
                } else {
                    let t = task::task_at(cur);
                    let rfd = fd_alloc(t);
                    // 先占用读端 fd，否则第二次 fd_alloc 会再返回同一个 fd
                    if let Some(r) = rfd {
                        t.fd_file[r] = 0xFE;
                    }
                    let wfd = if rfd.is_some() { fd_alloc(t) } else { None };
                    match (rfd, wfd) {
                        (Some(r), Some(w)) => {
                            pipes()[id] = Pipe::EMPTY;
                            pipes()[id].readers = 1;
                            pipes()[id].writers = 1;
                            t.fd_file[r] = PIPE_FD_BASE | ((id as u8) << 1);
                            t.fd_file[w] = PIPE_FD_BASE | ((id as u8) << 1) | 1;
                            write_user(l0, ptr, &(r as u32).to_le_bytes());
                            write_user(l0, ptr + 4, &(w as u32).to_le_bytes());
                            0
                        }
                        _ => {
                            if let Some(r) = rfd {
                                t.fd_file[r] = 0xFF;
                            }
                            ENOMEM
                        }
                    }
                }
            }
        }
        23 => {
            // dup(oldfd)：找一个空 fd 复制过去
            let old = frame.regs[0] as i64;
            if old < 0 || old >= 16 {
                EBADF
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[old as usize];
                let pos = t.fd_pos[old as usize];
                let fl = t.fd_flags[old as usize];
                match fd_alloc(t) {
                    Some(fd) => {
                        t.fd_file[fd] = fi;
                        t.fd_pos[fd] = pos;
                        t.fd_flags[fd] = fl;
                        fd as i64
                    }
                    None => ENOMEM,
                }
            }
        }
        24 => {
            // dup3(oldfd, newfd, flags)
            let oldfd = frame.regs[0] as i64;
            let newfd = frame.regs[1] as i64;
            if oldfd < 0 || oldfd >= 16 || newfd < 0 || newfd >= 16 || oldfd == newfd {
                EINVAL
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[oldfd as usize];
                if fi == 0xFF && oldfd > 2 {
                    EBADF
                } else {
                    t.fd_file[newfd as usize] = fi;
                    t.fd_pos[newfd as usize] = t.fd_pos[oldfd as usize];
                    newfd as i64
                }
            }
        }
        56 => {
            // openat(dirfd, path, flags, mode)
            // G16：先查可写 ramfs（支持创建/截断/追加），再退回只读内嵌表。
            let dirfd = frame.regs[0] as i64;
            let path_ptr = frame.regs[1] as usize;
            let flags = frame.regs[2] as usize;
            let mode = frame.regs[3] as usize;
            let mut path = [0u8; 256];
            match read_user_path(l0, path_ptr, &mut path) {
                Some(n) => {
                    let p = &path[..n];
                    let want_write = (flags & 3) != 0;
                    let o_creat = flags & 0o100 != 0;
                    let o_excl = flags & 0o200 != 0;
                    let o_trunc = flags & 0o1000 != 0;
                    let o_append = flags & 0o2000 != 0;
                    let o_dir = flags & 0o200000 != 0;
                    // 拼出绝对路径再规范化
                    let mut full = [0u8; 256];
                    let flen;
                    if n > 0 && p[0] == b'/' {
                        full[..n].copy_from_slice(p);
                        flen = n;
                    } else {
                        // 相对路径：AT_FDCWD（-100）当 "/"，否则用目录 fd 的路径
                        let base: &[u8] = if dirfd == -100 {
                            b"/"
                        } else if dirfd >= 3 && dirfd < 16 {
                            let dfi = task::task_at(cur).fd_file[dirfd as usize];
                            if is_dir_fd(dfi) {
                                dir_path(dfi).unwrap_or(b"/")
                            } else {
                                b"/"
                            }
                        } else {
                            b"/"
                        };
                        let need = base.len() + 1 + n;
                        if need > full.len() {
                            frame.regs[0] = (-36i64) as u64; // ENAMETOOLONG
                            return false;
                        }
                        full[..base.len()].copy_from_slice(base);
                        full[base.len()] = b'/';
                        full[base.len() + 1..need].copy_from_slice(p);
                        flen = need;
                    }
                    let mut norm = [0u8; 96];
                    let np = match crate::ramfs::normalize(&full[..flen], &mut norm) {
                        Some(m) => &norm[..m],
                        None => {
                            frame.regs[0] = (-36i64) as u64;
                            return false;
                        }
                    };
                    let t = task::task_at(cur);
                    // 1) ramfs 已有条目
                    if let Some(ri) = crate::ramfs::find_raw(np) {
                        let kind = crate::ramfs::stat(ri).map(|s| s.0);
                        match kind {
                            Some(crate::ramfs::Kind::Dir) => {
                                if want_write {
                                    frame.regs[0] = (-21i64) as u64; // EISDIR
                                    return false;
                                }
                                match (dir_slot_for(np), fd_alloc(t)) {
                                    (Some(fi), Some(fd)) => {
                                        t.fd_file[fd] = fi;
                                        t.fd_pos[fd] = 0;
                                        t.fd_flags[fd] = 0;
                                        frame.regs[0] = fd as u64;
                                        return false;
                                    }
                                    _ => {
                                        frame.regs[0] = ENOMEM as u64;
                                        return false;
                                    }
                                }
                            }
                            Some(crate::ramfs::Kind::Symlink) => {
                                frame.regs[0] = (-40i64) as u64; // ELOOP
                                return false;
                            }
                            _ => {
                                match fd_alloc(t) {
                                    Some(fd) => {
                                        if o_trunc && want_write {
                                            crate::ramfs::truncate(ri, 0);
                                        }
                                        t.fd_file[fd] = RAMFS_FD_BASE + ri as u8;
                                        t.fd_pos[fd] = 0;
                                        t.fd_flags[fd] = if o_append { 1 } else { 0 };
                                        frame.regs[0] = fd as u64;
                                        return false;
                                    }
                                    None => {
                                        frame.regs[0] = ENOMEM as u64;
                                        return false;
                                    }
                                }
                            }
                        }
                    }
                    // 2) 只读内嵌文件
                    if let Some(idx) = fs::index_of(np) {
                        if o_dir {
                            frame.regs[0] = (-20i64) as u64; // ENOTDIR
                            return false;
                        }
                        if want_write {
                            frame.regs[0] = (-30i64) as u64; // EROFS
                            return false;
                        }
                        match fd_alloc(t) {
                            Some(fd) => {
                                t.fd_file[fd] = idx as u8;
                                t.fd_pos[fd] = 0;
                                t.fd_flags[fd] = 0;
                                frame.regs[0] = fd as u64;
                                return false;
                            }
                            None => {
                                frame.regs[0] = ENOMEM as u64;
                                return false;
                            }
                        }
                    }
                    // 3) O_CREAT：在 ramfs 里新建
                    // （走到这里说明 ramfs 和只读层都没有这个路径，所以 O_EXCL 也应当创建成功）
                    if o_creat {
                        if o_excl {
                            // 目标确实不存在：允许创建（真正“已存在”的情况在前面已经返回了）
                            let _ = o_excl;
                        }
                        match crate::ramfs::create(np, mode as u16) {
                            Some(ri) => match fd_alloc(t) {
                                Some(fd) => {
                                    t.fd_file[fd] = RAMFS_FD_BASE + ri as u8;
                                    t.fd_pos[fd] = 0;
                                    t.fd_flags[fd] = if o_append { 1 } else { 0 };
                                    frame.regs[0] = fd as u64;
                                    return false;
                                }
                                None => {
                                    frame.regs[0] = ENOMEM as u64;
                                    return false;
                                }
                            },
                            None => {
                                frame.regs[0] = if crate::ramfs::is_dir(parent_of_path(np)) {
                                    (-28i64) as u64 // ENOSPC
                                } else {
                                    ENOENT as u64
                                };
                                return false;
                            }
                        }
                    }
                    // 4) 目录（只读层或 ramfs 里已有的目录）
                    if crate::ramfs::is_dir(np) || fs::is_dir(np) {
                        match (dir_slot_for(np), fd_alloc(t)) {
                            (Some(fi), Some(fd)) => {
                                t.fd_file[fd] = fi;
                                t.fd_pos[fd] = 0;
                                t.fd_flags[fd] = 0;
                                frame.regs[0] = fd as u64;
                                return false;
                            }
                            _ => {
                                frame.regs[0] = ENOMEM as u64;
                                return false;
                            }
                        }
                    }
                    frame.regs[0] = ENOENT as u64;
                    return false;
                }
                None => {
                    frame.regs[0] = EFAULT as u64;
                    return false;
                }
            }
        }
        25 => {
            // fcntl(fd, cmd, arg)：F_GETFL=3 / F_SETFL=4 支持 O_NONBLOCK，其余当成功
            let fd = frame.regs[0] as i64;
            let cmd = frame.regs[1] as usize;
            let arg = frame.regs[2] as usize;
            if (0..=2).contains(&fd) {
                0
            } else if fd >= 3 && fd < 16 && task::task_at(cur).fd_file[fd as usize] != 0xFF {
                let t = task::task_at(cur);
                if cmd == 3 {
                    let nb = t.fd_flags[fd as usize] & 2 != 0;
                    2 | if nb { 0x800 } else { 0 }
                } else if cmd == 4 {
                    if arg & 0x800 != 0 {
                        t.fd_flags[fd as usize] |= 2;
                    } else {
                        t.fd_flags[fd as usize] &= !2;
                    }
                    0
                } else {
                    0
                }
            } else {
                EBADF
            }
        }
        29 => {
            // ioctl：socket 上的调用（如 TIOCGWINSZ）当成功，其它返回 ENOTTY
            let fd = frame.regs[0] as i64;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if is_sock_fd(fi) {
                0
            } else {
                ENOTTY
            }
        }
        103 => {
            // setitimer：wget 用它做超时。返回成功（没有真正的信号定时器）。
            0
        }
        102 => {
            // getitimer：返回一个“未启用”的 itimerval（全 0）
            let ptr = frame.regs[1] as usize;
            if ptr != 0 && check_buf_writable(l0, ptr, 32) {
                write_user(l0, ptr, &[0u8; 32]);
            }
            0
        }
        198 => {
            // socket(domain, type, protocol)：目前只支持 AF_INET + SOCK_STREAM
            let domain = frame.regs[0] as i64;
            let stype = frame.regs[1] as i64;
            if domain != 2 {
                EAFNOSUPPORT
            } else if stype & 0xf != 1 && stype & 0xf != 2 {
                EOPNOTSUPP
            } else {
                match crate::net::sock_alloc(stype & 0xf) {
                    Some(fi) => {
                        let t = task::task_at(cur);
                        let mut fd = -1i64;
                        for i in 3..16usize {
                            if t.fd_file[i] == 0xFF {
                                fd = i as i64;
                                break;
                            }
                        }
                        if fd < 0 {
                            crate::net::sock_free(fi);
                            ENFILE
                        } else {
                            t.fd_file[fd as usize] = fi;
                            t.fd_pos[fd as usize] = 0;
                            // SOCK_NONBLOCK = 0x800，SOCK_CLOEXEC = 0x80000
                            t.fd_flags[fd as usize] = if stype & 0x800 != 0 { 2 } else { 0 };
                            fd
                        }
                    }
                    None => ENOMEM,
                }
            }
        }
        203 => {
            // connect(fd, addr, addrlen)
            let fd = frame.regs[0] as i64;
            let addr = frame.regs[1] as usize;
            let alen = frame.regs[2] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else {
                match read_sockaddr_in(l0, addr, alen) {
                    Some((ip, port)) => crate::net::sock_connect(fi, ip, port),
                    None => EINVAL,
                }
            }
        }
        206 => {
            // sendto(fd, buf, len, flags, dest, destlen)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let len = frame.regs[2] as usize;
            let dest = frame.regs[4] as usize;
            let destlen = frame.regs[5] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else if dest != 0 && destlen >= 8 {
                match read_sockaddr_in(l0, dest, destlen) {
                    Some((ip, port)) => sock_write_to(fi, l0, buf, len, ip, port),
                    None => EINVAL,
                }
            } else {
                sock_write(fi, l0, buf, len)
            }
        }
        207 => {
            // recvfrom(fd, buf, len, flags, src, srclen)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let len = frame.regs[2] as usize;
            let src = frame.regs[4] as usize;
            let srclenp = frame.regs[5] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else {
                let nb = fd >= 3 && fd < 16 && (task::task_at(cur).fd_flags[fd as usize] & 2) != 0;
                let r = sock_read(fi, l0, buf, len, nb);
                if r >= 0 && src != 0 && srclenp != 0 && check_buf_writable(l0, src, 16) {
                    let (a, b, c, d, port) = crate::net::udp_last_src(fi);
                    let mut sa = [0u8; 16];
                    sa[0] = 2;
                    sa[2] = (port >> 8) as u8;
                    sa[3] = (port & 0xff) as u8;
                    sa[4] = a;
                    sa[5] = b;
                    sa[6] = c;
                    sa[7] = d;
                    write_user(l0, src, &sa);
                    if check_buf_writable(l0, srclenp, 4) {
                        write_user(l0, srclenp, &16u32.to_le_bytes());
                    }
                }
                r
            }
        }
        208 | 209 => {
            // setsockopt / getsockopt：接受并忽略（TCP_NODELAY、SO_ERROR 等都当成功）
            let fd = frame.regs[0] as i64;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else {
                0
            }
        }
        210 => {
            // shutdown(fd, how)：标记成功，真正的关闭由 close 做
            let fd = frame.regs[0] as i64;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else {
                0
            }
        }
        204 | 205 => {
            // getsockname / getpeername：写一个 AF_INET 的 sockaddr_in（地址填本机/对端）
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let lenp = frame.regs[2] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else if !check_buf_writable(l0, buf, 16) || !check_buf_writable(l0, lenp, 4) {
                EFAULT
            } else {
                let mut sa = [0u8; 16];
                sa[0] = 2; // AF_INET
                // 端口和地址：本机 10.0.2.15，对端未知时填 0
                if nr == 204 {
                    sa[4] = 10;
                    sa[5] = 0;
                    sa[6] = 2;
                    sa[7] = 15;
                }
                write_user(l0, buf, &sa);
                write_user(l0, lenp, &16u32.to_le_bytes());
                0
            }
        }
        200 => {
            // bind：客户端用不到，成功返回
            let fd = frame.regs[0] as i64;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else {
                0
            }
        }
        201 | 202 | 242 | 199 => {
            // listen / accept / accept4 / socketpair：暂不支持
            EOPNOTSUPP
        }
        211 => {
            // sendmsg(fd, msg, flags)：把 iovec 里的数据发出去（控制消息忽略）
            let fd = frame.regs[0] as i64;
            let msg = frame.regs[1] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else if !check_buf(l0, msg, 56) {
                EFAULT
            } else {
                let mut m = [0u8; 56];
                if !copy_from_user(l0, msg, &mut m) {
                    EFAULT
                } else {
                    let iov = u64::from_le_bytes([m[16], m[17], m[18], m[19], m[20], m[21], m[22], m[23]]) as usize;
                    let iovlen = u64::from_le_bytes([m[24], m[25], m[26], m[27], m[28], m[29], m[30], m[31]]) as usize;
                    let mut total = 0i64;
                    let mut err = 0i64;
                    let mut cnt = 0usize;
                    for i in 0..iovlen.min(16) {
                        let mut raw = [0u8; 16];
                        if !check_buf(l0, iov + i * 16, 16) || !copy_from_user(l0, iov + i * 16, &mut raw) {
                            err = EFAULT;
                            break;
                        }
                        let base = u64::from_le_bytes([raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7]]) as usize;
                        let len = u64::from_le_bytes([raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15]]) as usize;
                        if len == 0 {
                            continue;
                        }
                        let r = sock_write(fi, l0, base, len);
                        if r < 0 {
                            if total == 0 {
                                err = r;
                            }
                            break;
                        }
                        total += r;
                        cnt += 1;
                    }
                    let _ = cnt;
                    if err != 0 {
                        err
                    } else {
                        total
                    }
                }
            }
        }
        212 => {
            // recvmsg(fd, msg, flags)：读进 iovec（只用第一段），回填 name/namelen
            let fd = frame.regs[0] as i64;
            let msg = frame.regs[1] as usize;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if !is_sock_fd(fi) {
                ENOTSOCK
            } else if !check_buf_writable(l0, msg, 56) {
                EFAULT
            } else {
                let mut m = [0u8; 56];
                if !copy_from_user(l0, msg, &mut m) {
                    EFAULT
                } else {
                    let name = u64::from_le_bytes([m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7]]) as usize;
                    let namelen = u32::from_le_bytes([m[8], m[9], m[10], m[11]]) as usize;
                    let iov = u64::from_le_bytes([m[16], m[17], m[18], m[19], m[20], m[21], m[22], m[23]]) as usize;
                    let iovlen = u64::from_le_bytes([m[24], m[25], m[26], m[27], m[28], m[29], m[30], m[31]]) as usize;
                    let mut raw = [0u8; 16];
                    if iovlen == 0 || !check_buf(l0, iov, 16) || !copy_from_user(l0, iov, &mut raw) {
                        EFAULT
                    } else {
                        let base = u64::from_le_bytes([raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7]]) as usize;
                        let len = u64::from_le_bytes([raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15]]) as usize;
                        let nb = fd >= 3 && fd < 16 && (task::task_at(cur).fd_flags[fd as usize] & 2) != 0;
                        let r = sock_read(fi, l0, base, len, nb);
                        if r >= 0 {
                            if name != 0 && namelen >= 16 && check_buf_writable(l0, name, 16) {
                                let (a, b, c, d, port) = crate::net::udp_last_src(fi);
                                let mut sa = [0u8; 16];
                                sa[0] = 2;
                                sa[2] = (port >> 8) as u8;
                                sa[3] = (port & 0xff) as u8;
                                sa[4] = a;
                                sa[5] = b;
                                sa[6] = c;
                                sa[7] = d;
                                write_user(l0, name, &sa);
                                write_user(l0, msg + 8, &16u32.to_le_bytes());
                            }
                            // msg_flags 清零
                            write_user(l0, msg + 48, &0u32.to_le_bytes());
                        }
                        r
                    }
                }
            }
        }
        213 => {
            // madvise：忽略
            0
        }
        73 => {
            // ppoll(fds, nfds, timeout, sigmask, sigsetsize)：真正等待 socket/管道就绪。
            // 非 socket/管道 fd 的 revents 保持 0（兼容 Rust 启动时的“检查 fd 是否有效”）。
            let fds = frame.regs[0] as usize;
            let nfds = frame.regs[1] as usize;
            let tsp = frame.regs[2] as usize;
            if nfds > 64 || !check_buf_writable(l0, fds, nfds * 8) {
                EFAULT
            } else {
                // 超时：默认 30 秒；timespec 为 { i64 tv_sec, i64 tv_nsec }
                let mut timeout_ms: u64 = 30_000;
                if tsp != 0 && check_buf(l0, tsp, 16) {
                    let mut raw = [0u8; 16];
                    if copy_from_user(l0, tsp, &mut raw) {
                        let sec = i64::from_le_bytes([
                            raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                        ]);
                        let nsec = i64::from_le_bytes([
                            raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15],
                        ]);
                        if sec >= 0 {
                            timeout_ms = (sec as u64) * 1000 + (nsec.max(0) as u64) / 1_000_000;
                        }
                    }
                }
                let deadline = crate::net::now_ms() + timeout_ms;
                loop {
                    crate::net::poll();
                    let mut ready = 0i64;
                    for i in 0..nfds {
                        let mut raw = [0u8; 8];
                        if !copy_from_user(l0, fds + i * 8, &mut raw) {
                            break;
                        }
                        let fd = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as i64;
                        let events = u16::from_le_bytes([raw[4], raw[5]]);
                        // 只报告调用方关心的事件（外加错误/挂断）
                        let rev = pollfd_ready(cur, fd) & (events | 0x30);
                        write_user(l0, fds + i * 8 + 6, &rev.to_le_bytes());
                        if rev != 0 {
                            ready += 1;
                        }
                    }
                    if ready > 0 {
                        break;
                    }
                    if crate::net::now_ms() > deadline {
                        break;
                    }
                    core::hint::spin_loop();
                }
                // 返回就绪的个数（重新统计一次 revents）
                let mut cnt = 0i64;
                for i in 0..nfds {
                    let mut raw = [0u8; 8];
                    if copy_from_user(l0, fds + i * 8, &mut raw) {
                        let rev = u16::from_le_bytes([raw[6], raw[7]]);
                        if rev != 0 {
                            cnt += 1;
                        }
                    }
                }
                cnt
            }
        }
        80 => {
            // fstat(fd, statbuf)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            if check_buf_writable(l0, buf, 128) {
                if (0..=2).contains(&fd) {
                    write_stat(l0, buf, 0o020666, 0);
                    0
                } else if fd >= 3 && fd < 16 {
                    let fi = task::task_at(cur).fd_file[fd as usize];
                    if is_dir_fd(fi) {
                        write_stat(l0, buf, 0o040755, 0);
                        0
                    } else if is_sock_fd(fi) {
                        write_stat(l0, buf, 0o140777, 0);
                        0
                    } else if is_ramfs_fd(fi) {
                        let idx = (fi - RAMFS_FD_BASE) as usize;
                        match crate::ramfs::stat(idx) {
                            Some((kind, size, mode)) => {
                                let m = match kind {
                                    crate::ramfs::Kind::Dir => 0o040000 | mode as u32,
                                    crate::ramfs::Kind::Symlink => 0o120000 | mode as u32,
                                    _ => 0o100000 | mode as u32,
                                };
                                write_stat(l0, buf, m, size as u64);
                                0
                            }
                            None => EBADF,
                        }
                    } else if fi != 0xFF {
                        if let Some(f) = fs::by_index(fi as usize) {
                            write_stat(l0, buf, 0o100644, f.data.len() as u64);
                            0
                        } else {
                            EBADF
                        }
                    } else {
                        EBADF
                    }
                } else {
                    EBADF
                }
            } else {
                EFAULT
            }
        }
        79 => {
            // newfstatat(dirfd, path, statbuf, flags)
            let dirfd = frame.regs[0] as i64;
            let path_ptr = frame.regs[1] as usize;
            let buf = frame.regs[2] as usize;
            if !check_buf_writable(l0, buf, 128) {
                EFAULT
            } else {
                let mut path = [0u8; 256];
                let n = read_user_path(l0, path_ptr, &mut path).unwrap_or(0);
                // G16：先按（可能相对的）路径在 ramfs 里查（会跟随符号链接）
                if let Some((norm, nn)) = read_path_at(l0, dirfd, path_ptr) {
                    if let Some(ri) = crate::ramfs::find(&norm[..nn]) {
                        if let Some((kind, size, mode)) = crate::ramfs::stat(ri) {
                            let m = match kind {
                                crate::ramfs::Kind::Dir => 0o040000 | mode as u32,
                                crate::ramfs::Kind::Symlink => 0o120000 | mode as u32,
                                _ => 0o100000 | mode as u32,
                            };
                            write_stat(l0, buf, m, size as u64);
                            frame.regs[0] = 0;
                            return false;
                        }
                    }
                    // 目录（ramfs 或只读层）
                    if crate::ramfs::is_dir(&norm[..nn]) || fs::is_dir(&norm[..nn]) {
                        write_stat(l0, buf, 0o040755, 0);
                        frame.regs[0] = 0;
                        return false;
                    }
                }
                let f = if n == 0 && dirfd >= 3 && dirfd < 16 {
                    let fi = task::task_at(cur).fd_file[dirfd as usize];
                    if fi != 0xFF { fs::by_index(fi as usize) } else { None }
                } else {
                    fs::lookup(&path[..n])
                };
                match f {
                    Some(f) => {
                        write_stat(l0, buf, 0o100644, f.data.len() as u64);
                        0
                    }
                    None => {
                        if fs::is_dir(&path[..n]) {
                            write_stat(l0, buf, 0o040755, 0);
                            0
                        } else {
                            ENOENT
                        }
                    }
                }
            }
        }
        78 => {
            // readlinkat(dirfd, path, buf, bufsiz)
            let path_ptr = frame.regs[1] as usize;
            let buf = frame.regs[2] as usize;
            let bufsiz = frame.regs[3] as usize;
            let mut path = [0u8; 256];
            match read_user_path(l0, path_ptr, &mut path) {
                Some(n) => match fs::readlink(&path[..n]) {
                    Some(target) => {
                        let m = core::cmp::min(target.len(), bufsiz);
                        if check_buf_writable(l0, buf, m) {
                            write_user(l0, buf, &target[..m]);
                            m as i64
                        } else {
                            EFAULT
                        }
                    }
                    None => ENOENT,
                },
                None => EFAULT,
            }
        }
        61 => {
            // getdents64(fd, dirp, count)
            let fd = frame.regs[0] as i64;
            let buf = frame.regs[1] as usize;
            let count = frame.regs[2] as usize;
            if fd < 3 || fd >= 16 {
                EBADF
            } else {
                let t = task::task_at(cur);
                let fi = t.fd_file[fd as usize];
                if !is_dir_fd(fi) {
                    EBADF
                } else {
                    let path = match dir_path(fi) {
                        Some(p) => p,
                        None => {
                            frame.regs[0] = EBADF as u64;
                            return false;
                        }
                    };
                    // G16：只读内嵌条目 + ramfs 条目（同名时只列一次，以只读层为准）
                    let ro_total = fs::dir_count(path);
                    let mut pos = t.fd_pos[fd as usize];
                    let mut written = 0usize;
                    loop {
                        let (name, is_dir): (&[u8], bool);
                        if pos < ro_total {
                            match fs::dir_entry(path, pos) {
                                Some(e) => {
                                    name = e.0.as_bytes();
                                    is_dir = e.1;
                                }
                                None => break,
                            }
                        } else {
                            let rpos = pos - ro_total;
                            match crate::ramfs::dir_entry(path, rpos) {
                                Some((n, kind)) => {
                                    // G22：只读层里已经有同名条目就跳过（避免 ls / 重复）
                                    if fs::dir_entry(path, 0).is_some()
                                        && (0..ro_total).any(|i| fs::dir_entry(path, i).map(|e| e.0.as_bytes() == n).unwrap_or(false))
                                    {
                                        pos += 1;
                                        continue;
                                    }
                                    name = n;
                                    is_dir = kind == crate::ramfs::Kind::Dir;
                                }
                                None => break,
                            }
                        }
                        let reclen = (19 + name.len() + 1 + 7) & !7;
                        if written + reclen > count || !check_buf_writable(l0, buf + written, reclen) {
                            break;
                        }
                        write_dirent(
                            l0,
                            buf + written,
                            (pos + 1) as u64,
                            (pos + 1) as i64,
                            if is_dir { 4 } else { 8 },
                            name,
                        );
                        written += reclen;
                        pos += 1;
                    }
                    t.fd_pos[fd as usize] = pos;
                    written as i64
                }
            }
        }
        48 | 439 => {
            // faccessat(dirfd, path, mode, flags) / faccessat2（参数一样）
            // 文件存在就当可访问（root 什么都能读）
            let path_ptr = frame.regs[1] as usize;
            let mut path = [0u8; 256];
            match read_user_path(l0, path_ptr, &mut path) {
                Some(n) => {
                    let p = &path[..n];
                    let mut norm = [0u8; 96];
                    if let Some(nn) = crate::ramfs::normalize(p, &mut norm) {
                        if crate::ramfs::find(&norm[..nn]).is_some()
                            || fs::lookup(&norm[..nn]).is_some()
                            || fs::is_dir(&norm[..nn])
                            || crate::ramfs::is_dir(&norm[..nn])
                        {
                            0
                        } else {
                            ENOENT
                        }
                    } else {
                        ENOENT
                    }
                }
                None => EFAULT,
            }
        }
        166 => {
            // umask(mask)：记住新的 umask，返回旧的
            static UMASK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0o022);
            let old = UMASK.swap(frame.regs[0] as u32 & 0o777, Ordering::Relaxed);
            old as i64
        }
        32 => 0, // flock(fd, op)：单任务环境下当成功
        44 => {
            // fstatfs(fd, buf)：填一个 120 字节的 statfs（内存文件系统）
            let buf = frame.regs[1] as usize;
            if !check_buf_writable(l0, buf, 120) {
                EFAULT
            } else {
                let mut st = [0u8; 120];
                st[0..8].copy_from_slice(&0x0102_1997u64.to_le_bytes()); // f_type
                st[8..16].copy_from_slice(&4096u64.to_le_bytes()); // f_bsize
                st[16..24].copy_from_slice(&2048u64.to_le_bytes()); // f_blocks
                st[24..32].copy_from_slice(&1024u64.to_le_bytes()); // f_bfree
                st[32..40].copy_from_slice(&1024u64.to_le_bytes()); // f_bavail
                st[40..48].copy_from_slice(&96u64.to_le_bytes()); // f_files
                st[48..56].copy_from_slice(&64u64.to_le_bytes()); // f_ffree
                st[64..72].copy_from_slice(&255u64.to_le_bytes()); // f_namelen
                st[72..80].copy_from_slice(&4096u64.to_le_bytes()); // f_frsize
                write_user(l0, buf, &st);
                0
            }
        }
        34 => {
            // mkdirat(dirfd, path, mode)
            let path_ptr = frame.regs[1] as usize;
            let mode = frame.regs[2] as usize;
            match read_path_at(l0, frame.regs[0] as i64, path_ptr) {
                Some((norm, nn)) => {
                    let p = &norm[..nn];
                    if crate::ramfs::is_dir(p) {
                        0
                    } else if crate::ramfs::find_raw(p).is_some() {
                        (-17i64) // EEXIST
                    } else {
                        let r = crate::ramfs::mkdir(p);
                        if r == 0 {
                            let _ = mode;
                            0
                        } else {
                            r
                        }
                    }
                }
                None => EFAULT,
            }
        }
        35 => {
            // unlinkat(dirfd, path, flags)：flags & 0x200 = AT_REMOVEDIR
            let path_ptr = frame.regs[1] as usize;
            let flags = frame.regs[2] as usize;
            match read_path_at(l0, frame.regs[0] as i64, path_ptr) {
                Some((norm, nn)) => crate::ramfs::unlink(&norm[..nn], flags & 0x200 != 0),
                None => EFAULT,
            }
        }
        36 => {
            // symlinkat(target, newdirfd, linkpath)
            let tgt_ptr = frame.regs[0] as usize;
            let path_ptr = frame.regs[2] as usize;
            let mut tgt = [0u8; 256];
            let tn = match read_user_path(l0, tgt_ptr, &mut tgt) {
                Some(n) => n,
                None => {
                    frame.regs[0] = EFAULT as u64;
                    return false;
                }
            };
            match read_path_at(l0, frame.regs[1] as i64, path_ptr) {
                Some((norm, nn)) => crate::ramfs::symlink(&tgt[..tn], &norm[..nn]),
                None => EFAULT,
            }
        }
        38 => {
            // renameat(olddirfd, oldpath, newdirfd, newpath)
            let old_ptr = frame.regs[1] as usize;
            let new_ptr = frame.regs[3] as usize;
            let old = match read_path_at(l0, frame.regs[0] as i64, old_ptr) {
                Some(v) => v,
                None => {
                    frame.regs[0] = EFAULT as u64;
                    return false;
                }
            };
            let new = match read_path_at(l0, frame.regs[2] as i64, new_ptr) {
                Some(v) => v,
                None => {
                    frame.regs[0] = EFAULT as u64;
                    return false;
                }
            };
            crate::ramfs::rename(&old.0[..old.1], &new.0[..new.1])
        }
        52 => 0, // fchmod(fd, mode)
        55 => 0, // fchown(fd, uid, gid)
        53 => 0, // fchmodat
        54 => 0, // fchownat
        88 => 0, // utimensat
        45 => {
            // truncate(path, length)
            let path_ptr = frame.regs[0] as usize;
            let len = frame.regs[1] as u32;
            match read_path_at(l0, -100, path_ptr) {
                Some((norm, nn)) => match crate::ramfs::find(&norm[..nn]) {
                    Some(i) => {
                        crate::ramfs::truncate(i, len);
                        0
                    }
                    None => ENOENT,
                },
                None => EFAULT,
            }
        }
        46 => {
            // ftruncate(fd, length)
            let fd = frame.regs[0] as i64;
            let len = frame.regs[1] as u32;
            let fi = if fd >= 3 && fd < 16 {
                task::task_at(cur).fd_file[fd as usize]
            } else {
                0xFF
            };
            if is_ramfs_fd(fi) {
                crate::ramfs::truncate((fi - RAMFS_FD_BASE) as usize, len);
                0
            } else if fi == 0xFF {
                EBADF
            } else {
                0
            }
        }
        17 => ENOENT, // getcwd

        // ---- 任务生命周期 ----
        93 => {
            // exit(status)
            task::task_at(cur).linux_exit_code = frame.regs[0] as i32;
            task::exit_current();
            frame.regs[0] = 0;
            return true;
        }
        94 => {
            // exit_group(status)
            task::task_at(cur).linux_exit_code = frame.regs[0] as i32;
            task::exit_current();
            frame.regs[0] = 0;
            return true;
        }
        96 => {
            // set_tid_address(tidptr)
            (1000 + cur) as i64
        }
        99 => 0, // set_robust_list
        98 => 0, // futex
        172 => (1000 + cur) as i64, // getpid
        178 => (1000 + cur) as i64, // gettid
        173 => 1, // getppid
        174 => 0, // getuid
        175 => 0, // geteuid
        176 => 0, // getgid
        177 => 0, // getegid
        129 | 130 | 131 => 0, // kill / tkill / tgkill
        161 => 0, // prctl

        // ---- 信号（最小桩）----
        132 => 0, // sigaltstack
        133 => 0, // rt_sigsuspend
        134 => 0, // rt_sigaction
        135 => 0, // rt_sigprocmask
        136 => 0, // rt_sigpending
        139 => 0, // rt_sigreturn

        // ---- 内存 ----
        214 => sys_brk(frame, cur),
        215 => 0, // munmap
        226 => 0, // mprotect
        233 => 0, // madvise
        222 => sys_mmap(frame, cur),

        // ---- 杂项 ----
        113 => {
            // clock_gettime(clockid, timespec)
            let ts = frame.regs[1] as usize;
            if !check_buf_writable(l0, ts, 16) {
                EFAULT
            } else {
                // CLOCK_REALTIME(0)：墙上时间 = 单调钟 + 固定基准（2026-12-31 00:00:00 UTC 起的毫秒）。
                // 其他时钟（CLOCK_MONOTONIC=1 等）：只给单调毫秒。
                let nsec = if frame.regs[0] as i64 == 0 {
                    (1_798_675_200_000u64 + crate::net::now_ms()) * 1_000_000
                } else {
                    crate::net::now_ms() * 1_000_000
                };
                write_u64_user(l0, ts, nsec / 1_000_000_000);
                write_u64_user(l0, ts + 8, nsec % 1_000_000_000);
                0
            }
        }
        278 => {
            // getrandom(buf, len, flags)
            let buf = frame.regs[0] as usize;
            let len = frame.regs[1] as usize;
            if len > 256 || !check_buf_writable(l0, buf, len) {
                EFAULT
            } else {
                let mut data = [0u8; 256];
                let mut x = 0x1234_5678_9abc_def0u64 ^ (crate::timer::ticks() << 17);
                for b in data[..len].iter_mut() {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    *b = (x >> 33) as u8;
                }
                write_user(l0, buf, &data[..len]);
                len as i64
            }
        }
        160 => {
            // uname(buf)：6 个 65 字节字段
            let buf = frame.regs[0] as usize;
            if !check_buf_writable(l0, buf, 390) {
                EFAULT
            } else {
                let mut u = [0u8; 390];
                let fields: [&[u8]; 6] = [b"Linux", b"plainkernel", b"6.0.0", b"#1 plainkernel", b"aarch64", b""];
                for (i, f) in fields.iter().enumerate() {
                    let n = core::cmp::min(f.len(), 64);
                    u[i * 65..i * 65 + n].copy_from_slice(&f[..n]);
                }
                write_user(l0, buf, &u);
                0
            }
        }
        123 => {
            // sched_getaffinity(pid, cpusetsize, mask)
            let size = frame.regs[1] as usize;
            let mask = frame.regs[2] as usize;
            if size < 8 || !check_buf_writable(l0, mask, 8) {
                EINVAL
            } else {
                write_u64_user(l0, mask, 1);
                8
            }
        }
        261 => {
            // prlimit64(pid, resource, new_limit, old_limit)
            let old = frame.regs[3] as usize;
            if old != 0 && !check_buf_writable(l0, old, 16) {
                EFAULT
            } else {
                if old != 0 {
                    write_u64_user(l0, old, u64::MAX);
                    write_u64_user(l0, old + 8, u64::MAX);
                }
                0
            }
        }
        293 => ENOSYS, // rseq（musl 容忍 ENOSYS）
        220 => {
            // clone(flags, stack, parent_tid, child_tid, tls)：只支持 fork（SIGCHLD）
            let flags = frame.regs[0];
            let stack = frame.regs[1];
            if flags & 0x100 != 0 || stack != 0 {
                ENOSYS // CLONE_VM / 自定义栈（线程）暂不支持
            } else {
                match task::fork_linux(frame) {
                    Some(slot) => (1000 + slot) as i64,
                    None => -11, // EAGAIN
                }
            }
        }
        221 => {
            // execve(path, argv, envp)
            let path_ptr = frame.regs[0] as usize;
            let argv_ptr = frame.regs[1] as usize;
            let envp_ptr = frame.regs[2] as usize;
            let mut path = [0u8; 256];
            let n = match read_user_path(l0, path_ptr, &mut path) {
                Some(n) => n,
                None => {
                    frame.regs[0] = EFAULT as u64;
                    return false;
                }
            };
            let mut argv_bufs = [[0u8; 128]; 8];
            let mut argv_lens = [0usize; 8];
            let argc = read_str_array(l0, argv_ptr, &mut argv_bufs, &mut argv_lens);
            let mut envp_bufs = [[0u8; 128]; 8];
            let mut envp_lens = [0usize; 8];
            let envc = if envp_ptr == 0 {
                0
            } else {
                read_str_array(l0, envp_ptr, &mut envp_bufs, &mut envp_lens)
            };
            let mut argv: [&[u8]; 8] = [&[]; 8];
            for i in 0..argc {
                argv[i] = &argv_bufs[i][..argv_lens[i]];
            }
            let mut envp: [&[u8]; 8] = [&[]; 8];
            for i in 0..envc {
                envp[i] = &envp_bufs[i][..envp_lens[i]];
            }
            let ret = task::exec_linux(frame, &path[..n], &argv[..argc], &envp[..envc]);
            if ret != 0 {
                return {
                    frame.regs[0] = ret as u64;
                    false
                };
            }
            0
        }
        260 => {
            // wait4(pid, wstatus, options, rusage)
            let pid = frame.regs[0] as i64;
            let wptr = frame.regs[1] as usize;
            let options = frame.regs[2] as usize;
            let cur_t = task::task_at(cur);
            // 找已退出的子任务
            let mut found: Option<usize> = None;
            for i in 0..task::MAX_TASKS {
                let c = task::task_at(i);
                if c.state == TaskState::Exited && c.linux_parent == cur && (pid == -1 || pid == (1000 + i) as i64) {
                    found = Some(i);
                    break;
                }
            }
            match found {
                Some(child) => {
                    let code = task::task_at(child).linux_exit_code;
                    if wptr != 0 && check_buf_writable(l0, wptr, 4) {
                        let status = ((code & 0xff) as u32) << 8;
                        write_user(l0, wptr, &status.to_le_bytes());
                    }
                    let c = task::task_at(child);
                    c.state = TaskState::Unused;
                    c.linux_parent = usize::MAX;
                    c.linux_exited = false;
                    (1000 + child) as i64
                }
                None => {
                    if options & 1 != 0 {
                        // WNOHANG：没有已退出的子任务
                        0
                    } else {
                        cur_t.linux_waiting = true;
                        cur_t.linux_wait_status_ptr = wptr;
                        cur_t.state = TaskState::Blocked;
                        cur_t.ipc_deadline = 0;
                        frame.regs[0] = 0;
                        return true;
                    }
                }
            }
        }
        _ => {
            report_unknown(nr);
            ENOSYS
        }
    };

    frame.regs[0] = ret as u64;
    false
}

/// brk(addr)：简单的堆增长（从 0x3000_0000 起，按页映射）。
fn sys_brk(frame: &mut TrapFrame, cur: usize) -> i64 {
    let addr = frame.regs[0] as usize;
    let t = task::task_at(cur);
    let old = t.linux_brk;
    if addr == 0 || addr < old {
        return old as i64;
    }
    // 限制：最多到 0x3800_0000（和 mmap 区之间留空）
    if addr >= 0x3800_0000 {
        return old as i64;
    }
    let start = (old + 4095) & !4095usize;
    let pages = (addr.saturating_sub(start) + 4095) / 4096;
    if !ensure_free(pages) {
        // 内存不够：brk 失败，返回旧值（Linux 语义），不 panic
        return old as i64;
    }
    let mut va = start;
    while va < addr {
        pagetable::linux_map_new_page(t.l0, va, pagetable::PAGE_USER_RW);
        va += 4096;
    }
    t.linux_brk = addr;
    addr as i64
}

/// mmap(addr, len, prot, flags, fd, offset)：匿名映射 + 内嵌文件映射（动态链接器用）。
fn sys_mmap(frame: &mut TrapFrame, cur: usize) -> i64 {
    let addr = frame.regs[0] as usize;
    let len = frame.regs[1] as usize;
    let _prot = frame.regs[2] as usize;
    let _flags = frame.regs[3] as usize;
    let fd = frame.regs[4] as i64;
    let file_off = frame.regs[5] as usize;
    if len == 0 || len > 64 * 1024 * 1024 {
        return EINVAL;
    }
    let len_aligned = match len.checked_add(4095) {
        Some(v) => v & !4095usize,
        None => return ENOMEM,
    };
    let t = task::task_at(cur);
    let (base, explicit) = if addr != 0 {
        (addr & !4095usize, true)
    } else {
        (t.linux_mmap_next, false)
    };
    let end = match base.checked_add(len_aligned) {
        Some(e) => e,
        None => return ENOMEM,
    };
    if base < 0x0800_0000 || end > 0x3f00_0000 {
        console::write_bytes(b"mmap: out of range next=");
        console::write_hex(base as u64);
        console::write_bytes(b"\n");
        return ENOMEM;
    }
    let pages = len_aligned / 4096;
    if !ensure_free(pages) {
        console::write_bytes(b"mmap: no free pages\n");
        return ENOMEM;
    }
    if !explicit {
        // 只在请求确实可行之后才推进游标
        t.linux_mmap_next = end;
    }
    // 文件映射（fd >= 3）：把文件内容拷进页里（动态链接器映射 libc 用）
    // G23：既支持只读内嵌表，也支持可写 ramfs（apk 装的 .so）
    let ramfs_idx: Option<usize> = if fd >= 3 && fd < 16 {
        let fi = t.fd_file[fd as usize];
        if is_ramfs_fd(fi) {
            Some((fi - RAMFS_FD_BASE) as usize)
        } else {
            None
        }
    } else {
        None
    };
    let file = if fd >= 3 && fd < 16 {
        let fi = t.fd_file[fd as usize];
        if fi != 0xFF { fs::by_index(fi as usize) } else { None }
    } else {
        None
    };
    let ramfs_size = ramfs_idx
        .and_then(|i| crate::ramfs::stat(i))
        .map(|(_, sz, _)| sz as usize)
        .unwrap_or(0);
    let mut va = base;
    while va < end {
        let pa = match pagetable::linux_user_phys(t.l0, va) {
            Some(p) => p & !0xfff,
            None => pagetable::linux_map_new_page(t.l0, va, pagetable::PAGE_USER_RW),
        };
        let foff = file_off + (va - base);
        if let Some(i) = ramfs_idx {
            if foff < ramfs_size {
                let n = core::cmp::min(4096, ramfs_size - foff);
                // SAFETY: pa 是新分配/已映射的用户页（内核恒等映射可写）。
                let dst = unsafe { core::slice::from_raw_parts_mut(pa as *mut u8, 4096) };
                let _ = crate::ramfs::read(i, foff as u32, &mut dst[..n]);
            }
        } else if let Some(f) = file {
            if foff < f.data.len() {
                let n = core::cmp::min(4096, f.data.len() - foff);
                // SAFETY: pa 是新分配/已映射的用户页（内核恒等映射可写）。
                unsafe {
                    core::ptr::copy_nonoverlapping(f.data.as_ptr().add(foff), pa as *mut u8, n);
                }
            }
        }
        va += 4096;
    }
    base as i64
}
