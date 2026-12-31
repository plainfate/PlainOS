//! PlainOS v0.01 的最小 UEFI 加载器（aarch64-unknown-uefi）。
//!
//! 流程：UEFI 固件从 ESP 加载 `\EFI\BOOT\BOOTAA64.EFI`（本程序）→ 打开同一卷上的
//! `\plainkernel.elf` → 解析 ELF64 → 把 PT_LOAD 段拷到链接地址（0x40080000 起）→
//! ExitBootServices → 屏蔽中断、清缓存 → 跳到内核入口。
//!
//! 不依赖任何第三方 crate；直接用 UEFI Boot Services 的函数指针。

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::panic::PanicInfo;

type Status = usize;

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const LOADED_IMAGE_GUID: Guid = Guid {
    data1: 0x5b1b31a1,
    data2: 0x9562,
    data3: 0x11d2,
    data4: [0x8e, 0x3f, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
};
const SIMPLE_FS_GUID: Guid = Guid {
    data1: 0x964e5b22,
    data2: 0x6459,
    data3: 0x11d2,
    data4: [0x8e, 0x39, 0x00, 0xa0, 0xc9, 0x69, 0x72, 0x3b],
};

#[repr(C)]
struct TableHeader {
    signature: u64,
    revision: u32,
    header_size: u32,
    crc32: u32,
    reserved: u32,
}

#[repr(C)]
struct SimpleTextOutput {
    revision: u64,
    reset: usize,
    output_string: usize,
}

#[repr(C)]
struct SystemTable {
    hdr: TableHeader,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    _pad: u32,
    console_in_handle: *mut c_void,
    con_in: *mut c_void,
    console_out_handle: *mut c_void,
    con_out: *mut SimpleTextOutput,
    standard_error_handle: *mut c_void,
    std_err: *mut c_void,
    runtime_services: *mut c_void,
    boot_services: *mut BootServices,
    number_of_table_entries: usize,
    configuration_table: *mut c_void,
}

/// EFI_BOOT_SERVICES：只列出用得到的函数（按 UEFI 规范的顺序，偏移必须一致）。
#[repr(C)]
struct BootServices {
    hdr: TableHeader,
    raise_tpl: usize,
    restore_tpl: usize,
    allocate_pages: usize,
    free_pages: usize,
    get_memory_map: usize,
    allocate_pool: usize,
    free_pool: usize,
    create_event: usize,
    set_timer: usize,
    wait_for_event: usize,
    signal_event: usize,
    close_event: usize,
    check_event: usize,
    install_protocol_interface: usize,
    reinstall_protocol_interface: usize,
    uninstall_protocol_interface: usize,
    handle_protocol: usize,
    reserved: usize,
    register_protocol_notify: usize,
    locate_handle: usize,
    locate_device_path: usize,
    install_configuration_table: usize,
    load_image: usize,
    start_image: usize,
    exit: usize,
    unload_image: usize,
    exit_boot_services: usize,
    get_next_monotonic_count: usize,
    stall: usize,
    set_watchdog_timer: usize,
    connect_controller: usize,
    disconnect_controller: usize,
    open_protocol: usize,
    close_protocol: usize,
    open_protocol_information: usize,
    protocols_per_handle: usize,
    locate_handle_buffer: usize,
    locate_protocol: usize,
    install_multiple_protocol_interfaces: usize,
    uninstall_multiple_protocol_interfaces: usize,
    calculate_crc32: usize,
    copy_mem: usize,
    set_mem: usize,
    create_event_ex: usize,
}

#[repr(C)]
struct LoadedImage {
    revision: u32,
    _pad: u32,
    parent_handle: *mut c_void,
    system_table: *mut c_void,
    device_handle: *mut c_void,
    file_path: *mut c_void,
    reserved: *mut c_void,
    load_options_size: u32,
    _pad2: u32,
    load_options: *mut c_void,
    image_base: *mut c_void,
    image_size: u64,
    image_code_type: u32,
    image_data_type: u32,
    unload: usize,
}

#[repr(C)]
struct SimpleFileSystem {
    revision: u64,
    open_volume: usize,
}

#[repr(C)]
struct FileProtocol {
    revision: u64,
    open: usize,
    close: usize,
    delete: usize,
    read: usize,
    write: usize,
    get_position: usize,
    set_position: usize,
    get_info: usize,
    set_info: usize,
    flush: usize,
}

static mut CON_OUT: usize = 0;

unsafe fn print(s: &str) {
    // 同时直接写 PL011 UART（QEMU virt 0x0900_0000）：UEFI 控制台输出可能被清屏/重定向，
    // 直接写 UART 保证日志里能看到加载器的输出。
    for &b in s.as_bytes() {
        core::ptr::write_volatile(0x0900_0000 as *mut u32, b as u32);
    }
    if CON_OUT == 0 {
        return;
    }
    let mut buf = [0u16; 256];
    let mut n = 0usize;
    for &b in s.as_bytes() {
        if n < 250 {
            buf[n] = b as u16;
            n += 1;
        }
    }
    buf[n] = 0;
    let con = CON_OUT as *mut SimpleTextOutput;
    let f: extern "efiapi" fn(*mut SimpleTextOutput, *const u16) -> Status =
        core::mem::transmute((*con).output_string);
    f(con, buf.as_ptr());
}

unsafe fn print_hex(v: u64) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut buf = [0u8; 18];
    buf[0] = b'0';
    buf[1] = b'x';
    for i in 0..16 {
        buf[2 + i] = HEX[((v >> (60 - i * 4)) & 0xf) as usize];
    }
    let s = core::str::from_utf8_unchecked(&buf);
    print(s);
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7],
    ])
}

