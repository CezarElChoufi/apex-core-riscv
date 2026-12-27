"""Shared helpers for the APEX Core scripts."""

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "build"
WORKERS = min(4, os.cpu_count() or 1)


def tool(name):
    """Full path of an external program, or a clear failure."""
    path = shutil.which(name)
    if path is None and os.name == "nt":
        # The Windows installer for LLVM does not add itself to PATH by default.
        path = shutil.which(name, path=r"C:\Program Files\LLVM\bin")
    if path is None:
        sys.exit(f"error: {name} is not installed or not on PATH")
    return path


def check(command, **kwargs):
    """Run a command; stop with its output if it fails."""
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True, **kwargs)
    if done.returncode != 0:
        sys.exit(f"error: {' '.join(map(str, command))}\n{done.stdout}{done.stderr}")
    return done.stdout


def build_guest(sources, out):
    """Compile guest C and assembly files and link them into one program."""
    tool("ld.lld")
    lib = ROOT / "guest" / "lib"
    out.parent.mkdir(parents=True, exist_ok=True)
    check([
        tool("clang"), "--target=riscv32-unknown-elf", "-march=rv32im_zicsr", "-mabi=ilp32",
        "-mcmodel=medany", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror",
        "-ffreestanding", "-nostdlib", "-static", "-fuse-ld=lld", "-Wl,--no-relax",
        "-Wl,--build-id=none", f"-T{lib / 'link.ld'}", f"-I{lib}",
        f"-I{ROOT / 'guest' / 'kernel'}", *sources, "-o", out,
    ])
    return out


def build_apex():
    """Build the optimised emulator and return the path of its executable."""
    check([tool("cargo"), "build", "--release", "--quiet"], cwd=ROOT)
    return ROOT / "target" / "release" / ("apex.exe" if os.name == "nt" else "apex")
