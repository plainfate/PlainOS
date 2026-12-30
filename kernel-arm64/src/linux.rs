//! G10：Linux ABI 兼容层（最小）。
//!
//! Linux 任务的系统调用约定（aarch64）：
//! - 调用号在 `x8`，参数在 `x0`–`x5`，返回值在 `x0`（负数是 `-errno`）。
//! 我们直接在内核里分发（“热路径进内核”的第一步）：Linux 程序用 `svc #0` 进来，
//! 这里按 Linux 的调用号处理，而不是 plainkernel 的原生调用号。
//!
//! 目前只实现了让静态 musl hello world 跑起来所需的最小集合；未知调用打印一次并返回 -ENOSYS。

use core::sync::atomic::{AtomicU64, Ordering};

use crate::console;
use crate::mm::pagetable;
use crate::task;
use crate::trap::TrapFrame;

const ENOSYS: i64 = -38;
const EINVAL: i64 = -22;
const ENOMEM: i64 = -12;
const EBADF: i64 = -9;
const ENOTTY: i64 = -25;
const ENOENT: i64 = -2;
const EPERM: i64 = -1;
const EFAULT: i64 = -14;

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
            if fd != 1 && fd != 2 {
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
        63 => {
            // read(fd, buf, len) → 暂时返回 EOF
            0
        }
        62 => 0,  // lseek
        57 => 0,  // close
        56 => ENOENT, // openat
        25 => {
            // fcntl(fd, cmd, arg)：0/1/2 当作已打开的标准 fd
            let fd = frame.regs[0] as i64;
            if (0..=2).contains(&fd) { 0 } else { EBADF }
        }
        29 => ENOTTY, // ioctl
        73 => {
            // ppoll(fds, nfds, timeout, sigmask, sigsetsize)：只做“立刻返回 0”的版本
            // （Rust 启动时用它检查标准 fd 是否有效；revents 保持 0 = 没有 POLLNVAL）
            let fds = frame.regs[0] as usize;
            let nfds = frame.regs[1] as usize;
            if nfds > 0 && nfds < 64 && check_buf_writable(l0, fds, nfds * 8) {
                for i in 0..nfds {
                    // revents 是 pollfd 的第 6、7 字节
                    write_user(l0, fds + i * 8 + 6, &[0u8, 0u8]);
                }
            }
            0
        }
        80 => {
            // fstat(fd, statbuf)：写全 0（128 字节的 aarch64 struct stat），返回 0
            let buf = frame.regs[1] as usize;
            if check_buf_writable(l0, buf, 128) {
                write_user(l0, buf, &[0u8; 128]);
                0
            } else {
                EFAULT
            }
        }
        79 => ENOENT, // newfstatat
        78 => ENOENT, // readlinkat
        61 => ENOENT, // getdents64
        17 => ENOENT, // getcwd

        // ---- 任务生命周期 ----
        93 => {
            // exit(status)
            task::exit_current();
            frame.regs[0] = 0;
            return true;
        }
        94 => {
            // exit_group(status)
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
                let nsec = crate::timer::ticks() * 10_000_000;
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

/// mmap(addr, len, prot, flags, fd, offset)：只支持匿名映射（MAP_ANONYMOUS）。
fn sys_mmap(frame: &mut TrapFrame, cur: usize) -> i64 {
    let addr = frame.regs[0] as usize;
    let len = frame.regs[1] as usize;
    let _prot = frame.regs[2] as usize;
    let _flags = frame.regs[3] as usize;
    let _fd = frame.regs[4] as i64;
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
        return ENOMEM;
    }
    let pages = len_aligned / 4096;
    if !ensure_free(pages) {
        return ENOMEM;
    }
    if !explicit {
        // 只在请求确实可行之后才推进游标
        t.linux_mmap_next = end;
    }
    let mut va = base;
    while va < end {
        if !pagetable::linux_user_page_ok(t.l0, va) {
            pagetable::linux_map_new_page(t.l0, va, pagetable::PAGE_USER_RW);
        }
        va += 4096;
    }
    base as i64
}
