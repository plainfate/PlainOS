//! G11：内核内嵌的只读文件表（给 Linux 动态链接器/程序用）。
//!
//! Linux 程序要打开文件（比如 /lib/ld-musl-aarch64.so.1），可我们现在还没有
//! 文件系统服务对接 Linux 的 openat。这里先做一个最小的“内嵌只读文件表”：
//! 文件内容来自内核镜像里的静态字节切片（include_bytes!），由 main.rs 在
//! G11 阶段开始时用 `init()` 注册。

use core::cell::UnsafeCell;

/// 最多几个文件。
pub const MAX_FILES: usize = 16;

#[derive(Clone, Copy)]
pub struct FileEntry {
    pub path: &'static str,
    pub data: &'static [u8],
}

const EMPTY: FileEntry = FileEntry { path: "", data: &[] };

struct FileTable(UnsafeCell<[FileEntry; MAX_FILES]>);
// SAFETY: 单核；只在系统调用路径里读。
unsafe impl Sync for FileTable {}

static FILES: FileTable = FileTable(UnsafeCell::new([EMPTY; MAX_FILES]));

fn table() -> &'static [FileEntry; MAX_FILES] {
    // SAFETY: 只读访问；注册在系统调用开始前完成。
    unsafe { &*FILES.0.get() }
}

/// 注册一组文件（覆盖旧表）。
pub fn init(files: &[FileEntry]) {
    // SAFETY: 单核初始化路径，此时还没有 Linux 任务在跑。
    let t = unsafe { &mut *FILES.0.get() };
    for f in t.iter_mut() {
        *f = EMPTY;
    }
    for (i, f) in files.iter().enumerate() {
        if i < MAX_FILES {
            t[i] = *f;
        }
    }
}

/// 按路径查文件（只支持绝对路径，大小写敏感）。
pub fn lookup(path: &[u8]) -> Option<&'static FileEntry> {
    for f in table() {
        if !f.path.is_empty() && f.path.as_bytes() == path {
            return Some(f);
        }
    }
    None
}

/// 给 readlinkat 用的“符号链接”答案（目前只有 /proc/self/exe）。
pub fn readlink(path: &[u8]) -> Option<&'static [u8]> {
    if path == b"/proc/self/exe" {
        Some(b"/bin/busybox")
    } else {
        None
    }
}

/// 按文件序号取文件（fd 表用）。
pub fn by_index(index: usize) -> Option<&'static FileEntry> {
    let t = table();
    if index < MAX_FILES && !t[index].path.is_empty() {
        Some(&t[index])
    } else {
        None
    }
}

/// 文件序号（给 fd 表存）。
pub fn index_of(path: &[u8]) -> Option<usize> {
    let t = table();
    for (i, f) in t.iter().enumerate() {
        if !f.path.is_empty() && f.path.as_bytes() == path {
            return Some(i);
        }
    }
    None
}
