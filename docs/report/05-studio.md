# Chapter 5: APEX Studio

A project that only runs in a terminal is hard to show. This chapter puts the
whole computer into a web page: the same processor, the same operating system, the
same lab. Nothing is recorded or imitated. When you type a command, a RISC-V
processor executes it on your own computer, inside the browser.

**Contents**

1. [Three views](#1-three-views)
2. [How Rust runs in a browser](#2-how-rust-runs-in-a-browser)
3. [Talking across the border](#3-talking-across-the-border)
4. [Keeping time](#4-keeping-time)
5. [Watching the scheduler](#5-watching-the-scheduler)
6. [One file, no server](#6-one-file-no-server)
7. [Design decisions](#7-design-decisions)
8. [How we know it works](#8-how-we-know-it-works)
9. [Problems found along the way](#9-problems-found-along-the-way)
10. [Limits](#10-limits)
11. [Try it yourself](#11-try-it-yourself)
12. [Interview questions](#12-interview-questions)

## 1. Three views

**Operating system.** A terminal with APEX OS. Beside it, a chart shows which task
has the processor. Start two endless loops with `spin &` and you can see them take
turns, ten milliseconds each.

![APEX OS in the browser, with two tasks sharing the processor](../figures/studio-system.png)

**Processor.** One instruction at a time: its 32 bits and what they mean, a sentence
that says what it will do, the registers, and memory. What changed last is
highlighted. Clicking a line sets a breakpoint.

![Stepping through a program](../figures/studio-processor.png)

**Lab.** Choose a program and a design, and see where the cycles go. Four buttons ask
questions from chapter 4 and answer each in one sentence.

![Comparing two cache designs](../figures/studio-lab.png)

## 2. How Rust runs in a browser

Browsers understand JavaScript and one more language: **WebAssembly**. It is a
compact instruction set for an imaginary processor, designed so that a browser can
translate it into real machine code quickly and safely. The Rust compiler can
produce it as easily as it produces a Windows program.

So there are three layers of processors here, one inside the other:

1. your computer's real processor runs
2. WebAssembly, which contains our emulator, which runs
3. RISC-V instructions of APEX OS.

There is no special browser version of the processor, the kernel or the lab. The page
uses the same code as the `apex` command. This was planned from the start: the core
knows nothing about files, screens or the operating system it runs on, and since
stage 1 we have checked that it compiles for the browser.

## 3. Talking across the border

WebAssembly functions can receive and return only numbers. How does the text
"spin &" get in, and how do 32 registers get out?

Through **shared memory**. JavaScript can see the memory of a WebAssembly module as an
array of bytes. To send text, it asks for a buffer, copies the bytes in, and calls a
function. For an answer, the function returns the position of the result:

```ts
private send(text: string): void {
  const bytes = new TextEncoder().encode(text);
  const at = this.wasm.studio_buffer(bytes.length);
  new Uint8Array(this.wasm.memory.buffer, at, bytes.length).set(bytes);
}
```

Structured answers, such as the machine's state, are written as JSON. That costs a
little time but is easy to read, and it is needed only once per frame, not once per
instruction.

There are tools that generate this layer automatically. Ours has 15 functions and
fits on a few pages, and writing it by hand shows what those tools do.

The three views use three separate instances of the module. Each has its own memory,
so a program in the processor view cannot disturb the operating system.

## 4. Keeping time

A browser redraws its page up to 60 times per second and calls our code before each
frame. If we compute for too long, the page freezes. So the emulator gets a budget
of 10 milliseconds per frame and works in small portions until either the guest's
clock has caught up with real time or the budget is used up:

```ts
while (pause === Pause.Steps && performance.now() < deadline) {
  pause = this.emulator.run(this.target, STEPS_PER_SLICE);
}
```

Usually the guest sleeps, and catching up takes almost no time. If it is busy, the
browser cannot reach the nominal 100 million steps per second. On the development
machine it manages about 25 million with this budget. Then the guest's clock simply
runs slower. It never tries to make up for lost time, because then it could never
come to rest.

## 5. Watching the scheduler

How can the page know which task is running? It could ask the kernel, but then the
kernel would have to do extra work, and we would measure something different from what
we want to see.

Instead, the emulator watches from outside. The kernel keeps a pointer named
`current` to the running task and writes it at every switch. The emulator sees every
store anyway. When one goes to that address, it follows the pointer and reads the
task's id and name from memory.

The kernel does not notice any of this. It runs the same instructions whether or not
someone is looking. All it had to do was promise not to move those two fields, and a
check at compile time enforces that promise. Debuggers for real operating systems work
in the same way.

## 6. One file, no server

`scripts/studio.py` packs everything into `studio/apex-studio.html`: the emulator, 11
programs, three fonts and the interface. It has 554 KiB, less than many photos.

- It opens with a double click. No installation, no server, no internet.
- It sends nothing anywhere. A test makes sure that it makes no network requests.
- It can be placed on any web space as it is.

The interface is written in TypeScript without a framework: about 1,100 lines. Text
from the guest is always inserted as text, never as HTML, so a guest program cannot
inject anything into the page.

## 7. Design decisions

| Decision | Why | Alternative |
|---|---|---|
| WebAssembly from the same Rust code | One implementation, so the page cannot disagree with the tests | Rewriting the emulator in JavaScript would mean two to keep correct |
| A single HTML file | Works from a double click, an email, or any web server | Separate files load faster on repeat visits but need a server |
| No framework | Three views do not need one, and every line can be explained | React would save some code and add a large dependency |
| No code generator for the border | 15 functions, easy to read | wasm-bindgen is the usual choice for larger projects |
| The guest's clock slows down when busy | Results stay the same on every computer | Real time would make a slow phone behave differently from a fast laptop |
| Observing the kernel from outside | Watching does not change what is watched | A system call would be simpler but would disturb the measurement |

## 8. How we know it works

**14 tests in a real browser.** A script opens the finished page in Chromium, types and
clicks as a person would, and checks what appears. Among other things it checks that

- a program ends with exactly the same 32 registers as in the `apex` command;
- the lab shows the published results for ten measurements;
- the pipeline diagram matches that of the `apex` command, row by row;
- two endless loops each get between 45% and 55% of the processor;
- Ctrl-C, breakpoints, memory inspection and switching off and on work;
- nothing is wider than a 360-pixel phone screen; and
- no error occurs and no network request is made, in any test.

**13 tests in Rust** cover the layer between emulator and page, for example that every
instruction is explained with its actual values.

All earlier tests still pass: 104 in Rust in total.

## 9. Problems found along the way

**The keyboard went dead.** After switching the machine off and on again with the
button, typing had no effect. The click had moved the keyboard focus to the button,
which then disappeared. A person would have clicked into the terminal without
thinking about it. The browser test did not, and reported the problem.

**The page jumped.** The address of the lab view ends in `#lab`, and the browser
scrolled to the element with that name, hiding the menu. Now the names differ.

**A diagram that showed nothing.** The pipeline view first began at the start of the
program. There, the first fetch waits 20 cycles for memory, and this one wait filled
the screen. It was correct and useless. Now the view starts in the middle of the
program, where caches and predictors have settled.

## 10. Limits

- A busy guest runs at about a quarter of its nominal speed in the browser.
- The terminal understands only the few control sequences that APEX OS uses.
- The page can run only the built-in programs. For your own, use the `apex` command.
- The first 50 million instructions of a program are measured in the lab. All built-in
  programs are shorter.
- Tested automatically in Chromium only. Firefox and Safari should work, but have not
  been tried.

## 11. Try it yourself

Double-click `studio/apex-studio.html`.

In the operating system view, try `spin &` twice and watch the chart. Then type
`slice 1000` and see the bars become ten times thinner.

To rebuild the page (needs Rust, Node.js and Python):

```
rustup target add wasm32-unknown-unknown
python scripts/studio.py
```

**Exercise.** In the lab, find the smallest data cache with which `matrix` loses less
than 0.2 cycles per instruction to data memory. Then try to do better by changing
the line size instead.

## 12. Interview questions

**What is WebAssembly, and why did you use it?**
A compact instruction set that browsers can run at close to native speed. It let me use
the same Rust code in the browser as in the command line, so there is only one
implementation to test.

**How do JavaScript and WebAssembly exchange text?**
Through the module's memory, which JavaScript sees as an array of bytes. One side
writes the bytes, and the other gets their position and length as numbers.

**How do you keep the page responsive while emulating a processor?**
The work is cut into portions. Each frame, the emulator may use 10 milliseconds. When
they are over, it stops and continues in the next frame.

**How does the scheduler chart work without changing the kernel?**
The emulator sees every store. When the kernel updates its pointer to the running
task, the emulator reads the task's name from guest memory. The kernel executes
nothing extra.

**How do you know that the browser version gives the same results?**
It is the same code, and tests confirm it: the same final registers as the command, and
the same cycle counts as the published measurements.

**Is it safe to open?**
A page cannot reach files or other programs on your computer. The guest is further
contained in its own array of bytes. The page makes no network requests, which a test
checks.

**Why no framework?**
For three views, plain TypeScript was enough. A framework pays off when many parts of a
page depend on shared, changing state. Here, the emulator holds the state and the
page draws it.
