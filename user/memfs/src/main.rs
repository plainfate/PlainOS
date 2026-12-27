//! G5：用户态内存文件系统 memfs（不持久化）。
//!
//! 通过 IPC（句柄 1）提供最小文件操作：
//!   [1, name_len, name..., data...]  创建并写入文件（文件已存在则覆盖）
//!   [2, name_len, name...]           读取文件 → 回复 [0, data...]
//!   [3, name_len, name...]           删除文件
//!   [4]                              列出文件名 → 回复 [0, count, name_len, name...]...
//!   [9]                              退出服务
//! 回复的第一个字节是状态：0 成功、1 不存在、2 名字太长、3 没空间、4 数据太大、5 坏请求。

#![no_std]
#![no_main]

use libuser::*;

const MAX_FILES: usize = 8;
const MAX_NAME: usize = 16;
const MAX_DATA: usize = 200;

#[derive(Clone, Copy)]
struct FileSlot {
    used: bool,
    name: [u8; MAX_NAME],
    name_len: usize,
    data: [u8; MAX_DATA],
    len: usize,
}

impl FileSlot {
    const EMPTY: FileSlot = FileSlot {
        used: false,
        name: [0; MAX_NAME],
        name_len: 0,
        data: [0; MAX_DATA],
        len: 0,
    };
}

static mut FILES: [FileSlot; MAX_FILES] = [FileSlot::EMPTY; MAX_FILES];

fn find(name: &[u8]) -> Option<usize> {
    let files = unsafe { &*core::ptr::addr_of!(FILES) };
    for i in 0..MAX_FILES {
        if files[i].used && files[i].name_len == name.len() && &files[i].name[..name.len()] == name {
            return Some(i);
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn main() -> ! {
    debug_write(b"memfs: up\n");
    let mut buf = [0u8; 256];

    loop {
        let n = match ipc_receive(1, &mut buf, 0) {
            Ok(n) => n,
            Err(_) => task_exit(1),
        };
        if n == 0 {
            continue;
        }
        match buf[0] {
            1 => {
                // 创建/覆盖
                if n < 2 {
                    let _ = ipc_reply(0, &[5]);
                    continue;
                }
                let nl = buf[1] as usize;
                if nl == 0 || nl > MAX_NAME || 2 + nl > n {
                    let _ = ipc_reply(0, &[2]);
                    continue;
                }
                let name = &buf[2..2 + nl];
                let data = &buf[2 + nl..n];
                if data.len() > MAX_DATA {
                    let _ = ipc_reply(0, &[4]);
                    continue;
                }
                let files = unsafe { &mut *core::ptr::addr_of_mut!(FILES) };
                let idx = match find(name) {
                    Some(i) => i,
                    None => match (0..MAX_FILES).find(|&i| !files[i].used) {
                        Some(i) => i,
                        None => {
                            let _ = ipc_reply(0, &[3]);
                            continue;
                        }
                    },
                };
                files[idx].used = true;
                files[idx].name_len = nl;
                files[idx].name[..nl].copy_from_slice(name);
                files[idx].len = data.len();
                files[idx].data[..data.len()].copy_from_slice(data);
                let _ = ipc_reply(0, &[0]);
            }
            2 => {
                if n < 2 {
                    let _ = ipc_reply(0, &[5]);
                    continue;
                }
                let nl = buf[1] as usize;
                if nl == 0 || nl > MAX_NAME || 2 + nl > n {
                    let _ = ipc_reply(0, &[2]);
                    continue;
                }
                match find(&buf[2..2 + nl]) {
                    Some(i) => {
                        let files = unsafe { &*core::ptr::addr_of!(FILES) };
                        let mut out = [0u8; MAX_DATA + 1];
                        out[0] = 0;
                        let len = files[i].len;
                        out[1..1 + len].copy_from_slice(&files[i].data[..len]);
                        let _ = ipc_reply(0, &out[..1 + len]);
                    }
                    None => {
                        let _ = ipc_reply(0, &[1]);
                    }
                }
            }
            3 => {
                if n < 2 {
                    let _ = ipc_reply(0, &[5]);
                    continue;
                }
                let nl = buf[1] as usize;
                if nl == 0 || nl > MAX_NAME || 2 + nl > n {
                    let _ = ipc_reply(0, &[2]);
                    continue;
                }
                match find(&buf[2..2 + nl]) {
                    Some(i) => {
                        let files = unsafe { &mut *core::ptr::addr_of_mut!(FILES) };
                        files[i].used = false;
                        let _ = ipc_reply(0, &[0]);
                    }
                    None => {
                        let _ = ipc_reply(0, &[1]);
                    }
                }
            }
            4 => {
                let files = unsafe { &*core::ptr::addr_of!(FILES) };
                let mut out = [0u8; 256];
                let mut p = 1usize;
                let mut count = 0u8;
                for i in 0..MAX_FILES {
                    if files[i].used && p + 1 + files[i].name_len <= 256 {
                        out[p] = files[i].name_len as u8;
                        out[p + 1..p + 1 + files[i].name_len]
                            .copy_from_slice(&files[i].name[..files[i].name_len]);
                        p += 1 + files[i].name_len;
                        count += 1;
                    }
                }
                out[0] = 0;
                out[1] = count;
                let _ = ipc_reply(0, &out[..2 + (p - 1)]);
            }
            9 => {
                let _ = ipc_reply(0, &[0]);
                debug_write(b"memfs: exit\n");
                task_exit(0);
            }
            _ => {
                let _ = ipc_reply(0, &[5]);
            }
        }
    }
}
