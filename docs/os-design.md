# APEX OS design

A small preemptive kernel in C and RISC-V assembly. It runs on the APEX board
and unchanged on QEMU's `virt` machine.

| File | Contents |
|---|---|
| `guest/kernel/entry.S` | start-up; saving and restoring a task's registers |
| `guest/kernel/kernel.c` | tasks, scheduler, system calls, faults, console input |
| `guest/kernel/shell.c` | the shell and its built-in commands |
| `guest/kernel/programs.c` | programs that can be started from the shell |
| `guest/kernel/registers.S` | helper for the `registers` test program |
| `guest/prebuilt/apex-os.elf` | compiled copy, built into the `apex` command |

After changing the kernel, run `python scripts/kernel.py --update`. It rebuilds
the kernel, replaces the compiled copy, and runs the tests.

## Rules

1. Kernel data changes only inside a trap, where interrupts are off. The kernel
   therefore needs no locks of its own.
2. Tasks always run with interrupts on.
3. Every task switch happens at the end of `handle_trap`. There is no second way.

## Tasks

- At most 16, including `idle` (id 0) and `shell` (id 1).
- Each has a fixed 4096-byte stack. Ids are never reused; slots are.
- A task ends when its function returns, when it calls `task_exit`, when it is
  stopped, when it faults, or when its parent ends.

| State | Leaves it when |
|---|---|
| ready | the scheduler chooses it |
| running | its time slice ends, or it waits for something |
| sleeping | the time has come (checked at each timer interrupt) |
| waiting for a task | that task ends |
| waiting for a key | a key arrives |
| waiting for a lock | the holder releases it or ends |

## Scheduling

Round robin in slot order. The timer interrupts every 10 ms by default; the
`slice` command changes this from 0.1 ms to 1 s. The interval is not restarted
when a task gives up the processor early, so the next one may get a shorter
turn. The idle task runs only when no other task is ready.

## System calls

A task puts the number in `a7` and arguments in `a0` to `a2`, then executes
`ECALL`. The result comes back in `a0`. All other registers are preserved.

| Number | Call | Arguments | Result |
|---:|---|---|---|
| 0 | spawn | name, function, argument | id, or −1 if there is no free slot |
| 1 | exit | | does not return |
| 2 | yield | | |
| 3 | sleep | milliseconds | |
| 4 | wait | id | |
| 5 | kill | id | 1 if stopped, 0 if not possible |
| 6 | info | slot, address of a `task_info` | 1 if the slot is in use |
| 7 | foreground | id, or 0 | |
| 8 | read | | the next key |
| 9 | lock | address of a `mutex` | |
| 10 | unlock | address of a `mutex` | |
| 11 | slice | microseconds, or 0 to ask | the value in use |

## Debug interface

A tool outside the machine can follow the scheduler without any help from the
kernel. The symbol `current` is a pointer to the running task. It is stored at
every task switch. In the structure it points to, the word at offset 128 is the
task's id and the word at offset 136 the address of its name, a C string.

APEX Studio uses this to draw its scheduler view. The kernel does not know that it
is being watched.

## Errors

A task that causes an exception, unlocks a lock it does not hold, or locks one
twice is stopped with a message. Its locks are released and its children end.

The kernel panics, which prints the reason and stops the machine with exit code
1, when it finds a stack overflow, when an exception happens inside the kernel,
or when the idle task or shell faults.

## What it does not do

- **No memory protection.** Everything runs in machine mode in one address space.
  A faulty task can overwrite the kernel or another task. System calls are a
  clean interface, not a security boundary.
- Stack overflow is noticed at the next trap, after the damage is done. That is
  why it is a panic and not just the end of one task.
- No file system, dynamic memory allocation, priorities, or networking.
