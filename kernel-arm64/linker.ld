/* plainkernel arm64 的链接脚本（G1：页表 + 异常向量 + 定时器）。
 *
 * QEMU aarch64 的 `virt` 机器：RAM 从 0x40000000 开始。
 * 内核放在 0x40080000（常用加载地址，避开最前面的 512 KiB）。
 * 入口必须是 .text.entry 段的 _start，否则 CPU 会跳进空白地址。
 *
 * G1 起各段按 4 KiB 页对齐，便于页表按段设置权限（W^X）。
 */
OUTPUT_ARCH(aarch64)
ENTRY(_start)

BASE_ADDRESS = 0x40080000;

SECTIONS
{
    . = BASE_ADDRESS;

    /* 启动汇编必须放在最前面，保证 _start 就在 BASE_ADDRESS */
    .text : {
        __text_start = .;
        *(.text.entry)
        *(.text .text.*)
        . = ALIGN(4096);
        __text_end = .;
    }

    .rodata : ALIGN(4096) {
        __rodata_start = .;
        *(.rodata .rodata.*)
        *(.srodata .srodata.*)
        . = ALIGN(4096);
        __rodata_end = .;
    }

    .data : ALIGN(4096) {
        __data_start = .;
        *(.data .data.*)
        *(.sdata .sdata.*)
        . = ALIGN(4096);
        __data_end = .;
    }

    .bss : ALIGN(4096) {
        __bss_start = .;
        *(.bss .bss.*)
        *(.sbss .sbss.*)
        *(COMMON)
        . = ALIGN(4096);
        __bss_end = .;
    }

    /* 内核镜像结束地址（页对齐）：帧分配器初始化时用它保留内核占用的物理页 */
    _kernel_end = .;

    /* 这些段对裸机内核没用，丢弃以免链接器放入挤占空间 */
    /DISCARD/ : {
        *(.eh_frame)
        *(.note*)
        *(.comment)
    }
}

/* 入口必须在 BASE_ADDRESS（ASSERT 只能放在 SECTIONS 之外） */
ASSERT(ADDR(.text) == BASE_ADDRESS, ".text must start at BASE_ADDRESS")
ASSERT((__text_end & 4095) == 0, ".text must end on a page boundary")
ASSERT((__rodata_start & 4095) == 0, ".rodata must start on a page boundary")
ASSERT((__data_start & 4095) == 0, ".data must start on a page boundary")
ASSERT((__bss_start & 4095) == 0, ".bss must start on a page boundary")
ASSERT((_kernel_end & 4095) == 0, "_kernel_end must be page aligned")
