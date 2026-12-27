# The first code a guest program runs: build the environment C expects, call
# main, and hand its return value to the exit device.

    .section .text.start
    .globl _start
_start:
    la      sp, stack_top
    la      t0, on_trap
    csrw    mtvec, t0

    la      t0, bss_start           # C requires zeroed globals
    la      t1, bss_end
1:  bgeu    t0, t1, 2f
    sw      zero, 0(t0)
    addi    t0, t0, 4
    j       1b

2:  call    main

exit:                               # a0 = exit code
    li      t0, 0x100000            # the exit device
    li      t1, 0x5555              # success
    beqz    a0, 3f
    slli    a0, a0, 16              # failure: code in the upper half
    li      t1, 0x3333
    or      t1, t1, a0
3:  sw      t1, 0(t0)
4:  j       4b

    .balign 4
on_trap:                            # nothing here expects an exception
    csrr    a0, mcause
    addi    a0, a0, 100             # exit code 100 + cause
    j       exit
