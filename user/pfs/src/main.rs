//! G12：用户态 virtio-blk 驱动 + 简单持久化文件系统 PLAINFS1。
//!
//! 布局（每块 4096 字节 = 8 个 512 字节扇区）：
//! - 块 0：超级块：magic "PLAINFS1"、version、block_size、num_blocks、file_count
//! - 块 1：inode 表：64 项 × 64 字节：used(1) name_len(1) name[22] pad[8] size(4) data_block(4) ...
//! - 块 2：保留（目录块，暂未用）
//! - 块 3 起：数据块（每个文件 1 块）
//!
//! 第一次启动（磁盘未格式化）：格式化并写入 /hello.txt；打印 `pfs: formatted`。
//! 之后启动：读出 /hello.txt 的内容并打印 `pfs: read ...`、`pfs: persisted ok`。

#![no_std]
#![no_main]

use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use core::sync::atomic::{fence, Ordering};
use libuser::*;

const VIRTIO_BASE: usize = 0x0000_0080_3000_0000;
const SLOT_STRIDE: usize = 0x200;
const NUM_SLOTS: usize = 32;

const REG_MAGIC: usize = 0x000;
const REG_VERSION: usize = 0x004;
const REG_DEVICE_ID: usize = 0x008;
const REG_DEVICE_FEATURES: usize = 0x010;
const REG_DEVICE_FEATURES_SEL: usize = 0x014;
const REG_DRIVER_FEATURES: usize = 0x020;
const REG_DRIVER_FEATURES_SEL: usize = 0x024;
const REG_GUEST_PAGE_SIZE: usize = 0x028;
const REG_QUEUE_SEL: usize = 0x030;
const REG_QUEUE_NUM_MAX: usize = 0x034;
const REG_QUEUE_NUM: usize = 0x038;
const REG_QUEUE_ALIGN: usize = 0x03c;
const REG_QUEUE_PFN: usize = 0x040;
const REG_QUEUE_NOTIFY: usize = 0x050;
const REG_INTERRUPT_STATUS: usize = 0x060;
const REG_INTERRUPT_ACK: usize = 0x064;
const REG_STATUS: usize = 0x070;

const STATUS_ACK: u32 = 1;
const STATUS_DRIVER: u32 = 2;
const STATUS_DRIVER_OK: u32 = 4;

const QSIZE: usize = 16;
const DESC_F_NEXT: u16 = 1;
const DESC_F_WRITE: u16 = 2;

const BLOCK_SIZE: usize = 4096;
const SECTORS_PER_BLOCK: usize = 8;

const DESC_OFF: usize = 0;
const AVAIL_OFF: usize = 256;
const USED_OFF: usize = 304;

const MAX_INODES: usize = 64;
const INODE_SIZE: usize = 64;

#[repr(align(4096))]
struct Ring([u8; 4096]);

static mut RING: Ring = Ring([0; 4096]);
#[repr(align(4096))]
struct Page([u8; 4096]);
static mut REQ_HDR: Page = Page([0; 4096]);
static mut REQ_DATA: Page = Page([0; 4096]);
static mut REQ_STATUS: Page = Page([0; 4096]);
static mut SCRATCH: Page = Page([0; 4096]);

#[inline]
fn r32(base: usize, off: usize) -> u32 {
    // SAFETY: base+off 是映射给本任务的设备寄存器。
    unsafe { read_volatile((base + off) as *const u32) }
}

#[inline]
fn w32(base: usize, off: usize, v: u32) {
    // SAFETY: 同上。
    unsafe { write_volatile((base + off) as *mut u32, v) }
}

unsafe fn rd16(addr: usize) -> u16 {
    read_volatile(addr as *const u16)
}

unsafe fn wr16(addr: usize, v: u16) {
    write_volatile(addr as *mut u16, v);
}

