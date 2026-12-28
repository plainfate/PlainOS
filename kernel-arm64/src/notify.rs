//! G6：异步通知对象（Notification）——不等待回复的信号。
//!
//! 一个通知对象有一个计数器和一个等待者：
//! - `notify_signal(handle)`：没有等待者时计数器加 1；有等待者就直接交付给它（不计数）并唤醒；
//! - `notify_wait(handle, timeout)`：计数器 > 0 就减 1 并返回；否则阻塞等（可超时）。
//!
//! 这是“异步 IPC”的最小形态：发信号的人不阻塞，等的人拿到“发生过”这件事。

use core::cell::UnsafeCell;
use core::sync::atomic::Ordering;

use crate::task::{self, HandleKind, TaskState};
use crate::trap::TrapFrame;

pub const MAX_NOTIFIES: usize = 16;
const NONE: usize = usize::MAX;

const E_INVALID_ARGUMENT: u64 = 1;
const E_INVALID_HANDLE: u64 = 2;
const E_PERMISSION_DENIED: u64 = 3;
const E_OUT_OF_MEMORY: u64 = 4;
const E_TIMED_OUT: u64 = 6;
const E_WOULD_BLOCK: u64 = 8;

#[derive(Clone, Copy)]
pub struct Notify {
    pub used: bool,
    pub count: u64,
    pub waiter: usize,
}

const EMPTY: Notify = Notify {
    used: false,
    count: 0,
    waiter: NONE,
};

struct NotifyTable(UnsafeCell<[Notify; MAX_NOTIFIES]>);
// SAFETY: 单核；通知表只在系统调用/中断路径里访问。
unsafe impl Sync for NotifyTable {}

static NOTIFIES: NotifyTable = NotifyTable(UnsafeCell::new([EMPTY; MAX_NOTIFIES]));

fn ns() -> &'static mut [Notify; MAX_NOTIFIES] {
    unsafe { &mut *NOTIFIES.0.get() }
}

pub fn init() {
    for n in ns().iter_mut() {
        *n = EMPTY;
    }
}

/// 新建一个通知对象（还没有句柄指向它）。
pub fn create_notify() -> Option<usize> {
    let table = ns();
    for i in 0..MAX_NOTIFIES {
        if !table[i].used {
            table[i] = EMPTY;
            table[i].used = true;
            return Some(i);
        }
    }
    None
}

fn ret_ok(frame: &mut TrapFrame, value: u64) {
    frame.regs[0] = value;
    frame.regs[1] = 0;
}

fn ret_err(frame: &mut TrapFrame, err: u64) {
    frame.regs[0] = u64::MAX;
    frame.regs[1] = err;
}

fn wake_waiter(slot: usize) {
    let t = task::task_at(slot);
    if t.state == TaskState::Blocked {
        t.state = TaskState::Ready;
        t.pending_result = Some((0, 0));
        t.ipc_deadline = 0;
    }
}

/// 15 notify_create() → 通知句柄。
pub fn sys_notify_create(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let n = match create_notify() {
        Some(n) => n,
        None => {
            ret_err(frame, E_OUT_OF_MEMORY);
            return false;
        }
    };
    let h = match task::handle_alloc(cur) {
        Some(h) => h,
        None => {
            ns()[n] = EMPTY;
            ret_err(frame, E_OUT_OF_MEMORY);
            return false;
        }
    };
    task::handle_install(cur, h, HandleKind::Notification, n, task::RIGHTS_ALL);
    ret_ok(frame, h as u64);
    false
}

/// 16 notify_signal(handle) → 0。不阻塞。
pub fn sys_notify_signal(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    let h = match task::handle_lookup(cur, handle) {
        Some(h) if h.kind == HandleKind::Notification => h,
        _ => {
            ret_err(frame, E_INVALID_HANDLE);
            return false;
        }
    };
    if h.rights & task::RIGHTS_SEND == 0 {
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }
    let n = &mut ns()[h.obj];
    if n.waiter != NONE {
        // 有等待者：信号直接交付给它（不增加计数），唤醒后它取走这次通知
        let w = n.waiter;
        n.waiter = NONE;
        wake_waiter(w);
    } else {
        n.count = n.count.saturating_add(1);
    }
    ret_ok(frame, 0);
    false
}

/// 17 notify_wait(handle, timeout_ticks) → 0；超时返回 TimedOut(6)。
pub fn sys_notify_wait(frame: &mut TrapFrame) -> bool {
    let cur = task::current_slot();
    let handle = frame.regs[0] as usize;
    let timeout = frame.regs[1];

    let h = match task::handle_lookup(cur, handle) {
        Some(h) if h.kind == HandleKind::Notification => h,
        _ => {
            ret_err(frame, E_INVALID_HANDLE);
            return false;
        }
    };
    if h.rights & task::RIGHTS_RECV == 0 {
        ret_err(frame, E_PERMISSION_DENIED);
        return false;
    }

    let n = &mut ns()[h.obj];
    if n.count > 0 {
        n.count -= 1;
        ret_ok(frame, 0);
        return false;
    }
    if n.waiter != NONE {
        ret_err(frame, E_WOULD_BLOCK);
        return false;
    }
    n.waiter = cur;
    let t = task::task_at(cur);
    t.state = TaskState::Blocked;
    t.ipc_deadline = if timeout == 0 {
        0
    } else {
        crate::timer::ticks().saturating_add(timeout)
    };
    true
}

/// 定时器 tick 调用：等待通知超时的任务唤醒并返回 TimedOut。
pub fn on_tick(now: u64) {
    for n in ns().iter_mut() {
        if !n.used || n.waiter == NONE {
            continue;
        }
        let t = task::task_at(n.waiter);
        if t.state == TaskState::Blocked && t.ipc_deadline != 0 && now >= t.ipc_deadline {
            let w = n.waiter;
            n.waiter = NONE;
            let t = task::task_at(w);
            t.state = TaskState::Ready;
            t.pending_result = Some((u64::MAX, E_TIMED_OUT));
            t.ipc_deadline = 0;
        }
    }
}

/// 任务退出时：如果它在等通知，把等待槽清掉。
pub fn on_task_exit(slot: usize) {
    for n in ns().iter_mut() {
        if n.used && n.waiter == slot {
            n.waiter = NONE;
        }
    }
}
