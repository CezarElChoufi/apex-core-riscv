# Chapter 6: What does a task switch really cost?

All parts of the project now work together to answer one question.

**Contents**

1. [The question](#1-the-question)
2. [The prediction](#2-the-prediction)
3. [The method](#3-the-method)
4. [Results](#4-results)
5. [Where the cycles go](#5-where-the-cycles-go)
6. [Checking the explanation](#6-checking-the-explanation)
7. [What it means](#7-what-it-means)
8. [Limits](#8-limits)
9. [Repeat it](#9-repeat-it)
10. [Interview questions](#10-interview-questions)

## 1. The question

APEX OS gives each task a **time slice**, 10 ms by default, before the next one gets its
turn. Short slices make a system feel quick. Long slices waste less time on switching.
Textbooks call this a trade-off, but how large is the price?

A switch has a **direct cost**: the instructions of the kernel that save one task and
load another. In chapter 3 we counted between 338 and 507 steps.

It also has an **indirect cost**, which nobody sees in the code. While the other task
ran, it filled the cache with its own data. When the first one returns, its data is
gone and has to be loaded again.

**How large is the indirect cost compared with the direct one, and when does it
matter?**

## 2. The prediction

It is easy to explain a result afterwards. So here is what we expected before the first
measurement. Two tasks each work on their own data. There are three cases:

1. **Both fit into the cache together.** They do not disturb each other. Switching costs
   only the kernel's work.
2. **Each fits alone, but not both.** They throw each other out at every switch and have
   to reload everything. This should be the expensive case.
3. **Not even one fits.** The data is always loaded from memory anyway. There is nothing
   left to lose, so switching should be cheap again.

The surprising part is case 3: tasks with *more* data should suffer *less*.

## 3. The method

Two tasks run on the real APEX OS kernel. Each reads its own array from beginning to
end, again and again, 2,097,152 reads in total. The arrays have 2, 4, 8 or 16 KiB. The
data cache has 8 KiB, so all three cases occur.

The time slice varies from 0.1 to 10 ms. Every run is compared with one whose slice is
so long that the tasks are never interrupted. In that run they simply work one after
the other.

Three things make the comparison fair:

- The tasks execute exactly the same instructions in every run. Only the kernel's share
  differs. The script checks this.
- The lab counts from the first instruction of the experiment to the last.
- Nothing is random. The same run gives the same number of cycles every time and on every
  computer.

The design is the default one from chapter 4, except for the 8 KiB data cache: 32-byte
lines, 2 per set, LRU, and 20 extra cycles to reach memory.

## 4. Results

![Extra cycles by time slice, for four amounts of data](../figures/slice-cost.svg)

| Data per task | 0.1 ms | 0.2 ms | 0.5 ms | 1 ms | 2 ms | 5 ms | 10 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2 KiB | 9.11% | 4.46% | 1.76% | 0.87% | 0.44% | 0.17% | 0.08% |
| 4 KiB | 10.74% | 5.26% | 2.08% | 1.03% | 0.51% | 0.20% | 0.10% |
| **8 KiB** | **48.43%** | **23.78%** | **9.39%** | **4.67%** | **2.31%** | **0.91%** | **0.45%** |
| 16 KiB | 6.80% | 3.33% | 1.32% | 0.65% | 0.33% | 0.13% | 0.06% |

The prediction holds. With 8 KiB of data, a task fits into the cache alone but not
beside the other. At a slice of 0.1 ms, the same work takes almost half as long
again. With 16 KiB, twice as much data, the extra cost is only 7%.

One more thing is visible in every row: halving the slice doubles the cost. That is what
to expect if each switch has a fixed price and there are simply twice as many.

## 5. Where the cycles go

So what is the price of one switch? The lab can separate it. A run with perfect memory
shows the kernel's work alone. The rest is reloading.

![Cycles per switch, split into the kernel's work and reloading the caches](../figures/switch-cost.svg)

| Data per task | Kernel's work | Reloading | Total | Extra misses | Lines the task uses |
|---|---:|---:|---:|---:|---:|
| 2 KiB | 708 | 460 | 1,168 | 24 | 64 |
| 4 KiB | 708 | 670 | 1,378 | 35 | 128 |
| **8 KiB** | 708 | **5,525** | 6,234 | **289** | **256** |
| 16 KiB | 708 | 677 | 1,386 | 34 | 512 |

The kernel's work is always 708 cycles. It does not depend on what the tasks do.
Reloading can cost nearly **eight times as much**, and no line of the kernel's code gives
a hint of it.

**The answer to the question: in the worst case, 89% of the cost of a task switch is the
cache.**

## 6. Checking the explanation

A good explanation should predict numbers, not only directions.

**How many misses should a switch cause?** With 8 KiB of data, the task has 8192 / 32 =
256 lines. All of them have to be loaded again. The kernel itself also uses the cache:
with 2 KiB of data, where the tasks do not disturb each other, there are 24 extra misses
per switch. That suggests about 280. We measured 289.

**How long should they take?** 289 misses at 20 cycles are 5,780 cycles. We measured
5,524 for data, 256 fewer. That is one cycle per line of the task's data, and there is a
reason: at the end of each round of the loop, the pipeline loses one cycle to a jump.
When it is waiting for memory anyway, this cycle is hidden behind the wait. The lab counts
overlapping delays only once.

**Does a larger cache cure it?** If the explanation is right, a 16 KiB cache holds both
tasks, and the cost must disappear. With 4 KiB, not even one fits, and it must disappear
as well.

| Data cache | Extra cycles at 1 ms | Extra misses per switch | Case |
|---|---:|---:|---|
| 4 KiB | 0.65% | 34 | none fits |
| **8 KiB** | **4.67%** | **289** | **one fits** |
| 16 KiB | 1.03% | 35 | both fit |
| 32 KiB | 0.95% | 30 | both fit |

It does, in both directions.

**What if memory is slower?** Real processors often wait 100 cycles or more. Then the
worst case grows from 48% to 233% at 0.1 ms, and from 0.45% to 2.15% at 10 ms. The faster
processors become compared with memory, the more a switch costs.

## 7. What it means

**For APEX OS:** the default slice of 10 ms is a sensible choice. Even in the worst case, it
costs less than half a percent. One could go down to 5 ms and stay below one percent. At
1 ms, a system would feel no quicker to a person but could lose almost 5%.

**For programmers:** a program can become slower without a change to its code, only because
another one is running beside it. Whoever measures performance should know what else the
computer is doing.

**For designers of operating systems:** counting the instructions of a context switch is not
enough. Saving registers faster does little good if the real cost is in the cache. This is
why real systems try to keep a task on the same processor core, and why they avoid
unnecessary switches.

None of this is new to experts. The effect was studied decades ago. What this project adds
is a small system in which it can be seen completely, from the C code of the kernel to
the single cache line, and repeated by anyone with one command.

## 8. Limits

- The tasks only read, in order, over and over. That is a clear case, not a typical
  program. Real programs use their data unevenly, so the cost usually lies between the
  extremes.
- Two tasks, one processor, one level of cache. With a large second-level cache, the
  penalty for a miss would often be smaller.
- The model has no prefetching. Many real processors would recognise this simple pattern
  and load the lines in advance.
- The slice is measured in steps of the emulator, as explained in chapter 2. A design that
  needs more cycles does not receive more interrupts.
- The percentages belong to this design. The three cases and the reason behind them do not.

## 9. Repeat it

This needs only Rust and Python. It takes a few seconds:

```
python scripts/slice_experiment.py
```

It writes [results/time-slice.md](../../results/time-slice.md) and draws the charts. An
automatic test on GitHub repeats it on Linux and Windows after every change and fails if a
single number differs.

**Exercise.** What would happen with *three* tasks of 4 KiB each and the 8 KiB cache? Decide
which of the three cases applies. Then change `TASKS` in `guest/experiments/slice.c`, run
the script with `--build` (this needs LLVM), and look at the row for 4 KiB. The script
overwrites the published results, so undo your changes afterwards with
`git checkout -- .`

(The answer: case 2. Any one fits, all three do not. We measured 133 extra misses per
switch, and a task uses 128 lines.)

## 10. Interview questions

**What did you find out?**
That the visible cost of a task switch can be the smaller part. In my system, the kernel
needs 708 cycles per switch, but reloading the cache can take another 5,500. It happens
when each task fits into the cache alone but not together with the other.

**Why do tasks with more data suffer less?**
If the data does not fit into the cache at all, it is always loaded from memory. A switch
cannot make that worse.

**How do you know that it is really the cache?**
Three ways. The number of extra misses matches the size of the data. With perfect memory,
the extra cost disappears. And with a cache twice as large, it disappears too.

**What time slice would you choose?**
For this system, 5 to 10 ms. The loss stays below one percent even in the worst case, and
a person does not notice such delays.

**Did you expect the result?**
Yes, the three cases were written down before measuring. The size of the effect was a
surprise, and so was the small difference of 256 cycles, which turned out to be delays
hidden behind other delays.

**Would you see the same on a real computer?**
The effect, yes. The numbers, no. Real processors have several levels of cache,
prefetching, and many cores. To measure it there, one would use performance counters.
