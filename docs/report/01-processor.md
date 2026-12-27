# Chapter 1: The processor

This chapter explains the APEX processor: what it does, how the code works, why
it was designed this way, and how we know it is correct. It assumes you can read
code but have never built a processor.

**Contents**

1. [The idea](#1-the-idea)
2. [What the processor remembers](#2-what-the-processor-remembers)
3. [How an instruction is encoded](#3-how-an-instruction-is-encoded)
4. [Decoding](#4-decoding)
5. [Executing](#5-executing)
6. [Memory](#6-memory)
7. [When something goes wrong: exceptions](#7-when-something-goes-wrong-exceptions)
8. [Loading a real program](#8-loading-a-real-program)
9. [Design decisions](#9-design-decisions)
10. [How we know it works](#10-how-we-know-it-works)
11. [Problems found along the way](#11-problems-found-along-the-way)
12. [Limits](#12-limits)
13. [Try it yourself](#13-try-it-yourself)
14. [Interview questions](#14-interview-questions)

## 1. The idea

A processor does one thing, over and over:

1. **Fetch** the next instruction from memory.
2. **Decode** it: work out which operation it is and what it operates on.
3. **Execute** it: change a register, memory, or the place to fetch from next.

An instruction is just a 32-bit number. The list of which numbers mean what is
the **instruction set architecture**, or ISA. It is a contract: any program that
follows it runs on any processor that follows it. How a processor is built
inside, with its pipelines and caches, is its **microarchitecture**, and programs
cannot see it except through timing.

APEX implements the RISC-V ISA in software. It is a *functional* emulator: every
instruction produces the right result, but nothing in this chapter says how many
nanoseconds a physical chip would take. Timing comes in the architecture lab.

RISC-V was chosen because it is open, small, and regular, and because compilers
and test suites for it already exist. An invented instruction set would have
needed all of those built from scratch, with nothing to check them against.

## 2. What the processor remembers

The whole visible state fits in a small structure (`crates/apex-cpu/src/cpu.rs`):

```rust
pub struct Cpu {
    x: [u32; 32],
    pc: u32,
    csr: Csrs,
}
```

- **`x`** is 32 general registers of 32 bits each. Arithmetic happens only
  between registers; memory is reached only by explicit loads and stores.
- **`pc`**, the program counter, is the address of the current instruction.
- **`csr`** holds the control and status registers, covered in section 7.

Register `x0` always reads as zero, and writes to it are thrown away. This looks
wasteful but removes the need for many separate instructions. Copying a register
is "add zero", a plain jump is "jump and save the return address into `x0`", and
comparing with zero needs no special case. In the code, one check enforces it:

```rust
pub fn set_reg(&mut self, r: Reg, value: u32) {
    if r != Reg::ZERO {
        self.x[r.index()] = value;
    }
}
```

## 3. How an instruction is encoded

Take `add x3, x1, x2`, which means x3 = x1 + x2. In memory it is `0x002081b3`:

```
0000000  00010  00001  000     00011  0110011
funct7   rs2    rs1    funct3  rd     opcode
         x2     x1             x3
```

- The **opcode** says "arithmetic between two registers".
- **funct3** and **funct7** pick which one. Changing funct7 to `0100000` turns
  the same instruction into a subtraction.
- **rs1**, **rs2** and **rd** are register numbers. Five bits can count to 31,
  which is why there are 32 registers.

Instructions that contain a constant (an *immediate*) use some of those bits for
it. Here is `addi x5, x5, -1`, or `0xfff28293`:

```
111111111111  00101  000     00101  0010011
immediate     rs1    funct3  rd     opcode
```

### Negative numbers and sign extension

Computers store negative numbers in **two's complement**, where −1 is all ones.
In 12 bits, −1 is `0xfff`. The register is 32 bits wide, and there −1 is
`0xffffffff`. Simply padding `0xfff` with zeros would give 4095 instead.
**Sign extension** copies the top bit into all the new positions, which keeps
the value the same.

RISC-V always puts an immediate's sign in bit 31 of the instruction, so one
trick works everywhere: treat the word as a *signed* number and shift it right.
A signed right shift fills with copies of the top bit.

```rust
const fn imm_i(w: u32) -> u32 {
    (w as i32 >> 20) as u32
}
```

### Scrambled immediates

Branch and jump offsets look scrambled. A branch stores its offset bits in this
order: 12, 10–5, 4–1, 11. The reason is hardware cost: this order keeps the
register fields and the sign bit in the same place in every format, so a chip
needs fewer wires and switches. In software it costs a few shifts and masks:

```rust
const fn imm_b(w: u32) -> u32 {
    ((w as i32 >> 31) << 12) as u32 // bit 12 and the sign
        | ((w << 4) & 0x800) // bit 11 comes from bit 7
        | ((w >> 20) & 0x7e0) // bits 10:5
        | ((w >> 7) & 0x1e) // bits 4:1; bit 0 is always 0
}
```

Bit 0 is not stored at all, because instructions never sit at odd addresses.

## 4. Decoding

`decode` in `crates/apex-cpu/src/isa.rs` turns the number into a description:

```rust
pub fn decode(word: u32) -> Option<Instr>
```

`Instr` has one variant per kind of instruction, with the registers and
immediate already extracted. For example, the `add` above becomes
`Op { op: Add, rd: x3, rs1: x1, rs2: x2 }`.

Two points matter here:

- **The result is optional.** Most 32-bit numbers are not valid instructions.
  `None` forces the caller to deal with that, so an unknown instruction can
  never quietly behave like a different one.
- **Execution never sees raw bits.** All bit handling is in one place, which
  makes it easy to test alone. The disassembler uses the same `Instr`, so what
  you see in the debugger is what the processor understood.

A subtle case is shifting by a constant. `slli x1, x1, 32` makes sense on a
64-bit processor but not on a 32-bit one, where only 0 to 31 are possible. The
decoder rejects it by requiring the upper bits to be exactly right.

## 5. Executing

One call to `Cpu::step` runs one instruction. Its shape is the most important
design point in the processor. In outline:

```rust
let outcome = /* fetch, decode, then execute */;

match outcome {
    Ok(effect) => { /* write the register, move the PC */ }
    Err(trap)  => { /* change nothing; go to the exception handler */ }
}
```

`execute` does not write registers itself. It works out an `Effect`: which
register should change, to what, and where to go next. Only when the instruction
is known to have succeeded does `step` apply it. Stores and control-register
writes do happen inside `execute`, but only as the last action that can fail, so
the guarantee holds for them too.

This gives **precise exceptions**. If a load fails, its destination register
still holds the old value, and the operating system sees a machine that stopped
exactly between two instructions. It can fix the problem and run the instruction
again. If partly finished work could leak out, that would be impossible.

### Arithmetic

Registers wrap around like an odometer: `0xffffffff + 1` is 0. Rust normally
treats overflow as a bug, so the code asks for wrapping explicitly:

```rust
AluOp::Add => a.wrapping_add(b),
AluOp::Slt => u32::from((a as i32) < (b as i32)),
AluOp::Sltu => u32::from(a < b),
AluOp::Sra => (a as i32 >> shamt) as u32,
```

Registers have no type. The bits `0xffffffff` are −1 or 4,294,967,295 depending
on the instruction that reads them. That is why comparison, right shift,
division and widening loads each come in signed and unsigned versions, while
addition needs only one: the resulting bits are the same either way.

### Division

RISC-V division never causes an exception. Dividing by zero gives all ones, and
the remainder is the original number. There is one more awkward case: −2³¹ ÷ −1
should be +2³¹, which does not fit in 32 bits. The result wraps back to −2³¹.
Software that cares can check for these cases itself.

### The step record

`step` returns a `Step` record: the instruction, the register it changed, the
memory it touched, any exception, and the next PC. Traces and the debugger print
this record. The cache and pipeline models will consume it too, so the
instruction set only has to be implemented once.

## 6. Memory

The processor does not know what it is connected to. It talks to a `Bus`:

```rust
pub trait Bus {
    fn fetch(&mut self, addr: u32) -> Result<u32, BusError>;
    fn load(&mut self, addr: u32, width: Width) -> Result<u32, BusError>;
    fn store(&mut self, addr: u32, width: Width, value: u32) -> Result<(), BusError>;
}
```

The board (`crates/apex-machine/src/board.rs`) implements it and decides what
each address means. Most addresses are RAM, starting at `0x80000000`. One is a
*device*: storing `0x5555` at `0x00100000` switches the machine off. This is
**memory-mapped I/O**: devices are controlled with ordinary loads and stores to
special addresses. The console and timer will work the same way.

Three rules apply to every access:

- **Little-endian.** A word is stored lowest byte first, so `0x12345678` at
  address 100 puts `0x78` at 100 and `0x12` at 103.
- **Alignment.** A word must be at a multiple of 4 and a halfword at a multiple
  of 2. Anything else raises an exception.
- **Bounds.** Guest addresses are never host pointers. An address is converted
  to an offset into a byte array with checked arithmetic, so no guest program can
  read or damage the host's memory:

```rust
pub fn ram(&self, addr: u32, len: usize) -> Option<&[u8]> {
    let start = addr.checked_sub(RAM_BASE)? as usize;
    self.ram.get(start..start.checked_add(len)?)
}
```

## 7. When something goes wrong: exceptions

Some instructions cannot complete: the address does not exist, or the word is
not an instruction. Others ask for help on purpose: `ECALL` is how a program
calls its operating system. In every case the processor does the same thing,
called a **trap**:

1. Save the current PC in `mepc`.
2. Save the reason in `mcause`, and a detail such as the bad address in `mtval`.
3. Remember whether interrupts were on, then turn them off.
4. Jump to the address in `mtvec`, where the operating system put its handler.

```rust
self.mepc = pc;
self.mcause = cause;
self.mtval = tval;
self.mstatus = if self.mstatus & MSTATUS_MIE != 0 { MSTATUS_MPIE } else { 0 };
```

The handler reads those registers, does its work, and executes `MRET`, which
restores the interrupt setting and jumps back to `mepc`.

These are **control and status registers** (CSRs), and they have their own
instructions. Each one reads the old value and changes the register in a single
step, so an interrupt can never slip in between.

Interrupts must be turned off on entry because there is only one `mepc`. A
second trap before the handler has saved it would overwrite the return address.

Everything an operating system does rests on this mechanism. In the next stages,
the timer will use the same path to take the processor away from one task and
give it to another.

## 8. Loading a real program

Compilers produce ELF files. An ELF file lists **segments** ("put these bytes at
this address"), an **entry point**, and **symbols**, which are names for
addresses. The loader in `crates/apex-machine/src/elf.rs` reads all three.

A segment can be larger in memory than in the file. The extra space holds global
variables that start at zero, so there is no reason to store the zeros.

A program file is untrusted input, so every offset and size is checked before it
is used, and a broken file produces a message rather than a crash.

Before a C function can run, someone has to prepare the environment C expects.
That is `guest/lib/start.S`: set the stack pointer, set the trap handler, zero
the global variables, call `main`, and pass its result to the exit device. There
is no operating system underneath to do it.

## 9. Design decisions

| Decision | Why | Alternative |
|---|---|---|
| Rust | Fast, checks memory use, and compiles for browsers. Unsafe code is forbidden in this project | C++ is as fast, but memory mistakes would be ours to find |
| Interpreter | Each instruction is visible and simple to verify | Translating to host code is faster but much harder to inspect |
| QEMU's memory layout | The same program runs on both, so each checks the other | Our own layout would have had nothing to compare with |
| Traps built now, not later | The official tests need them | Leaving them until the operating system would have delayed those tests |
| Multiply and divide included | Eight instructions; without them, C division needs extra library code | A smaller base-only processor |
| Misaligned access is an error | Simple, and it exposes bugs in guest code | Supporting it hides those bugs |
| No external libraries | The loader and decoder are part of what the project shows | An ELF library would save about 200 lines |

## 10. How we know it works

Testing your own understanding with your own tests has a weakness: if you
misread the specification, the code and the test are wrong together. So most of
the evidence comes from sources that share no code with APEX. The numbers below
are from the end of stage 1; [chapter 2](02-virtual-computer.md) has newer ones.

**Our own tests: 40.** They check edge cases with exact values, and check that
20,000 deliberately damaged program files never crash the emulator.

**Official RISC-V tests: 64 of 64 passed.** Three more were not run because they
need features APEX does not have. They are listed in
[isa-support.md](../isa-support.md).

**The decoder against LLVM: 200,156 words.** LLVM is the compiler behind Clang.
Both programs disassembled the same words. They agree, apart from two groups
where rejecting the word is correct for this processor: shifts by 32 or more,
and supervisor-mode instructions. Fences are compared by name only.

**Execution against QEMU: 1,653,700 instructions, no differences.** A script
writes 1,000 random programs containing arithmetic, memory access, jumps, and
deliberate faults. APEX and QEMU run each one, and the PC and all registers are
compared before *every* instruction. This includes 48,774 exceptions. If they
ever disagree, the script names the exact instruction. The method is called
**differential testing**.

**C programs.** Sorting, prime numbers, matrix multiplication, recursion and
division each check their own answer. They finish with the same exit code on APEX
and QEMU.

**Testing the tests.** We put 24 deliberate bugs into copies of the processor,
one at a time, such as "`lb` forgets to sign-extend" or "`jalr` keeps bit 0". Our
own tests caught all 24. This is called **mutation testing**, and it shows the
tests can fail when they should.

### Speed

| Program | Instructions | Million per second |
|---|---:|---:|
| sort | 778,658 | 111 |
| matrix | 919,375 | 117 |
| primes | 1,656,696 | 115 |

Each speed is the middle value of 25 short runs (about 0.01 seconds each) on the
cloud development machine: an Intel Xeon at 2.3 GHz, using one thread. The
emulator used about 13 MiB of memory for the primes program.
They measure how fast the *emulator* runs. They are not a clock speed for the
virtual processor, and they have not been measured on the laptop yet.

## 11. Problems found along the way

The official tests passed the first time they ran. The more useful lessons came
from the comparisons.

**`mtval` after a breakpoint.** The first QEMU comparison disagreed after
`EBREAK`. APEX stored the instruction's address in `mtval`, and QEMU stored zero.
The specification allows either, so neither was wrong. We changed APEX to match
QEMU, because the board is meant to behave like QEMU's.

**An "empty" address that was not empty.** The random programs used `0x40000000`
as an address where nothing exists. On QEMU's board that is the PCIe area, so
loads succeeded there and failed on APEX. The test was wrong. It now uses an
address above RAM on both.

**QEMU does not stop at once.** It runs a few more instructions after the exit
request, so its history was longer than ours. Each random program now ends in an
infinite loop, which marks where the comparison should end.

**A bad reference table.** The decoder test failed on `jal`. The decoder was
right: the assembler had left the jump offsets blank for the linker to fill in,
so the "expected" values were wrong.

**A file that multiplies itself.** While reviewing the loader we noticed that a
small file could list the same bytes 65,535 times and exhaust the host's memory.
All the individual bounds checks passed. The loader now limits the number of
segments, and a test covers it.

The general lesson: when two implementations disagree, either one can be wrong,
and so can the test. The specification decides.

## 12. Limits

- This chapter covers exceptions but not interrupts. Those are in
  [chapter 2](02-virtual-computer.md).
- Only machine mode exists, so guest code has no protection from other guest code.
- `mcycle` counts one per instruction. It is not a timing model.
- Passing these tests is strong evidence, not proof, and it is not an official
  RISC-V certification.
- The numbers above were measured on Linux. The tests also pass on Windows, on a machine
  provided by GitHub. Speed on a laptop has not been measured.

## 13. Try it yourself

Run these in the project folder. The first needs only Rust.

Three instructions, explained:

```
cargo run --release -p apex-cli -- demo
```

Build the C programs (needs Python and LLVM):

```
python scripts/guest_programs.py
```

Watch the first 20 instructions of a program (`apex` prints its own messages to
standard error):

```
cargo run --release -p apex-cli -- run build/guest/sum.elf --trace 20
```

Step through it:

```
cargo run --release -p apex-cli -- debug build/guest/sum.elf
```

In the debugger, try `b main`, `r`, `s 3`, `regs`, and `m stack_top 32`.

**Exercise.** In `crates/apex-cpu/src/cpu.rs`, change `AluOp::Sra` to shift
without copying the sign: `a >> shamt`. Run `cargo test` and read which test
fails and why. Then change it back.

## 14. Interview questions

**What is the difference between an ISA and a microarchitecture?**
The ISA is the contract software sees: instructions, registers, and what they do.
The microarchitecture is one way of fulfilling it. Two chips can share an ISA and
run the same programs while having completely different pipelines and caches.

**Is this a simulation of a real chip?**
It models the behaviour, not the circuit. Every instruction gives the result the
specification requires, but there are no gates or clock signals, and the
instruction rate says nothing about a physical processor.

**Why is x0 hard-wired to zero?**
It lets a few instructions cover many needs. Copy, negate, compare with zero, and
jump without saving a return address are all existing instructions with `x0` as
an operand, so the instruction set stays small.

**Why does the decoder return an option instead of an instruction?**
Because most 32-bit words are not valid instructions. The type makes the caller
handle that case, which becomes an illegal-instruction exception. A default would
let a bad word silently run as something else.

**What is a precise exception, and how do you guarantee it?**
When an instruction faults, everything before it has completed and it has changed
nothing itself. `execute` returns the intended change instead of applying it, and
`step` applies it only on success. The operating system can then fix the cause
and retry.

**Why turn interrupts off when a trap begins?**
There is one `mepc`. If an interrupt arrived before the handler saved it, the
original return address would be lost.

**Why is there a signed and an unsigned "less than", but only one "add"?**
In two's complement, addition produces the same bits for both readings. Order
does not: `0xffffffff` is below zero as a signed number and the largest possible
unsigned one.

**How did you verify it?**
With four independent sources: the official tests, LLVM for decoding, QEMU for
execution, and C programs with known answers. Then with mutation testing, to
check that our own tests would notice a real bug.

**Why compare every instruction with QEMU and not just the final result?**
A final mismatch says something went wrong somewhere in thousands of
instructions, and two errors can cancel out. Comparing every step points at the
exact instruction.

**Could QEMU and APEX share the same mistake?**
Yes, which is why it is not the only check. The official tests were written from
the specification by other people, and the specification settles disagreements.

**Can a guest program harm the computer it runs on?**
It has no way to name a host address, file, or command. Guest addresses are
checked offsets into a byte array, and the project forbids unsafe Rust. It is
still an educational emulator, not a security product, and has not been audited.

**What would you do to make it faster?**
Measure first. The likely gain is to keep decoded instructions so that loops are
not decoded repeatedly. After that, translating blocks of guest code into host
code, as QEMU does, at a large cost in complexity.
