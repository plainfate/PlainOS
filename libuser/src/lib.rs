//! plainkernel 用户态运行时库 libuser（G2 最小版 + G3 IPC 封装）。
//!
//! 提供系统调用封装（arm64：x8 调用号，x0–x5 参数，x0 返回，x1 错误码）、
//! 程序入口 `_start` 和 panic 处理。

#![no_std]

use core::arch::asm;

/// 系统调用：返回 (x0, x1)。
#[inline]
fn syscall(num: usize, a0: usize, a1: usize) -> (usize, usize) {
    let ret: usize;
    let err: usize;
    // SAFETY: 内核保存/恢复所有寄存器；svc #0 进入内核。
    unsafe {
        asm!(
            "svc #0",
            in("x8") num,
            inlateout("x0") a0 => ret,
            inlateout("x1") a1 => err,
            options(nostack),
        );
    }
    (ret, err)
}

/// 六参数系统调用（x0–x5）。
#[inline]
fn syscall6(
    num: usize,
    a0: usize,
    a1: usize,
    a2: usize,
    a3: usize,
    a4: usize,
    a5: usize,
) -> (usize, usize) {
    let ret: usize;
    let err: usize;
    // SAFETY: 内核保存/恢复所有寄存器；svc #0 进入内核。
    unsafe {
        asm!(
            "svc #0",
            in("x8") num,
            inlateout("x0") a0 => ret,
            inlateout("x1") a1 => err,
            in("x2") a2,
            in("x3") a3,
            in("x4") a4,
            in("x5") a5,
            options(nostack),
        );
    }
    (ret, err)
}

/// 调试输出：把 bytes 写给内核的调试控制台。返回写入字节数。
pub fn debug_write(bytes: &[u8]) -> usize {
    let (ret, err) = syscall(0, bytes.as_ptr() as usize, bytes.len());
    if err != 0 {
        usize::MAX
    } else {
        ret
    }
}

/// 主动让出 CPU。
pub fn task_yield() {
    let _ = syscall(2, 0, 0);
}

/// 结束当前任务。
pub fn task_exit(code: usize) -> ! {
    loop {
        let _ = syscall(1, code, 0);
    }
}

// ---------------------------------------------------------------------------
// G3：句柄与同步 IPC
// ---------------------------------------------------------------------------

/// 8 endpoint_create() → 新端点句柄。
pub fn endpoint_create() -> Result<usize, usize> {
    let (ret, err) = syscall(8, 0, 0);
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 6 handle_duplicate(handle, rights) → 新句柄。rights=0 表示复制原权限。
pub fn handle_duplicate(handle: usize, rights: usize) -> Result<usize, usize> {
    let (ret, err) = syscall(6, handle, rights);
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 7 handle_close(handle)。
pub fn handle_close(handle: usize) -> Result<(), usize> {
    let (_, err) = syscall(7, handle, 0);
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

/// 9 ipc_call(handle, send, recv, timeout_ticks) → 回复长度。
/// timeout_ticks = 0 表示不超时。
pub fn ipc_call(
    handle: usize,
    send: &[u8],
    recv: &mut [u8],
    timeout_ticks: usize,
) -> Result<usize, usize> {
    let (ret, err) = syscall6(
        9,
        handle,
        send.as_ptr() as usize,
        send.len(),
        recv.as_mut_ptr() as usize,
        recv.len(),
        timeout_ticks,
    );
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 9 ipc_call 的原始版本（测试非法指针用）。
pub fn ipc_call_raw(
    handle: usize,
    send_ptr: usize,
    send_len: usize,
    recv_ptr: usize,
    recv_cap: usize,
    timeout_ticks: usize,
) -> Result<usize, usize> {
    let (ret, err) = syscall6(
        9,
        handle,
        send_ptr,
        send_len,
        recv_ptr,
        recv_cap,
        timeout_ticks,
    );
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 10 ipc_receive(handle, recv, timeout_ticks) → 消息长度。
pub fn ipc_receive(
    handle: usize,
    recv: &mut [u8],
    timeout_ticks: usize,
) -> Result<usize, usize> {
    let (ret, err) = syscall6(
        10,
        handle,
        recv.as_mut_ptr() as usize,
        recv.len(),
        timeout_ticks,
        0,
        0,
    );
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 11 ipc_reply(token, data) → 回复长度。token 在 G3 里只作保留（传 0）。
pub fn ipc_reply(token: usize, data: &[u8]) -> Result<usize, usize> {
    let (ret, err) = syscall6(11, token, data.as_ptr() as usize, data.len(), 0, 0, 0);
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 13 irq_wait(intid)：阻塞直到该中断到达（G4 串口服务用）。
pub fn irq_wait(intid: usize) -> usize {
    let (ret, _err) = syscall(13, intid, 0);
    ret
}

/// 14 irq_ack(intid)：清 pending、重新打开该中断。
pub fn irq_ack(intid: usize) {
    let _ = syscall(14, intid, 0);
}

// ---------------------------------------------------------------------------
// G6：异步通知与调度
// ---------------------------------------------------------------------------

/// 15 notify_create() → 通知对象句柄。
pub fn notify_create() -> Result<usize, usize> {
    let (ret, err) = syscall(15, 0, 0);
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

/// 16 notify_signal(handle)：发一次通知（没有等待者时计数 +1；有等待者直接交付），不阻塞。
pub fn notify_signal(handle: usize) -> Result<(), usize> {
    let (_, err) = syscall(16, handle, 0);
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

/// 17 notify_wait(handle, timeout_ticks)：等一次通知；timeout=0 表示不超时。
pub fn notify_wait(handle: usize, timeout_ticks: usize) -> Result<(), usize> {
    let (_, err) = syscall(17, handle, timeout_ticks);
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

/// 18 set_priority(prio)：设置当前任务优先级（0..=7，越大越优先）。
pub fn set_priority(prio: usize) -> Result<(), usize> {
    let (_, err) = syscall(18, prio, 0);
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

/// 19 sched_set_policy(policy)：0 = RoundRobin，1 = Priority。
pub fn sched_set_policy(policy: usize) -> Result<(), usize> {
    let (_, err) = syscall(19, policy, 0);
    if err == 0 {
        Ok(())
    } else {
        Err(err)
    }
}

/// 20 get_priority() → 当前任务优先级。
pub fn get_priority() -> usize {
    let (ret, _) = syscall(20, 0, 0);
    ret
}

/// 21 phys_addr(va)：用户虚拟地址 → 物理地址（G9：virtio 队列要用物理地址）。
pub fn phys_addr(va: usize) -> Result<usize, usize> {
    let (ret, err) = syscall(21, va, 0);
    if err == 0 {
        Ok(ret)
    } else {
        Err(err)
    }
}

extern "C" {
    /// 用户程序自己的 main（由各用户程序提供）。
    fn main() -> !;
}

/// 用户程序入口：内核把 ELR 设到这里。
#[no_mangle]
#[link_section = ".text.entry"]
pub extern "C" fn _start() -> ! {
    // SAFETY: 内核已设置好用户栈（SP_EL0）并映射了代码/数据页。
    unsafe { main() }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    let _ = debug_write(b"user panic\n");
    task_exit(1);
}
