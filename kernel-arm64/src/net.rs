//! G11：内核 TCP/IP 协议栈（smoltcp）+ virtio-net 驱动 + Linux socket 后端。
//!
//! 为什么放内核里：Linux 兼容层要支持 `socket/connect/read/write`，而 smoltcp 需要
//! 一个能收发的网卡设备。G9 的 netd 是用户态驱动，但 Linux 程序（busybox wget、apk）
//! 用的是普通 socket 系统调用，所以这里把 virtio-net 驱动和协议栈都放进内核，
//! 直接用 socket 系统调用对外服务。
//!
//! 网卡：QEMU virt 的 virtio-mmio 是 **legacy 版本 1**（和 G9 的 netd 一样）：
//! - 队列用 GuestPageSize / QueueAlign / QueuePFN 配置；
//! - virtio-net 头是 10 字节（没有 VERSION_1 的 num_buffers 字段）。
//!
//! 网络配置写死为 QEMU `-netdev user` 的默认值：
//! - 本机 10.0.2.15/24，网关 10.0.2.2，DNS 10.0.2.3。
//!
//! 轮询模型：系统调用在 SVC 里执行时中断是关的，所以这里全部用**忙等轮询**：
//! 每次等待都调用 `poll()` 让 smoltcp 收包/发包，并用 CNTPCT_EL0 做超时。
//! 单核、非重入（只在系统调用路径里访问）。

use core::cell::UnsafeCell;
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use core::sync::atomic::{fence, Ordering};

use alloc::vec;
use alloc::vec::Vec;
use smoltcp::iface::{Config, Interface, SocketHandle, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Instant;
use smoltcp::wire::{
    EthernetAddress, HardwareAddress, IpAddress, IpCidr, IpEndpoint, IpListenEndpoint,
    Ipv4Address,
};

use crate::console;

// ---------- virtio-mmio 寄存器（legacy v1） ----------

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
const REG_CONFIG: usize = 0x100;

const STATUS_ACK: u32 = 1;
const STATUS_DRIVER: u32 = 2;
const STATUS_DRIVER_OK: u32 = 4;

const QSIZE: usize = 16;
const DESC_F_WRITE: u16 = 2;

/// 一页 vring（legacy 布局，QueueAlign = 16）：
/// - desc:   偏移 0，16 字节 × QSIZE = 256
/// - avail:  偏移 256，flags(2) idx(2) ring[16](32) used_event(2)
/// - used:   偏移 304，flags(2) idx(2) ring[16](128) avail_event(2)
const DESC_OFF: usize = 0;
const AVAIL_OFF: usize = 256;
const USED_OFF: usize = 304;

/// virtio-net 头（legacy，未协商 VERSION_1 / MRG_RXBUF）：10 字节
const VNET_HDR: usize = 10;

/// 单帧最大长度（以太网 MTU 1500 + 14 字节头）
const FRAME_MAX: usize = 1514;

#[repr(align(4096))]
struct Page([u8; 4096]);

static mut RING_RX: Page = Page([0; 4096]);
static mut RING_TX: Page = Page([0; 4096]);
static mut RX_BUF: Page = Page([0; 4096]);
static mut TX_BUF: Page = Page([0; 4096]);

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

/// 单调毫秒时间：直接用 arm64 通用定时器的计数器（不依赖中断）。
pub fn now_ms() -> u64 {
    let cnt: u64;
    let frq: u64;
    // SAFETY: 读取系统寄存器不会访问内存。
    unsafe {
        core::arch::asm!("mrs {}, cntpct_el0", out(reg) cnt, options(nostack, nomem));
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) frq, options(nostack, nomem));
    }
    if frq == 0 {
        0
    } else {
        cnt / (frq / 1000).max(1)
    }
}

// ---------- 设备状态 ----------

#[derive(Clone, Copy)]
struct DevState {
    base: usize,
    up: bool,
    rx_used: u16,
    tx_used: u16,
}

struct DevCell(UnsafeCell<DevState>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for DevCell {}

static DEV: DevCell = DevCell(UnsafeCell::new(DevState {
    base: 0,
    up: false,
    rx_used: 0,
    tx_used: 0,
}));

fn dev() -> &'static mut DevState {
    // SAFETY: 单核。
    unsafe { &mut *DEV.0.get() }
}

