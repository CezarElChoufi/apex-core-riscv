# APEX Core

A RISC-V computer built in software: a processor, the machine around it, a small
operating system, and a lab for measuring how they behave together.

![APEX OS running in the browser](docs/figures/studio-system.png)

**[Try it now in your browser](https://cezarelchoufi.github.io/apex-core-riscv/)**. The whole computer runs inside the
page, and nothing has to be installed. It also works without internet: download
[`studio/apex-studio.html`](studio/apex-studio.html) and open it with a double click.

**What a task switch really costs:** with an unlucky amount of data, 89% of the cost is
not in the kernel but in the cache. [Chapter 6](docs/report/06-experiment.md) shows why.

![Cycles per task switch: the kernel's work, and reloading the caches](docs/figures/switch-cost.svg)

| Stage | State |
|---|---|
| 1. Processor: RV32IM, control registers, exceptions | Done |
| 2. Virtual computer: console, timer, interrupts | Done |
| 3. APEX OS: boot, tasks, shell | Done |
| 4. Architecture lab: cache and five-stage pipeline | Done |
| 5. APEX Studio: browser interface | Done |
| 6. Scheduling and cache experiment, final report | Done |

## Use it from a terminal

Install [Rust](https://rustup.rs) (1.88 or newer), then start the operating system
from the project folder:

```
cargo run --release -p apex-cli -- os
```

Type `help` to see what it can do, and `shutdown` to leave.

The lab measures programs on a modelled five-stage pipeline with caches:

```
cargo run --release -p apex-cli -- lab matrix --from main
```

![Where five programs spend their cycles](docs/figures/cycles.svg)

To see how the processor runs three instructions, one step at a time:

```
cargo run --release -p apex-cli -- demo
```

Eleven programs are built in. To change them, or the kernel, also install Python 3 and
[LLVM](https://releases.llvm.org) (which includes the RISC-V compiler):

```
python scripts/guest_programs.py
```

That leaves the compiled programs in `build/guest`. Step through one, instruction by
instruction:

```
cargo run --release -p apex-cli -- debug build/guest/sum.elf
```

## Tests

```
cargo test
```

This includes booting the operating system. More scripts compare APEX with
independent references and test the kernel. GitHub runs all of them on Linux after
every change, and on Windows all except the comparisons with QEMU, LLVM's
disassembler and pycachesim.

| Command | Checks against | Needs |
|---|---|---|
| `python scripts/riscv_tests.py` | the official RISC-V unit tests | git, LLVM |
| `python scripts/compare_decoder.py` | LLVM's disassembler | LLVM |
| `python scripts/compare_qemu.py` | QEMU, after every instruction | QEMU |
| `python scripts/compare_cache.py` | another cache simulator | LLVM, `pip install pycachesim` |
| `python scripts/studio.py --test` | APEX Studio in a real browser | Node.js, Playwright |
| `python scripts/kernel.py` | what the shell should answer, also on QEMU | LLVM, QEMU if installed |

## Documentation

- **[The complete report as a PDF](docs/APEX-Core-Report.pdf)**, or chapter by chapter:
  [introduction](docs/report/00-introduction.md)
- [Report, chapter 1: the processor](docs/report/01-processor.md)
- [Report, chapter 2: the virtual computer](docs/report/02-virtual-computer.md)
- [Report, chapter 3: the operating system](docs/report/03-operating-system.md)
- [Report, chapter 4: the architecture lab](docs/report/04-architecture-lab.md)
- [Report, chapter 5: APEX Studio](docs/report/05-studio.md)
- [Report, chapter 6: the experiment](docs/report/06-experiment.md)
- [Report: conclusion and glossary](docs/report/07-conclusion.md)
- [Results of the architecture experiments](results/architecture.md)
- [Results of the time-slice experiment](results/time-slice.md)
- [Supported instructions](docs/isa-support.md)
- [The board: memory map and devices](docs/platform.md)
- [APEX OS: design and system calls](docs/os-design.md)
- [The architecture lab: rules of the model](docs/architecture-lab.md)

## Layout

```
crates/apex-cpu        decoding, execution, control registers, exceptions
crates/apex-machine    RAM, devices, program loading, run control
crates/apex-archlab    caches, branch prediction and the pipeline model
crates/apex-cli        the apex command and its debugger
crates/apex-web        the emulator as WebAssembly
studio/                APEX Studio, the browser interface
guest/kernel           APEX OS
guest/programs         small programs that run without an operating system
guest/lib              start-up code and console functions for both
scripts/               tests against independent references, and experiments
results/               measured results
docs/                  specifications and the project report
```

## License

[MIT](LICENSE). The fonts embedded in APEX Studio have their own license; see
[THIRD-PARTY.md](THIRD-PARTY.md).

## How it was made

The code, tests and report were written by an AI assistant, Claude, directed by Cezar El
Choufi. Because nobody should have to trust the author of a processor, the results are
compared with independent sources wherever possible. The
[introduction](docs/report/00-introduction.md) says more.
