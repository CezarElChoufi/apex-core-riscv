# Supported instructions

APEX implements **RV32IM_Zicsr_Zifencei** with machine mode only. This is a
statement of what was built and tested, not a formal RISC-V certification.

| Group | Instructions |
|---|---|
| Arithmetic | ADD, SUB, ADDI, LUI, AUIPC |
| Logic | AND, OR, XOR, ANDI, ORI, XORI |
| Shifts | SLL, SRL, SRA, SLLI, SRLI, SRAI |
| Comparison | SLT, SLTU, SLTI, SLTIU |
| Loads and stores | LB, LH, LW, LBU, LHU, SB, SH, SW |
| Branches and jumps | BEQ, BNE, BLT, BGE, BLTU, BGEU, JAL, JALR |
| Multiply and divide (M) | MUL, MULH, MULHSU, MULHU, DIV, DIVU, REM, REMU |
| Control registers (Zicsr) | CSRRW, CSRRS, CSRRC, CSRRWI, CSRRSI, CSRRCI |
| System | ECALL, EBREAK, MRET, WFI |
| Ordering | FENCE, FENCE.I |

Any other word raises an illegal-instruction exception.

## Choices the specification leaves open

| Topic | What APEX does |
|---|---|
| Misaligned loads and stores | raise an exception |
| FENCE, FENCE.I | do nothing; memory is always up to date |
| WFI | returns immediately; the board may move the clock forward (see [platform.md](platform.md)) |
| `mtval` after EBREAK | zero |
| `mtval` after an illegal instruction | the instruction word |
| `mcycle` | advances by one per step; it does not model real timing |

## Interrupts

Software (cause 3) and timer (cause 7) interrupts are supported, in direct and
vectored mode. Software has priority. They are taken between instructions.

## Control registers

| Register | Behaviour |
|---|---|
| `mstatus` | MIE and MPIE are writable; MPP always reads as machine mode |
| `mtvec` | direct and vectored modes; exceptions always go to the base address |
| `mie` | software, timer and external enable bits |
| `mip` | shows the software and timer requests; read-only, cleared at the device |
| `mscratch`, `mepc`, `mcause`, `mtval` | writable; the low two bits of `mepc` are always zero |
| `mcycle`, `minstret` and upper halves | writable 64-bit counters |
| `cycle`, `instret` and upper halves | read-only copies |
| `misa` | fixed: RV32 with I and M |
| `mhartid`, `mvendorid`, `marchid`, `mimpid`, `mconfigptr` | read-only zero |
| `mstatush`, `mhpmcounter3`–`31`, `mhpmevent3`–`31` | read as zero, ignore writes |

Accessing any other control register, or writing a read-only one, raises an
illegal-instruction exception.

## Not supported

- External interrupts: `mie` has the enable bit, but no device raises one
- User and supervisor modes, virtual memory, physical memory protection
- Compressed (C), atomic (A), floating-point (F, D) and vector (V) instructions
- The `time` counter, hardware breakpoint registers, `mcountinhibit`

## Test results

Measured on 27 December 2026 on Linux.

| Check | Result |
|---|---|
| Official tests, `rv32ui` | 42 of 42 passed |
| Official tests, `rv32um` | 8 of 8 passed |
| Official tests, `rv32mi` | 14 of 14 passed |
| Decoder compared with LLVM 18 | 200,156 words, no unexplained differences |
| Execution compared with QEMU 8.2.2 | 1,681,773 instructions, including 36,928 exceptions and 2,054 interrupts, no differences |

Three official tests were not run because they need features APEX does not have:
`rv32ui/ma_data` (misaligned access), `rv32mi/breakpoint` (hardware breakpoint
registers) and `rv32mi/pmpaddr` (memory protection). The tests are from
`riscv-tests` commit `d11abcf`.
