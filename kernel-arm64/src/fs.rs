//! G11：内核内嵌的只读文件表（给 Linux 动态链接器/程序用）。
//!
//! Linux 程序要打开文件（比如 /lib/ld-musl-aarch64.so.1），可我们现在还没有
//! 文件系统服务对接 Linux 的 openat。这里先做一个最小的“内嵌只读文件表”：
//! 文件内容来自内核镜像里的静态字节切片（include_bytes!），由 main.rs 在
//! G11 阶段开始时用 `init()` 注册。

use core::cell::UnsafeCell;

/// 最多几个文件。
pub const MAX_FILES: usize = 32;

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

// ---------------------------------------------------------------------------
// G11：最小目录树（getdents64 用；文件内容仍在 FILES 表里）
// ---------------------------------------------------------------------------

/// 目录条目：父目录 + 名字 + 是否目录。
pub struct DirEnt {
    pub parent: &'static str,
    pub name: &'static str,
    pub is_dir: bool,
}

/// 静态目录树（G11：够动态链接器和 busybox 列目录用）。
pub const DIRENTS: &[DirEnt] = &[
    DirEnt { parent: "/", name: "bin", is_dir: true },
    DirEnt { parent: "/", name: "dev", is_dir: true },
    DirEnt { parent: "/", name: "etc", is_dir: true },
    DirEnt { parent: "/", name: "lib", is_dir: true },
    DirEnt { parent: "/", name: "proc", is_dir: true },
    DirEnt { parent: "/bin", name: "busybox", is_dir: false },
    DirEnt { parent: "/bin", name: "cat", is_dir: false },
    DirEnt { parent: "/bin", name: "cut", is_dir: false },
    DirEnt { parent: "/bin", name: "echo", is_dir: false },
    DirEnt { parent: "/bin", name: "grep", is_dir: false },
    DirEnt { parent: "/bin", name: "head", is_dir: false },
    DirEnt { parent: "/bin", name: "ls", is_dir: false },
    DirEnt { parent: "/bin", name: "sed", is_dir: false },
    DirEnt { parent: "/bin", name: "sh", is_dir: false },
    DirEnt { parent: "/bin", name: "sort", is_dir: false },
    DirEnt { parent: "/bin", name: "tr", is_dir: false },
    DirEnt { parent: "/bin", name: "uniq", is_dir: false },
    DirEnt { parent: "/bin", name: "wc", is_dir: false },
    DirEnt { parent: "/lib", name: "ld-musl-aarch64.so.1", is_dir: false },
    DirEnt { parent: "/lib", name: "libc.musl-aarch64.so.1", is_dir: false },
    DirEnt { parent: "/etc", name: "ld-musl-aarch64.path", is_dir: false },
    DirEnt { parent: "/proc", name: "self", is_dir: true },
    DirEnt { parent: "/proc/self", name: "exe", is_dir: false },
    DirEnt { parent: "/etc", name: "apk", is_dir: true },
    DirEnt { parent: "/etc", name: "ssl", is_dir: true },
    DirEnt { parent: "/etc/apk", name: "repositories", is_dir: false },
    DirEnt { parent: "/etc/apk", name: "keys", is_dir: true },
    DirEnt { parent: "/etc/ssl", name: "certs", is_dir: true },
    DirEnt { parent: "/etc/ssl", name: "cert.pem", is_dir: false },
    DirEnt { parent: "/etc/ssl/certs", name: "ca-certificates.crt", is_dir: false },
    DirEnt { parent: "/", name: "sbin", is_dir: true },
    DirEnt { parent: "/sbin", name: "apk", is_dir: false },
    DirEnt { parent: "/etc/apk/keys", name: "alpine-devel@lists.alpinelinux.org-616ae350.rsa.pub", is_dir: false },
    DirEnt { parent: "/etc/apk/keys", name: "alpine-devel@lists.alpinelinux.org-58199dcc.rsa.pub", is_dir: false },
];

/// 这个路径是不是目录（"/"、"/bin"、"/lib"、"/etc"、"/proc"、"/proc/self" 或任何 DirEnt 的 parent）。
pub fn is_dir(path: &[u8]) -> bool {
    if path == b"/" {
        return true;
    }
    for d in DIRENTS {
        if !d.is_dir {
            continue;
        }
        // 拼出完整路径：parent 是 "/" 时是 "/name"，否则 "parent/name"
        let mut buf = [0u8; 64];
        let p = d.parent.as_bytes();
        let n = d.name.as_bytes();
        if p.len() + 1 + n.len() > buf.len() {
            continue;
        }
        buf[..p.len()].copy_from_slice(p);
        let mut len = p.len();
        if p != b"/" {
            buf[len] = b'/';
            len += 1;
        }
        buf[len..len + n.len()].copy_from_slice(n);
        len += n.len();
        if &buf[..len] == path {
            return true;
        }
    }
    false
}

/// 取目录 `dir` 的第 `idx` 个条目。
pub fn dir_entry(dir: &[u8], idx: usize) -> Option<(&'static str, bool)> {
    DIRENTS
        .iter()
        .filter(|d| d.parent.as_bytes() == dir)
        .nth(idx)
        .map(|d| (d.name, d.is_dir))
}

/// 目录里条目总数。
pub fn dir_count(dir: &[u8]) -> usize {
    DIRENTS.iter().filter(|d| d.parent.as_bytes() == dir).count()
}
