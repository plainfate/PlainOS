//! G3：端点、同步 IPC 与句柄操作（arm64）。
//!
//! 模型（G3 简化版）：
//! - 一个端点同一时间只记一个等待接收者、一个待接收的调用者、一个等待回复的调用者；
//! - `ipc_call`：把消息放进内核缓冲 → 若已有接收者就直接交付并唤醒它，否则自己排队等接收者；
//!   无论哪种情况，调用者都阻塞到对方 `ipc_reply` 或超时/对端退出；
//! - `ipc_receive`：有待接收的调用者就直接交付并返回；否则阻塞登记为接收者；
//! - `ipc_reply`：把回复放进调用者的内核缓冲，唤醒它（数据在它恢复时拷进用户缓冲区）；
//! - 超时：定时器 tick 扫描 Blocked 任务；到期限就唤醒并返回 TimedOut；
//! - 对端退出：任务退出时清理端点队列，唤醒等待者返回 PeerClosed。

use core::cell::UnsafeCell;

use crate::mm::pagetable;
use crate::task::{self, HandleKind, TaskState, MAX_MSG, MAX_TASKS};
use crate::trap::TrapFrame;

pub const MAX_ENDPOINTS: usize = 16;
const NONE: usize = usize::MAX;

// 错误码（与 docs/DEVELOPMENT.md 21.4 一致）
pub const E_INVALID_ARGUMENT: u64 = 1;
pub const E_INVALID_HANDLE: u64 = 2;
pub const E_PERMISSION_DENIED: u64 = 3;
pub const E_OUT_OF_MEMORY: u64 = 4;
pub const E_MESSAGE_TOO_LARGE: u64 = 5;
pub const E_TIMED_OUT: u64 = 6;
pub const E_PEER_CLOSED: u64 = 7;
pub const E_WOULD_BLOCK: u64 = 8;
pub const E_NOT_SUPPORTED: u64 = 9;

#[derive(Clone, Copy)]
pub struct Endpoint {
    pub used: bool,
    /// 阻塞在 ipc_receive 等消息的任务。
    pub receiver: usize,
    /// 阻塞在 ipc_call 等接收者的任务。
    pub pending_call: usize,
    /// 已收到消息、阻塞在等回复的调用者任务。
    pub caller: usize,
}

const EMPTY_ENDPOINT: Endpoint = Endpoint {
    used: false,
    receiver: NONE,
    pending_call: NONE,
    caller: NONE,
};

struct EndpointTable(UnsafeCell<[Endpoint; MAX_ENDPOINTS]>);
// SAFETY: 单核；端点表只在系统调用/中断路径里访问。
unsafe impl Sync for EndpointTable {}

static ENDPOINTS: EndpointTable = EndpointTable(UnsafeCell::new([EMPTY_ENDPOINT; MAX_ENDPOINTS]));

fn eps() -> &'static mut [Endpoint; MAX_ENDPOINTS] {
    unsafe { &mut *ENDPOINTS.0.get() }
}

pub fn init() {
    let table = eps();
    for e in table.iter_mut() {
        *e = EMPTY_ENDPOINT;
    }
}

/// 新建一个端点对象（还没有句柄指向它）。
pub fn create_endpoint() -> Option<usize> {
    let table = eps();
    for i in 0..MAX_ENDPOINTS {
        if !table[i].used {
            table[i] = EMPTY_ENDPOINT;
            table[i].used = true;
            return Some(i);
        }
    }
    None
}

/// 回滚：把刚创建、还没交给任何句柄的端点槽放回去。
fn release_endpoint(ep: usize) {
    eps()[ep] = EMPTY_ENDPOINT;
}

fn ret_ok(frame: &mut TrapFrame, value: u64) {
    frame.regs[0] = value;
    frame.regs[1] = 0;
}

fn ret_err(frame: &mut TrapFrame, err: u64) {
    frame.regs[0] = u64::MAX;
    frame.regs[1] = err;
}

fn wake(slot: usize, err: u64) {
    let t = task::task_at(slot);
    if t.state == TaskState::Blocked {
        t.state = TaskState::Ready;
        t.pending_result = Some((u64::MAX, err));
        t.ipc_deadline = 0;
    }
}

