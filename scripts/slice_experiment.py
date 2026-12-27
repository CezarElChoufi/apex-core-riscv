"""How does the scheduler's time slice affect the cache?

Two tasks read their own data again and again, on the real kernel, while the
lab counts cycles. The slice, the amount of data and the design vary. Each run is
compared with one in which the tasks are never interrupted.

Writes results/time-slice.csv, results/time-slice.md and two charts. The model
is deterministic: every computer gets the same numbers. The programs are in
guest/prebuilt/slice-os.elf; --build compiles them again first.

Needs: cargo. With --build also clang and ld.lld.
"""

import argparse
import csv
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import charts
from common import BUILD, ROOT, WORKERS, build_apex, build_guest

SLICES = [100, 200, 500, 1000, 2000, 5000, 10000]  # microseconds
NEVER = 1_000_000  # longer than either task needs
SIZES = [2, 4, 8, 16]  # KiB per task
CACHES = [4, 8, 16, 32]  # KiB
LINE = 32
USUAL = {"dcache": f"8k:{LINE}:2", "icache": f"4k:{LINE}:2", "miss": "20"}
PERFECT = {**USUAL, "dcache": "none", "icache": "none"}


def runs():
    """All runs as (experiment, KiB of data, slice, design)."""
    for size in SIZES:
        for us in [NEVER, *SLICES]:
            yield "slice", size, us, USUAL
        for us in [NEVER, 1000]:
            yield "perfect", size, us, PERFECT
    for cache in CACHES:
        for us in [NEVER, 1000]:
            yield f"cache-{cache}", 8, us, {**USUAL, "dcache": f"{cache}k:{LINE}:2"}
    for us in [NEVER, *SLICES]:
        yield "slow-memory", 8, us, {**USUAL, "miss": "100"}


def label(us):
    return f"{us / 1000:g} ms"


