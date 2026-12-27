# Introduction

APEX Core is a computer that exists only as software. It has a processor, memory, a
console, a timer, and an operating system with a shell. It also has something no
ordinary computer has: a laboratory that explains where every clock cycle goes.

You can run it now. Open `studio/apex-studio.html` with a double click, type `help`,
and you are using an operating system written for this project, on a processor
written for this project.

## The question behind it

Computer engineering is usually taught in separate courses: digital logic, computer
organization, operating systems. Each has its own examples, and they rarely meet. But
the most interesting questions lie in between. When an operating system switches from
one program to another, what does that do to the cache? The operating systems course
says "a context switch costs time". The architecture course says "a cache miss costs
time". How much of the first is really the second?

To answer that, you need a real kernel running on a processor you can look inside.
This project builds both. Chapter 6 gives the answer.

## How the parts fit together

```
  APEX Studio (browser)          apex command (terminal)
        |                               |
        +---------------+---------------+
                        |
     +------------------+------------------+
     |                                     |
     v                                     v
  Virtual computer                   Architecture lab
  processor, RAM, console,  ----->   pipeline, caches,
  timer                     every    branch prediction
     ^                      step
     | runs
     |
  APEX OS and programs
  (compiled RISC-V code)
```

- **The processor** (chapter 1) executes RISC-V instructions, one at a time and exactly
  as the specification says.
- **The virtual computer** (chapter 2) adds a console, a clock and interrupts.
- **APEX OS** (chapter 3) is a small kernel that shares the processor between programs.
- **The architecture lab** (chapter 4) watches each step and calculates how long it
  would take on a chosen hardware design.
- **APEX Studio** (chapter 5) puts all of it into a web page.
- **The experiment** (chapter 6) uses everything together.

The arrow between computer and lab points in one direction only. The lab watches but
cannot interfere, so whatever it measures, the programs compute the same results.

## The project in numbers

| | |
|---|---:|
| Rust: processor, machine, lab, command, browser module | 3,700 lines |
| C and assembly: kernel, library, programs | 1,500 lines |
| TypeScript, HTML and CSS: browser interface | 1,300 lines |
| Tests in Rust and for the browser | 2,000 lines |
| Python: comparison with references, experiments | 1,200 lines |
| Third-party code in the emulator, kernel and interface | none |

Lines are counted without empty ones and rounded.

## How it was made

The code, the tests and this report were written by an AI assistant, Claude. The goals
and the decision what to build came from Cezar El Choufi, who worked out the first plan
with another AI assistant and directed the project. The report exists so that its owner,
and anyone else, can understand and explain every part of it.

That is also why testing takes so much space here. Nobody should have to trust the
author of a processor, human or not. So the results were compared with independent
sources wherever possible: the official RISC-V tests, QEMU, LLVM, another cache
simulator, and hand calculation. In addition, bugs were planted on purpose to see
whether the tests would notice.

## How to read this report

Each chapter can be read alone. All follow the same pattern: the idea in plain words,
how the code works, the design decisions and their alternatives, the evidence, the
problems on the way, the limits, something to try, and interview questions with answers.

If you have ten minutes, read chapter 6 and look at the first section of the others. If
you prepare for an interview, read the last section of each chapter first and go back
wherever an answer surprises you.

A glossary is at the end.