fn copy_from_user(ptr: usize, dst: &mut [u8], len: usize) {
    // SAFETY: 调用前已用 user_range_mapped 校验过这段用户内存。
    unsafe { core::ptr::copy_nonoverlapping(ptr as *const u8, dst.as_mut_ptr(), len) };
}

fn copy_to_user(src: &[u8], ptr: usize, len: usize) {
    // SAFETY: 调用前已校验过这段用户内存。
    unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), ptr as *mut u8, len) };
}

// ---------------------------------------------------------------------------
// 系统调用：句柄与端点
// ---------------------------------------------------------------------------

/// 8 endpoint_create() → 新端点的句柄。
pub fn sys_endpoint_create(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let rights = frame.regs[0] as u32;
    let rights = if rights == 0 { task::RIGHTS_ALL } else { rights };
    let ep = match create_endpoint() {
        Some(e) => e,
        None => {
            ret_err(frame, E_OUT_OF_MEMORY);
            return false;
        }
    };
    let h = match task::handle_alloc(cur) {
        Some(h) => h,
        None => {
            release_endpoint(ep);
            ret_err(frame, E_OUT_OF_MEMORY);
            return false;
        }
    };
    task::handle_install(cur, h, HandleKind::Endpoint, ep, rights);
    ret_ok(frame, h as u64);
    false
}

/// 6 handle_duplicate(handle, rights) → 新句柄（权限只能缩小）。
pub fn sys_handle_duplicate(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    let rights = frame.regs[1] as u32;
    let e = match task::handle_lookup(cur, handle) {
        Some(e) => e,
        None => {
            ret_err(frame, E_INVALID_HANDLE);
            return false;
        }
    };
    if rights != 0 && (rights & !e.rights) != 0 {
        // 不能放大权限（24.1：复制时请求更大权限 → PermissionDenied）
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }
    let new_rights = if rights == 0 { e.rights } else { rights };
    if new_rights == 0 {
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }
    let nh = match task::handle_alloc(cur) {
        Some(h) => h,
        None => {
            ret_err(frame, E_OUT_OF_MEMORY);
            return false;
        }
    };
    task::handle_install(cur, nh, e.kind, e.obj, new_rights);
    ret_ok(frame, nh as u64);
    false
}

/// 7 handle_close(handle)。
pub fn sys_handle_close(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    if task::handle_close(cur, handle) {
        ret_ok(frame, 0);
    } else {
        ret_err(frame, E_INVALID_HANDLE);
    }
    false
}

// ---------------------------------------------------------------------------
// 系统调用：同步 IPC
// ---------------------------------------------------------------------------

/// 9 ipc_call(handle, send_ptr, send_len, recv_ptr, recv_cap, timeout_ticks)
/// 成功时返回回复长度（x0）；错误时 x1 = 错误码。
pub fn sys_ipc_call(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    let send_ptr = frame.regs[1] as usize;
    let send_len = frame.regs[2] as usize;
    let recv_ptr = frame.regs[3] as usize;
    let recv_cap = frame.regs[4] as usize;
    let timeout = frame.regs[5];

    let h = match task::handle_lookup(cur, handle) {
        Some(h) if h.kind == HandleKind::Endpoint => h,
        _ => {
            ret_err(frame, E_INVALID_HANDLE);
            return false;
        }
    };
    if h.rights & task::RIGHTS_SEND == 0 {
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }
    if send_len > MAX_MSG || recv_cap > MAX_MSG {
        ret_err(frame, E_MESSAGE_TOO_LARGE);
        return false;
    }
    let l0 = task::task_at(cur).l0;
    if !pagetable::user_range_mapped(l0, send_ptr, send_len)
        || !pagetable::user_range_writable(l0, recv_ptr, recv_cap)
    {
        ret_err(frame, E_INVALID_ARGUMENT);
        return false;
    }

    // G3 单槽模型：槽位已被占用时显式拒绝，不覆盖还活着的等待者（G3 审查阻塞问题 3）
    {
        let ep = &eps()[h.obj];
        let t = task::task_at(cur);
        if ep.pending_call != NONE || ep.caller != NONE || t.ipc_reply_to != NONE {
            ret_err(frame, E_WOULD_BLOCK);
            return false;
        }
        if ep.receiver != NONE && task::task_at(ep.receiver).ipc_reply_to != NONE {
            ret_err(frame, E_WOULD_BLOCK);
            return false;
        }
    }

    {
        let t = task::task_at(cur);
        copy_from_user(send_ptr, &mut t.ipc_send[..send_len], send_len);
        t.ipc_send_len = send_len;
        t.ipc_recv_ptr = recv_ptr;
        t.ipc_recv_cap = recv_cap;
        t.ipc_deadline = if timeout == 0 {
            0
        } else {
            crate::timer::ticks().saturating_add(timeout)
        };
        t.state = TaskState::Blocked;
    }

    let ep = &mut eps()[h.obj];
    let r = ep.receiver;
    if r != NONE {
        ep.receiver = NONE;
        deliver_to_receiver(r, cur, send_len);
        ep.caller = cur;
    } else {
        ep.pending_call = cur;
    }
    true
}

