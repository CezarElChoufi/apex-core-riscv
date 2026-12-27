# The architecture lab: rules of the model

`apex lab` runs a program on the functional processor and calculates how many
cycles it would take on a chosen design. This page states exactly what is
modelled, so that results can be interpreted and repeated.

## Pipeline

Five stages, in order, one instruction per stage: fetch (IF), decode (ID),
execute (EX), memory (MEM), write-back (WB). An instruction enters a stage as
soon as it is ready and the instruction in front has moved on.

| Situation | Rule |
|---|---|
| Registers | read in the last cycle of ID; written in the first half of WB and readable in the second half |
| With forwarding | a result is available to EX right after the producer's EX; a loaded value right after its MEM |
| Without forwarding | a reader stays in ID until the producer is in WB |
| Store | needs both its address and its value at the start of EX |
| Multiply, divide | occupy EX for 3 and 20 cycles by default |

| The next instruction is known | Cycles lost |
|---|---:|
| branch predicted not taken, correctly | 0 |
| JAL, or branch predicted taken, correctly (target calculated in ID) | 1 |
| branch predicted wrongly, JALR, MRET (known after EX) | 2 |
| exception or interrupt (taken after MEM) | 3 |

`cycles = instructions + exceptions + 4 + lost cycles`, exactly. When several
delays overlap, each lost cycle is given to one cause, starting with the latest
stage: data memory, multiply/divide, waiting for a result, instruction memory,
wrong path.

## Caches

Separate instruction and data caches. Size, line size and ways are powers of two.

| Topic | Rule |
|---|---|
| Hit | no extra cycles |
| Line loaded | 20 extra cycles by default |
| Replacement | LRU or FIFO, per set |
| Write-back | a store that misses loads the line; changed lines go to memory when evicted |
| Write-through | every store goes to memory; a store that misses does not load the line |
| Writing to memory | never stalls: an unlimited write buffer is assumed |
| Devices | never cached; each access costs the same as a miss |

`bytes moved` counts loaded lines, lines written back, and, for write-through, the
bytes of every store.

## Branch prediction

Applies to conditional branches only. One-bit and two-bit predictors have a table
indexed by the address of the branch; different branches can share an entry. Tables
start at "not taken" (for two bits: weakly).

## What is left out

- **Wrong-path fetches do not disturb the instruction cache.** The model follows
  the instructions that really executed.
- No competition between the two caches for memory, and no second-level cache.
- No branch target buffer or return address stack.
- Dependencies through control registers are ignored.
- The guest's clock still counts steps, not modelled cycles, so timer interrupts
  arrive at the same instruction in every design. That keeps comparisons fair, but
  a slower design does not receive more of them.
- Time spent asleep in WFI is not counted.