/// 零尺寸的 smoltcp 设备适配器：真正状态都在静态变量里。
pub struct VirtioNet;

/// 接收令牌：在 `receive` 时就把帧拷进自己的缓冲并立刻把描述符还给设备，
/// 这样即使设备马上写下一帧也不会覆盖还没被 smoltcp 消费的数据。
pub struct NetRxToken {
    buf: [u8; FRAME_MAX],
    len: usize,
}

/// 发送令牌：`consume` 时填 virtio-net 头 + 帧，通知队列 1，并等设备消费完。
pub struct NetTxToken;

impl RxToken for NetRxToken {
    fn consume<R, F>(self, f: F) -> R
    where
        F: FnOnce(&[u8]) -> R,
    {
        f(&self.buf[..self.len])
    }
}

impl TxToken for NetTxToken {
    fn consume<R, F>(self, len: usize, f: F) -> R
    where
        F: FnOnce(&mut [u8]) -> R,
    {
        let d = dev();
        let base = d.base;
        let tx_buf = unsafe { addr_of_mut!(TX_BUF) as *mut u8 };
        let total = VNET_HDR + len;
        // 清 virtio-net 头（10 字节全 0）
        // SAFETY: TX_BUF 页对齐，total ≤ VNET_HDR + FRAME_MAX < 4096。
        unsafe {
            let mut i = 0;
            while i < VNET_HDR {
                write_volatile(tx_buf.add(i), 0);
                i += 1;
            }
            let frame = core::slice::from_raw_parts_mut(tx_buf.add(VNET_HDR), len);
            let r = f(frame);
            // 描述符 0 → TX_BUF，长度 total，无写标志
            let ring = addr_of_mut!(RING_TX) as *mut u8 as usize;
            write_volatile((ring + DESC_OFF) as *mut u64, tx_buf as u64);
            write_volatile((ring + DESC_OFF + 8) as *mut u32, total as u32);
            wr16(ring + DESC_OFF + 12, 0);
            wr16(ring + DESC_OFF + 14, 0);
            let idx = rd16(ring + AVAIL_OFF + 2);
            wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
            fence(Ordering::SeqCst);
            wr16(ring + AVAIL_OFF + 2, idx + 1);
            fence(Ordering::SeqCst);
            w32(base, REG_QUEUE_NOTIFY, 1);
            // 等设备消费（used.idx 前进）
            let mut spins = 0u32;
            while rd16(ring + USED_OFF + 2) == d.tx_used {
                spins += 1;
                if spins > 50_000_000 {
                    break;
                }
                core::hint::spin_loop();
            }
            d.tx_used = rd16(ring + USED_OFF + 2);
            let iar = r32(base, REG_INTERRUPT_STATUS);
            if iar != 0 {
                w32(base, REG_INTERRUPT_ACK, iar);
            }
            r
        }
    }
}

impl Device for VirtioNet {
    type RxToken<'a> = NetRxToken;
    type TxToken<'a> = NetTxToken;

    fn receive(&mut self, _timestamp: Instant) -> Option<(NetRxToken, NetTxToken)> {
        let d = dev();
        if !d.up {
            return None;
        }
        let ring = unsafe { addr_of!(RING_RX) as *const u8 as usize };
        // SAFETY: RING_RX 页对齐。
        unsafe {
            let used = rd16(ring + USED_OFF + 2);
            if used == d.rx_used {
                return None;
            }
            let elem = USED_OFF + 4 + 8 * (d.rx_used as usize % QSIZE);
            let total = read_volatile((ring + elem + 4) as *const u32) as usize;
            let rx = addr_of!(RX_BUF) as *const u8;
            // 去掉 10 字节 virtio-net 头，拷进令牌自己的缓冲
            let flen = total.saturating_sub(VNET_HDR).min(FRAME_MAX);
            let mut tok = NetRxToken {
                buf: [0; FRAME_MAX],
                len: flen,
            };
            let mut i = 0;
            while i < flen {
                tok.buf[i] = read_volatile(rx.add(VNET_HDR + i));
                i += 1;
            }
            d.rx_used = d.rx_used.wrapping_add(1);
            // 立刻把描述符 0 还给设备（重新挂到 avail 环并通知）
            let rx_pa = rx as usize;
            write_volatile((ring + DESC_OFF) as *mut u64, rx_pa as u64);
            write_volatile((ring + DESC_OFF + 8) as *mut u32, 2048);
            wr16(ring + DESC_OFF + 12, DESC_F_WRITE);
            wr16(ring + DESC_OFF + 14, 0);
            let idx = rd16(ring + AVAIL_OFF + 2);
            wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
            fence(Ordering::SeqCst);
            wr16(ring + AVAIL_OFF + 2, idx + 1);
            fence(Ordering::SeqCst);
            w32(d.base, REG_QUEUE_NOTIFY, 0);
            let iar = r32(d.base, REG_INTERRUPT_STATUS);
            if iar != 0 {
                w32(d.base, REG_INTERRUPT_ACK, iar);
            }
            Some((tok, NetTxToken))
        }
    }

