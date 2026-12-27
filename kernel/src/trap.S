# plainkernel 异常入口（M1）
#
# 约定：进入时 sp 指向被中断代码的栈；保存 31 个通用寄存器 + sepc + sstatus，
# 共 272 字节，然后以 sp 作为 TrapFrame 指针调用 Rust 的 trap_handler。
# TrapFrame 布局：regs[0..32] 在偏移 0..256（regs[n] 对应 x[n]），
# sepc 在偏移 256，sstatus 在偏移 264。

.section .text
.option norvc

.balign 4
.globl trap_entry
trap_entry:
    # 分配 272 字节陷阱帧（16 字节对齐）
    addi sp, sp, -272

    # 先保存 t0，因为下面要临时用它计算陷入前的 sp
    sd t0, 40(sp)
    addi t0, sp, 272
    sd t0, 16(sp)          # regs[2] = 陷入前的 sp

    sd ra, 8(sp)
    sd gp, 24(sp)
    sd tp, 32(sp)
    sd t1, 48(sp)
    sd t2, 56(sp)
    sd s0, 64(sp)
    sd s1, 72(sp)
    sd a0, 80(sp)
    sd a1, 88(sp)
    sd a2, 96(sp)
    sd a3, 104(sp)
    sd a4, 112(sp)
    sd a5, 120(sp)
    sd a6, 128(sp)
    sd a7, 136(sp)
    sd s2, 144(sp)
    sd s3, 152(sp)
    sd s4, 160(sp)
    sd s5, 168(sp)
    sd s6, 176(sp)
    sd s7, 184(sp)
    sd s8, 192(sp)
    sd s9, 200(sp)
    sd s10, 208(sp)
    sd s11, 216(sp)
    sd t3, 224(sp)
    sd t4, 232(sp)
    sd t5, 240(sp)
    sd t6, 248(sp)

    csrr t0, sepc
    sd t0, 256(sp)
    csrr t0, sstatus
    sd t0, 264(sp)

    mv a0, sp
    call trap_handler

    # 恢复 sepc 与 sstatus（trap_handler 可能改过 sepc）
    ld t0, 256(sp)
    csrw sepc, t0
    ld t0, 264(sp)
    csrw sstatus, t0

    # 恢复通用寄存器（t0 最后恢复）
    ld ra, 8(sp)
    ld gp, 24(sp)
    ld tp, 32(sp)
    ld t1, 48(sp)
    ld t2, 56(sp)
    ld s0, 64(sp)
    ld s1, 72(sp)
    ld a0, 80(sp)
    ld a1, 88(sp)
    ld a2, 96(sp)
    ld a3, 104(sp)
    ld a4, 112(sp)
    ld a5, 120(sp)
    ld a6, 128(sp)
    ld a7, 136(sp)
    ld s2, 144(sp)
    ld s3, 152(sp)
    ld s4, 160(sp)
    ld s5, 168(sp)
    ld s6, 176(sp)
    ld s7, 184(sp)
    ld s8, 192(sp)
    ld s9, 200(sp)
    ld s10, 208(sp)
    ld s11, 216(sp)
    ld t3, 224(sp)
    ld t4, 232(sp)
    ld t5, 240(sp)
    ld t6, 248(sp)
    ld t0, 40(sp)

    addi sp, sp, 272
    sret
