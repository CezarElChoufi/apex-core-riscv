# APEX Core

A RISC-V computer built in software: a processor, the machine around it, a small
operating system, and a lab for measuring how they behave together.

**Status:** the processor, the machine around it, the operating system, and the
cache and pipeline lab work and are tested. The browser interface is not built
yet.

| Stage | State |
|---|---|
| 1. Processor: RV32IM, control registers, exceptions | Done |
| 2. Virtual computer: console, timer, interrupts | Done |
| 3. APEX OS: boot, tasks, shell | Done |
| 4. Architecture lab: cache and five-stage pipeline | Done |
| 5. APEX Studio: browser interface | Next |
| 6. Scheduling and cache experiment, final report | Planned |

## Try it

Install [Rust](https://rustup.rs) (1.88 or newer), then start the operating system
from the project folder:

```
cargo run --release -p apex-cli -- os
```

Type `help` to see what it can do, and `shutdown` to leave.

![Where five programs spend their cycles](docs/figures/cycles.svg)

The lab measures programs on a modelled five-stage pipeline with caches. This needs
the C programs, see below:

```
cargo run --release -p apex-cli -- lab build/guest/matrix.elf --from main
```

To see how the processor runs three instructions, one step at a time:

```
cargo run --release -p apex-cli -- demo
```

To run the C programs in `guest/programs`, also install Python 3 and
[LLVM](https://releases.llvm.org) (which includes the RISC-V compiler):

```
python scripts/guest_programs.py
```

That leaves the compiled programs in `build/guest`. Type to one of them:

```
cargo run --release -p apex-cli -- console build/guest/echo.elf
```

Or step through one, instruction by instruction:

```
cargo run --release -p apex-cli -- debug build/guest/sum.elf
```

## Tests

```
cargo test
```

This includes booting the operating system. More scripts compare APEX with
independent references and test the kernel. They were developed on Linux and have
not been run on Windows yet.

| Command | Checks against | Needs |
|---|---|---|
| `python scripts/riscv_tests.py` | the official RISC-V unit tests | git, LLVM |
| `python scripts/compare_decoder.py` | LLVM's disassembler | LLVM |
| `python scripts/compare_qemu.py` | QEMU, after every instruction | QEMU |
| `python scripts/compare_cache.py` | another cache simulator | LLVM, `pip install pycachesim` |
| `python scripts/kernel.py` | what the shell should answer, also on QEMU | LLVM, QEMU if installed |

## Documentation

- [Report, chapter 1: the processor](docs/report/01-processor.md)
- [Report, chapter 2: the virtual computer](docs/report/02-virtual-computer.md)
- [Report, chapter 3: the operating system](docs/report/03-operating-system.md)
- [Report, chapter 4: the architecture lab](docs/report/04-architecture-lab.md)
- [Results of the architecture experiments](results/architecture.md)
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
guest/kernel           APEX OS
guest/programs         small programs that run without an operating system
guest/lib              start-up code and console functions for both
scripts/               tests against independent references, and experiments
results/               measured results
docs/                  specifications and the project report
```