/// 把调用者 `caller` 的消息放进接收者 `r` 的内核收件箱，并唤醒它。
fn deliver_to_receiver(r: usize, caller: usize, len: usize) {
    let t = task::task_at(r);
    let c = task::task_at(caller);
    t.ipc_inbox[..len].copy_from_slice(&c.ipc_send[..len]);
    t.ipc_inbox_len = len;
    t.ipc_inbox_ready = true;
    t.ipc_reply_to = caller;
    t.state = TaskState::Ready;
    t.pending_result = None;
    t.ipc_deadline = 0;
}

/// 10 ipc_receive(handle, buf_ptr, buf_cap, timeout_ticks) → 消息长度。
pub fn sys_ipc_receive(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    let buf_ptr = frame.regs[1] as usize;
    let buf_cap = frame.regs[2] as usize;
    let timeout = frame.regs[3];

    let h = match task::handle_lookup(cur, handle) {
        Some(h) if h.kind == HandleKind::Endpoint => h,
        _ => {
            ret_err(frame, E_INVALID_HANDLE);
            return false;
        }
    };
    if h.rights & task::RIGHTS_RECV == 0 {
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }
    if buf_cap > MAX_MSG {
        ret_err(frame, E_MESSAGE_TOO_LARGE);
        return false;
    }
    let l0 = task::task_at(cur).l0;
    if !pagetable::user_range_writable(l0, buf_ptr, buf_cap) {
        ret_err(frame, E_INVALID_ARGUMENT);
        return false;
    }
    if task::task_at(cur).ipc_reply_to != NONE {
        // 上一条消息还没回复：不能再收新消息
        ret_err(frame, E_WOULD_BLOCK);
        return false;
    }

    let ep = &mut eps()[h.obj];
    let caller = ep.pending_call;
    if caller != NONE {
        if ep.caller != NONE {
            ret_err(frame, E_WOULD_BLOCK);
            return false;
        }
        // 已有调用者在等接收者：立刻交付，返回消息长度
        ep.pending_call = NONE;
        ep.caller = caller;
        let len = task::task_at(caller).ipc_send_len;
        // G3 审查阻塞问题 1：只拷 min(发送长度, 接收方容量)，不能越界写用户缓冲区
        let n = core::cmp::min(len, buf_cap);
        let c = task::task_at(caller);
        copy_to_user(&c.ipc_send[..n], buf_ptr, n);
        {
            let t = task::task_at(cur);
            t.ipc_reply_to = caller;
        }
        ret_ok(frame, n as u64);
        false
    } else {
        if ep.receiver != NONE {
            ret_err(frame, E_WOULD_BLOCK);
            return false;
        }
        // 没有调用者：阻塞等消息
        ep.receiver = cur;
        let t = task::task_at(cur);
        t.ipc_recv_ptr = buf_ptr;
        t.ipc_recv_cap = buf_cap;
        t.ipc_deadline = if timeout == 0 {
            0
        } else {
            crate::timer::ticks().saturating_add(timeout)
        };
        t.state = TaskState::Blocked;
        true
    }
}

