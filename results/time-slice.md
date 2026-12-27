# The time slice and the cache

Written by `python scripts/slice_experiment.py`; do not edit. Two tasks read their own data
again and again under the APEX OS kernel. Unless stated otherwise, the data cache has 8 KiB
and memory costs 20 extra cycles. All numbers describe the modelled design.

## Extra cycles compared with never switching

| Data per task | 0.1 ms | 0.2 ms | 0.5 ms | 1 ms | 2 ms | 5 ms | 10 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2 KiB | 9.11% | 4.46% | 1.76% | 0.87% | 0.44% | 0.17% | 0.08% |
| 4 KiB | 10.74% | 5.26% | 2.08% | 1.03% | 0.51% | 0.20% | 0.10% |
| 8 KiB | 48.43% | 23.78% | 9.39% | 4.67% | 2.31% | 0.91% | 0.45% |
| 16 KiB | 6.80% | 3.33% | 1.32% | 0.65% | 0.33% | 0.13% | 0.06% |

## What one switch costs, in cycles, at a slice of 1 ms

| Data per task | Kernel's work | Loading instructions | Loading data | Total | Extra data misses | Lines the task uses |
|---|---:|---:|---:|---:|---:|---:|
| 2 KiB | 708 | 1 | 459 | 1,168 | 24 | 64 |
| 4 KiB | 708 | 1 | 669 | 1,378 | 35 | 128 |
| 8 KiB | 708 | 1 | 5,524 | 6,234 | 289 | 256 |
| 16 KiB | 708 | 1 | 676 | 1,386 | 34 | 512 |

## Other cache sizes, with 8 KiB of data per task and a slice of 1 ms

| Data cache | Extra cycles | Extra data misses per switch | Miss rate without switching |
|---|---:|---:|---:|
| 4 KiB | 0.65% | 34 | 12.5% |
| 8 KiB | 4.67% | 289 | 0.0% |
| 16 KiB | 1.03% | 35 | 0.0% |
| 32 KiB | 0.95% | 30 | 0.0% |

## Slower memory: 100 extra cycles, with 8 KiB of data per task

| Memory delay | 0.1 ms | 0.2 ms | 0.5 ms | 1 ms | 2 ms | 5 ms | 10 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 20 cycles | 48.43% | 23.78% | 9.39% | 4.67% | 2.31% | 0.91% | 0.45% |
| 100 cycles | 233.03% | 114.46% | 45.21% | 22.49% | 11.14% | 4.36% | 2.15% |
