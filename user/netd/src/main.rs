//! G9：用户态 virtio-net 驱动（原始帧收发）。
//!
//! 驱动独占 virtio-mmio 设备窗口（映射在 USER_VIRTIO_BASE，4 页 32 个槽）。
//! QEMU virt 上这台机器的 virtio-mmio 是 **legacy 版本 1**：
//! - 队列用 GuestPageSize / QueueAlign / QueuePFN 配置（不是现代的 QueueReady + 64 位地址）；
//! - virtio-net 头是 10 字节（没有 VERSION_1 的 num_buffers 字段）。
//!
//! 流程：扫描槽位找到 DeviceID=1 的 virtio-net → 初始化 → 两个 virtqueue（0=rx、1=tx）
//! → 发一个 ARP 请求问网关 10.0.2.2 的 MAC → 轮询 rx 队列等回复 → 打印结果 → 退出。
//! 还没有 IP/UDP/TCP 协议栈（G9 只做原始帧）。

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
const REG_CONFIG: usize = 0x100;

const STATUS_ACK: u32 = 1;
const STATUS_DRIVER: u32 = 2;
const STATUS_DRIVER_OK: u32 = 4;

const QSIZE: usize = 16;
const DESC_F_WRITE: u16 = 2;

/// 一页 vring（legacy 布局，QueueAlign = 16）：
/// - desc:   偏移 0，16 字节 × QSIZE = 256
/// - avail:  偏移 256，flags(2) idx(2) ring[16](32) used_event(2) → 到 294
/// - used:   偏移 304（294 向上取整到 16），flags(2) idx(2) ring[16](128) avail_event(2)
const DESC_OFF: usize = 0;
const AVAIL_OFF: usize = 256;
const USED_OFF: usize = 304;

/// virtio-net 头（legacy，未协商 VERSION_1 / MRG_RXBUF）：10 字节
const VNET_HDR: usize = 10;

#[repr(align(4096))]
struct Ring([u8; 4096]);

static mut RING_RX: Ring = Ring([0; 4096]);
static mut RING_TX: Ring = Ring([0; 4096]);

#[repr(align(4096))]
struct Page([u8; 4096]);

static mut RX_BUF: Page = Page([0; 4096]);
static mut TX_BUF: Page = Page([0; 4096]);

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

fn write_hex_byte(b: u8) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let s = [HEX[(b >> 4) as usize], HEX[(b & 0xf) as usize]];
    debug_write(&s);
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
        if r32(base, REG_MAGIC) == 0x74726976 && r32(base, REG_DEVICE_ID) == 1 {
            return Some(base);
        }
        i += 1;
    }
    None
}

/// legacy 队列配置：QueueNum / QueueAlign=16 / QueuePFN（物理页号）。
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

fn ring_addr(ring: *const Ring) -> usize {
    ring as usize
}

/// 把 rx 缓冲挂到 rx 队列（队列 0）。
fn post_rx(base: usize, rx_buf_pa: usize) {
    let ring = unsafe { addr_of_mut!(RING_RX) as *mut u8 as usize };
    // SAFETY: RING_RX 页对齐，一页足够放下 desc/avail/used。
    unsafe {
        // desc[0]
        write_volatile((ring + DESC_OFF) as *mut u64, rx_buf_pa as u64);
        write_volatile((ring + DESC_OFF + 8) as *mut u32, 2048);
        wr16(ring + DESC_OFF + 12, DESC_F_WRITE);
        wr16(ring + DESC_OFF + 14, 0);
        // avail ring 加一项
        let idx = rd16(ring + AVAIL_OFF + 2);
        wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
        fence(Ordering::SeqCst);
        wr16(ring + AVAIL_OFF + 2, idx + 1);
    }
    fence(Ordering::SeqCst);
    w32(base, REG_QUEUE_NOTIFY, 0);
}