    fn transmit(&mut self, _timestamp: Instant) -> Option<NetTxToken> {
        if dev().up {
            Some(NetTxToken)
        } else {
            None
        }
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = FRAME_MAX;
        caps
    }
}

// ---------- 协议栈 ----------

struct Stack {
    iface: Interface,
    sockets: SocketSet<'static>,
}

struct StackCell(UnsafeCell<Option<Stack>>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for StackCell {}

static STACK: StackCell = StackCell(UnsafeCell::new(None));

fn stack() -> &'static mut Option<Stack> {
    // SAFETY: 单核。
    unsafe { &mut *STACK.0.get() }
}

/// 网卡是否已经初始化。
pub fn is_up() -> bool {
    dev().up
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

/// 初始化网卡 + 协议栈。成功返回 true。
pub fn init() -> bool {
    let base = match find_device() {
        Some(b) => b,
        None => {
            console::write_line("net: no virtio-net device");
            return false;
        }
    };
    let ver = r32(base, REG_VERSION);
    if ver != 1 {
        console::write_line("net: unsupported virtio-mmio version");
        return false;
    }

    // legacy 复位 → ACK → DRIVER
    w32(base, REG_STATUS, 0);
    w32(base, REG_GUEST_PAGE_SIZE, 4096);
    w32(base, REG_STATUS, STATUS_ACK);
    w32(base, REG_STATUS, STATUS_ACK | STATUS_DRIVER);
    // 只协商 MAC（bit 5），不协商 VERSION_1 → 头是 10 字节
    w32(base, REG_DEVICE_FEATURES_SEL, 0);
    let f0 = r32(base, REG_DEVICE_FEATURES);
    w32(base, REG_DRIVER_FEATURES_SEL, 0);
    w32(base, REG_DRIVER_FEATURES, f0 & (1 << 5));

    let ring_rx_pa = unsafe { addr_of!(RING_RX) as usize };
    let ring_tx_pa = unsafe { addr_of!(RING_TX) as usize };
    if !setup_queue_legacy(base, 0, ring_rx_pa) || !setup_queue_legacy(base, 1, ring_tx_pa) {
        console::write_line("net: queue setup failed");
        return false;
    }
    w32(base, REG_STATUS, STATUS_ACK | STATUS_DRIVER | STATUS_DRIVER_OK);

    // 读 MAC
    let mut mac = [0u8; 6];
    let mut i = 0;
    while i < 6 {
        // SAFETY: 设备 config 空间。
        mac[i] = unsafe { read_volatile((base + REG_CONFIG + i) as *const u8) };
        i += 1;
    }

    let d = dev();
    d.base = base;
    d.rx_used = 0;
    d.tx_used = 0;
    d.up = true;

    // 先把 rx 描述符 0 挂上（2048 字节，设备可写）
    let rx_buf_pa = unsafe { addr_of!(RX_BUF) as usize };
    let ring = unsafe { addr_of_mut!(RING_RX) as *mut u8 as usize };
    // SAFETY: RING_RX 页对齐。
    unsafe {
        write_volatile((ring + DESC_OFF) as *mut u64, rx_buf_pa as u64);
        write_volatile((ring + DESC_OFF + 8) as *mut u32, 2048);
        wr16(ring + DESC_OFF + 12, DESC_F_WRITE);
        wr16(ring + DESC_OFF + 14, 0);
        let idx = rd16(ring + AVAIL_OFF + 2);
        wr16(ring + AVAIL_OFF + 4 + 2 * (idx as usize % QSIZE), 0);
        fence(Ordering::SeqCst);
        wr16(ring + AVAIL_OFF + 2, idx + 1);
    }
    fence(Ordering::SeqCst);
    w32(base, REG_QUEUE_NOTIFY, 0);

    // 建 smoltcp 接口
    let mut devs = VirtioNet;
    let mut config = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac)));
    config.random_seed = 0x1234_5678_9abc_def0 ^ now_ms();
    let mut iface = Interface::new(config, &mut devs, Instant::from_millis(now_ms() as i64));
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(IpCidr::new(IpAddress::v4(10, 0, 2, 15), 24));
    });
    let _ = iface
        .routes_mut()
        .add_default_ipv4_route(Ipv4Address::new(10, 0, 2, 2));
    let sockets: SocketSet<'static> = SocketSet::new(Vec::new());

    *stack() = Some(Stack { iface, sockets });

    console::write_bytes(b"net: up, mac ");
    for (i, b) in mac.iter().enumerate() {
        if i != 0 {
            console::write_bytes(b":");
        }
        let hex = b"0123456789abcdef";
        console::write_bytes(&[hex[(*b >> 4) as usize], hex[(*b & 0xf) as usize]]);
    }
    console::write_line("");
    true
}

