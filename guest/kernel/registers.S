# void yield_with_registers(uint32_t base, uint32_t seen[32])
#
# Puts base + n in every register n, lets other tasks run, and then stores
# what the registers contain. Only the stack pointer keeps its normal value,
# and a7 holds the number of the system call.

    .text
    .globl yield_with_registers
yield_with_registers:
    addi    sp, sp, -192
    .irp n, 1,8,9,18,19,20,21,22,23,24,25,26,27     # the caller needs these
    sw      x\n, 4*\n(sp)
    .endr
    sw      a1, 128(sp)

    mv      x31, a0
    .irp n, 1,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    addi    x\n, x31, \n
    .endr
    addi    x31, x31, 31
    li      a7, 2                   # SYS_YIELD
    ecall

    sw      x31, 132(sp)            # one register to work with
    lw      x31, 128(sp)            # seen
    .irp n, 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    sw      x\n, 4*\n(x31)
    .endr
    lw      t0, 132(sp)
    sw      t0, 4*31(x31)

    .irp n, 1,8,9,18,19,20,21,22,23,24,25,26,27
    lw      x\n, 4*\n(sp)
    .endr
    addi    sp, sp, 192
    ret
