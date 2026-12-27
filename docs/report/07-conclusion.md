# Conclusion

## What was achieved

APEX Core set out to build a computer from its instruction set up to an operating system,
to be able to explain every part of it, and to use it to learn something. These were the
conditions for calling it finished, set before the first line was written:

| Condition | State |
|---|---|
| Builds in a documented environment | Yes: README, tested on Linux and Windows |
| The command runs a real guest program | Yes: eleven are built in |
| Supported instructions are listed | Yes: `docs/isa-support.md` |
| Automated tests with recorded results | Yes: they run on GitHub after every change |
| Register and memory results are validated | Yes: official tests, QEMU |
| Experiments follow a documented model and can be repeated | Yes: 147 measurements, identical on Linux and Windows |
| The kernel boots as guest code | Yes: also on QEMU, unchanged |
| Every shell command works through the guest | Yes: the shell runs in the guest |
| The interface shows real emulator state | Yes: compared with the command |
| Benchmarks separate host speed from modelled speed | Yes |
| Resource use is measured on a laptop | Not yet: only on cloud machines |
| Documentation of installation, design, limits, licenses | Yes: MIT license, third-party material listed |
| The demonstration shows real execution | Yes |
| Nothing unfinished is advertised | Yes: each chapter lists its limits |

## The evidence in one table

| Check | Result |
|---|---|
| Official RISC-V tests | 64 of 64 applicable tests pass; 3 need features APEX does not have |
| Execution compared with QEMU | 1,681,773 instructions, 36,928 exceptions, 2,054 interrupts: no differences |
| Decoding compared with LLVM | 200,156 words: no unexplained differences |
| Pipeline compared with a second model | 400,000 instructions: no differences |
| Cache compared with pycachesim | 5,438,520 accesses: no differences |
| Kernel tests | 15 of 15 on APEX, 15 of 15 on QEMU |
| Browser tests | 14 of 14 |
| Rust tests | 104 of 104 |
| Planted bugs | 80 in total: 76 caught at once; 4 led to new tests that catch them |

This evidence has limits: passing tests is not a proof, the official
tests are not a certification, and the cycle counts describe a model, not a chip.

## What was left out

The original plan contained more. These parts were left out on purpose, so that the rest
could be finished and tested:

- **A file system.** It would show data structures on a disk, but nothing new about the
  interplay of processor, kernel and cache.
- **User mode and memory protection.** This is the most important gap. Without it, tasks
  are not isolated from each other.
- **Several processors.** Locks, caches and scheduling all become much harder. It would be
  a project of its own.

## What could come next

1. **User mode with memory protection.** The processor would need a second privilege mode and
   protection registers. The kernel's system calls already have the right shape for it.
2. **A second-level cache**, to see how much of the cost in chapter 6 it hides.
3. **A small file system** on a virtual disk.
4. **Part of the processor in hardware**, in Verilog on an FPGA, checked against this emulator
   in the same way as the emulator was checked against QEMU.

## Five lessons

**Compare with someone else.** Tests written by the author share the author's mistakes. Nearly
every interesting problem in this project was found by comparing with something independent.

**When two programs disagree, either can be wrong.** Sometimes it was ours, more often the test,
and once the well-known reference. The specification decides.

**Test the tests.** Four planted bugs went unnoticed at first. Each showed a gap that no
passing test would ever have revealed.

**Follow up small differences.** Two misses in 58,000 accesses, a test that was a little
slow, 256 missing cycles: behind each was something worth knowing.

**Make time repeatable.** Counting time in steps was a small decision early on. It made
interrupts, race conditions and experiments repeatable, down to the last cycle.

# Glossary

**ABI** (application binary interface). Agreement on how compiled programs use registers and
the stack, for example that the first argument is in `a0`.

**Branch prediction.** Guessing whether a conditional jump will be taken, so that the
pipeline need not wait.

**Cache.** Small, fast memory that keeps recently used data close to the processor.

**Cache line.** The unit in which data moves between cache and memory, here usually 32 bytes.

**Context switch.** Saving the registers of one task and loading those of another.

**CPI.** Cycles per instruction. A perfect simple pipeline reaches 1.

**CSR** (control and status register). A special register that controls the processor, for
example the address of the trap handler.

**Differential testing.** Running the same input through two implementations and comparing.

**ELF.** The file format of compiled programs.

**Emulator.** A program that behaves like another computer.

**Exception.** An interruption caused by the current instruction, such as a load from an
address that does not exist.

**Forwarding.** Passing a result directly to the next instruction in the pipeline, without
waiting for the register file.

**Guest and host.** The guest is the emulated computer; the host is the real one it runs on.

**Interrupt.** A request from a device that makes the processor stop what it is doing and run a
handler.

**ISA** (instruction set architecture). The instructions a processor understands and what they
do. RISC-V is one.

**Kernel.** The core of an operating system.

**Lock**, or mutex. Makes sure that only one task at a time works on shared data.

**LRU** (least recently used). When the cache is full, the line that was unused for the longest
time leaves.

**Memory-mapped I/O.** Controlling devices by loading from and storing to special addresses.

**Microarchitecture.** How a processor is built inside: pipeline, caches, prediction.

**Mutation testing.** Planting bugs on purpose to see whether the tests notice.

**Pipeline.** Working on several instructions at once, each in a different stage.

**Preemption.** Taking the processor away from a task without asking it.

**Privilege mode.** How much a program may do. Machine mode, the only one here, may do everything.

**Program counter (PC).** The address of the current instruction.

**Race condition.** An error that depends on the exact timing of two tasks.

**Register.** One of 32 storage places inside the processor, each 32 bits wide.

**RISC-V.** An open instruction set that anyone may implement.

**RV32IM.** The 32-bit RISC-V base instructions (I) plus multiplication and division (M).

**Scheduler.** The part of the kernel that decides which task runs next.

**System call.** A request from a program to the kernel.

**Time slice.** How long a task may run before the next one gets its turn.

**Trap.** The common mechanism behind exceptions, interrupts and system calls.

**Two's complement.** The usual way to store negative numbers. −1 is all ones.

**WebAssembly.** A compact instruction set that browsers can run at high speed.

**Write-back and write-through.** Whether a store reaches memory only when the line leaves the
cache, or at once.