/// 让协议栈收包/发包一次。系统调用里每次等待都调用它。
pub fn poll() {
    if !dev().up {
        return;
    }
    if let Some(st) = stack().as_mut() {
        let mut devs = VirtioNet;
        let _ = st
            .iface
            .poll(Instant::from_millis(now_ms() as i64), &mut devs, &mut st.sockets);
    }
}

// ---------- Linux socket 表 ----------

/// socket fd 的 fd_file 编码：0xC0..0xCF 对应 16 个 socket 槽。
pub const SOCK_FD_BASE: u8 = 0xC0;
pub const MAX_SOCKS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SockKind {
    Tcp,
    Udp,
}

#[derive(Clone, Copy)]
struct Sock {
    kind: SockKind,
    handle: Option<SocketHandle>,
    /// 对端地址（UDP connect 后记住；TCP 不用）
    peer: (u8, u8, u8, u8, u16),
    has_peer: bool,
    /// 最近一次 UDP 收到数据的来源（recvfrom 用）
    last_src: (u8, u8, u8, u8, u16),
    /// UDP 是否已经绑定了本地端口
    bound: bool,
}

struct SockTable(UnsafeCell<[Option<Sock>; MAX_SOCKS]>);
// SAFETY: 单核；只在系统调用路径里访问。
unsafe impl Sync for SockTable {}

static SOCKS: SockTable = SockTable(UnsafeCell::new([None; MAX_SOCKS]));

fn socks() -> &'static mut [Option<Sock>; MAX_SOCKS] {
    // SAFETY: 单核。
    unsafe { &mut *SOCKS.0.get() }
}

/// 新建一个 socket，返回 fd_file 编码（0xC0|槽号）。
/// `kind`: 1 = SOCK_STREAM（TCP），2 = SOCK_DGRAM（UDP）。
pub fn sock_alloc(kind: i64) -> Option<u8> {
    let st = stack().as_mut()?;
    let table = socks();
    let slot = table.iter().position(|s| s.is_none())?;
    let (k, handle) = if kind == 1 {
        let rx = tcp::SocketBuffer::new(vec![0u8; 16384]);
        let tx = tcp::SocketBuffer::new(vec![0u8; 8192]);
        let s = tcp::Socket::new(rx, tx);
        (SockKind::Tcp, st.sockets.add(s))
    } else if kind == 2 {
        // UDP：小缓冲即可（DNS 报文最大 512 字节，加些余量）
        let rx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 2048]);
        let tx = udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0u8; 2048]);
        let s = udp::Socket::new(rx, tx);
        (SockKind::Udp, st.sockets.add(s))
    } else {
        return None;
    };
    table[slot] = Some(Sock {
        kind: k,
        handle: Some(handle),
        peer: (0, 0, 0, 0, 0),
        has_peer: false,
        last_src: (0, 0, 0, 0, 0),
        bound: false,
    });
    Some(SOCK_FD_BASE | slot as u8)
}

