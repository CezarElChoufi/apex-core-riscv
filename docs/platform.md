# The APEX board

This is the contract between guest software and the virtual computer. The
addresses match QEMU's `virt` machine, so one program runs on both.

## Memory map

| Address | What is there |
|---|---|
| `0x0010_0000` | Exit device |
| `0x8000_0000` | RAM, 16 MiB by default (`--ram` accepts 1 to 1024 MiB) |

Any other address causes an access-fault exception. Instructions can be fetched
only from RAM. Memory is little-endian.

Planned for stage 2, at QEMU's addresses: timer (`0x0200_0000`) and console
(`0x1000_0000`).

## Reset state

- The program counter holds the program's entry point. For a raw `.bin` file
  that is `0x8000_0000`.
- All registers and control registers are zero, and interrupts are off.
- RAM is zero except for the loaded program.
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

## Programs

APEX loads 32-bit little-endian RISC-V ELF executables, using each segment's
physical address. It refuses programs built with compressed instructions or
hardware floating point. Compile with `-march=rv32im_zicsr -mabi=ilp32`.

## When the machine stops

| Reason | Meaning |
|---|---|
| Exited | the guest used the exit device or `tohost` |
| Budget | the instruction limit was reached (100 million by default) |
| Breakpoint | the debugger's breakpoint was reached |
| No trap handler | an exception occurred and the handler address is not in RAM |

Real hardware has no equivalent of the last one: it would fault on the handler
address forever. Stopping lets APEX report the original cause.
