"""Compare the APEX decoder with LLVM's on a large set of instruction words.

Both programs disassemble the same words. Every word must be accepted or
rejected by both, and accepted words must produce the same text.

Needs: cargo, clang, llvm-objcopy, llvm-objdump.
"""

import argparse
import random
import re
import sys

from common import BUILD, build_apex, check, tool

# Opcodes used by RV32IM_Zicsr_Zifencei. Purely random words almost never hit
# a valid instruction, so most words get one of these.
OPCODES = [0x37, 0x17, 0x6F, 0x67, 0x63, 0x03, 0x23, 0x13, 0x33, 0x0F, 0x73]
BASE = 0x8000_0000
# LLVM always knows these, but they need a privilege mode APEX does not have.
SUPERVISOR = {"sret", "sfence.vma"}


def words(count, seed):
    rng = random.Random(seed)
    for _ in range(count):
        word = rng.getrandbits(32)
        kind = rng.random()
        if kind < 0.95:
            word = word & ~0x7F | rng.choice(OPCODES)
        if kind < 0.60:
            word = word & 0x01FF_FFFF | rng.choice([0x00, 0x01, 0x20]) << 25
        # Other low bits announce 16-bit or 48-bit-and-longer instructions,
        # which would make LLVM lose step. A unit test covers those.
        word |= 0b11
        if word & 0b11100 == 0b11100:
            word ^= 0b00100
        yield word
    # The privileged instructions differ from each other in few bits; try
    # every single-bit change of each.
    for exact in [0x00000073, 0x00100073, 0x30200073, 0x10500073, 0x0000000F, 0x0000100F]:
        yield exact
        yield from (exact ^ 1 << bit for bit in range(7, 32))


def normalise(text):
    text = re.sub(r"\s+", " ", text.strip())
    text = re.sub(r" <\.text.*>$", "", text)  # LLVM's note about a jump's destination
    upper = re.fullmatch(r"((?:lui|auipc) x\d+), (\w+)", text)  # decimal or hexadecimal
    return f"{upper[1]}, {int(upper[2], 0)}" if upper else text


def without_csr(text):
    """Drop the register name from a CSR instruction."""
    return re.sub(r"^(csr\w+ x\d+), [^,]+,", r"\1,", text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--count", type=int, default=200_000)
    parser.add_argument("--seed", type=int, default=1)
    args = parser.parse_args()

    BUILD.mkdir(exist_ok=True)
    data = list(words(args.count, args.seed))
    raw = BUILD / "decoder.bin"
    raw.write_bytes(b"".join(w.to_bytes(4, "little") for w in data))

    # Wrap the words in an object file that llvm-objdump treats as code.
    source, obj = BUILD / "decoder.S", BUILD / "decoder.o"
    source.write_text(f'.section .text\n.incbin "{raw.as_posix()}"\n')
    march = "-march=rv32im_zicsr_zifencei"
    check([tool("clang"), "--target=riscv32-unknown-elf", march, "-c", source, "-o", obj])
    listing = check([tool("llvm-objdump"), "-D", "-j", ".text", "-M", "no-aliases,numeric", "--no-print-imm-hex",
                     "--mattr=+m,+zicsr,+zifencei", f"--adjust-vma={BASE:#x}", obj])
    # The word is printed as four bytes or as one number, depending on the version.
    theirs = re.findall(r"^\s*[0-9a-f]+: (?:(?:[0-9a-f]{2} ){4}|[0-9a-f]{8}\b)\s*(.*)$",
                        listing, re.M)
    ours = re.findall(r"^  [0-9a-f]{8}  [0-9a-f]{8}  (.*)$",
                      check([build_apex(), "dis", raw]), re.M)
    if not len(theirs) == len(ours) == len(data):
        sys.exit(f"error: {len(data)} words, {len(theirs)} from LLVM, {len(ours)} from APEX")

    valid, fences, bad = 0, 0, []
    for i, word in enumerate(data):
        llvm, apex = normalise(theirs[i]), normalise(ours[i])
        apex = apex.replace("(not an instruction)", "<unknown>")
        if word & 0x7F == 0x0F and apex != "<unknown>":
            # Fence operands have no effect here, so APEX prints only the name.
            # LLVM also refuses fences with non-zero reserved fields, which the
            # specification says hardware must accept.
            fences += 1
            if llvm.split(" ")[0] in (apex, "fence.tso", "pause", "<unknown>"):
                continue
        if apex.startswith("csr") and "0x" in apex:
            # A CSR that APEX does not have. Accessing it traps, so APEX shows
            # only its number where LLVM may know a name.
            llvm, apex = without_csr(llvm), without_csr(apex)
        if re.fullmatch(r"(slli|srli|srai) x\d+, x\d+, (3[2-9]|[4-6]\d)", llvm):
            # LLVM prints these, but they are 64-bit instructions. The official
            # test rv32mi/shamt requires a 32-bit processor to reject them.
            llvm = "<unknown>"
        if llvm.split(" ")[0] in SUPERVISOR:
            llvm = "<unknown>"
        if llvm != apex:
            bad.append((word, llvm, apex))
        elif llvm != "<unknown>":
            valid += 1
    print(f"{len(data)} words: {valid} valid and identical, {fences} fences, "
          f"{len(data) - valid - fences - len(bad)} rejected by both, {len(bad)} different")
    for word, llvm, apex in bad[:20]:
        print(f"  {word:08x}  LLVM: {llvm:<36} APEX: {apex}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
