# Chapter 3: The operating system

APEX now has an operating system of its own. It boots on the processor from
chapter 1, uses the timer from chapter 2, runs several programs at the same time,
and gives you a shell to type commands into. This chapter explains how.

**Contents**

1. [What an operating system does](#1-what-an-operating-system-does)
2. [Booting](#2-booting)
3. [What is a task?](#3-what-is-a-task)
4. [Switching tasks](#4-switching-tasks)
5. [Who runs next?](#5-who-runs-next)
6. [System calls](#6-system-calls)
7. [Sleeping and waiting](#7-sleeping-and-waiting)
8. [The race: how one instruction lost 199,730 updates](#8-the-race-how-one-instruction-lost-199730-updates)
9. [When a program crashes](#9-when-a-program-crashes)
10. [The shell](#10-the-shell)
11. [Design decisions](#11-design-decisions)
12. [How we know it works](#12-how-we-know-it-works)
13. [Problems found along the way](#13-problems-found-along-the-way)
14. [Limits](#14-limits)
15. [Try it yourself](#15-try-it-yourself)
16. [Interview questions](#16-interview-questions)

## 1. What an operating system does

One processor can run one instruction at a time. Yet you expect to type while a
calculation runs in the background, and you expect one broken program not to
take everything else with it. The operating system creates that impression. Its
core, the **kernel**, does three things here:

- It shares the processor between programs.
- It offers services, such as sleeping and reading keys.
- It cleans up after programs that fail.

APEX OS is about 1,000 lines of C and assembly. It is real guest software: it is
compiled for RISC-V and runs instruction by instruction on our processor. The
same file also boots on QEMU.

## 2. Booting

When the machine starts, there is no stack, no C environment, and nobody to ask
for help. `guest/kernel/entry.S` sets up the minimum: a stack, the address of the
trap handler, and zeroed global variables. Then it jumps to `kernel_main`, which

1. prints the banner, reading the processor's `misa` register to find out what it
   is running on;
2. creates the first two tasks, `idle` and `shell`;
3. sets the timer; and
4. starts the shell in an unusual way: it "returns" to it.

There is an instruction for returning from a trap, `MRET`, but none for starting
a task. So the kernel prepares a task to *look* as if it had been interrupted
just before its first instruction, and then returns to it. Starting a task and
continuing one are the same operation, which means less code and fewer bugs.

```c
task->frame[PC] = entry;
task->frame[RA] = (uint32_t)task_exit;
task->frame[SP] = (uint32_t)&stacks[slot][STACK_WORDS];
task->frame[A0] = argument;
```

The return address is a nice detail. When the task's function returns, it returns
into `task_exit`, so a program ends properly even if its author forgot about it.

## 3. What is a task?

A task is a running program. At any instant it is completely described by

- its **registers and program counter**, kept in a 32-word **frame**;
- its **stack**, 4096 bytes of its own; and
- a few notes for the kernel: name, state, parent, processor time used.

Save those, put another task's in their place, and the processor is running
something else. The first task will never notice.

## 4. Switching tasks

A switch begins with a trap, usually from the timer. Here is a real one. Two
copies of the program `spin` are running, and each is an endless loop:

```
800019f8  ffdff06f  jal x0, 0x800019f4            -> 0x800019f4 <spin>
800019f4  -- Timer interrupt --  -> 0x80000044 <trap_entry>
```

The handler must save all registers but needs one to hold the address to save
them to. The solution is `mscratch`, a control register with no function of its
own. The kernel keeps the address of the current frame there, and one instruction
swaps it with `x31`:

```
80000044  340f9ff3  csrrw x31, mscratch, x31      x31 = 0x80003bb8
80000048  001fa223  sw x1, 4(x31)                 mem[0x80003bbc] = 0x80001090
8000004c  002fa423  sw x2, 8(x31)                 mem[0x80003bc0] = 0x80008510
```

Now `x31` points to the frame, and the task's own `x31` is safe in `mscratch`.
After saving everything, the handler switches to the kernel's stack and calls the
C function `handle_trap`. That function deals with the cause and returns the
frame to continue with. If it returns a *different* task's frame, that is the
entire task switch:

```
80000170  07cfaf83  lw x31, 124(x31)              x31 = 0x0
80000174  30200073  mret                          -> 0x800019f8 <spin+0x4>
```

The first `spin` stopped at `0x800019f4`. The one that continues is at
`0x800019f8`. It is the other copy, resuming where *it* was interrupted earlier.

**What it costs.** In our measurements, a timer interrupt with a switch took
between 338 and 507 steps. A task runs for up to 1,000,000 steps in between, so
the overhead is about 0.05%.

## 5. Who runs next?

APEX OS uses **round robin**: go through the tasks in order and take the next one
that is ready. Everyone gets the same share, and nobody can be forgotten.

```c
for (int i = 1; i <= MAX_TASKS; i++) {
    struct task *task = &tasks[(slot + i) % MAX_TASKS];
    if (task->state == TASK_READY && slot_of(task) != IDLE_TASK)
        return task;
}
return &tasks[IDLE_TASK];
```

If nobody is ready, the **idle task** runs. It executes `WFI` in a loop, so the
processor sleeps until the next interrupt.

A task runs for one **time slice**, 10 ms by default. This is a compromise. Short
slices make the system feel quick, but more time goes into switching. Long slices
are efficient but make you wait. The `slice` command changes it, and stage 6 will
measure what it does to the cache.

Taking the processor away without asking is called **preemption**. Without it,
one endless loop would freeze the machine. Try it: `spin &` runs one in the
background, and the shell still answers.

## 6. System calls

A task asks the kernel for something with `ECALL`, which causes a trap on
purpose. The number of the service goes into register `a7`, arguments into `a0`
to `a2`, and the answer comes back in `a0`.

```c
void task_sleep(uint32_t milliseconds) { call(SYS_SLEEP, milliseconds, 0, 0); }
```

Why not just call a kernel function directly? Because a trap switches interrupts
off. While the kernel changes its list of tasks, no timer can interrupt it and
find that list half changed. One rule makes the whole kernel safe:

> Kernel data changes only inside a trap.

After an `ECALL`, `mepc` points at the `ECALL` itself. The kernel adds 4, or the
task would ask the same question for ever.

## 7. Sleeping and waiting

A task that waits must not use the processor. So waiting is a **state**, not a
loop: the kernel marks the task as sleeping, chooses another, and marks it ready
again when the time comes. The same idea covers four cases: waiting for time, a
key, a task, or a lock.

The key case shows how nicely this works. The shell asks for a key and is put to
sleep. Later, the kernel finds that a key has arrived and writes it straight into
the sleeping task's saved `a0`:

```c
tasks[i].frame[A0] = (uint8_t)input[input_start];
tasks[i].state = TASK_READY;
```

When the shell runs again, its system call simply returns the key.

## 8. The race: how one instruction lost 199,730 updates

The program `race` starts two tasks that each add 1 to the same counter 500,000
times. The result should be 1,000,000. This is what happens:

```
apex> race
without a lock: counted to 696276, 303724 lost
with a lock: counted to 1000000, 0 lost
```

`counter = counter + 1` looks like one step but is three: load, add, store. APEX
can show the exact moment it goes wrong. The first task loads the counter and is
interrupted before it can store:

```
80001b00  e209a583  lw x11, -480(x19)             x11 = 0x2ff1c
80001b04  -- Timer interrupt --  -> 0x80000044 <trap_entry>
```

It now holds the value 196,380 in a register. The other task runs for its whole
time slice and counts up to 396,110 (`0x60b4e`). Then the first task continues.
It knows nothing of this, adds 1 to its old value, and stores it:

```
80001b04  00158593  addi x11, x11, 1              x11 = 0x2ff1d
80001b0c  e2b9a023  sw x11, -480(x19)             mem[0x800038f0] = 0x2ff1d
```

The counter falls from 396,110 to 196,381. One store has destroyed 199,730
updates. This is a **race condition**.

The cure is a **lock**, also called a mutex. Only one task can hold it, and any
other that wants it has to wait. When the holder is done, the kernel passes the
lock to the next one waiting.

On a real computer, the number of lost updates changes every time, which makes
such bugs miserable to find. On APEX it is the same number every time, because
time is counted in steps. You can replay the bug as often as you like.

## 9. When a program crashes

`crash` reads from an address where nothing exists:

```
apex> crash

[task 3 (crash) stopped: load from an address where nothing exists, address 90000000, pc 80001a90]
apex>
```

The processor raises an exception, the kernel finds that it came from a task,
prints the reason, ends that task, and runs the next one. The shell was only
waiting for the program to end, and it did.

Ending a task properly takes some care:

- Its **locks** are released. Otherwise a task that dies while printing would
  silence every other task for good.
- Its **children** end too. Otherwise Ctrl-C on `race` would leave its two
  counting tasks running.
- Everyone **waiting for it** is woken.

If something goes wrong inside the kernel itself, it cannot be repaired, because
its data may already be damaged. It then prints a **kernel panic** and stops.

A stack overflow is also a panic. Each stack has a few words of a known pattern at
its far end, and the kernel checks them at every trap. If they have changed, the
task has written beyond its stack, and whatever was there is gone.

## 10. The shell

The shell is an ordinary task. It has no special access and learns everything
from system calls. It reads keys, handles backspace and Ctrl-C, splits the line
into words, and looks for a command.

A program normally runs in the foreground, and the shell waits for it. With `&`
at the end it runs in the background:

```
apex> spin &
task 2 started
apex> count 2
count 1
count 2
apex> tasks
 id  name     state         cpu ms  switches  stack
  0  idle     ready              0         0      0
  1  shell    running            0         2    340
  2  spin     ready           1029       103      0
```

Every number here is measured. The processor time comes from the clock at each
switch. The stack column is the most the task ever used: stacks are filled with a
pattern when a task starts, and the kernel counts how much of it is left.

## 11. Design decisions

| Decision | Why | Alternative |
|---|---|---|
| Task switches only at the end of a trap | One path to write, test and trust | A separate switch function for voluntary switches is faster but is a second path |
| Kernel runs with interrupts off | No locks inside the kernel | Large kernels cannot do this: interrupts would wait too long |
| A separate kernel stack | A task with a nearly full stack cannot break the kernel | Using the task's stack saves a few instructions |
| Fixed number of tasks and stacks | Nothing can fail halfway for lack of memory | Dynamic allocation is flexible but adds a whole component |
| System calls although there is only one privilege mode | A clean interface, and traps give safety from interrupts | Direct function calls would need interrupts switched off by hand |
| Kernel compiled in advance and stored in the project | `apex os` needs only Rust | Everyone would need a RISC-V compiler |
| Round robin | Simple, fair, easy to predict | Priorities help urgent tasks but can starve others |

## 12. How we know it works

**Kernel tests: 15 of 15 on APEX and 15 of 15 on QEMU.** A script starts the
machine, types commands as a person would, and checks the answers. Among other
things it checks that

- two endless loops receive equal processor time (within 20%);
- four sleeps of half a second take two seconds, and the processor is idle
  meanwhile;
- Ctrl-C stops a program and its children;
- a lock held by a crashed task can be taken again;
- the shell answers quickly with ten busy tasks; and
- a freed slot can be used again.

**Every register, checked.** The program `registers` runs two tasks that fill 29
registers with different values and take turns 2,000 times. Any register lost in a
switch would show up as a wrong value.

**Three tests in Rust** boot the finished kernel as part of `cargo test`. One of
them runs the race twice and requires exactly the same result.

**Planted bugs: 14 of 14 caught.** We damaged copies of the kernel in 14 ways,
such as not restoring one register or not passing on a lock. The two register
bugs were caught *only* by the `registers` program. Every other test passed,
because the compiler happened not to use those registers at a critical moment.
Without that program, the bug would have waited for an unlucky day.

**Everything from chapters 1 and 2** still passes.

## 13. Problems found along the way

**The shell was slow when the machine was busy.** With ten endless loops in the
background, one line of 60 characters took 6.7 seconds to appear. The cause: when
a task asked for a key and one was *already there*, the kernel still marked it as
waiting and moved on. Every key cost a full round of the other tasks. Now the
task carries on if the key is there, and the same line takes 0.1 seconds. The
tests had all passed; it was noticed only because one of them was strangely slow.

**A stack overflow that never happened.** The program meant to overflow its stack
ran quietly instead. The compiler had recognised the recursion and turned it into
a loop that needs no stack. Reading a `volatile` variable after the call prevents
that.

**A bug that APEX could not show.** On APEX there is only machine mode. QEMU also
has user mode, and there `MRET` goes to whichever mode `mstatus` names. After a
reset, that is user mode. The first task would have started without permission to
do anything. We noticed this while reading the code before the first run on QEMU,
and the kernel now sets the mode explicitly. It is a good argument for testing on
more than one machine.

**Two mistakes in the test script.** It split the text `\r\n` when it arrived in
two pieces, and it once mistook an old prompt for a new one. When a test fails,
the test itself is also a suspect.

## 14. Limits

- **There is no memory protection.** All tasks share one address space and run in
  machine mode. A faulty program can overwrite the kernel. These are tasks, not
  isolated processes.
- A stack overflow is found only at the next trap, after it has done damage.
- At most 16 tasks, each with 4096 bytes of stack.
- No files, no dynamic memory, no priorities.
- In `apex os` on a normal terminal, keys arrive one line at a time, and pressing
  Ctrl-C closes the emulator instead of reaching the guest. The browser version
  will send every key to the guest.
- On Windows, the kernel tests pass, but only without the comparison with QEMU.

## 15. Try it yourself

This needs only Rust:

```
cargo run --release -p apex-cli -- os
```

Then type, for example:

```
help
primes 50000
spin &
tasks
race
crash
kill 3
shutdown
```

Use the number that `tasks` shows for `spin` in place of 3.

To run the kernel tests (needs Python and LLVM; uses QEMU if it is installed):

```
python scripts/kernel.py
```

**Exercise.** Start `spin &` twice and look at `tasks` every few seconds. The
processor time of both should grow at the same rate. Then type `slice 1000000`,
which is one second, and notice how the shell feels. Why?

## 16. Interview questions

**What happens in a context switch?**
A trap interrupts the task. The handler saves all its registers and program
counter in memory, the scheduler picks another task, and the handler loads that
one's registers and returns. The processor continues with the second task as if
nothing had happened.

**How do you save registers when you need a register to do it?**
RISC-V has `mscratch` for this. It holds the address of the save area, and one
instruction swaps it with a general register. Nothing is lost.

**What is the difference between cooperative and preemptive multitasking?**
In a cooperative system, a task runs until it gives up the processor, so one
endless loop stops everything. In a preemptive system, a timer takes the
processor away. APEX OS is preemptive, and tasks can also yield voluntarily.

**How do you start a task for the first time?**
By building the frame it would have if it had been interrupted just before its
first instruction, and then resuming it like any other.

**What is a race condition? Give an example.**
A result that depends on timing. Two tasks run `counter = counter + 1`, which is a
load, an addition and a store. If one is interrupted between the load and the
store, it later overwrites everything the other did. In my demonstration, one
such store destroyed 199,730 updates.

**Why does the kernel itself need no locks?**
Its data changes only inside traps, where interrupts are off, and there is one
processor. Nothing can run in between. With two processors, that would no longer
be enough.

**What happens if a task crashes while holding a lock?**
The kernel keeps a list of the locks each task holds and releases them when it
ends. The data the lock protects may still be half changed. That is a general
problem, and real systems handle it in different ways.

**How do you choose the length of a time slice?**
It is a compromise between response time and overhead. A switch here costs about
400 steps, so at 10 ms the overhead is around 0.05%. At 0.1 ms it would be around
5%. There is also a hidden cost, the cache, which the next stages will measure.

**Is this a real operating system?**
It boots on bare (virtual) hardware, schedules tasks preemptively, handles
interrupts and faults, and offers system calls. It has no memory protection or
file system, so it is comparable to a small embedded kernel, not to Linux.

**How did you test it?**
A script types into the shell and checks the answers, on two emulators. A special
program checks that switches preserve every register. Finally, I planted bugs to
see whether the tests would notice.
