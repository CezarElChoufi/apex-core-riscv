"""Run the official RISC-V unit tests (riscv-software-src/riscv-tests) on APEX.

Needs: git, cargo, clang, ld.lld. Downloads the tests on first use into build/.
The tests are third-party BSD-licensed code and are not part of this repository.
"""

import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

from common import BUILD, WORKERS, build_apex, check, tool

URL = "https://github.com/riscv-software-src/riscv-tests"
COMMIT = "d11abcf43810c3f3abcb3e033d4b7de165cd07e7"
SUITES = ["rv32ui", "rv32um", "rv32mi"]

# Tests for features this processor deliberately does not have.
EXCLUDED = {
    "rv32ui/ma_data": "needs misaligned loads and stores to work; APEX traps them",
    "rv32mi/breakpoint": "needs hardware breakpoint registers (Sdtrig)",
    "rv32mi/pmpaddr": "needs physical memory protection registers",
}


def fetch():
    source = BUILD / "riscv-tests"
    if not (source / "env" / "p").exists():
        source.mkdir(parents=True, exist_ok=True)
        git = tool("git")
        check([git, "init", "-q"], cwd=source)
        check([git, "fetch", "-q", "--depth", "1", URL, COMMIT], cwd=source)
        check([git, "checkout", "-q", "FETCH_HEAD"], cwd=source)
        check([git, "submodule", "update", "-q", "--init", "--depth", "1", "env"], cwd=source)
    return source


def main():
    apex = build_apex()
    source = fetch()
    out = BUILD / "riscv-tests-bin"
    out.mkdir(parents=True, exist_ok=True)
    clang = tool("clang")
    tool("ld.lld")

    def run(path):
        name = f"{path.parent.name}/{path.stem}"
        elf = out / f"{path.parent.name}-{path.stem}"
        check([
            clang, "--target=riscv32-unknown-elf", "-march=rv32im_zicsr_zifencei", "-mabi=ilp32",
            "-static", "-mcmodel=medany", "-nostdlib", "-nostartfiles", "-fuse-ld=lld",
            "-Wno-unused-command-line-argument",
            f"-I{source / 'env' / 'p'}", f"-I{source / 'isa' / 'macros' / 'scalar'}",
            f"-T{source / 'env' / 'p' / 'link.ld'}", path, "-o", elf,
        ])
        done = subprocess.run([str(apex), "run", str(elf), "--max", "1000000"],
                              capture_output=True, text=True)
        return name, done.returncode == 0, (done.stdout + done.stderr).strip()

    paths = [p for suite in SUITES for p in sorted((source / "isa" / suite).glob("*.S"))]
    selected = [p for p in paths if f"{p.parent.name}/{p.stem}" not in EXCLUDED]
    with ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(run, selected))

    for suite in SUITES:
        mine = [r for r in results if r[0].startswith(suite + "/")]
        print(f"{suite}: {sum(ok for _, ok, _ in mine)} of {len(mine)} passed")
    for name, reason in EXCLUDED.items():
        print(f"not run: {name} ({reason})")
    failed = [r for r in results if not r[1]]
    for name, _, output in failed:
        print(f"FAILED: {name}: {output}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