fn write_dec(mut v: u32) {
    if v == 0 {
        debug_write(b"0");
        return;
    }
    let mut buf = [0u8; 10];
    let mut i = buf.len();
    while v > 0 {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    debug_write(&buf[i..]);
}

fn find_device() -> Option<usize> {
    let mut i = 0;
    while i < NUM_SLOTS {
        let base = VIRTIO_BASE + i * SLOT_STRIDE;
        if r32(base, REG_MAGIC) == 0x74726976 && r32(base, REG_DEVICE_ID) == 2 {
            return Some(base);
        }
        i += 1;
    }
    None
}

fn setup_queue_legacy(base: usize, q: u32, ring_pa: usize) -> bool {
    w32(base, REG_QUEUE_SEL, q);
    let max = r32(base, REG_QUEUE_NUM_MAX) as usize;
    if max < QSIZE {
        return false;
    }
    w32(base, REG_QUEUE_NUM, QSIZE as u32);
    w32(base, REG_QUEUE_ALIGN, 16);
    w32(base, REG_QUEUE_PFN, (ring_pa >> 12) as u32);
    true
}

/// 用 legacy virtio-blk 做一次读/写块请求。返回 true 表示设备状态 OK。
fn blk_request(base: usize, write: bool, block: usize, data_va: *mut u8) -> bool {
    let hdr_pa = phys_addr(unsafe { addr_of!(REQ_HDR) as usize }).unwrap_or(0);
    let data_pa = phys_addr(unsafe { addr_of!(REQ_DATA) as usize }).unwrap_or(0);
    let status_pa = phys_addr(unsafe { addr_of!(REQ_STATUS) as usize }).unwrap_or(0);
    let ring = unsafe { addr_of_mut!(RING) as *mut u8 as usize };

    // 把数据放进请求缓冲（写请求）或稍后取出（读请求）
    if write {
        let src = data_va;
        let dst = unsafe { addr_of_mut!(REQ_DATA) as *mut u8 };
        unsafe {
            let mut i = 0;
            while i < BLOCK_SIZE {
                *dst.add(i) = *src.add(i);
                i += 1;
            }
        }
    }

    // 请求头：type(u32) reserved(u32) sector(u64)
    // type: 0 = IN（读），1 = OUT（写）
    unsafe {
        let h = addr_of_mut!(REQ_HDR) as *mut u32;
        write_volatile(h, if write { 1 } else { 0 });
        write_volatile(h.add(1), 0);
        write_volatile(h.add(2), 0);
        write_volatile(h.add(3), 0);
        let sec = (block * SECTORS_PER_BLOCK) as u64;
        write_volatile((addr_of_mut!(REQ_HDR) as *mut u8).add(8) as *mut u64, sec);
    }

    // 描述符链：0=hdr → 1=data → 2=status
    unsafe {
        // desc 0: header
        write_volatile((ring + DESC_OFF) as *mut u64, hdr_pa as u64);
        write_volatile((ring + DESC_OFF + 8) as *mut u32, 16);
        wr16(ring + DESC_OFF + 12, DESC_F_NEXT);
        wr16(ring + DESC_OFF + 14, 1);
        // desc 1: data
        write_volatile((ring + DESC_OFF + 16) as *mut u64, data_pa as u64);
        write_volatile((ring + DESC_OFF + 16 + 8) as *mut u32, BLOCK_SIZE as u32);
        wr16(
            ring + DESC_OFF + 16 + 12,
            if write { DESC_F_NEXT } else { DESC_F_NEXT | DESC_F_WRITE },
        );
        wr16(ring + DESC_OFF + 16 + 14, 2);
        // desc 2: status byte
        write_volatile((ring + DESC_OFF + 32) as *mut u64, status_pa as u64);
        write_volatile((ring + DESC_OFF + 32 + 8) as *mut u32, 1);
        wr16(ring + DESC_OFF + 32 + 12, DESC_F_WRITE);
        wr16(ring + DESC_OFF + 32 + 14, 0);
        // status 初始 0xFF
        write_volatile(addr_of_mut!(REQ_STATUS) as *mut u8, 0xFF);
        // avail ring
        let idx = rd16(ring + AVAIL_OFF + 2);
        wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
        fence(Ordering::SeqCst);
        wr16(ring + AVAIL_OFF + 2, idx + 1);
    }
    fence(Ordering::SeqCst);
    // 记录本次请求前的 used.idx（每次请求它都会递增）
    let used_before = unsafe { rd16(ring + USED_OFF + 2) };
    w32(base, REG_QUEUE_NOTIFY, 0);

    // 等 used.idx 前进
    let mut spins = 0u32;
    loop {
        let used = unsafe { rd16(ring + USED_OFF + 2) };
        if used != used_before {
            break;
        }
        spins += 1;
        if spins > 20_000_000 {
            debug_write(b"pfs: block request timeout\n");
            return false;
        }
        if spins % 200_000 == 0 {
            task_yield();
        }
    }
    // 读回数据
    if !write {
        let dst = data_va;
        let src = unsafe { addr_of!(REQ_DATA) as *const u8 };
        unsafe {
            let mut i = 0;
            while i < BLOCK_SIZE {
                *dst.add(i) = *src.add(i);
                i += 1;
            }
        }
    }
    let st = unsafe { read_volatile(addr_of!(REQ_STATUS) as *const u8) };
    let iar = r32(base, REG_INTERRUPT_STATUS);
    if iar != 0 {
        w32(base, REG_INTERRUPT_ACK, iar);
    }
    if st != 0 {
        debug_write(b"pfs: block request status ");
        write_dec(st as u32);
        debug_write(b"\n");
        return false;
    }
    true
}

fn scratch() -> *mut u8 {
    unsafe { addr_of_mut!(SCRATCH) as *mut u8 }
}

/// 读一个块到 SCRATCH。
fn read_block(base: usize, block: usize) -> bool {
    blk_request(base, false, block, scratch())
}

/// 把 SCRATCH 写到磁盘的一个块。
fn write_block(base: usize, block: usize) -> bool {
    blk_request(base, true, block, scratch())
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    debug_write(b"pfs: up\n");
    let base = match find_device() {
        Some(b) => b,
        None => {
            debug_write(b"pfs: no virtio-blk device\n");
            task_exit(1);
        }
    };
    debug_write(b"pfs: virtio-blk device found\n");
    let ver = r32(base, REG_VERSION);
    if ver != 1 {
        debug_write(b"pfs: unsupported virtio-mmio version\n");
        task_exit(1);
    }

    // legacy 初始化
    w32(base, REG_STATUS, 0);
    w32(base, REG_GUEST_PAGE_SIZE, 4096);
    let mut status = 0u32;
    status |= STATUS_ACK;
    w32(base, REG_STATUS, status);
    status |= STATUS_DRIVER;
    w32(base, REG_STATUS, status);
    w32(base, REG_DEVICE_FEATURES_SEL, 0);
    let _f0 = r32(base, REG_DEVICE_FEATURES);
    w32(base, REG_DRIVER_FEATURES_SEL, 0);
    w32(base, REG_DRIVER_FEATURES, 0);

    let ring_pa = match phys_addr(unsafe { addr_of!(RING) as usize }) {
        Ok(p) => p,
        Err(_) => {
            debug_write(b"pfs: phys_addr failed\n");
            task_exit(1);
        }
    };
    if !setup_queue_legacy(base, 0, ring_pa) {
        debug_write(b"pfs: queue setup failed\n");
        task_exit(1);
    }
    status |= STATUS_DRIVER_OK;
    w32(base, REG_STATUS, status);

    // 读超级块
    if !read_block(base, 0) {
        task_exit(1);
    }
    let s = scratch();
    let mut magic = [0u8; 8];
    unsafe {
        let mut i = 0;
        while i < 8 {
            magic[i] = *s.add(i);
            i += 1;
        }
    }
    let formatted = &magic == b"PLAINFS1";

    if !formatted {
        // 格式化：超级块 + inode 表 + 数据块
        debug_write(b"pfs: formatting disk\n");
        let s = scratch();
        unsafe {
            let mut i = 0;
            while i < BLOCK_SIZE {
                *s.add(i) = 0;
                i += 1;
            }
        }
        unsafe {
            let mut i = 0;
            while i < 8 {
                *s.add(i) = b"PLAINFS1"[i];
                i += 1;
            }
        }
        if !write_block(base, 0) {
            task_exit(1);
        }

        // inode 表（块 1）
        unsafe {
            let mut i = 0;
            while i < BLOCK_SIZE {
                *s.add(i) = 0;
                i += 1;
            }
        }
        let content = b"hello from PLAINFS1";
        // inode[0]: used=1, name_len=9, name="hello.txt", size, data_block=3
        unsafe {
            *s.add(0) = 1;
            *s.add(1) = 9;
            let name = b"hello.txt";
            let mut i = 0;
            while i < 9 {
                *s.add(2 + i) = name[i];
                i += 1;
            }
            let mut i = 0;
            while i < 22 {
                *s.add(16 + i) = 0;
                i += 1;
            }
            let size = content.len() as u32;
            write_volatile(s.add(32) as *mut u32, size);
            write_volatile(s.add(36) as *mut u32, 3);
        }
        if !write_block(base, 1) {
            task_exit(1);
        }

        // 数据块（块 3）
        unsafe {
            let mut i = 0;
            while i < BLOCK_SIZE {
                *s.add(i) = 0;
                i += 1;
            }
            let mut j = 0;
            while j < content.len() {
                *s.add(j) = content[j];
                j += 1;
            }
        }
        if !write_block(base, 3) {
            task_exit(1);
        }
        debug_write(b"pfs: formatted\n");
        debug_write(b"pfs: wrote hello.txt\n");
    } else {
        // 已格式化：读 inode 表 → 找 hello.txt → 读数据块
        debug_write(b"pfs: found existing filesystem\n");
        if !read_block(base, 1) {
            task_exit(1);
        }
        let s = scratch();
        let mut size = 0u32;
        let mut data_block = 0u32;
        let mut found = false;
        unsafe {
            if *s.add(0) == 1 && *s.add(1) == 9 {
                let name = b"hello.txt";
                let mut ok = true;
                let mut i = 0;
                while i < 9 {
                    if *s.add(2 + i) != name[i] {
                        ok = false;
                    }
                    i += 1;
                }
                if ok {
                    found = true;
                    size = read_volatile(s.add(32) as *const u32);
                    data_block = read_volatile(s.add(36) as *const u32);
                }
            }
        }
        if !found {
            debug_write(b"pfs: hello.txt not found\n");
            task_exit(1);
        }
        if !read_block(base, data_block as usize) {
            task_exit(1);
        }
        let s = scratch();
        let n = core::cmp::min(size as usize, 64);
        let mut buf = [0u8; 64];
        unsafe {
            let mut i = 0;
            while i < n {
                buf[i] = *s.add(i);
                i += 1;
            }
        }
        debug_write(b"pfs: read ");
        debug_write(&buf[..n]);
        debug_write(b"\n");
        if &buf[..n] == b"hello from PLAINFS1" {
            debug_write(b"pfs: persisted ok\n");
        } else {
            debug_write(b"pfs: content mismatch\n");
            task_exit(1);
        }
    }

    debug_write(b"pfs: exit\n");
    task_exit(0);
}
