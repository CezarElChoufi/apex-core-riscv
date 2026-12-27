# APEX Core

A RISC-V computer built in software: a processor, the machine around it, a small
operating system, and a lab for measuring how they behave together.

**Status:** the processor, console, timer and interrupts work and are tested. The
operating system, the cache and pipeline lab, and the browser interface are not
built yet.

| Stage | State |
|---|---|
| 1. Processor: RV32IM, control registers, exceptions | Done |
| 2. Virtual computer: console, timer, interrupts | Done |
| 3. APEX OS: boot, tasks, shell | Next |
| 4. Architecture lab: cache and five-stage pipeline | Planned |
| 5. APEX Studio: browser interface | Planned |
| 6. Scheduling and cache experiment, final report | Planned |

## Try it

Install [Rust](https://rustup.rs) (1.88 or newer), then run this in the project folder:

```
cargo run --release -p apex-cli -- demo
```

It runs three instructions and shows how each one is fetched, decoded and
executed.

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

Three more scripts compare APEX with independent references. They were
developed on Linux and have not been run on Windows yet.

| Command | Compares APEX with | Needs |
|---|---|---|
| `python scripts/riscv_tests.py` | the official RISC-V unit tests | git, LLVM |
| `python scripts/compare_decoder.py` | LLVM's disassembler | LLVM |
| `python scripts/compare_qemu.py` | QEMU, after every instruction | QEMU |

## Documentation

- [Report, chapter 1: the processor](docs/report/01-processor.md)
- [Report, chapter 2: the virtual computer](docs/report/02-virtual-computer.md)
- [Supported instructions](docs/isa-support.md)
- [The board: memory map and devices](docs/platform.md)

## Layout

```
crates/apex-cpu        decoding, execution, control registers, exceptions
crates/apex-machine    RAM, devices, program loading, run control
crates/apex-cli        the apex command and its debugger
guest/                 programs that run inside the virtual computer
scripts/               comparison with independent references
docs/                  specifications and the project report
```
