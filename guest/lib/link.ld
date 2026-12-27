/* Memory layout of a guest program on the APEX board (and QEMU virt). */
OUTPUT_ARCH(riscv)
ENTRY(_start)

SECTIONS
{
    . = 0x80000000;                 /* start of RAM */
    .text   : { *(.text.start) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.* .srodata .srodata.*) }
    .data   : { *(.data .data.*) *(.sdata .sdata.*) }
    .bss    : {
        . = ALIGN(4);
        bss_start = .;
        *(.sbss .sbss.*) *(.bss .bss.*) *(COMMON)
        . = ALIGN(4);
        bss_end = .;
    }
    . = ALIGN(16);
    . += 64K;                       /* the stack grows down from here */
    stack_top = .;
}
