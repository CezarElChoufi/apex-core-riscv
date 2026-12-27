"""Build the programs in guest/programs and run each on APEX and on QEMU.

Every program checks its own answer. This script also requires both emulators
to report the same exit code. Built programs are left in build/guest.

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
        f"-T{lib / 'link.ld'}", lib / "start.S", source, "-o", out,
    ])
    return out


def main():
    apex = build_apex()
    (BUILD / "guest").mkdir(parents=True, exist_ok=True)
    qemu = shutil.which("qemu-system-riscv32")
    failed = False
    print(f"{'program':<12}{'instructions':>14}{'M instr/s':>11}{'APEX exit':>11}{'QEMU exit':>11}")
    for source in sorted((ROOT / "guest" / "programs").glob("*.[cS]")):
        elf = build(source)
        run = subprocess.run([str(apex), "run", str(elf), "--stats"],
                             capture_output=True, text=True)
        code = re.search(r"guest exited (?:successfully|with code (\d+))", run.stdout)
        ours = int(code[1] or 0) if code else run.stdout.strip()
        count, speed = re.search(r"(\d+) instructions .*\(([\d.]+) million", run.stdout).groups()
        theirs = "not run"
        if qemu:
            theirs = subprocess.run([qemu, "-M", "virt", "-bios", "none", "-display", "none",
                                     "-serial", "none", "-monitor", "none", "-kernel", str(elf)],
                                    timeout=60).returncode
        ok = ours == EXPECTED.get(source.stem, 0) and theirs in (ours, "not run")
        failed |= not ok
        print(f"{source.stem:<12}{count:>14}{speed:>11}{ours:>11}{theirs:>11}"
              f"{'' if ok else '  FAILED'}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