/// 给 UDP socket 绑定一个本地端口（第一次发送/接收前调用）。
fn udp_ensure_bound(st: &mut Stack, h: SocketHandle) -> bool {
    static NEXT_UPORT: core::sync::atomic::AtomicU16 =
        core::sync::atomic::AtomicU16::new(41000);
    let sock = st.sockets.get_mut::<udp::Socket>(h);
    if sock.endpoint().port != 0 {
        return true;
    }
    let p = NEXT_UPORT.fetch_add(1, Ordering::Relaxed);
    sock.bind(IpListenEndpoint {
        addr: None,
        port: p,
    })
    .is_ok()
}

fn sock_of(fi: u8) -> Option<(usize, Sock)> {
    if fi < SOCK_FD_BASE || (fi - SOCK_FD_BASE) as usize >= MAX_SOCKS {
        return None;
    }
    let idx = (fi - SOCK_FD_BASE) as usize;
    socks()[idx].map(|s| (idx, s))
}

/// 释放 socket（关闭连接后调用）。
pub fn sock_free(fi: u8) {
    if let Some((idx, s)) = sock_of(fi) {
        if let (Some(st), Some(h)) = (stack().as_mut(), s.handle) {
            match s.kind {
                SockKind::Tcp => {
                    let sock = st.sockets.get_mut::<tcp::Socket>(h);
                    sock.close();
                }
                SockKind::Udp => {
                    let sock = st.sockets.get_mut::<udp::Socket>(h);
                    sock.close();
                }
            }
            // 让 FIN 发出去（等一小会儿）
            let deadline = now_ms() + 300;
            while now_ms() < deadline {
                poll();
                if s.kind == SockKind::Tcp {
                    if let Some(st2) = stack().as_mut() {
                        if let Some(h2) = s.handle {
                            if st2.sockets.get::<tcp::Socket>(h2).state() == tcp::State::Closed {
                                break;
                            }
                        }
                    }
                } else {
                    break;
                }
            }
            if let Some(st3) = stack().as_mut() {
                st3.sockets.remove(h);
            }
        }
        socks()[idx] = None;
    }
}

/// connect 的通用入口：TCP 走三次握手，UDP 记住对端地址即可。
pub fn sock_connect(fi: u8, ip: [u8; 4], port: u16) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    if s.kind == SockKind::Tcp {
        return tcp_connect(fi, ip, port);
    }
    // UDP：绑定本地端口、记住对端
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    if let Some(h) = s.handle {
        if !udp_ensure_bound(st, h) {
            return EBADF;
        }
    }
    if let Some(slot) = socks()[((fi - SOCK_FD_BASE) as usize)].as_mut() {
        slot.peer = (ip[0], ip[1], ip[2], ip[3], port);
        slot.has_peer = true;
    }
    0
}

