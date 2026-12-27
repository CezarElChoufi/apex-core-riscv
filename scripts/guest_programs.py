"""Build the programs in guest/programs and run each on APEX and on QEMU.

Every program checks its own answer and reports it as an exit code. If there
is a file NAME.out, the program must also print exactly that; NAME.in is what
it reads from the console. Both emulators must agree. Built programs are left
in build/guest.

Needs: cargo, clang, ld.lld. Uses qemu-system-riscv32 if it is installed.
"""

import re
import shutil
import subprocess
import sys

from common import BUILD, ROOT, build_apex, check, tool

EXPECTED = {"crash": 105}  # all others should return 0


def build(source):
    out = BUILD / "guest" / f"{source.stem}.elf"
    lib = ROOT / "guest" / "lib"
    tool("ld.lld")
    check([
        tool("clang"), "--target=riscv32-unknown-elf", "-march=rv32im_zicsr", "-mabi=ilp32",
        "-mcmodel=medany", "-std=c11", "-O2", "-g", "-Wall", "-Wextra", "-Werror",
        "-ffreestanding", "-nostdlib", "-static", "-fuse-ld=lld", "-Wl,--no-relax",
        f"-T{lib / 'link.ld'}", f"-I{lib}", lib / "start.S", lib / "console.c", source, "-o", out,
    ])
    return out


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
    apex = build_apex()
    (BUILD / "guest").mkdir(parents=True, exist_ok=True)
    qemu = shutil.which("qemu-system-riscv32")
    failed = False
    print(f"{'program':<12}{'instructions':>14}{'M instr/s':>11}{'APEX':>9}{'QEMU':>9}")
    for source in sorted((ROOT / "guest" / "programs").glob("*.[cS]")):
        elf = build(source)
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
