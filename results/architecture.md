# Architecture experiments

Written by `python scripts/experiments.py`; do not edit. All numbers describe the modelled
design in [architecture-lab.md](../docs/architecture-lab.md), not a real chip. Settings not
mentioned have their default values. Measured from `main` to the end, starting with empty
caches.

## Lost cycles per instruction

| Program | Instructions | Result not ready | Wrong path | Instruction memory | Data memory | Multiply, divide | Total cycles |
|---|---:|---:|---:|---:|---:|---:|---:|
| sort | 758,646 | 0.007 | 0.217 | 0.000 | 0.092 | 0.013 | 1.329 |
| matrix | 891,715 | 0.127 | 0.137 | 0.000 | 0.678 | 0.284 | 2.226 |
| primes | 1,556,684 | 0.064 | 0.098 | 0.000 | 1.705 | 0.000 | 2.867 |
| fibonacci | 676,833 | 0.000 | 0.254 | 0.000 | 0.000 | 0.000 | 1.255 |
| divide | 342,253 | 0.000 | 0.172 | 0.000 | 0.000 | 0.455 | 1.627 |

## Forwarding

| Program | Cycles per instruction without | With | Cycles saved |
|---|---:|---:|---:|
| sort | 1.695 | 1.329 | 22% |
| matrix | 2.703 | 2.226 | 18% |
| primes | 3.360 | 2.867 | 15% |
| fibonacci | 1.577 | 1.255 | 20% |
| divide | 2.396 | 1.627 | 32% |

## Branches guessed correctly

| Program | Never taken | Always taken | Taken if backward | One bit | Two bits |
|---|---:|---:|---:|---:|---:|
| sort | 52.4% | 47.6% | 51.3% | 67.1% | 71.5% |
| matrix | 2.1% | 97.9% | 97.9% | 95.8% | 97.9% |
| primes | 25.7% | 74.3% | 95.7% | 94.4% | 97.2% |
| fibonacci | 61.8% | 38.2% | 50.0% | 38.2% | 50.0% |
| divide | 50.9% | 49.1% | 66.0% | 66.1% | 83.0% |

## Data cache size and miss rate

| Program | 512 B | 1 KiB | 2 KiB | 4 KiB | 8 KiB | 16 KiB | 32 KiB | 64 KiB | 128 KiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| sort | 4.63% | 3.83% | 3.12% | 2.45% | 1.96% | 1.03% | 0.47% | 0.44% | 0.44% |
| matrix | 52.03% | 51.86% | 51.65% | 12.73% | 3.38% | 0.83% | 0.37% | 0.37% | 0.37% |
| primes | 37.91% | 37.59% | 37.38% | 37.20% | 36.81% | 35.53% | 31.98% | 21.57% | 0.88% |

## Associativity, for two arrays 4096 bytes apart

| Lines per set | Misses | Miss rate | Cycles |
|---|---:|---:|---:|
| 1 (direct-mapped) | 10,784 | 66.9% | 260,799 |
| 2 | 64 | 0.4% | 51,517 |
| 4 | 64 | 0.4% | 51,517 |
| 128 (fully associative) | 64 | 0.4% | 51,517 |

## Line size and direction, for adding up a 64 x 64 matrix

| Walking along | 8 bytes | 16 bytes | 32 bytes | 64 bytes | 128 bytes |
|---|---:|---:|---:|---:|---:|
| rows | 50.0% | 25.0% | 12.5% | 6.3% | 3.2% |
| columns | 100.0% | 100.0% | 100.0% | 100.0% | 100.0% |

## Bytes between data cache and memory

| Program | Write-back | Write-through |
|---|---:|---:|
| sort | 198,624 | 275,396 |
| matrix | 1,059,360 | 813,444 |
| primes | 8,387,712 | 356,838 |
| fibonacci | 384 | 458,904 |
| divide | 0 | 0 |
