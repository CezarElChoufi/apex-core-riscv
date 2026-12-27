"""Build the programs in guest/programs and run each on APEX and on QEMU.

Every program checks its own answer and reports it as an exit code. If there
is a file NAME.out, the program must also print exactly that; NAME.in is what
it reads from the console. Both emulators must agree. Built programs are left
in build/guest. With --update, those in guest/prebuilt are replaced as well;
these are built into the apex command and APEX Studio.

Needs: cargo, clang, ld.lld. Uses qemu-system-riscv32 if it is installed.
"""

import argparse
import re
import shutil
import subprocess
import sys

from common import BUILD, ROOT, build_apex, build_guest

PREBUILT = ["hello", "sum", "sort", "matrix", "primes", "fibonacci", "divide", "rows", "columns",
            "collide"]
EXPECTED = {"crash": 105}  # all others should return 0


def build(source):
    lib = ROOT / "guest" / "lib"
    return build_guest([lib / "start.S", lib / "console.c", lib / "memory.c", source],
                       BUILD / "guest" / f"{source.stem}.elf")


def run_apex(apex, elf, given):
    command = [str(apex), "run", str(elf), "--stats"] + (["--input", str(given)] if given else [])
    done = subprocess.run(command, capture_output=True)
    messages = done.stderr.decode()
    code = re.search(r"guest exited (?:successfully|with code (\d+))", messages)
    if not code:
        sys.exit(f"error: {elf.name}: {messages}")
    count, speed = re.search(r"(\d+) instructions .*\(([\d.]+) million", messages).groups()
    return int(code[1] or 0), done.stdout, count, speed


def run_qemu(qemu, elf, given):
    done = subprocess.run(
        [qemu, "-M", "virt", "-bios", "none", "-display", "none", "-monitor", "none",
         "-serial", "stdio", "-kernel", str(elf)],
        input=given.read_bytes() if given else b"", capture_output=True, timeout=60)
    return done.returncode, done.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update", action="store_true")
    update = parser.parse_args().update

    apex = build_apex()
    qemu = shutil.which("qemu-system-riscv32")
    failed = False
    print(f"{'program':<12}{'instructions':>14}{'M instr/s':>11}{'APEX':>9}{'QEMU':>9}")
    for source in sorted((ROOT / "guest" / "programs").glob("*.[cS]")):
        elf = build(source)
        copy = ROOT / "guest" / "prebuilt" / elf.name
        if update and source.stem in PREBUILT:
            shutil.copyfile(elf, copy)
        elif source.stem in PREBUILT and copy.read_bytes() != elf.read_bytes():
            print(f"note: {copy.relative_to(ROOT)} differs from this build; see --update")
        given = source.with_suffix(".in")
        given = given if given.exists() else None
        wanted = source.with_suffix(".out")
        expected = (EXPECTED.get(source.stem, 0), wanted.read_bytes() if wanted.exists() else b"")

        *ours, count, speed = run_apex(apex, elf, given)
        verdicts = ["ok" if tuple(ours) == expected else "FAILED"]
        if qemu:
            verdicts.append("ok" if run_qemu(qemu, elf, given) == expected else "FAILED")
        else:
            verdicts.append("not run")
        failed |= "FAILED" in verdicts
        print(f"{source.stem:<12}{count:>14}{speed:>11}{verdicts[0]:>9}{verdicts[1]:>9}")
        if verdicts[0] == "FAILED":
            print(f"  wanted {expected}\n  got    {tuple(ours)}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