/// 发一帧：前 VNET_HDR 字节是 virtio-net 头（全 0），后面是以太网帧。
fn send_frame(base: usize, tx_buf_pa: usize, frame: &[u8]) {
    let buf = unsafe { addr_of_mut!(TX_BUF) as *mut u8 };
    // SAFETY: TX_BUF 页对齐，frame ≤ 1500。
    unsafe {
        let mut i = 0;
        while i < VNET_HDR + frame.len() {
            write_volatile(buf.add(i), 0);
            i += 1;
        }
        let mut j = 0;
        while j < frame.len() {
            write_volatile(buf.add(VNET_HDR + j), frame[j]);
            j += 1;
        }
    }
    let ring = unsafe { addr_of_mut!(RING_TX) as *mut u8 as usize };
    // SAFETY: RING_TX 页对齐。
    unsafe {
        write_volatile((ring + DESC_OFF) as *mut u64, tx_buf_pa as u64);
        write_volatile((ring + DESC_OFF + 8) as *mut u32, (VNET_HDR + frame.len()) as u32);
        wr16(ring + DESC_OFF + 12, 0);
        wr16(ring + DESC_OFF + 14, 0);
        let idx = rd16(ring + AVAIL_OFF + 2);
        wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
        fence(Ordering::SeqCst);
        wr16(ring + AVAIL_OFF + 2, idx + 1);
    }
    fence(Ordering::SeqCst);
    w32(base, REG_QUEUE_NOTIFY, 1);
}

