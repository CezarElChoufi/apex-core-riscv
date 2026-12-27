"""Run random programs on APEX and QEMU and compare them instruction by instruction.

Each program is a few thousand random but well-formed instructions: arithmetic,
loads and stores, jumps, deliberate faults, and software interrupts. Both
emulators report the program counter and all registers before every
instruction, and the two histories must be identical.

Needs: cargo, qemu-system-riscv32.
"""

import argparse
import random
import re
import subprocess
import sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor

from common import BUILD, WORKERS, build_apex, tool

BASE = 0x8000_0000
DATA = BASE + 0x10_0000  # scratch memory for loads and stores
EXIT_DEVICE = 0x0010_0000
UNMAPPED = 0x9000_0000  # above RAM on both boards
ADDR, LINK = 31, 30  # registers reserved for addresses

# Start from QEMU's generic 32-bit processor and remove what APEX does not have.
REMOVED = ["c", "a", "f", "d", "h", "s", "u", "zawrs", "zfa"]
QEMU_CPU = ",".join(["rv32"] + [f"{name}=false" for name in REMOVED])
INTERESTING = [0, 1, 2, 31, 32, 0x7FF, 0x800, 0x7FFF_FFFF, 0x8000_0000, 0x8000_0001,
               0xFFFF_FFFE, 0xFFFF_FFFF, 0x5555_5555, 0xAAAA_AAAA, 0x0000_FFFF, 0xFFFF_0000]


# Encoders, written from the instruction format tables in the specification
# and independent of the Rust decoder.

def r_type(f7, rs2, rs1, f3, rd, op):
    return f7 << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op


def i_type(imm, rs1, f3, rd, op):
    return (imm & 0xFFF) << 20 | rs1 << 15 | f3 << 12 | rd << 7 | op


