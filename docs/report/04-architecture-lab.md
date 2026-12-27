# Chapter 4: The architecture lab

So far, every instruction in APEX has taken "one step". Real processors are not
like that. The same instruction can take 1 cycle or 40, depending on what came
before it and where its data is. This chapter builds a model of that, and uses
it to answer questions such as: what does forwarding gain? How large must a cache
be? Why does the direction of a loop matter?

**Contents**

1. [Two questions, two models](#1-two-questions-two-models)
2. [The pipeline](#2-the-pipeline)
3. [When a result is not ready](#3-when-a-result-is-not-ready)
4. [When the wrong instructions are fetched](#4-when-the-wrong-instructions-are-fetched)
5. [Guessing branches](#5-guessing-branches)
6. [Caches](#6-caches)
7. [Accounting for every cycle](#7-accounting-for-every-cycle)
8. [Results](#8-results)
9. [Design decisions](#9-design-decisions)
10. [How we know it works](#10-how-we-know-it-works)
11. [Problems found along the way](#11-problems-found-along-the-way)
12. [Limits](#12-limits)
13. [Try it yourself](#13-try-it-yourself)
14. [Interview questions](#14-interview-questions)

## 1. Two questions, two models

- *What* does an instruction do? The processor from chapter 1 answers that.
- *When* does it happen? That is the job of the lab.

The lab only watches. For each step, the processor hands over a record: the
instruction, the registers it changed, the memory it touched. The lab calculates
when each of these would happen in a chosen design. It has no way to influence
the program, so every design computes the same results. A test checks this by
running the operating system with and without the lab.

This has a price, too: **these are cycles of a model, not of a chip.** The rules
of the model are written down in [architecture-lab.md](../architecture-lab.md).

## 2. The pipeline

Doing laundry, you do not wait for the first load to be dry before you start
washing the second. A pipeline does the same with instructions:

| Stage | What happens |
|---|---|
| IF | fetch the instruction |
| ID | decode it and read registers |
| EX | calculate |
| MEM | access memory |
| WB | write the result to a register |

Each instruction needs five cycles, but one can *finish* in every cycle. This is
real output from `apex lab`:

```
cycle                               1   2   3   4   5   6   7
80000588  addi x5, x0, 100          IF  ID  EX  MEM WB
8000058c  addi x10, x0, 0               IF  ID  EX  MEM WB
80000590  add x10, x10, x5                  IF  ID  EX  MEM WB
```

The measure of success is **CPI**, cycles per instruction. A perfect five-stage
pipeline reaches 1. Everything in this chapter is about why it does not.

## 3. When a result is not ready

Look at the third instruction above. It needs `x10` and `x5` in cycle 5, but the
second instruction writes `x10` to the register file only in cycle 6. Why does
this work?

Because of **forwarding**. The result exists at the end of EX. Extra wires carry
it straight to the next instruction, without the detour through the registers.

One case remains. A loaded value exists only after MEM, one stage later. If the
very next instruction needs it, nothing can help, and it has to wait. This is the
**load-use hazard**. Here is the inner loop of `collide`, which adds two arrays:

```
cycle                               1   2   3   4   5   6   7   8   9   10
800005d4  lw x16, 0(x15)            IF  ID  EX  MEM WB
800005d8  add x17, x15, x12             IF  ID  EX  MEM WB
800005dc  lw x17, 0(x17)                    IF  ID  EX  MEM WB
800005e0  add x16, x17, x16                     IF  ID  ..  EX  MEM WB
800005e4  sw x16, 0(x15)                            IF  ..  ID  EX  MEM WB
```

The dots show the `add` waiting one cycle for `x17`. Everything behind it waits
too. Now the same five instructions without forwarding:

```
cycle                               1   2   3   4   5   6   7   8   9   10  11  12  13  14  15
800005d4  lw x16, 0(x15)            IF  ID  EX  MEM WB
800005d8  add x17, x15, x12             IF  ID  EX  MEM WB
800005dc  lw x17, 0(x17)                    IF  ID  ..  ..  EX  MEM WB
800005e0  add x16, x17, x16                     IF  ..  ..  ID  ..  ..  EX  MEM WB
800005e4  sw x16, 0(x15)                                    IF  ..  ..  ID  ..  ..  EX  MEM WB
```

Fifteen cycles instead of ten.

## 4. When the wrong instructions are fetched

At the end of a loop there is a branch: jump back, or continue? The answer is
known after EX, but the pipeline has to fetch something in the next cycle. It
guesses. If the guess is wrong, the two instructions fetched in the meantime are
thrown away:

```
80000598  bne x5, x0, 0x80000590    IF  ID  EX  MEM WB
80000590  add x10, x10, x5                      IF  ID  EX  MEM WB
```

The gap between the two rows is the **branch penalty**, two cycles. Exceptions and
interrupts are recognised even later and cost three.

## 5. Guessing branches

The lab offers five ways to guess:

- **Never taken** and **always taken**: no thinking at all.
- **Taken if backward**: a jump backwards is probably a loop, and loops repeat.
- **One bit** per branch: assume it does what it did last time.
- **Two bits** per branch: a counter from 0 to 3. Below 2 means "not taken".

Why two bits? Take a loop that runs ten times and is itself repeated. At its end,
the branch surprises the predictor once. A one-bit predictor immediately changes
its mind and is therefore wrong *again* when the loop starts anew. The two-bit
counter only becomes less certain. It takes two surprises in a row to change its
opinion. A test confirms it: over five repetitions, one bit is wrong 10 times and
two bits only 6 times.

## 6. Caches

Memory is much slower than the processor. In our default design, reaching it costs
20 extra cycles. A **cache** is a small, fast memory that keeps recently used data,
in the hope that it is needed again (*temporal locality*) or that its neighbours
are (*spatial locality*).

Data moves in **lines** of, say, 32 bytes. An address is split into three parts:

```
 tag (21 bits)          | index (6 bits) | offset (5 bits)
 which line is it?      | which set?     | which byte in the line?
```

The numbers fit the default cache: 4096 bytes, 32-byte lines, 2 lines per set, and
so 64 sets. The index selects a set. If one of its lines is valid and has the right
tag, it is a **hit**.

```rust
if let Some(line) = set.iter_mut().find(|l| l.valid && l.tag == tag) {
```

Otherwise it is a **miss**. The line is loaded, and if the set is full, another
has to leave:

- **LRU** throws out the line that was not used for the longest time.
- **FIFO** throws out the one that came first, even if it is in constant use.

Stores raise a further question: when does memory learn about them?

- **Write-back** changes only the cache and marks the line as *dirty*. Memory is
  updated when the line leaves.
- **Write-through** sends every store to memory at once.

## 7. Accounting for every cycle

A single number such as "2.2 cycles per instruction" does not explain anything. So
the lab gives every lost cycle a cause, and the sum has to be exact:

```
cycles = instructions + exceptions + 4 + lost cycles
```

The 4 is for filling the pipeline at the start. If the model ever lost or invented
a cycle, this equation would fail. It is checked for all 91 measurements below.

## 8. Results

Each program is measured from `main` to its end, starting with empty caches. All
numbers are in [results/architecture.md](../../results/architecture.md), and one
command repeats them.

### Where the time goes

![Stacked bars: cycles per instruction for five programs, split by cause](../figures/cycles.svg)

| Program | Result not ready | Wrong path | Data memory | Multiply, divide | Total |
|---|---:|---:|---:|---:|---:|
| sort | 0.007 | 0.217 | 0.092 | 0.013 | 1.329 |
| matrix | 0.127 | 0.137 | 0.678 | 0.284 | 2.226 |
| primes | 0.064 | 0.098 | 1.705 | 0.000 | 2.867 |
| fibonacci | 0.000 | 0.254 | 0.000 | 0.000 | 1.255 |
| divide | 0.000 | 0.172 | 0.000 | 0.455 | 1.627 |

Every program has a different problem. `sort` suffers from branches that are hard to
guess, because they depend on random data. `primes` walks through 100,000 bytes and
waits for memory most of the time. `divide` divides. There is no single
improvement that helps them all, which is why processor design is about
compromises.

### Forwarding

| Program | CPI without | CPI with | Cycles saved |
|---|---:|---:|---:|
| sort | 1.695 | 1.329 | 22% |
| matrix | 2.703 | 2.226 | 18% |
| primes | 3.360 | 2.867 | 15% |
| fibonacci | 1.577 | 1.255 | 20% |
| divide | 2.396 | 1.627 | 32% |

A few extra wires save between 15% and 32% of all cycles.

### Branch prediction

| Program | Never taken | Always taken | Backward | One bit | Two bits |
|---|---:|---:|---:|---:|---:|
| sort | 52.4% | 47.6% | 51.3% | 67.1% | 71.5% |
| matrix | 2.1% | 97.9% | 97.9% | 95.8% | 97.9% |
| primes | 25.7% | 74.3% | 95.7% | 94.4% | 97.2% |
| fibonacci | 61.8% | 38.2% | 50.0% | 38.2% | 50.0% |
| divide | 50.9% | 49.1% | 66.0% | 66.1% | 83.0% |

Two bits are never worse than one here. But look at `fibonacci`: the one-bit
predictor is right only 38.2% of the time, worse than not predicting at all. Its
main branch asks "is this the end of the recursion?", and the answers follow the
Fibonacci pattern itself. They change more often than they stay the same, so
"same as last time" is a bad guess. The 61.8% is no coincidence either: it is
the golden ratio.

### How large must the data cache be?

![Lines: miss rate by cache size for three programs](../figures/cache-size.svg)

The curves do not fall smoothly. They have cliffs. `matrix` drops from 52% to 13%
between 2 and 4 KiB, when the lines needed for one column fit at last and can be
used again for the next column. `primes` works on 100,000 bytes in long strides,
and only a cache of 128 KiB holds them all. Up to 32 KiB, a larger cache is almost
wasted on it.

**The lesson: a cache helps when the data in use fits, and hardly at all before.**

### Two arrays in the wrong places

`collide` adds two arrays of 1 KiB each. Both would fit into the 4 KiB cache
twice over. But their elements lie exactly 4096 bytes apart, so `a[i]` and `b[i]`
have the same index.

| Lines per set | Misses | Miss rate | Cycles |
|---|---:|---:|---:|
| 1 (direct-mapped) | 10,784 | 66.9% | 260,799 |
| 2 | 64 | 0.4% | 51,517 |
| 4 | 64 | 0.4% | 51,517 |
| 128 (fully associative) | 64 | 0.4% | 51,517 |

With one line per set, the arrays keep throwing each other out. These are
**conflict misses**. With two, they live side by side, and the program runs five
times as fast. More than two bring nothing. The remaining 64 misses are
unavoidable: 2 KiB in lines of 32 bytes are 64 lines, and each has to be loaded
once.

### Rows or columns?

![Lines: miss rate by line size, walking along rows and columns](../figures/line-size.svg)

`rows` and `columns` add up the same 64 × 64 matrix. Only the order of the two
loops differs.

| Walking along | 8 bytes | 16 bytes | 32 bytes | 64 bytes | 128 bytes |
|---|---:|---:|---:|---:|---:|
| rows | 50.0% | 25.0% | 12.5% | 6.3% | 3.2% |
| columns | 100.0% | 100.0% | 100.0% | 100.0% | 100.0% |

Along the rows, a 32-byte line holds the next 8 numbers, so one access in eight
misses: 12.5%, exactly as measured. Down the columns, the next number is 256 bytes
away. By the time the walk returns to a line, it has been thrown out. *Every*
access misses, whatever the line size.

**The lesson for programmers: the order of two loops can matter more than
anything else in them.**

### Write-back or write-through?

Textbooks say that write-back reduces traffic to memory. Usually it does. Not
always:

| Program | Write-back, bytes | Write-through, bytes |
|---|---:|---:|
| sort | 198,624 | 275,396 |
| matrix | 1,059,360 | 813,444 |
| primes | 8,387,712 | 356,838 |
| fibonacci | 384 | 458,904 |

For `fibonacci`, which writes to the same few stack positions again and again,
write-back moves 1,200 times less. For `primes` it is the other way round, by a
factor of 23. The sieve marks single bytes, far apart. With write-back, each of
these stores first loads 32 bytes and later writes 32 bytes back, to change
*one*. Write-through sends just that byte.

It also shows in time: 4.46 million cycles against 2.01 million. This second
number needs caution, however. The model assumes that writing to memory never
holds up the processor. With a real, limited write buffer, the advantage would be
smaller. The traffic numbers do not depend on that assumption.

## 9. Design decisions

| Decision | Why | Alternative |
|---|---|---|
| Timing is calculated from the executed steps | Instructions are implemented once, and results cannot be wrong | A pipeline that executes by itself can model wrong paths, but needs a second processor |
| Entry times are calculated, not simulated cycle by cycle | Fast: about 26 million instructions per second | A clock-by-clock simulation is easier to understand; we use one as a check |
| Every lost cycle has one cause | Numbers explain themselves | Counting overlapping delays twice gives sums that do not fit |
| Two extremes and three predictors in between | Each step shows one idea | Modern predictors are far better, and far more complex |
| No second-level cache | One level shows every effect in this chapter | Real processors have two or three |
| Guest time stays independent of the design | Timer interrupts hit the same instruction, so comparisons are fair | More realistic, but then two runs would no longer execute the same instructions |

## 10. How we know it works

A timing model is hard to test because no one knows the right answer. We used
four approaches.

**Hand calculation.** The textbook cases, such as a load followed directly by its
use, are tests with the expected cycle count.

**A second pipeline.** For the tests, we wrote another model that works in a
completely different way: it simulates every clock cycle and tracks which
instruction is in which stage. Both must agree on the cycle in which each of
400,000 random instructions enters each stage, with and without forwarding. They
do.

**A second and a third cache.** The cache is compared with a second version
written with queues, over 124 combinations of shape and policy. It is also
compared with *pycachesim*, a cache simulator by other authors: 5 guest programs, 24
designs, 5,438,520 accesses, no differences.

**Accounting.** The sum of all causes must equal the total, and a cause that does not
occur in a program must never be blamed.

**Planted bugs.** We put 20 bugs into the models, and the tests caught 18. The two
others showed that nobody checked the cost of computed jumps and of correctly
predicted branches in a complete program. New tests now do, and they catch both. Of two
more bugs planted afterwards, one also slipped through and led to a further test.

In total there are 29 new tests. All earlier tests still pass: 91 in Rust, the 64
official RISC-V tests, the comparisons with QEMU and LLVM, and 15 kernel tests on each of
two emulators.

## 11. Problems found along the way

**Another program's idea of LRU.** At first, the comparison with pycachesim showed
three differences in 120 combinations, each of one or two misses among about
58,000 accesses. It would have been easy to ignore them. We looked for the first access
where the two disagreed and found that pycachesim had thrown out a line used more
recently than another. The reason is in its source code: a store that hits does not
count as a use. A third implementation, straight from the definition, gave our numbers.
The comparison now works around this, and the difference is gone.

**Measuring the wrong thing.** The first result for `columns` was a miss rate of 71%,
although theory says 100%. The model was right. We were also measuring the
start-up code, which clears the memory in a friendly order. Now the measurement
begins at the function in question.

**Expecting too much of a textbook sentence.** We expected write-back to reduce
traffic for every program. `primes` proved otherwise, and explaining why taught
more than a confirmation would have.

## 12. Limits

- It is a model of one simple design, not of a real chip. Modern processors execute
  several instructions at once and out of order.
- Instructions fetched on a wrong path do not disturb the instruction cache.
- Writing to memory never causes a wait.
- The two caches do not compete for memory, and there is no second level.
- The programs are small. Conclusions about large software cannot be drawn from
  them.

## 13. Try it yourself

Build the programs once (needs Python and LLVM):

```
python scripts/guest_programs.py
```

Measure one:

```
cargo run --release -p apex-cli -- lab build/guest/matrix.elf --from main
```

Draw the pipeline, and then again with `--no-forwarding` at the end:

```
cargo run --release -p apex-cli -- lab build/guest/sum.elf --from main --icache none --timeline 12
```

Even the operating system can be measured, and this needs no compiler. Put the
commands `primes 20000` and `shutdown` in a file named `session.txt`, one per line:

```
cargo run --release -p apex-cli -- lab os --input session.txt
```

Repeat all experiments of this chapter:

```
python scripts/experiments.py
```

**Exercise.** Before running it, predict what happens to `collide` with a
direct-mapped cache of 8 KiB: `--dcache 8k:32:1`. Hint: what is the index of an
address 4096 bytes further on?

## 14. Interview questions

**What are the three kinds of pipeline hazards?**
Data hazards: a result is not ready yet. Control hazards: the next instruction is not
known yet. Structural hazards: two instructions need the same part of the
processor. In my model, a division that occupies EX is of the third kind.

**What is forwarding, and what can it not solve?**
It passes a result directly from one stage to another without waiting for the
register file. It cannot help an instruction that needs a loaded value
immediately, because the value does not exist yet. One cycle is lost.

**Why does a two-bit predictor beat a one-bit predictor?**
At the end of a loop, a one-bit predictor changes its mind and is wrong again at the
next start. A two-bit counter needs two surprises in a row. In my measurements it was
never worse.

**How does a cache find an address?**
The low bits select the byte in the line, the middle bits select the set, and the
rest is the tag. The tags of all lines in the set are compared at the same time.

**What are the three kinds of cache misses?**
Compulsory: the first use of a line. Capacity: the data does not fit. Conflict: it
would fit, but too many lines share a set. My `collide` program shows conflict
misses. With two ways instead of one, misses fall from 10,784 to 64, and those 64 are
compulsory.

**A program is slow. How would you find out why?**
By asking where the cycles go. My lab assigns each lost cycle to a cause. If it is
memory, I look at the access pattern; if branches, at how predictable they are. On real
hardware, performance counters give similar information.

**Is write-back always better than write-through?**
No. For a program that sets single bytes far apart, write-back moved 23 times more
data in my model, because it loads and later stores a whole line for each byte. For
repeated writes to the same place, it moved 1,200 times less.

**How can you trust a timing model?**
I compared it with hand calculations, with a second model written in a different way,
and, for the cache, with another author's simulator. When that one differed by two
misses in about 58,000 accesses, I followed it up and found the cause.

**Do your cycle counts match real hardware?**
No, and they are not meant to. They describe a design with stated rules. They are good
for comparing design choices, not for predicting the speed of a product.