/// UDP 发送到指定地址。
pub fn udp_send_to(fi: u8, ip: [u8; 4], port: u16, data: &[u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    if !udp_ensure_bound(st, h) {
        return EBADF;
    }
    let remote = IpEndpoint::new(IpAddress::v4(ip[0], ip[1], ip[2], ip[3]), port);
    {
        let sock = st.sockets.get_mut::<udp::Socket>(h);
        if let Err(_) = sock.send_slice(data, remote) {
            console::write_line("net: udp send_slice failed");
            return EAGAIN_IO;
        }
    }
    // 把包发出去
    let deadline = now_ms() + 2000;
    while now_ms() < deadline {
        poll();
        if let Some(st2) = stack().as_mut() {
            if st2.sockets.get::<udp::Socket>(h).send_queue() == 0 {
                break;
            }
        }
        core::hint::spin_loop();
    }
    data.len() as i64
}

/// UDP 发送（用 connect 记住的对端）。
pub fn udp_send(fi: u8, data: &[u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    if !s.has_peer {
        return ENOTCONN_IO;
    }
    let p = s.peer;
    udp_send_to(fi, [p.0, p.1, p.2, p.3], p.4, data)
}

/// UDP 接收（阻塞轮询最多 5 秒）。
pub fn udp_recv(fi: u8, buf: &mut [u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    if !udp_ensure_bound(st, h) {
        return EBADF;
    }
    let deadline = now_ms() + 5000;
    loop {
        poll();
        let sock = st.sockets.get_mut::<udp::Socket>(h);
        if sock.can_recv() {
            match sock.recv_slice(buf) {
                Ok((n, meta)) => {
                    let a = match meta.endpoint.addr {
                        IpAddress::Ipv4(v4) => v4.octets(),
                        _ => [0, 0, 0, 0],
                    };
                    if let Some(slot) = socks()[((fi - SOCK_FD_BASE) as usize)].as_mut() {
                        slot.last_src = (a[0], a[1], a[2], a[3], meta.endpoint.port);
                    }
                    return n as i64;
                }
                Err(_) => {}
            }
        }
        if now_ms() > deadline {
            return ETIMEDOUT;
        }
        core::hint::spin_loop();
    }
}

/// 通用发送：按 socket 类型分派（sendto 没有目的地址时用）。
pub fn sock_send(fi: u8, data: &[u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    if s.kind == SockKind::Tcp {
        tcp_send(fi, data)
    } else {
        udp_send(fi, data)
    }
}

/// 非阻塞接收（musl 的 DNS 解析器用非阻塞 UDP + ppoll）：没有数据返回 -EAGAIN。
pub fn sock_recv_nb(fi: u8, buf: &mut [u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    poll();
    match s.kind {
        SockKind::Udp => {
            if !udp_ensure_bound(st, h) {
                return EBADF;
            }
            let sock = st.sockets.get_mut::<udp::Socket>(h);
            if sock.can_recv() {
                match sock.recv_slice(buf) {
                    Ok((n, meta)) => {
                        let a = match meta.endpoint.addr {
                            IpAddress::Ipv4(v4) => v4.octets(),
                            _ => [0, 0, 0, 0],
                        };
                        if let Some(slot) = socks()[((fi - SOCK_FD_BASE) as usize)].as_mut() {
                            slot.last_src = (a[0], a[1], a[2], a[3], meta.endpoint.port);
                        }
                        return n as i64;
                    }
                    Err(_) => {}
                }
            }
            EAGAIN_IO
        }
        SockKind::Tcp => {
            let sock = tcp_socket(st, h);
            if sock.can_recv() {
                match sock.recv_slice(buf) {
                    Ok(n) if n > 0 => return n as i64,
                    _ => {}
                }
            }
            match sock.state() {
                tcp::State::CloseWait | tcp::State::TimeWait | tcp::State::Closed | tcp::State::LastAck => 0,
                _ => EAGAIN_IO,
            }
        }
    }
}

/// 带目的地址的发送（sendto）：UDP 用目的地址，TCP 忽略目的地址。
pub fn sock_send_dest(fi: u8, ip: [u8; 4], port: u16, data: &[u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    if s.kind == SockKind::Tcp {
        tcp_send(fi, data)
    } else {
        udp_send_to(fi, ip, port, data)
    }
}

/// 通用接收：按 socket 类型分派。
pub fn sock_recv(fi: u8, buf: &mut [u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    if s.kind == SockKind::Tcp {
        tcp_recv(fi, buf)
    } else {
        udp_recv(fi, buf)
    }
}

/// 这个 socket 最近一次 UDP 收到的来源地址（recvfrom 回填用）。
pub fn udp_last_src(fi: u8) -> (u8, u8, u8, u8, u16) {
    match sock_of(fi) {
        Some((_, s)) => s.last_src,
        None => (0, 0, 0, 0, 0),
    }
}

const EAGAIN_IO: i64 = -11;
const ENOTCONN_IO: i64 = -107;

// ---------- TCP 操作 ----------

const ETIMEDOUT: i64 = -110;
const ECONNREFUSED: i64 = -111;
const ENETUNREACH: i64 = -101;
const EPIPE: i64 = -32;
const EBADF: i64 = -9;

fn tcp_socket(st: &mut Stack, h: SocketHandle) -> &mut tcp::Socket<'static> {
    st.sockets.get_mut::<tcp::Socket>(h)
}

/// connect：阻塞轮询直到 Established（最多 10 秒）。
pub fn tcp_connect(fi: u8, ip: [u8; 4], port: u16) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    let remote = IpEndpoint::new(IpAddress::v4(ip[0], ip[1], ip[2], ip[3]), port);
    // 本地端口：每次 connect 递增（避免和上一次 TIME-WAIT 冲突）
    static NEXT_PORT: core::sync::atomic::AtomicU16 = core::sync::atomic::AtomicU16::new(40000);
    let lport = NEXT_PORT.fetch_add(1, Ordering::Relaxed);
    let local = IpListenEndpoint {
        addr: None,
        port: lport,
    };
    {
        let cx = st.iface.context();
        let sock = st.sockets.get_mut::<tcp::Socket>(h);
        if let Err(e) = sock.connect(cx, remote, local) {
            console::write_bytes(b"net: connect error ");
            console::write_line(match e {
                smoltcp::socket::tcp::ConnectError::InvalidState => "InvalidState",
                smoltcp::socket::tcp::ConnectError::Unaddressable => "Unaddressable",
            });
            return ECONNREFUSED;
        }
    }
    let deadline = now_ms() + 10_000;
    loop {
        poll();
        let sock = tcp_socket(st, h);
        match sock.state() {
            tcp::State::Established => return 0,
            tcp::State::Closed => return ECONNREFUSED,
            _ => {}
        }
        if now_ms() > deadline {
            sock.abort();
            return ETIMEDOUT;
        }
    }
}

/// 发送数据（阻塞轮询直到全部进入发送缓冲，最多 10 秒）。
pub fn tcp_send(fi: u8, data: &[u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    let mut off = 0usize;
    let deadline = now_ms() + 10_000;
    while off < data.len() {
        poll();
        let sock = tcp_socket(st, h);
        if sock.state() == tcp::State::Closed {
            return if off > 0 { off as i64 } else { EPIPE };
        }
        match sock.send_slice(&data[off..]) {
            Ok(n) => off += n,
            Err(_) => {}
        }
        if off < data.len() {
            if now_ms() > deadline {
                return if off > 0 { off as i64 } else { ETIMEDOUT };
            }
            core::hint::spin_loop();
        }
    }
    off as i64
}

/// 接收数据：有数据就返回字节数；对端关闭且没数据返回 0；超时返回 -ETIMEDOUT。
pub fn tcp_recv(fi: u8, buf: &mut [u8]) -> i64 {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return EBADF,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return EBADF,
    };
    let st = match stack().as_mut() {
        Some(st) => st,
        None => return ENETUNREACH,
    };
    let deadline = now_ms() + 15_000;
    loop {
        poll();
        let sock = tcp_socket(st, h);
        if sock.can_recv() {
            match sock.recv_slice(buf) {
                Ok(n) if n > 0 => return n as i64,
                Ok(_) => {}
                Err(_) => {}
            }
        }
        let state = sock.state();
        if !sock.can_recv() {
            match state {
                tcp::State::CloseWait | tcp::State::TimeWait | tcp::State::Closed | tcp::State::LastAck => {
                    return 0;
                }
                _ => {}
            }
        }
        if now_ms() > deadline {
            return ETIMEDOUT;
        }
        core::hint::spin_loop();
    }
}

/// 这个 socket 现在能不能读（有数据或对端已关）——给 ppoll 用。
pub fn tcp_readable(fi: u8) -> bool {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return false,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return false,
    };
    if let Some(st) = stack().as_mut() {
        if s.kind == SockKind::Udp {
            return st.sockets.get::<udp::Socket>(h).can_recv();
        }
        let sock = tcp_socket(st, h);
        if sock.can_recv() {
            return true;
        }
        matches!(
            sock.state(),
            tcp::State::CloseWait | tcp::State::TimeWait | tcp::State::Closed | tcp::State::LastAck
        )
    } else {
        false
    }
}

/// 这个 socket 现在能不能写——给 ppoll 用。
pub fn tcp_writable(fi: u8) -> bool {
    let (_, s) = match sock_of(fi) {
        Some(v) => v,
        None => return false,
    };
    let h = match s.handle {
        Some(h) => h,
        None => return false,
    };
    if let Some(st) = stack().as_mut() {
        if s.kind == SockKind::Udp {
            return st.sockets.get::<udp::Socket>(h).can_send();
        }
        let sock = tcp_socket(st, h);
        matches!(sock.state(), tcp::State::Established | tcp::State::CloseWait) && sock.can_send()
    } else {
        false
    }
}

/// 忽略：给编译用的占位（防止未用告警）。
pub fn _unused() {
    let _ = IpAddress::v4(0, 0, 0, 0);
    let _ = IpEndpoint::new(IpAddress::v4(0, 0, 0, 0), 0);
}
