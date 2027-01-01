//! G21：内核 virtio-blk 驱动（legacy virtio-mmio v1）——给 ramfs 持久化用。
//!
//! 和 G12 的 user/pfs 是同一套寄存器/队列初始化，但跑在内核里：
//! - 只做 4096 字节的整块读写（读/写一个块）；
//! - 单队列（queue 0），描述符链：0=请求头 → 1=数据 → 2=状态字节。
//!
//! 选设备规则：**只用最后一个** DeviceID=2 的设备（pfs 用第一个）。
//! 这样两块盘可以共存：G12 的 pfs 格式化 hd0，内核持久化用 hd1。
//! 只有一个 virtio-blk 时（比如 run-g12.sh / 镜像启动），持久化直接不启用。

use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use core::sync::atomic::{fence, Ordering};

use crate::console;

const VIRTIO_BASE: usize = 0x0a00_0000;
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

/// 块大小（字节）与每块的扇区数。
pub const BLOCK_SIZE: usize = 4096;
const SECTORS_PER_BLOCK: usize = 8;

/// legacy vring 布局（QueueAlign = 16）。
const DESC_OFF: usize = 0;
const AVAIL_OFF: usize = 256;
const USED_OFF: usize = 304;

#[repr(align(4096))]
struct Page([u8; 4096]);

static mut RING: Page = Page([0; 4096]);
static mut REQ_DATA: Page = Page([0; 4096]);
static mut REQ_HDR: [u8; 16] = [0; 16];
static mut REQ_STATUS: [u8; 8] = [0; 8];

#[inline]
fn r32(base: usize, off: usize) -> u32 {
    // SAFETY: base+off 是内核恒等映射的设备寄存器。
    unsafe { read_volatile((base + off) as *const u32) }
}

#[inline]
fn w32(base: usize, off: usize, v: u32) {
    // SAFETY: 同上。
    unsafe { write_volatile((base + off) as *mut u32, v) }
}

#[inline]
unsafe fn rd16(addr: usize) -> u16 {
    read_volatile(addr as *const u16)
}

#[inline]
unsafe fn wr16(addr: usize, v: u16) {
    write_volatile(addr as *mut u16, v);
}

struct DevState {
    base: usize,
    up: bool,
}

struct DevCell(core::cell::UnsafeCell<DevState>);
// SAFETY: 单核；只在系统调用/初始化路径里访问。
unsafe impl Sync for DevCell {}
static DEV: DevCell = DevCell(core::cell::UnsafeCell::new(DevState { base: 0, up: false }));

fn dev() -> &'static mut DevState {
    // SAFETY: 单核。
    unsafe { &mut *DEV.0.get() }
}

/// 收集所有 virtio-blk 设备（DeviceID=2）的基址，按槽位升序返回（数量）。
fn collect_blks(bases: &mut [usize; NUM_SLOTS]) -> usize {
    let mut n = 0usize;
    let mut i = 0;
    while i < NUM_SLOTS {
        let base = VIRTIO_BASE + i * SLOT_STRIDE;
        if r32(base, REG_MAGIC) == 0x74726976 && r32(base, REG_DEVICE_ID) == 2 {
            bases[n] = base;
            n += 1;
        }
        i += 1;
    }
    n
}

/// 把一个 virtio-blk 设备按 legacy 协议初始化（供探测和实际使用）。
fn bring_up(base: usize) -> bool {
    if r32(base, REG_VERSION) != 1 {
        return false;
    }
    // legacy 复位 → ACK → DRIVER
    w32(base, REG_STATUS, 0);
    w32(base, REG_GUEST_PAGE_SIZE, 4096);
    w32(base, REG_STATUS, STATUS_ACK);
    w32(base, REG_STATUS, STATUS_ACK | STATUS_DRIVER);
    // 不协商任何特性（和 pfs 一致）
    w32(base, REG_DEVICE_FEATURES_SEL, 0);
    let _f0 = r32(base, REG_DEVICE_FEATURES);
    w32(base, REG_DRIVER_FEATURES_SEL, 0);
    w32(base, REG_DRIVER_FEATURES, 0);

    // 队列 0
    w32(base, REG_QUEUE_SEL, 0);
    if (r32(base, REG_QUEUE_NUM_MAX) as usize) < QSIZE {
        return false;
    }
    w32(base, REG_QUEUE_NUM, QSIZE as u32);
    w32(base, REG_QUEUE_ALIGN, 16);
    let ring_pa = unsafe { addr_of!(RING) as usize };
    w32(base, REG_QUEUE_PFN, (ring_pa >> 12) as u32);

    w32(base, REG_STATUS, STATUS_ACK | STATUS_DRIVER | STATUS_DRIVER_OK);
    let d = dev();
    d.base = base;
    d.up = true;
    true
}

/// 放弃一个探测过的设备（复位它，让别的驱动还能用）。
fn release(base: usize) {
    w32(base, REG_STATUS, 0);
    let d = dev();
    d.up = false;
    d.base = 0;
}

/// 块 0 是不是 GPT 保护性 MBR（启动盘）。
fn is_gpt_disk() -> bool {
    let mut probe = [0u8; BLOCK_SIZE];
    if !read_block(0, &mut probe) {
        return false;
    }
    probe[510] == 0x55 && probe[511] == 0xAA && probe[450] == 0xEE
}

/// 块 0 是不是 G12 的 PLAINFS1（pfs 的盘，别碰）。
fn is_plainfs1_disk() -> bool {
    let mut probe = [0u8; BLOCK_SIZE];
    if !read_block(0, &mut probe) {
        return false;
    }
    &probe[0..8] == b"PLAINFS1"
}

