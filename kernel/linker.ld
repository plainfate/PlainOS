/* plainkernel 的链接脚本（M1）。
 *
 * QEMU virt 机器上，OpenSBI 会把控制权交给 S 模式内核的入口地址 0x80200000。
 * 入口必须是 .text.entry 段的 _start，否则 CPU 会跳进空白地址。
 */
OUTPUT_ARCH(riscv)
ENTRY(_start)

BASE_ADDRESS = 0x80200000;

SECTIONS
{
    . = BASE_ADDRESS;

    /* 启动汇编必须放在最前面，保证 _start 就在 0x80200000 */
    .text : {
        *(.text.entry)
        *(.text .text.*)
    }

    .rodata : ALIGN(16) {
        *(.rodata .rodata.*)
        *(.srodata .srodata.*)
    }

    .data : ALIGN(16) {
        *(.data .data.*)
        *(.sdata .sdata.*)
    }

    .bss : ALIGN(16) {
        __bss_start = .;
        *(.bss .bss.*)
        *(.sbss .sbss.*)
        *(COMMON)
        . = ALIGN(8);
        __bss_end = .;
    }

    /* 内核镜像结束地址：帧分配器初始化时用它保留内核占用的物理页 */
    _kernel_end = .;

    /* 这些段对裸机内核没用，丢弃以免链接器放入挤占空间 */
    /DISCARD/ : {
        *(.eh_frame)
        *(.note*)
        *(.comment)
    }
}

/* 入口必须在 BASE_ADDRESS，否则 OpenSBI 跳转会落空（ASSERT 只能放在 SECTIONS 之外） */
ASSERT(ADDR(.text) == BASE_ADDRESS, ".text must start at BASE_ADDRESS")
