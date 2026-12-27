# Chapter 2: The virtual computer

Chapter 1 built a processor that can calculate but not communicate. This chapter
gives it a console, a clock, and interrupts. At the end, a C program inside APEX
prints text, reads what you type, and sleeps until a timer wakes it.

**Contents**

1. [A processor is not a computer](#1-a-processor-is-not-a-computer)
2. [Printing a character](#2-printing-a-character)
3. [Reading the keyboard](#3-reading-the-keyboard)
4. [What time is it?](#4-what-time-is-it)
5. [Interrupts](#5-interrupts)
6. [One interrupt, step by step](#6-one-interrupt-step-by-step)
7. [Two traps in a 64-bit clock](#7-two-traps-in-a-64-bit-clock)
8. [Sleeping](#8-sleeping)
9. [Design decisions](#9-design-decisions)
10. [How we know it works](#10-how-we-know-it-works)
11. [Problems found along the way](#11-problems-found-along-the-way)
12. [Limits](#12-limits)
13. [Try it yourself](#13-try-it-yourself)
14. [Interview questions](#14-interview-questions)

## 1. A processor is not a computer

The processor can only do arithmetic and move data to and from addresses. It has
no instruction for "print" or "wait one second". Everything else is a **device**,
and devices are reached through addresses:

| Address | Device |
|---|---|
| `0x0010_0000` | Exit: switches the machine off |
| `0x0200_0000` | Timer and software interrupts |
| `0x1000_0000` | Console serial port |
| `0x8000_0000` | RAM |

The `Board` in `crates/apex-machine/src/board.rs` looks at each address and sends
the access to RAM or to a device. An address that belongs to nothing causes an
exception. These are the same addresses QEMU uses, so one program runs on both.

## 2. Printing a character

The console is modelled on the **16550**, a serial port chip from the 1980s that
is still what most small systems imitate. A program sees it as a few one-byte
registers. Two matter for printing:

- **Data**, at offset 0. Storing a byte here sends it.
- **Line status**, at offset 5. Bit 5 says "ready for another byte".

A real serial line is far slower than a processor, so the program must check the
status before each byte. From `guest/lib/console.c`:

```c
while (!(UART_STATUS & UART_OUTPUT_READY))
    ;
UART_DATA = (uint8_t)c;
```

The addresses are declared `volatile`. That tells the compiler that every access
matters. Without it, the compiler could read the status once and keep testing the
old copy for ever.

The `print` function is built on that loop. It turns numbers into digits and
supports a small part of what C's `printf` does. There is no C library
underneath; about 100 lines of our own code do the whole job.

**On the host side**, the port appends the byte to a buffer, and the `apex`
command copies the buffer to your terminal. If 64 KiB is waiting, the port
reports itself busy, so a program that prints without end has to wait instead of
filling your computer's memory. Real hardware slows software down the same way.

## 3. Reading the keyboard

Reading works in reverse. Bit 0 of the status says a byte has arrived, and
reading the data register takes it out of the queue. Asking repeatedly like this
is called **polling**:

```c
int poll_char(void)
{
    return UART_STATUS & UART_INPUT_READY ? UART_DATA : -1;
}
```

Notice that *reading* this register changes something: each read removes a byte.
That is why the debugger never reads devices when it shows memory. Looking at the
machine must not change it.

## 4. What time is it?

The timer has two 64-bit registers:

- **`mtime`** counts up, 10 million times per second.
- **`mtimecmp`** is an alarm. While `mtime` is at or past it, the timer asks for
  an interrupt.

The interesting question is what "per second" means in a virtual computer. We
could read the host's clock, but then a program would be interrupted at a
slightly different instruction on every run, and a bug that depends on timing
might never show itself twice.

In APEX, time is **counted in steps**: `mtime` goes up by one every 10 steps.
The same program with the same input therefore takes its interrupts at exactly
the same instructions, every time. A test runs a program twice and checks that
every step is equal.

Ten steps per tick makes the virtual processor a nominal 100 million
instructions per second. That is close to what the emulator reaches on the
development machine, so guest time and real time can run side by side.

When you use a program interactively (`apex console`), the host lets guest time
catch up with real time 200 times per second and rests in between. A guest that
sleeps for one second then really takes a second.

## 5. Interrupts

Checking the clock over and over wastes the processor. An **interrupt** turns it
around: the device calls the processor.

It uses the trap mechanism from chapter 1. The difference is the cause. An
*exception* is the fault of the current instruction. An *interrupt* comes from
outside and has nothing to do with the instruction that happens to be next.

Before each instruction, the processor checks whether to take one:

```rust
if self.mstatus & MSTATUS_MIE == 0 {
    return None;
}
match self.mip & self.mie {
    0 => None,
    ready if ready & SOFTWARE_BIT != 0 => Some(Interrupt::Software),
    _ => Some(Interrupt::Timer),
}
```

Three registers are involved:

- **`mip`**, pending: which devices are asking right now.
- **`mie`**, enable: which ones the program wants to hear from.
- **`mstatus.MIE`**: the master switch.

All three must agree. If two interrupts are ready, the specification fixes the
order: software first, then timer.

When one is taken, `mcause` receives its number with the top bit set. As a signed
number that is negative, so a handler can tell an interrupt from an exception
with a single branch.

**Vectored mode.** Normally every trap goes to one address. If the lowest bit of
`mtvec` is 1, each interrupt jumps to its own entry in a table, at the base
address plus 4 × its number. Exceptions still go to the base.

**The software interrupt** is raised by storing 1 at `0x0200_0000`. A program can
use it to interrupt itself, and we use it for testing because it arrives at an
exact, known instruction.

## 6. One interrupt, step by step

This is real output from `guest/programs/clock.c`, which wakes every 10 ms. The
program is asleep:

```
800005e0  10500073  wfi
800005e4  -- Timer interrupt --  -> 0x80000670 <on_interrupt>
```

The processor saved `0x800005e4` in `mepc` and jumped to the handler. The handler
first saves every register it is about to use, because the interrupted code has
no idea this is happening:

```
80000670  ff010113  addi x2, x2, -16              x2 = 0x80010750
80000674  00a12623  sw x10, 12(x2)                mem[0x8001075c] = 0x1
```

It checks the cause. `0x80000007` is an interrupt, number 7, the timer:

```
80000684  34202573  csrrs x10, mcause, x0         x10 = 0x80000007
```

It adds one to the tick counter and sets the next alarm, 100,000 ticks later:

```
800006a0  0eb52223  sw x11, 228(x10)              mem[0x80000778] = 0x2
...
800006e0  00d52023  sw x13, 0(x10)                mem[0x2004000] = 0x493e3
```

That last store also ends the request. The timer's line stays on as long as the
alarm lies in the past; moving it to the future switches it off. If the handler
forgot, the same interrupt would fire again the moment it returned.

Finally it restores the registers and returns:

```
800006e4  00c12503  lw x10, 12(x2)                x10 = 0x1
800006f8  30200073  mret                          -> 0x800005e4 <main+0xa8>
```

The main program carries on at `0x800005e4` as if nothing had happened.

An operating system needs only one more idea: before returning, restore the
registers of a *different* program. That is preemptive multitasking, and it is
the next chapter.

## 7. Two traps in a 64-bit clock

The clock has 64 bits, but the processor reads 32 at a time. That hides two bugs
that would appear only rarely.

**Reading.** Suppose the clock is `0x00000001_ffffffff`. We read the upper half
(1). The clock ticks to `0x00000002_00000000`. We read the lower half (0). The
result, `0x00000001_00000000`, is more than four billion ticks (about seven
minutes) too early. The fix is to read the upper half again and retry if it
changed:

```c
do {
    high = MTIME_HIGH;
    low = MTIME_LOW;
} while (high != MTIME_HIGH);
```

**Writing.** Setting the alarm also takes two stores. In between, the register
holds half of the old value and half of the new one, and that mixture may lie in
the past and fire at once. So `timer_set` first stores the largest possible lower
half, which can only make the alarm later:

```c
MTIMECMP_LOW = 0xffffffffu;
MTIMECMP_HIGH = (uint32_t)(when >> 32);
MTIMECMP_LOW = (uint32_t)when;
```

These are **race conditions**: the result depends on what happens to fall between
two steps.

## 8. Sleeping

`WFI`, wait for interrupt, tells the processor there is nothing to do. A real
chip saves power. An emulator could spin through a million empty steps, but
nothing would happen in them. So when the guest sleeps, APEX moves the clock
straight to the next alarm:

```rust
if step.instr == Some(Instr::Wfi)
    && csrs.timer_interrupt_enabled()
    && !csrs.interrupt_waiting()
{
    self.board.timer.skip(time_limit);
}
```

The clock program covers 50 ms of guest time, which would be 5 million steps. It
finishes in 1,224.

The conditions matter. If the timer interrupt is off, the alarm cannot wake the
guest, so jumping to it would be wrong. And in interactive use there is a limit:
the clock must not run ahead of real time, or a line you type would arrive in the
guest's past.

## 9. Design decisions

| Decision | Why | Alternative |
|---|---|---|
| Time counted in steps | Every run is identical, so timing bugs can be repeated | Host time is realistic but different on every run |
| A real chip's registers (16550) | The same driver works on QEMU | A made-up "print" device would be simpler but would run nowhere else |
| Taking an interrupt is its own step | The trace shows exactly when it happened | Combining it with the next instruction hides it |
| Console input is polled | The operating system will check it at every timer tick, which is quick enough for typing | An interrupt controller is another device to build and test |
| Clock skips ahead during WFI | Waiting costs nothing | Counting empty steps would keep the host busy for no reason |
| The compiler saves registers in the handler | Clang's `interrupt` attribute saves exactly those used | Written by hand in assembly, which task switching will need |

## 10. How we know it works

**Our own tests: 57**, of which 17 are new and cover interrupts and devices.

**Execution against QEMU: 1,681,773 instructions, no differences.** The random
programs from chapter 1 now also raise software interrupts, switch interrupts on
and off, and use both trap modes. This run contained 36,928 exceptions and 2,054
interrupts, each of which had to arrive at the same instruction in both
emulators.

Timer interrupts cannot be compared this way, because QEMU's clock follows real
time. They are checked by our own tests and by comparing the output of the clock
program.

**Guest programs: 10 of 10.** Three are new. `hello`, `echo` and `clock` must
print exactly the expected text on both APEX and QEMU.

**The official tests** still pass, 64 of 64, and the decoder still agrees with
LLVM.

**Planted bugs.** We put 20 new bugs into the interrupt and device code. The
tests caught 19. The one that slipped through is described below, and a new test
now catches it.

### The cost

The emulator became slower, because it now updates the clock and checks for
interrupts at every step:

| Program | Chapter 1 | Now | Unit |
|---|---:|---:|---|
| sort | 111 | 89 | million instructions per second |
| matrix | 117 | 89 | million instructions per second |
| primes | 115 | 96 | million instructions per second |

These are the middle values of 25 short runs on the cloud development machine.
Shared cloud machines vary, so small differences mean little. The loss of roughly
a fifth is real, and acceptable for now: the correct result comes first, and the
operating system will spend most of its time asleep.

## 11. Problems found along the way

**A test that was missing.** One planted bug made sleeping skip the clock even
when the timer interrupt was off. Every test still passed. The code was right,
but nothing would have protected it from a later mistake. This is what planting
bugs is for: it finds holes in the tests, not in the program.

**An interrupt that looked like an instruction.** The first comparison with
interrupts showed APEX one step behind QEMU. APEX counts taking an interrupt as a
step, and its log listed that step as if an instruction had run. QEMU logs only
instructions. The log was wrong, not the processor.

**A register QEMU starts with an unusual value.** `mstatus` has a field for the
previous privilege mode. The specification says it can hold only modes that
exist, and this processor has just one, so APEX always reads 3. QEMU reads 0
until the first trap. We kept APEX's behaviour, which follows the specification,
and made the test programs set the field before the comparison starts.

**QEMU listing one instruction twice.** Sometimes QEMU logged an instruction, was
interrupted by its own internal work before running it, and logged it again. The
registers in both entries were identical. The random programs never loop, so a
repeat cannot be real, and the script now ignores it.

**Output in two places.** At first, messages from `apex` were mixed with the
guest's own output. Now the guest's text goes to standard output and everything
else to standard error, so `apex run hello.elf > file.txt` saves only what the
guest said.

## 12. Limits

- Console input does not raise an interrupt. There is no interrupt controller.
- Baud rate and similar settings are stored but have no effect.
- `mcycle` counts steps and is not a timing model. The architecture lab adds one.
- In the interactive console, input is sent one line at a time, because that is
  how a normal terminal delivers it. The browser version will send single keys.
- Interactive use in a Windows terminal has not been tried. The automatic tests pass
  there.

## 13. Try it yourself

Build the guest programs (needs Python and LLVM):

```
python scripts/guest_programs.py
```

The first words from inside APEX:

```
cargo run --release -p apex-cli -- run build/guest/hello.elf
```

Type to a guest program:

```
cargo run --release -p apex-cli -- console build/guest/echo.elf
```

See the timer interrupt from section 6 (it appears after about 65 steps):

```
cargo run --release -p apex-cli -- run build/guest/clock.elf --trace 110
```

**Exercise.** In `guest/programs/clock.c`, remove the line `timer_set(next);`
inside `on_interrupt`. Before running it, predict what will happen. Section 6 has
the answer.

## 14. Interview questions

**What is memory-mapped I/O?**
Devices respond to addresses, so ordinary loads and stores control them. The
processor needs no special instructions, and the board decides which addresses
belong to which device.

**Why must device registers be `volatile` in C?**
The compiler assumes memory changes only when the program changes it. A status
register changes by itself, and storing the same value twice may mean "print it
twice". `volatile` forbids removing, repeating, or reordering those accesses.

**What is the difference between an exception and an interrupt?**
An exception is caused by the current instruction and happens at the same place
every time. An interrupt is caused by a device and can arrive before any
instruction. After an exception, `mepc` points at the instruction responsible;
after an interrupt, at the one that has not run yet.

**Interrupts or polling: which is better?**
Polling is simple and fine when data is nearly always ready or checking is rare.
Interrupts are better when events are rare, because the processor can do other
work or sleep. APEX uses a timer interrupt and, at each one, a quick poll of the
console.

**What happens if a handler does not clear the cause?**
The request line is still on, so the interrupt is taken again as soon as the
handler returns. The main program never gets to run another instruction.

**Why must a handler save registers?**
The interrupted code did not call it and expects nothing to change. If the handler
altered even one register, the program would go wrong at a random moment, which is
one of the hardest kinds of bug to find.

**How do you read a 64-bit clock on a 32-bit processor?**
Read the upper half, the lower half, then the upper half again. If the two upper
values differ, the lower half wrapped around in between, so try again.

**Why is your clock not real time?**
So that runs can be repeated exactly. With real time, an interrupt lands on a
different instruction each run. When someone is typing, the host paces the guest
to match real time, but the guest's own clock is still counted in steps.

**What does WFI do in your emulator?**
It is treated as an instruction that finishes at once, which the specification
allows. The machine around the processor notices it and, if a timer interrupt is
due later, moves the clock forward to it.

**How did you test something as unpredictable as interrupts?**
By making them predictable. A software interrupt is raised by a store, so it
arrives at a known instruction. Random programs raise thousands of them, and QEMU
must take each one at the same place.