def table(head, rows):
    lines = ["| " + " | ".join(head) + " |", "|---" + "|---:" * (len(head) - 1) + "|"]
    return "\n".join(lines + ["| " + " | ".join(map(str, row)) + " |" for row in rows]) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", action="store_true")
    elf = ROOT / "guest" / "prebuilt" / "slice-os.elf"
    if parser.parse_args().build:
        kernel, lib = ROOT / "guest" / "kernel", ROOT / "guest" / "lib"
        build_guest([*sorted(kernel.glob("*.S")), kernel / "kernel.c", kernel / "shell.c",
                     ROOT / "guest" / "experiments" / "slice.c", lib / "console.c",
                     lib / "memory.c"], elf)
    BUILD.mkdir(exist_ok=True)
    apex = str(build_apex())

    def measure(run):
        _, size, us, design = run
        typed = BUILD / f"slice-{us}-{size}.txt"
        typed.write_text(f"slice {us}\npair {size}\n", newline="\n")
        options = [part for name, value in design.items() for part in (f"--{name}", value)]
        done = subprocess.run([apex, "lab", str(elf), "--json", "--from", "pair", "--input",
                               str(typed), *options], capture_output=True, text=True)
        if done.returncode != 0:
            sys.exit(f"error: {run}: {done.stdout}{done.stderr}")
        return json.loads(done.stdout)

    todo = list(runs())
    with ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(measure, todo))
    found = {run[:3]: r for run, r in zip(todo, results)}

    misses = lambda r: r["dcache"]["read_misses"] + r["dcache"]["write_misses"]
    extra = lambda name, size, us: 100 * (found[name, size, us]["cycles"]
                                          / found[name, size, NEVER]["cycles"] - 1)

    def per_switch(name, size, us, value):
        """How much one switch adds to a quantity."""
        now, never = found[name, size, us], found[name, size, NEVER]
        assert never["interrupts"] == 0
        return (value(now) - value(never)) / now["interrupts"]

    # The tasks do the same work in every run. All that a shorter slice adds are
    # instructions of the kernel, and always the same number per switch.
    for size in SIZES:
        for us in SLICES:
            added = per_switch("slice", size, us, lambda r: r["instructions"])
            assert 415 < added < 430, (size, us, added)

    results_dir = ROOT / "results"
    with open(results_dir / "time-slice.csv", "w", newline="") as file:
        out = csv.writer(file, lineterminator="\n")
        out.writerow(["experiment", "data_kib_per_task", "slice_us", "dcache", "miss_penalty",
                      "instructions", "cycles", "interrupts", "lost_data_memory",
                      "lost_instruction_memory", "data_misses"])
        for (name, size, us, design), r in zip(todo, results):
            out.writerow([name, size, us, design["dcache"], design["miss"], r["instructions"],
                          r["cycles"], r["interrupts"], r["lost"]["memory"], r["lost"]["fetch"],
                          misses(r) if r["dcache"] else ""])

    text = ["# The time slice and the cache\n",
            "Written by `python scripts/slice_experiment.py`; do not edit. Two tasks read their "
            "own data\nagain and again under the APEX OS kernel. Unless stated otherwise, the data "
            "cache has 8 KiB\nand memory costs 20 extra cycles. All numbers describe the modelled "
            "design.\n",
            "## Extra cycles compared with never switching\n",
            table(["Data per task", *map(label, SLICES)],
                  [[f"{size} KiB", *[f"{extra('slice', size, us):.2f}%" for us in SLICES]]
                   for size in SIZES]),
            "## What one switch costs, in cycles, at a slice of 1 ms\n"]
    rows, bars = [], []
    for size in SIZES:
        total = per_switch("slice", size, 1000, lambda r: r["cycles"])
        work = per_switch("perfect", size, 1000, lambda r: r["cycles"])
        code = per_switch("slice", size, 1000, lambda r: r["lost"]["fetch"])
        data = total - work - code
        lines = per_switch("slice", size, 1000, misses)
        rows.append([f"{size} KiB", f"{work:,.0f}", f"{code:,.0f}", f"{data:,.0f}",
                     f"{total:,.0f}", f"{lines:.0f}", size * 1024 // LINE])
        bars.append((f"{size} KiB", [work, code + data]))
    text.append(table(["Data per task", "Kernel's work", "Loading instructions", "Loading data",
                       "Total", "Extra data misses", "Lines the task uses"], rows))
    text += ["## Other cache sizes, with 8 KiB of data per task and a slice of 1 ms\n",
             table(["Data cache", "Extra cycles", "Extra data misses per switch",
                    "Miss rate without switching"],
                   [[f"{c} KiB", f"{extra(f'cache-{c}', 8, 1000):.2f}%",
                     f"{per_switch(f'cache-{c}', 8, 1000, misses):.0f}",
                     f"{100 * misses(found[f'cache-{c}', 8, NEVER]) / found[f'cache-{c}', 8, NEVER]['dcache']['reads']:.1f}%"]
                    for c in CACHES])]
    text += ["## Slower memory: 100 extra cycles, with 8 KiB of data per task\n",
             table(["Memory delay", *map(label, SLICES)],
                   [["20 cycles", *[f"{extra('slice', 8, us):.2f}%" for us in SLICES]],
                    ["100 cycles", *[f"{extra('slow-memory', 8, us):.2f}%" for us in SLICES]]])]
    (results_dir / "time-slice.md").write_text("\n".join(text), encoding="utf-8", newline="\n")

    figures = ROOT / "docs" / "figures"
    (figures / "slice-cost.svg").write_text(charts.lines(
        "Short time slices can be expensive",
        "Extra cycles compared with never switching, for two tasks and an 8 KiB data cache",
        [label(us) for us in SLICES],
        [(f"{size} KiB per task", [extra("slice", size, us) for us in SLICES]) for size in SIZES],
        "Time slice"), encoding="utf-8", newline="\n")
    (figures / "switch-cost.svg").write_text(charts.stacked_bars(
        "What one task switch costs",
        "Cycles per switch at a slice of 1 ms, by data per task (8 KiB data cache)", bars,
        ["Kernel's work", "Reloading the caches"], "Cycles", digits=0),
        encoding="utf-8", newline="\n")
    print(f"{len(todo)} measurements written to results/time-slice.md")


if __name__ == "__main__":
    main()