def s_type(imm, rs2, rs1, f3):
    return (imm >> 5 & 0x7F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12 | (imm & 0x1F) << 7 | 0x23


def b_type(imm, rs2, rs1, f3):
    return ((imm >> 12 & 1) << 31 | (imm >> 5 & 0x3F) << 25 | rs2 << 20 | rs1 << 15 | f3 << 12
            | (imm >> 1 & 0xF) << 8 | (imm >> 11 & 1) << 7 | 0x63)


def j_type(imm, rd):
    return ((imm >> 20 & 1) << 31 | (imm >> 1 & 0x3FF) << 21 | (imm >> 11 & 1) << 20
            | (imm >> 12 & 0xFF) << 12 | rd << 7 | 0x6F)


def csrrw(rd, csr, rs1):
    return i_type(csr, rs1, 1, rd, 0x73)


def csrrs(rd, csr, rs1):
    return i_type(csr, rs1, 2, rd, 0x73)


def load_constant(rd, value):
    """Always two instructions: LUI then ADDI."""
    upper = (value + 0x800) & 0xFFFF_F000
    return [upper | rd << 7 | 0x37, i_type(value - upper, rd, 0, rd, 0x13)]


MSCRATCH, MTVEC, MEPC, MCAUSE, MTVAL = 0x340, 0x305, 0x341, 0x342, 0x343
MSTATUS, MIE = 0x300, 0x304
MSIP_PAGE = 0x0200_0000  # storing 1 here raises a software interrupt
VECTORS = BASE + 4  # where the trap handler begins


def trap_handler():
    """Record why we trapped in x27..x29 and return. In two parts, the second
    of which runs only for interrupts.

    In vectored mode exceptions enter at entry 0 and software interrupts at
    entry 3. In direct mode everything enters at entry 0.
    """
    record = [csrrs(27, MCAUSE, 0), csrrs(28, MEPC, 0), csrrs(29, MTVAL, 0)]
    # An exception: skip the instruction that caused it.
    exception = record + [b_type(4 * 4, 0, 27, 4),  # negative cause: an interrupt after all
                          i_type(4, 28, 0, 28, 0x13), csrrw(0, MEPC, 28), 0x3020_0073]
    # An interrupt: switch it off at its source and carry on where we were.
    interrupt = [csrrs(27, MCAUSE, 0), csrrs(29, MEPC, 0),
                 MSIP_PAGE | 28 << 7 | 0x37, s_type(0, 0, 28, 2), 0x3020_0073]
    table = [j_type(4 * 4, 0), 0, 0, j_type(4 * (1 + len(exception)), 0)]
    return table + exception, interrupt


def random_block(rng):
    """A short run of instructions that is only ever entered at its start.

    Returns words, or a function of the byte offset to the target block.
    """
    any_reg = lambda: rng.randrange(32)
    dest = lambda: rng.randrange(ADDR - 1)  # never the reserved registers
    f3 = rng.randrange(8)
    kind = rng.random()
    if kind < 0.24:  # register arithmetic
        f7 = rng.choice([0, 0x20]) if f3 in (0, 5) else 0
        return [r_type(f7, any_reg(), any_reg(), f3, dest(), 0x33)]
    if kind < 0.40:  # multiply and divide
        return [r_type(1, any_reg(), any_reg(), f3, dest(), 0x33)]
    if kind < 0.58:  # arithmetic with a constant
        imm = rng.getrandbits(12)
        if f3 == 1:
            imm &= 0x1F
        elif f3 == 5:
            imm = imm & 0x1F | rng.choice([0, 0x400])
        return [i_type(imm, any_reg(), f3, dest(), 0x13)]
    if kind < 0.62:  # LUI and AUIPC
        return [rng.getrandbits(20) << 12 | dest() << 7 | rng.choice([0x37, 0x17])]
    if kind < 0.70:  # keep corner-case values in circulation
        return load_constant(dest(), rng.choice(INTERESTING))
    if kind < 0.84:  # load or store, aligned, within the scratch area
        size = rng.randrange(3)
        offset = rng.randrange(-2048, 2048) >> size << size
        if rng.random() < 0.5:
            return [s_type(offset, any_reg(), ADDR, size)]
        unsigned = 4 if size < 2 and rng.random() < 0.5 else 0
        return [i_type(offset, ADDR, size | unsigned, dest(), 0x03)]
    if kind < 0.91:  # conditional branch
        branch, a, b = rng.choice([0, 1, 4, 5, 6, 7]), any_reg(), any_reg()
        return lambda offset: [b_type(offset, a, b, branch)]
    if kind < 0.94:  # jumps
        rd = dest()
        if rng.random() < 0.5:
            return lambda offset: [j_type(offset, rd)]
        # AUIPC then JALR. Sometimes set bit 0, which JALR must ignore.
        bit = rng.randrange(2)
        return lambda offset: [LINK << 7 | 0x17, i_type(offset | bit, LINK, 0, rd, 0x67)]
    if kind < 0.95:  # request a software interrupt, or allow or forbid interrupts
        if rng.random() < 0.6:
            return [MSIP_PAGE | LINK << 7 | 0x37, i_type(1, 0, 0, 29, 0x13), s_type(0, 29, LINK, 2)]
        register, set_or_clear = rng.choice([MSTATUS, MIE]), rng.choice([6, 6, 7])
        return [i_type(register, 8, set_or_clear, dest(), 0x73)]
    if kind < 0.97:  # control registers
        return [i_type(MSCRATCH, any_reg(), rng.choice([1, 2, 3, 5, 6, 7]), dest(), 0x73)]
    fault = rng.randrange(6)  # deliberate exceptions
    if fault == 0:
        return [0x0000_0073]  # ECALL
    if fault == 1:
        return [0x0010_0073]  # EBREAK
    if fault == 2:
        # Among them SLLI by 32, which exists only on 64-bit processors.
        return [rng.choice([0x0000_0000, 0xFFFF_FFFF, 0x0000_707F, 0x4000_1033, 0x0200_1013])]
    if fault == 3:  # access to an address where nothing exists
        access = i_type(0, LINK, rng.choice([0, 1, 2, 4, 5]), dest(), 0x03)
        if rng.random() < 0.5:
            access = s_type(0, any_reg(), LINK, rng.randrange(3))
        return load_constant(LINK, UNMAPPED) + [access]
    if fault == 4:  # jump to an address that is not a multiple of four
        return [j_type(6, dest())]
    return [csrrw(dest(), 0xF14, any_reg())]  # write to read-only mhartid


def random_program(seed, blocks):
    """Returns the program and the address where comparison should begin."""
    rng = random.Random(seed)
    handler = sum(trap_handler(), [])
    code = [j_type(4 * (len(handler) + 1), 0)] + handler
    vectored = rng.randrange(2)
    code += load_constant(1, VECTORS | vectored) + [csrrw(0, MTVEC, 1), csrrw(0, MSCRATCH, 0)]
    # QEMU starts with "previous privilege" at 0, although a processor with only
    # machine mode can hold only 3 there. Give both the legal value.
    code += load_constant(1, 0x1800) + [csrrw(0, MSTATUS, 1)]
    for reg in range(1, 32):
        value = rng.choice(INTERESTING) if rng.random() < 0.5 else rng.getrandbits(32)
        code += load_constant(reg, DATA if reg == ADDR else value)
    start = BASE + 4 * len(code)

    body = [random_block(rng) for _ in range(blocks)]
    sizes = [len(b(0)) if callable(b) else len(b) for b in body]
    offsets = [0]
    for size in sizes:
        offsets.append(offsets[-1] + 4 * size)
    for i, block in enumerate(body):
        if callable(block):  # jump forward over a few blocks
            target = min(i + rng.randrange(1, 9), blocks)
            block = block(offsets[target] - offsets[i])
        code += block

    # QEMU keeps running briefly after the exit request, so end in a loop.
    code += load_constant(1, EXIT_DEVICE) + load_constant(2, 0x5555) + [s_type(0, 2, 1, 2)]
    code.append(j_type(0, 0))
    return b"".join(w.to_bytes(4, "little") for w in code), start


def qemu_history(program, log, start, end):
    """States from address `start` until the final loop at address `end`."""
    command = [tool("qemu-system-riscv32"), "-M", "virt", "-cpu", QEMU_CPU, "-m", "16M",
               "-display", "none", "-serial", "none", "-monitor", "none", "-bios", str(program),
               "-accel", "tcg,one-insn-per-tb=on", "-d", "cpu,nochain", "-D", str(log)]
    subprocess.run(command, check=True, timeout=60)
    history, started = [], False
    pattern = re.compile(r"^ pc +([0-9a-f]+)$|x\d+/\S+ +([0-9a-f]{8})", re.M)
    state = []
    for pc, reg in pattern.findall(log.read_text()):
        if pc:
            state = [pc[-8:]]
        else:
            state.append(reg)
        if len(state) == 33:
            if int(state[0], 16) == end:
                break
            started = started or int(state[0], 16) == start
            line = " ".join([state[0]] + state[2:])  # leave out x0
            # QEMU logs an instruction when it is about to run it. If a device
            # interrupts QEMU itself at that moment, it logs the same one again.
            # These programs never loop, so a repeat is never a real step.
            if started and history[-1:] != [line]:
                history.append(line)
    return history


def apex_history(apex, program, log, start):
    subprocess.run([apex, "run", str(program), "--state-log", str(log)],
                   check=True, capture_output=True, timeout=60)
    lines = log.read_text().splitlines()
    first = next(i for i, line in enumerate(lines) if int(line[:8], 16) == start)
    return lines[first:]


def compare(job):
    seed, blocks, apex = job
    work = BUILD / "compare-qemu"
    program, qemu_log, apex_log = (work / f"{seed}.{x}" for x in ("bin", "qemu", "apex"))
    data, start = random_program(seed, blocks)
    program.write_bytes(data)
    theirs = qemu_history(program, qemu_log, start, end=BASE + len(data) - 4)
    ours = apex_history(apex, program, apex_log, start)
    interrupt_code = VECTORS + 4 * len(trap_handler()[0])
    traps = Counter(int(line[:8], 16) for line in ours)
    interrupts = traps[interrupt_code]
    exceptions = traps[VECTORS] + traps[VECTORS + 12] - interrupts
    for i, (a, b) in enumerate(zip(theirs, ours)):
        if a != b:
            return seed, i, exceptions, interrupts, describe(data, theirs, ours, i)
    if len(theirs) != len(ours):
        return seed, 0, exceptions, interrupts, f"QEMU ran {len(theirs)} instructions, APEX {len(ours)}"
    for path in (program, qemu_log, apex_log):  # keep files only for failures
        path.unlink()
    return seed, len(ours), exceptions, interrupts, None


def describe(data, theirs, ours, i):
    qemu, apex = theirs[i].split(), ours[i].split()
    names = ["pc"] + [f"x{n}" for n in range(1, 32)]
    changes = [f"{n}: QEMU {q}, APEX {a}" for n, q, a in zip(names, qemu, apex) if q != a]
    pc = int(ours[i - 1][:8], 16)
    word = int.from_bytes(data[pc - BASE:pc - BASE + 4], "little")
    return f"after {word:08x} at {pc:08x}: " + "; ".join(changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--programs", type=int, default=60)
    parser.add_argument("--blocks", type=int, default=1500, help="length of each program")
    parser.add_argument("--seed", type=int, default=1, help="seed of the first program")
    args = parser.parse_args()

    apex = str(build_apex())
    (BUILD / "compare-qemu").mkdir(parents=True, exist_ok=True)
    jobs = [(args.seed + i, args.blocks, apex) for i in range(args.programs)]
    with ProcessPoolExecutor(WORKERS) as pool:
        results = list(pool.map(compare, jobs))

    failures = [r for r in results if r[4]]
    total, exceptions, interrupts = (sum(r[i] for r in results) for i in (1, 2, 3))
    print(f"{len(results)} random programs, {total} instructions compared, "
          f"{exceptions} exceptions, {interrupts} interrupts, {len(failures)} programs differ")
    for seed, *_, why in failures[:10]:
        print(f"  seed {seed}: {why}")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
