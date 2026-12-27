/* plainkernel 用户程序的链接脚本（G2）。
 *
 * 用户地址空间从 USER_BASE = 0x0000_0080_0000_0000（512 GiB）开始；
 * 内核的恒等映射在 L0[0]（0–512 GiB），所以用户区放在 L0[1]。
 * 各段按 4 KiB 页对齐，便于按段设置权限（可执行 / 只读 / 可读写）。
 */
OUTPUT_ARCH(aarch64)
ENTRY(_start)

SECTIONS
{
    . = 0x8000000000;

    .text : {
        *(.text.entry)
        *(.text .text.*)
        . = ALIGN(4096);
    }

    .rodata : ALIGN(4096) {
        *(.rodata .rodata.*)
        *(.srodata .srodata.*)
        . = ALIGN(4096);
    }

    .data : ALIGN(4096) {
        *(.data .data.*)
        *(.sdata .sdata.*)
        *(.got .got.*)
        . = ALIGN(4096);
    }

    .bss : ALIGN(4096) {
        *(.bss .bss.*)
        *(.sbss .sbss.*)
        *(COMMON)
        . = ALIGN(4096);
    }

    /DISCARD/ : {
        *(.eh_frame)
        *(.note*)
        *(.comment)
    }
}