/// 初始化持久化用的块设备。
/// 选盘规则：按槽位从高到低探测，**跳过 GPT 启动盘和 PLAINFS1 盘**，用第一个可用的盘。
/// - 自测链（非 shell 模式）：第一块盘归 G12 的 pfs，所以从第二块起找；
/// - 发行镜像 shell 模式：没有 pfs，所有盘都可以。
/// 成功返回 true。
pub fn init() -> bool {
    let mut bases = [0usize; NUM_SLOTS];
    let n = collect_blks(&mut bases);
    if n == 0 {
        return false;
    }
    // 自测链里最低槽位那块是 pfs 的，跳过
    let min_idx = if crate::shell_mode() { 0 } else { 1 };
    if n <= min_idx {
        return false;
    }
    // 从高槽位往低槽位探测
    let mut i = n;
    while i > min_idx {
        i -= 1;
        let base = bases[i];
        if !bring_up(base) {
            continue;
        }
        if is_gpt_disk() {
            console::write_line("blk: skip gpt boot disk");
            release(base);
            continue;
        }
        if is_plainfs1_disk() {
            console::write_line("blk: skip pfs disk");
            release(base);
            continue;
        }
        console::write_bytes(b"blk: using disk at slot ");
        console::write_u64((i) as u64);
        console::write_bytes(b"\n");
        return true;
    }
    false
}

pub fn is_up() -> bool {
    dev().up
}

/// 一次块请求：`write` = true 写盘，false 读盘。成功返回 true。
fn blk_request(write: bool, block: usize, buf: *mut u8) -> bool {
    let d = dev();
    if !d.up {
        return false;
    }
    let base = d.base;
    let hdr_pa = unsafe { addr_of!(REQ_HDR) as usize };
    let data_pa = unsafe { addr_of!(REQ_DATA) as usize };
    let status_pa = unsafe { addr_of!(REQ_STATUS) as usize };
    let ring = unsafe { addr_of_mut!(RING) as *mut u8 as usize };

    // 写请求：把数据拷进请求缓冲；读请求：稍后从请求缓冲拷出
    unsafe {
        let data = addr_of_mut!(REQ_DATA) as *mut u8;
        if write {
            core::ptr::copy_nonoverlapping(buf, data, BLOCK_SIZE);
        }
        // 请求头：type(u32) reserved(u32) sector(u64)
        let h = addr_of_mut!(REQ_HDR) as *mut u8;
        let ty: u32 = if write { 1 } else { 0 };
        core::ptr::copy_nonoverlapping(ty.to_le_bytes().as_ptr(), h, 4);
        core::ptr::copy_nonoverlapping([0u8; 4].as_ptr(), h.add(4), 4);
        let sec = (block * SECTORS_PER_BLOCK) as u64;
        core::ptr::copy_nonoverlapping(sec.to_le_bytes().as_ptr(), h.add(8), 8);

        // 描述符链：0=hdr → 1=data → 2=status
        write_volatile((ring + DESC_OFF) as *mut u64, hdr_pa as u64);
        write_volatile((ring + DESC_OFF + 8) as *mut u32, 16);
        wr16(ring + DESC_OFF + 12, DESC_F_NEXT);
        wr16(ring + DESC_OFF + 14, 1);

        write_volatile((ring + DESC_OFF + 16) as *mut u64, data_pa as u64);
        write_volatile((ring + DESC_OFF + 16 + 8) as *mut u32, BLOCK_SIZE as u32);
        wr16(
            ring + DESC_OFF + 16 + 12,
            if write { DESC_F_NEXT } else { DESC_F_NEXT | DESC_F_WRITE },
        );
        wr16(ring + DESC_OFF + 16 + 14, 2);

        write_volatile((ring + DESC_OFF + 32) as *mut u64, status_pa as u64);
        write_volatile((ring + DESC_OFF + 32 + 8) as *mut u32, 1);
        wr16(ring + DESC_OFF + 32 + 12, DESC_F_WRITE);
        wr16(ring + DESC_OFF + 32 + 14, 0);

        // 状态字节初始 0xFF
        write_volatile(status_pa as *mut u8, 0xFF);

        // avail ring 加一项
        let idx = rd16(ring + AVAIL_OFF + 2);
        wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
        fence(Ordering::SeqCst);
        wr16(ring + AVAIL_OFF + 2, idx + 1);
    }
    fence(Ordering::SeqCst);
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
        if spins > 50_000_000 {
            console::write_line("blk: request timeout");
            return false;
        }
        core::hint::spin_loop();
    }
    // 读请求：拷出数据
    unsafe {
        let data = addr_of!(REQ_DATA) as *const u8;
        if !write {
            core::ptr::copy_nonoverlapping(data, buf, BLOCK_SIZE);
        }
    }
    let st = unsafe { read_volatile(addr_of!(REQ_STATUS) as *const u8) };
    let iar = r32(base, REG_INTERRUPT_STATUS);
    if iar != 0 {
        w32(base, REG_INTERRUPT_ACK, iar);
    }
    st == 0
}

/// 读一个块到 `out`。
pub fn read_block(block: usize, out: &mut [u8; BLOCK_SIZE]) -> bool {
    blk_request(false, block, out.as_mut_ptr())
}

/// 把 `data` 写到一个块。
pub fn write_block(block: usize, data: &[u8; BLOCK_SIZE]) -> bool {
    blk_request(true, block, data.as_ptr() as *mut u8)
}
