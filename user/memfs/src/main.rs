//! G5：用户态内存文件系统 memfs（不持久化）。
//!
//! 通过 IPC（句柄 1）提供最小文件操作：
//!   [1, name_len, name..., data...]  创建并写入文件（文件已存在则覆盖）
//!   [2, name_len, name...]           读取文件 → 回复 [0, data...]
//!   [3, name_len, name...]           删除文件
//!   [4]                              列出文件名 → 回复 [0, count, name_len, name..., name_len, name..., ...]
//!   [9]                              退出服务
//! 回复的第一个字节是状态：0 成功、1 不存在、2 名字太长、3 没空间、4 数据太大、5 坏请求。

#![no_std]
#![no_main]

use core::cell::UnsafeCell;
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

/// 文件表。单线程用户程序；用 UnsafeCell 包装，所有访问都经由 `files()` 拿同一个引用，
/// 避免 `static mut` 同时出现 `&` 和 `&mut` 的别名问题。
struct FileTable(UnsafeCell<[FileSlot; MAX_FILES]>);
// SAFETY: 单线程用户程序，一次只在一个系统调用处理里访问文件表。
unsafe impl Sync for FileTable {}

static FILES: FileTable = FileTable(UnsafeCell::new([FileSlot::EMPTY; MAX_FILES]));

fn files() -> &'static mut [FileSlot; MAX_FILES] {
    // SAFETY: 单线程；调用方拿到引用后在本次操作结束前不会再拿第二个引用。
    unsafe { &mut *FILES.0.get() }
}

fn find(files: &[FileSlot; MAX_FILES], name: &[u8]) -> Option<usize> {
    for i in 0..MAX_FILES {
        if files[i].used && files[i].name_len == name.len() && &files[i].name[..name.len()] == name {
            return Some(i);
        }
    }
    None
}

/// 解析 [op, name_len, name...]：成功返回 name 切片，否则返回错误状态码。
/// `nl == 0` 或请求被截断 → 5（坏请求）；`nl > MAX_NAME` → 2（名字太长）。
fn parse_name<'a>(buf: &'a [u8], n: usize) -> Result<&'a [u8], u8> {
    if n < 2 {
        return Err(5);
    }
    let nl = buf[1] as usize;
    if nl == 0 || 2 + nl > n {
        return Err(5);
    }
    if nl > MAX_NAME {
        return Err(2);
    }
    Ok(&buf[2..2 + nl])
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
                let name = match parse_name(&buf, n) {
                    Ok(name) => name,
                    Err(code) => {
                        let _ = ipc_reply(0, &[code]);
                        continue;
                    }
                };
                let data = &buf[2 + name.len()..n];
                if data.len() > MAX_DATA {
                    let _ = ipc_reply(0, &[4]);
                    continue;
                }
                let files = files();
                let idx = match find(files, name) {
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
                files[idx].name_len = name.len();
                files[idx].name[..name.len()].copy_from_slice(name);
                files[idx].len = data.len();
                files[idx].data[..data.len()].copy_from_slice(data);
                let _ = ipc_reply(0, &[0]);
            }
            2 => {
                let name = match parse_name(&buf, n) {
                    Ok(name) => name,
                    Err(code) => {
                        let _ = ipc_reply(0, &[code]);
                        continue;
                    }
                };
                let files = files();
                match find(files, name) {
                    Some(i) => {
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
                let name = match parse_name(&buf, n) {
                    Ok(name) => name,
                    Err(code) => {
                        let _ = ipc_reply(0, &[code]);
                        continue;
                    }
                };
                let files = files();
                match find(files, name) {
                    Some(i) => {
                        files[i].used = false;
                        let _ = ipc_reply(0, &[0]);
                    }
                    None => {
                        let _ = ipc_reply(0, &[1]);
                    }
                }
            }
            4 => {
                // 列表回复：[0, count, name_len, name..., name_len, name...]
                let files = files();
                let mut out = [0u8; 256];
                out[0] = 0;
                out[1] = 0;
                // 条目从 index 2 开始写（index 1 留给 count），修掉“count 覆盖首个 name_len”的 bug
                let mut p = 2usize;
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
                out[1] = count;
                let _ = ipc_reply(0, &out[..p]);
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
