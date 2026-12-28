//! G6：通知与调度系统调用的错误路径测试。

#![no_std]
#![no_main]

use libuser::*;

#[no_mangle]
pub extern "C" fn main() -> ! {
    // 非法句柄
    match notify_signal(99) {
        Err(2) => {
            debug_write(b"notify-bad: invalid handle signal ok\n");
        }
        _ => {
            debug_write(b"notify-bad: invalid handle signal FAILED\n");
        }
    }
    match notify_wait(99, 0) {
        Err(2) => {
            debug_write(b"notify-bad: invalid handle wait ok\n");
        }
        _ => {
            debug_write(b"notify-bad: invalid handle wait FAILED\n");
        }
    }

    // 权限：只复制 RECV 权限的句柄不能 signal → PermissionDenied(3)
    match handle_duplicate(1, 2) {
        Ok(h) => {
            let r = notify_signal(h);
            let _ = handle_close(h);
            match r {
                Err(3) => {
                    debug_write(b"notify-bad: permission denied ok\n");
                }
                _ => {
                    debug_write(b"notify-bad: permission denied FAILED\n");
                }
            }
        }
        Err(_) => {
            debug_write(b"notify-bad: permission dup FAILED\n");
        }
    }

    // 放大权限 → PermissionDenied(3)
    match handle_duplicate(1, 0xFF) {
        Err(3) => {
            debug_write(b"notify-bad: rights enlarge denied ok\n");
        }
        _ => {
            debug_write(b"notify-bad: rights enlarge FAILED\n");
        }
    }

    // 优先级越界 → InvalidArgument(1)
    match set_priority(8) {
        Err(1) => {
            debug_write(b"notify-bad: bad priority rejected ok\n");
        }
        _ => {
            debug_write(b"notify-bad: bad priority FAILED\n");
        }
    }
    // 策略越界 → InvalidArgument(1)
    match sched_set_policy(2) {
        Err(1) => {
            debug_write(b"notify-bad: bad policy rejected ok\n");
        }
        _ => {
            debug_write(b"notify-bad: bad policy FAILED\n");
        }
    }
    // 默认优先级是 1
    if get_priority() == 1 {
        debug_write(b"notify-bad: default priority ok\n");
    } else {
        debug_write(b"notify-bad: default priority FAILED\n");
    }

    // 关闭句柄后再用 → InvalidHandle(2)
    if handle_close(1).is_ok() {
        match notify_signal(1) {
            Err(2) => {
                debug_write(b"notify-bad: closed handle rejected ok\n");
            }
            _ => {
                debug_write(b"notify-bad: closed handle FAILED\n");
            }
        }
    } else {
        debug_write(b"notify-bad: close FAILED\n");
    }

    debug_write(b"notify-bad: exit\n");
    task_exit(0);
}