const PAGE: usize = 4096;

#[no_mangle]
pub extern "efiapi" fn efi_main(image: *mut c_void, st: *mut SystemTable) -> Status {
    unsafe {
        CON_OUT = (*st).con_out as usize;
        print("plainkernel UEFI loader\r\n");
        let bs = &*(*st).boot_services;

        // 1. 拿到本加载器所在的设备（LoadedImage.DeviceHandle）
        let mut li: *mut c_void = core::ptr::null_mut();
        let handle_protocol: extern "efiapi" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Status =
            core::mem::transmute(bs.handle_protocol);
        let s = handle_protocol(image, &LOADED_IMAGE_GUID, &mut li);
        if s != 0 {
            print("loader: HandleProtocol(LoadedImage) failed\r\n");
            return s;
        }
        let device = (*(li as *const LoadedImage)).device_handle;

        // 2. 打开该设备上的 SimpleFileSystem，再打开卷根
        let mut sfs: *mut c_void = core::ptr::null_mut();
        let s = handle_protocol(device, &SIMPLE_FS_GUID, &mut sfs);
        if s != 0 {
            print("loader: HandleProtocol(SimpleFileSystem) failed\r\n");
            return s;
        }
        let sfs = sfs as *mut SimpleFileSystem;
        let mut root: *mut FileProtocol = core::ptr::null_mut();
        let open_volume: extern "efiapi" fn(*mut SimpleFileSystem, *mut *mut FileProtocol) -> Status =
            core::mem::transmute((*sfs).open_volume);
        let s = open_volume(sfs, &mut root);
        if s != 0 {
            print("loader: OpenVolume failed\r\n");
            return s;
        }

        // 3. 打开 \plainkernel.elf
        let mut path: [u16; 32] = [0; 32];
        let name = b"\\plainkernel.elf";
        for (i, &b) in name.iter().enumerate() {
            path[i] = b as u16;
        }
        let mut file: *mut FileProtocol = core::ptr::null_mut();
        let open: extern "efiapi" fn(*mut FileProtocol, *mut *mut FileProtocol, *const u16, u64, u64) -> Status =
            core::mem::transmute((*root).open);
        let s = open(root, &mut file, path.as_ptr(), 1, 0);
        if s != 0 {
            print("loader: open \\plainkernel.elf failed\r\n");
            return s;
        }
        print("loader: opened \\plainkernel.elf\r\n");

        // 4. 读文件到内存（16 MiB 缓冲）
        let allocate_pages: extern "efiapi" fn(u32, u32, usize, *mut usize) -> Status =
            core::mem::transmute(bs.allocate_pages);
        let mut filebuf: usize = 0;
        let s = allocate_pages(0, 2, 4096, &mut filebuf); // AllocateAnyPages, EfiLoaderData, 16 MiB
        if s != 0 {
            print("loader: AllocatePages(filebuf) failed\r\n");
            return s;
        }
        let read: extern "efiapi" fn(*mut FileProtocol, *mut usize, *mut u8) -> Status =
            core::mem::transmute((*file).read);
        let mut total = 0usize;
        loop {
            let mut chunk = 65536usize;
            let s = read(file, &mut chunk, (filebuf + total) as *mut u8);
            if s != 0 {
                print("loader: Read failed\r\n");
                return s;
            }
            if chunk == 0 {
                break;
            }
            total += chunk;
            if total > 16 * 1024 * 1024 {
                print("loader: file too large\r\n");
                return 1;
            }
        }
        print("loader: file size = ");
        print_hex(total as u64);
        print("\r\n");
        let data = core::slice::from_raw_parts(filebuf as *const u8, total);

        // 5. 解析 ELF64
        if total < 64 || &data[0..4] != b"\x7fELF" || data[4] != 2 || u16le(data, 18) != 183 {
            print("loader: not an ELF64 aarch64 image\r\n");
            return 1;
        }
        let entry = u64le(data, 24) as usize;
        let phoff = u64le(data, 32) as usize;
        let phent = u16le(data, 54) as usize;
        let phnum = u16le(data, 56) as usize;
        print("loader: entry = ");
        print_hex(entry as u64);
        print("\r\n");

        // 计算加载范围
        let mut lo = usize::MAX;
        let mut hi = 0usize;
        for i in 0..phnum {
            let ph = phoff + i * phent;
            if u32le(data, ph) != 1 {
                continue; // PT_LOAD
            }
            let vaddr = u64le(data, ph + 16) as usize;
            let memsz = u64le(data, ph + 40) as usize;
            if vaddr < lo {
                lo = vaddr;
            }
            if vaddr + memsz > hi {
                hi = vaddr + memsz;
            }
        }
        let base = lo & !(PAGE - 1);
        let end = (hi + PAGE - 1) & !(PAGE - 1);
        let pages = (end - base) / PAGE;
        print("loader: loading at ");
        print_hex(base as u64);
        print(" size ");
        print_hex((end - base) as u64);
        print("\r\n");

        let mut dest = base;
        // AllocateAddress(2), EfiLoaderCode(1)
        let s = allocate_pages(2, 1, pages, &mut dest);
        if s != 0 {
            print("loader: AllocatePages(AllocateAddress) failed: ");
            print_hex(s as u64);
            print("\r\n");
            return s;
        }
        print("loader: AllocatePages ok\r\n");

        // 拷 PT_LOAD 段
        for i in 0..phnum {
            let ph = phoff + i * phent;
            if u32le(data, ph) != 1 {
                continue;
            }
            let off = u64le(data, ph + 8) as usize;
            let vaddr = u64le(data, ph + 16) as usize;
            let filesz = u64le(data, ph + 32) as usize;
            let memsz = u64le(data, ph + 40) as usize;
            if filesz > 0 {
                core::ptr::copy_nonoverlapping(data.as_ptr().add(off), vaddr as *mut u8, filesz);
            }
            if memsz > filesz {
                core::ptr::write_bytes((vaddr + filesz) as *mut u8, 0, memsz - filesz);
            }
        }
        print("loader: segments copied\r\n");

        // 6. ExitBootServices（拿内存映射，失败就重试）
        let get_memory_map: extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> Status =
            core::mem::transmute(bs.get_memory_map);
        let exit_boot_services: extern "efiapi" fn(*mut c_void, usize) -> Status =
            core::mem::transmute(bs.exit_boot_services);
        let mut mapbuf: usize = 0;
        let s = allocate_pages(0, 2, 32, &mut mapbuf); // 128 KiB
        if s != 0 {
            print("loader: AllocatePages(mapbuf) failed\r\n");
            return s;
        }
        let mut exited = false;
        for _ in 0..8 {
            let mut map_size = 128 * 1024usize;
            let mut map_key = 0usize;
            let mut desc_size = 0usize;
            let mut desc_version = 0u32;
            let s = get_memory_map(&mut map_size, mapbuf as *mut u8, &mut map_key, &mut desc_size, &mut desc_version);
            if s != 0 {
                print("loader: GetMemoryMap failed\r\n");
                return s;
            }
            let s = exit_boot_services(image, map_key);
            if s == 0 {
                exited = true;
                break;
            }
        }
        if !exited {
            print("loader: ExitBootServices failed\r\n");
            return 1;
        }

        // 7. 屏蔽中断、清缓存、跳到内核入口
        core::arch::asm!("msr daifset, #0xf", options(nostack, nomem));
        let mut a = base;
        while a < end {
            core::arch::asm!("dc cvau, {0}", in(reg) a, options(nostack, nomem));
            a += 64;
        }
        core::arch::asm!("dsb ish", options(nostack, nomem));
        core::arch::asm!("ic iallu", options(nostack, nomem));
        core::arch::asm!("dsb ish", options(nostack, nomem));
        core::arch::asm!("isb", options(nostack, nomem));

        print("loader: jumping to kernel\r\n");
        core::arch::asm!("br {0}", in(reg) entry, options(nostack, noreturn));
        loop {}
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}
