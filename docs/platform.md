# The APEX board

This is the contract between guest software and the virtual computer. The
addresses match QEMU's `virt` machine, so one program runs on both.

## Memory map

| Address | What is there |
|---|---|
| `0x0010_0000` | Exit device |
| `0x0200_0000` – `0x0200_ffff` | Timer and software interrupts |
| `0x1000_0000` – `0x1000_0007` | Console serial port |
| `0x8000_0000` | RAM, 16 MiB by default (`--ram` accepts 1 to 1024 MiB) |

Any other address causes an access-fault exception. Instructions can be fetched
only from RAM. Memory is little-endian.

Each device accepts one access size only: bytes for the console, words for the
others. Any other size causes an access-fault exception.

## Reset state

- The program counter holds the program's entry point. For a raw `.bin` file
  that is `0x8000_0000`.
- All registers and control registers are zero, and interrupts are off.
- RAM is zero except for the loaded program.
- The clock is zero and no timer interrupt is due.
- There is no stack. The program sets its own stack pointer.

QEMU differs in one way: before starting the program it runs a few instructions
of its own, which leave values in `t0`, `a0`, `a1` and `a2`. Programs should not
rely on initial register values.

## Exit device

A 32-bit store to `0x0010_0000` stops the machine.

| Value | Meaning |
|---|---|
| `0x0000_5555` | success (exit code 0) |
| `(code << 16) \| 0x3333` | failure with the given code |
| anything else | ignored |

If a program has a symbol named `tohost`, storing a non-zero word there also
stops the machine. This is how the official RISC-V tests report results.

A symbol named `console_echo` says that the program repeats the characters it
receives. `apex console` then hides that echo, because the terminal has already
shown the line.

## Console

A 16550 serial port, without interrupts. Registers are one byte wide.

| Offset | Read | Write |
|---|---|---|
| 0 | next byte typed, or 0 if none | send a byte |
| 2 | always 1: no interrupt pending | stored, no effect |
| 5 | status: bit 0 input ready, bits 5 and 6 output ready | ignored |
| 6 | always `0xb0`: connected | ignored |
| 1, 3, 4, 7 | the stored value | stored |

While bit 7 of register 3 is set, registers 0 and 1 hold the baud-rate divisor
instead. It is stored and has no effect.

Output ready turns off while 64 KiB of output is waiting. Bytes sent anyway are
lost.

## Timer and software interrupts

Registers are 32 bits wide. The 64-bit ones are read and written in halves.

| Address | Register |
|---|---|
| `0x0200_0000` | `msip`: bit 0 raises the software interrupt |
| `0x0200_4000`, `0x0200_4004` | `mtimecmp`, lower and upper half |
| `0x0200_bff8`, `0x0200_bffc` | `mtime`, lower and upper half |

The timer interrupt is requested while `mtime >= mtimecmp`. The guest ends the
request by moving `mtimecmp` into the future.

`mtime` counts 10,000,000 per second of guest time. Guest time is not read from
the host: it advances one tick every 10 steps, where a step is one instruction,
exception or interrupt. When the guest executes WFI with the timer interrupt
enabled and nothing pending, the clock moves directly to `mtimecmp`.

## Programs

APEX loads 32-bit little-endian RISC-V ELF executables, using each segment's
physical address. It refuses programs built with compressed instructions or
hardware floating point. Compile with `-march=rv32im_zicsr -mabi=ilp32`.

## When the machine stops

| Reason | Meaning |
|---|---|
| Exited | the guest used the exit device or `tohost` |
| Budget | the instruction limit was reached (100 million by default) |
| Time limit | guest time reached the limit set by whoever runs the machine |
| Breakpoint | the debugger's breakpoint was reached |
| No trap handler | an exception occurred and the handler address is not in RAM |

Real hardware has no equivalent of the last one: it would fault on the handler
address forever. Stopping lets APEX report the original cause.