/// 11 ipc_reply(token, buf_ptr, buf_len) → 回复长度（token 在 G3 里只作保留）。
pub fn sys_ipc_reply(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let ptr = frame.regs[1] as usize;
    let len = frame.regs[2] as usize;

    let t = task::task_at(cur);
    let target = t.ipc_reply_to;
    if target == NONE {
        ret_err(frame, E_PEER_CLOSED);
        return false;
    }
    if len > MAX_MSG {
        ret_err(frame, E_MESSAGE_TOO_LARGE);
        return false;
    }
    if !pagetable::user_range_mapped(t.l0, ptr, len) {
        ret_err(frame, E_INVALID_ARGUMENT);
        return false;
    }

    let caller = task::task_at(target);
    if caller.state != TaskState::Blocked {
        // 调用者已经超时/退出：迟到的回复不再投递
        t.ipc_reply_to = NONE;
        ret_err(frame, E_PEER_CLOSED);
        return false;
    }
    copy_from_user(ptr, &mut caller.ipc_reply_buf[..len], len);
    caller.ipc_reply_len = len;
    caller.ipc_reply_ready = true;
    caller.ipc_inbox_ready = false;
    caller.pending_result = None;
    caller.state = TaskState::Ready;
    caller.ipc_deadline = 0;

    t.ipc_reply_to = NONE;
    // 端点上的“等回复的调用者”清掉
    for e in eps().iter_mut() {
        if e.used && e.caller == target {
            e.caller = NONE;
        }
    }

    ret_ok(frame, len as u64);
    false
}

// ---------------------------------------------------------------------------
// 超时与任务退出
// ---------------------------------------------------------------------------

/// 定时器 tick 调用：把超时的 Blocked 任务唤醒（返回 TimedOut）。
pub fn on_tick(now: u64) {
    crate::notify::on_tick(now);
    for i in 0..MAX_TASKS {
        let t = task::task_at(i);
        if t.state == TaskState::Blocked && t.ipc_deadline != 0 && now >= t.ipc_deadline {
            for e in eps().iter_mut() {
                if !e.used {
                    continue;
                }
                if e.receiver == i {
                    e.receiver = NONE;
                }
                if e.pending_call == i {
                    e.pending_call = NONE;
                }
                if e.caller == i {
                    e.caller = NONE;
                }
            }
            // 别的任务若正准备回复这个超时的任务，也清掉
            for j in 0..MAX_TASKS {
                if task::task_at(j).ipc_reply_to == i {
                    task::task_at(j).ipc_reply_to = NONE;
                }
            }
            t.state = TaskState::Ready;
            t.pending_result = Some((u64::MAX, E_TIMED_OUT));
            t.ipc_deadline = 0;
            t.ipc_reply_ready = false;
            t.ipc_inbox_ready = false;
            t.ipc_reply_to = NONE;
        }
    }
}

/// 任务退出时清理：唤醒等待它的任务（PeerClosed），清掉端点队列里的引用。
pub fn on_task_exit(slot: usize) {
    crate::notify::on_task_exit(slot);
    let waiting_reply_to = task::task_at(slot).ipc_reply_to;
    if waiting_reply_to != NONE {
        wake(waiting_reply_to, E_PEER_CLOSED);
        for e in eps().iter_mut() {
            if e.used && e.caller == waiting_reply_to {
                e.caller = NONE;
            }
        }
        task::task_at(slot).ipc_reply_to = NONE;
    }

    for e in eps().iter_mut() {
        if !e.used {
            continue;
        }
        if e.receiver == slot {
            e.receiver = NONE;
            if e.pending_call != NONE {
                wake(e.pending_call, E_PEER_CLOSED);
                e.pending_call = NONE;
            }
        }
        if e.pending_call == slot {
            e.pending_call = NONE;
        }
        if e.caller == slot {
            e.caller = NONE;
        }
    }

    for j in 0..MAX_TASKS {
        if task::task_at(j).ipc_reply_to == slot {
            task::task_at(j).ipc_reply_to = NONE;
        }
    }
}