/// 轮询 rx 的 used 环，等到一帧（返回长度），最多等 max_spins 次。
fn wait_rx(base: usize, max_spins: u32) -> Option<usize> {
    let ring = unsafe { addr_of!(RING_RX) as *const u8 as usize };
    // SAFETY: RING_RX 页对齐。
    // 注意：设备可能在 post_rx 之后、我们进入这里之前就已经消费了 rx 描述符
    // （used.idx 从 0 变成 1）。所以“起始 idx”应取“已消费计数”而不是进入时的值。
    let mut start = 0u16;
    let cur = unsafe { rd16(ring + USED_OFF + 2) };
    debug_write(b"netd: rx used idx at start=");
    write_dec(cur as u32);
    debug_write(b"\n");
    if cur > 0 {
        // 已经有帧在 used 环里：直接读第一条
        let elem = USED_OFF + 4 + 8 * (start as usize % QSIZE);
        // SAFETY: 同上。
        let len = unsafe { read_volatile((ring + elem + 4) as *const u32) };
        return Some(len as usize);
    }
    let mut spins = 0u32;
    while spins < max_spins {
        // SAFETY: 同上。
        let idx = unsafe { rd16(ring + USED_OFF + 2) };
        if idx != start {
            let elem = USED_OFF + 4 + 8 * (start as usize % QSIZE);
            // SAFETY: 同上。
            let len = unsafe { read_volatile((ring + elem + 4) as *const u32) };
            let iar = r32(base, REG_INTERRUPT_STATUS);
            if iar != 0 {
                w32(base, REG_INTERRUPT_ACK, iar);
            }
            return Some(len as usize);
        }
        spins += 1;
        if spins % 200_000 == 0 {
            task_yield();
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    debug_write(b"netd: up\n");

    let base = match find_device() {
        Some(b) => b,
        None => {
            debug_write(b"netd: no virtio-net device\n");
            task_exit(1);
        }
    };
    debug_write(b"netd: virtio-net device found\n");

    let ver = r32(base, REG_VERSION);
    debug_write(b"netd: virtio-mmio version ");
    write_dec(ver);
    debug_write(b"\n");
    if ver != 1 {
        debug_write(b"netd: unsupported virtio-mmio version\n");
        task_exit(1);
    }

    // legacy 复位 → ACKNOWLEDGE → DRIVER
    w32(base, REG_STATUS, 0);
    w32(base, REG_GUEST_PAGE_SIZE, 4096);
    let mut status = 0u32;
    status |= STATUS_ACK;
    w32(base, REG_STATUS, status);
    status |= STATUS_DRIVER;
    w32(base, REG_STATUS, status);

    // 读设备特性，协商 MAC（bit 5）
    w32(base, REG_DEVICE_FEATURES_SEL, 0);
    let f0 = r32(base, REG_DEVICE_FEATURES);
    w32(base, REG_DRIVER_FEATURES_SEL, 0);
    w32(base, REG_DRIVER_FEATURES, f0 & (1 << 5));

    let ring_rx_pa = match phys_addr(unsafe { addr_of!(RING_RX) as usize }) {
        Ok(p) => p,
        Err(_) => {
            debug_write(b"netd: phys_addr failed\n");
            task_exit(1);
        }
    };
    let ring_tx_pa = phys_addr(unsafe { addr_of!(RING_TX) as usize }).unwrap_or(0);
    let rx_buf_pa = phys_addr(unsafe { addr_of!(RX_BUF) as usize }).unwrap_or(0);
    let tx_buf_pa = phys_addr(unsafe { addr_of!(TX_BUF) as usize }).unwrap_or(0);

    if !setup_queue_legacy(base, 0, ring_rx_pa) {
        debug_write(b"netd: rx queue setup failed\n");
        task_exit(1);
    }
    if !setup_queue_legacy(base, 1, ring_tx_pa) {
        debug_write(b"netd: tx queue setup failed\n");
        task_exit(1);
    }
    status |= STATUS_DRIVER_OK;
    w32(base, REG_STATUS, status);

    // 读 MAC（config 空间前 6 字节）
    let mut mac = [0u8; 6];
    let mut i = 0;
    while i < 6 {
        // SAFETY: 设备 config 空间。
        mac[i] = unsafe { read_volatile((base + REG_CONFIG + i) as *const u8) };
        i += 1;
    }
    debug_write(b"netd: mac ");
    i = 0;
    while i < 6 {
        if i != 0 {
            debug_write(b":");
        }
        write_hex_byte(mac[i]);
        i += 1;
    }
    debug_write(b"\n");

    // 先挂 rx 缓冲，再发 ARP 请求（网关 10.0.2.2，本机 10.0.2.15）
    post_rx(base, rx_buf_pa);

    let mut frame = [0u8; 42];
    i = 0;
    while i < 6 {
        frame[i] = 0xff; // dst: broadcast
        i += 1;
    }
    i = 0;
    while i < 6 {
        frame[6 + i] = mac[i];
        i += 1;
    }
    frame[12] = 0x08;
    frame[13] = 0x06;
    frame[14] = 0x00;
    frame[15] = 0x01; // htype Ethernet
    frame[16] = 0x08;
    frame[17] = 0x00; // ptype IPv4
    frame[18] = 6;
    frame[19] = 4;
    frame[20] = 0x00;
    frame[21] = 0x01; // request
    i = 0;
    while i < 6 {
        frame[22 + i] = mac[i];
        i += 1;
    }
    frame[28] = 10;
    frame[29] = 0;
    frame[30] = 2;
    frame[31] = 15;
    frame[38] = 10;
    frame[39] = 0;
    frame[40] = 2;
    frame[41] = 2;

    send_frame(base, tx_buf_pa, &frame);
    debug_write(b"netd: arp request sent\n");

    match wait_rx(base, 20_000_000) {
        Some(len) => {
            let rx = unsafe { addr_of!(RX_BUF) as *const u8 };
            // 前 VNET_HDR 字节是 virtio-net 头，后面是以太网帧
            // SAFETY: RX_BUF 页对齐，设备已写入 len 字节。
            let ethertype = unsafe {
                ((read_volatile(rx.add(VNET_HDR + 12)) as u16) << 8)
                    | read_volatile(rx.add(VNET_HDR + 13)) as u16
            };
            // SAFETY: 同上。
            let oper = unsafe {
                ((read_volatile(rx.add(VNET_HDR + 20)) as u16) << 8)
                    | read_volatile(rx.add(VNET_HDR + 21)) as u16
            };
            if ethertype == 0x0806 && oper == 2 && len >= VNET_HDR + 42 {
                debug_write(b"netd: got arp reply\n");
                debug_write(b"netd: arp reply from 10.0.2.2\n");
                debug_write(b"netd: exit\n");
                task_exit(0);
            }
            debug_write(b"netd: unexpected frame\n");
            task_exit(1);
        }
        None => {
            debug_write(b"netd: no arp reply (timeout)\n");
            // 诊断：tx 的 used 有没有前进？isr 是多少？
            let tx_used = unsafe { rd16(addr_of!(RING_TX) as usize + USED_OFF + 2) };
            let rx_used = unsafe { rd16(addr_of!(RING_RX) as usize + USED_OFF + 2) };
            debug_write(b"netd: diag tx_used=");
            write_dec(tx_used as u32);
            debug_write(b" rx_used=");
            write_dec(rx_used as u32);
            debug_write(b" isr=");
            write_dec(r32(base, REG_INTERRUPT_STATUS));
            debug_write(b" status=");
            write_dec(r32(base, REG_STATUS));
            debug_write(b"\n");
            task_exit(1);
        }
    }
}
