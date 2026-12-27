# Adds the numbers 1 to 100 and returns 0 if the answer is 5050.

    .globl main
main:
    li      t0, 100
    li      a0, 0
1:  add     a0, a0, t0
    addi    t0, t0, -1
    bnez    t0, 1b

    li      t1, 5050
    sub     a0, a0, t1
    snez    a0, a0
    ret
