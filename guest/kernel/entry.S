# Where the kernel meets the processor: starting up, entering the kernel when
# a trap happens, and leaving it again to run a task.
#
# A "frame" holds everything needed to continue a task: its program counter
# and its registers. mscratch always points to the frame of the running task.

    .section .text.start
    .globl _start
_start:
    la      sp, stack_top
    la      t0, trap_entry
    csrw    mtvec, t0
    la      t0, boot_frame          # in case something goes wrong before
    csrw    mscratch, t0            # the first task runs

    la      t0, bss_start
    la      t1, bss_end
1:  bgeu    t0, t1, 2f
    sw      zero, 0(t0)
    addi    t0, t0, 4
    j       1b
2:  j       kernel_main

    .text

# Registers 1 to 30, at word 1 to 30 of the frame x31 points to.
.macro each_register instruction
    .irp n, 1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30
    \instruction x\n, 4*\n(x31)
    .endr
.endm

# Every interrupt, system call and fault arrives here. The interrupted task is
# not expecting it, so no register may be changed before it is saved. Swapping
# x31 with mscratch gives us one register to work with without losing any.
    .balign 4
    .globl trap_entry
trap_entry:
    csrrw   x31, mscratch, x31
    each_register sw
    csrr    x1, mscratch            # the task's own x31
    sw      x1, 4*31(x31)
    csrr    x1, mepc
    sw      x1, 0(x31)
    csrw    mscratch, x31

    la      sp, stack_top           # the kernel has a stack of its own
    mv      a0, x31
    call    handle_trap             # returns the frame to continue with

# Continue the task whose frame is in a0.
    .globl resume
resume:
    mv      x31, a0
    csrw    mscratch, x31
    lw      x1, 0(x31)
    csrw    mepc, x1
    each_register lw
    lw      x31, 4*31(x31)
    mret                            # also switches interrupts back on

    .bss
    .balign 4
boot_frame:
    .space  128
