//! G5：内存文件系统客户端（测试程序）。

#![no_std]
#![no_main]

use libuser::*;

/// 构造 [op, name_len, name..., data...] 到 buf，返回总长度。
fn build(buf: &mut [u8], op: u8, name: &[u8], data: &[u8]) -> usize {
    buf[0] = op;
    buf[1] = name.len() as u8;
    buf[2..2 + name.len()].copy_from_slice(name);
    buf[2 + name.len()..2 + name.len() + data.len()].copy_from_slice(data);
    2 + name.len() + data.len()
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    let mut buf = [0u8; 256];
    let mut reply = [0u8; 256];

    // 1. 创建 hello.txt，写 "hello from memfs"
    let msg = b"hello from memfs";
    let n = build(&mut buf, 1, b"hello.txt", msg);
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(1) if reply[0] == 0 => {
            debug_write(b"memfs-client: create+write ok\n");
        }
        _ => {
            debug_write(b"memfs-client: create FAILED\n");
        }
    }

    // 2. 读回并比较内容
    let n = build(&mut buf, 2, b"hello.txt", b"");
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(r) if r >= 1 && reply[0] == 0 && &reply[1..r] == msg => {
            debug_write(b"memfs-client: read back ok\n");
        }
        _ => {
            debug_write(b"memfs-client: read FAILED\n");
        }
    }

    // 3. 覆盖写入，再读回
    let msg2 = b"second version";
    let n = build(&mut buf, 1, b"hello.txt", msg2);
    let _ = ipc_call(1, &buf[..n], &mut reply, 1000);
    let n = build(&mut buf, 2, b"hello.txt", b"");
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(r) if r == 1 + msg2.len() && &reply[1..r] == msg2 => {
            debug_write(b"memfs-client: overwrite ok\n");
        }
        _ => {
            debug_write(b"memfs-client: overwrite FAILED\n");
        }
    }

    // 4. 第二个文件 + 列出（逐条解析名字并比对，真正验证 list 格式）
    let n = build(&mut buf, 1, b"b.txt", b"B");
    let _ = ipc_call(1, &buf[..n], &mut reply, 1000);
    match ipc_call(1, &[4], &mut reply, 1000) {
        Ok(r) if r >= 2 && reply[0] == 0 && reply[1] == 2 => {
            // 解析 [count, name_len, name..., name_len, name...]
            let mut p = 2usize;
            let mut ok = true;
            let mut seen = 0usize;
            while p < r && seen < 2 {
                let nl = reply[p] as usize;
                if nl == 0 || nl > 16 || p + 1 + nl > r {
                    ok = false;
                    break;
                }
                let name = &reply[p + 1..p + 1 + nl];
                let expect: &[u8] = if seen == 0 { b"hello.txt" } else { b"b.txt" };
                if name != expect {
                    ok = false;
                }
                p += 1 + nl;
                seen += 1;
            }
            if ok && seen == 2 && p == r {
                debug_write(b"memfs-client: list ok\n");
            } else {
                debug_write(b"memfs-client: list FAILED (bad entries)\n");
            }
        }
        _ => {
            debug_write(b"memfs-client: list FAILED\n");
        }
    }

    // 5. 删除 hello.txt，再读应返回 NotFound(1)
    let n = build(&mut buf, 3, b"hello.txt", b"");
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(1) if reply[0] == 0 => {
            debug_write(b"memfs-client: delete ok\n");
        }
        _ => {
            debug_write(b"memfs-client: delete FAILED\n");
        }
    }
    let n = build(&mut buf, 2, b"hello.txt", b"");
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(1) if reply[0] == 1 => {
            debug_write(b"memfs-client: deleted file not found ok\n");
        }
        _ => {
            debug_write(b"memfs-client: not found FAILED\n");
        }
    }

    // 6. 名字太长 → 状态 2
    let mut longname = [b'a'; 40];
    longname[0] = b'x';
    let n = build(&mut buf, 1, &longname, b"");
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(1) if reply[0] == 2 => {
            debug_write(b"memfs-client: long name rejected ok\n");
        }
        _ => {
            debug_write(b"memfs-client: long name FAILED\n");
        }
    }

    // 7. 数据太大（> MAX_DATA）→ 状态 4
    let big = [b'z'; 220];
    let n = build(&mut buf, 1, b"big.bin", &big);
    match ipc_call(1, &buf[..n], &mut reply, 1000) {
        Ok(1) if reply[0] == 4 => {
            debug_write(b"memfs-client: big data rejected ok\n");
        }
        _ => {
            debug_write(b"memfs-client: big data FAILED\n");
        }
    }

    // 8. 让 memfs 退出
    match ipc_call(1, &[9], &mut reply, 1000) {
        Ok(1) if reply[0] == 0 => {
            debug_write(b"memfs-client: asked memfs to exit\n");
        }
        _ => {
            debug_write(b"memfs-client: quit FAILED\n");
        }
    }

    // 9. 服务退出后再调用应超时
    match ipc_call(1, &[4], &mut reply, 2) {
        Err(6) => {
            debug_write(b"memfs-client: memfs gone ok\n");
        }
        _ => {
            debug_write(b"memfs-client: gone FAILED\n");
        }
    }

    debug_write(b"memfs-client: exit\n");
    task_exit(0);
}
