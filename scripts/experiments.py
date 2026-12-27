"""Run the architecture experiments and write their results.

Writes results/architecture.csv (every measurement), results/architecture.md
(tables) and docs/figures/*.svg (charts). The model is deterministic: the same
programs give the same numbers on every computer. The programs are the ones built
into the apex command, because another compiler version would produce slightly
different ones.

Needs: cargo.
"""

import csv
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import charts
from common import ROOT, WORKERS, build_apex

CAUSES = ["data", "control", "fetch", "memory", "execute"]
PROGRAMS = ["sort", "matrix", "primes", "fibonacci", "divide"]
PREDICTORS = ["not-taken", "taken", "backward", "one-bit", "two-bit"]
SIZES = ["512", "1k", "2k", "4k", "8k", "16k", "32k", "64k", "128k"]
SIZE_NAMES = ["512 B"] + [s.replace("k", " KiB") for s in SIZES[1:]]
LINES = [8, 16, 32, 64, 128]
WAYS = [1, 2, 4, 128]


def experiments():
    """All runs as (experiment, program, setting, options)."""
    for p in PROGRAMS:
        yield "breakdown", p, "default", []
        yield "forwarding", p, "with", []
        yield "forwarding", p, "without", ["--no-forwarding"]
        for name in PREDICTORS:
            yield "prediction", p, name, ["--predictor", name]
        yield "writing", p, "back", ["--dcache", "4k:32:2:back"]
        yield "writing", p, "through", ["--dcache", "4k:32:2:through"]
    for p in ["sort", "matrix", "primes"]:
        for size in SIZES:
            yield "size", p, size, ["--dcache", f"{size}:32:2"]
    for ways in WAYS:
        yield "ways", "collide", str(ways), ["--dcache", f"4k:32:{ways}"]
    for p in ["rows", "columns"]:
        for line in LINES:
            yield "line", p, str(line), ["--dcache", f"4k:{line}:2"]


def table(head, rows):
    lines = ["| " + " | ".join(head) + " |", "|---" + "|---:" * (len(head) - 1) + "|"]
    return "\n".join(lines + ["| " + " | ".join(map(str, row)) + " |" for row in rows]) + "\n"


def main():
    apex = str(build_apex())

    def measure(run):
        experiment, program, _, options = run
        # Leave out the start-up code, which clears the program's memory.
        start = "add_up" if experiment == "line" else "main"
        done = subprocess.run([apex, "lab", program, "--json",
                               "--from", start, *options], capture_output=True, text=True)
        if done.returncode != 0:
            sys.exit(f"error: {program} {options}: {done.stdout}{done.stderr}")
        return json.loads(done.stdout)

    runs = list(experiments())
    with ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(measure, runs))
    found = {run[:3]: r for run, r in zip(runs, results)}

    for r in results:  # the model must never lose a cycle
        issued = r["instructions"] + r["exceptions"]
        assert r["cycles"] == issued + 4 + sum(r["lost"].values())
    for p in {run[1] for run in runs}:  # and a design must not change what a program does
        assert len({r["instructions"] for run, r in zip(runs, results) if run[1] == p}) == 1

    (ROOT / "results").mkdir(exist_ok=True)
    figures = ROOT / "docs" / "figures"
    figures.mkdir(exist_ok=True)
    with open(ROOT / "results" / "architecture.csv", "w", newline="") as file:
        out = csv.writer(file, lineterminator="\n")
        out.writerow(["experiment", "program", "setting", "options", "instructions", "cycles",
                      *[f"lost_{c}" for c in CAUSES], "branches", "mispredicted",
                      "data_accesses", "data_misses", "data_traffic_bytes"])
        for (name, program, setting, options), r in zip(runs, results):
            d = r["dcache"]
            out.writerow([name, program, setting, " ".join(options), r["instructions"],
                          r["cycles"], *[r["lost"][c] for c in CAUSES], r["branches"],
                          r["mispredicted"], d["reads"] + d["writes"],
                          d["read_misses"] + d["write_misses"], d["traffic"]])

    cpi = lambda r: r["cycles"] / r["instructions"]
    per = lambda r, cause: r["lost"][cause] / r["instructions"]
    misses = lambda r: r["dcache"]["read_misses"] + r["dcache"]["write_misses"]
    miss_rate = lambda r: 100 * misses(r) / (r["dcache"]["reads"] + r["dcache"]["writes"])

    base = {p: found["breakdown", p, "default"] for p in PROGRAMS}
    parts = [[p, f"{base[p]['instructions']:,}", *[f"{per(base[p], c):.3f}" for c in CAUSES],
              f"{cpi(base[p]):.3f}"] for p in PROGRAMS]
    text = ["# Architecture experiments\n",
            "Written by `python scripts/experiments.py`; do not edit. All numbers describe the "
            "modelled\ndesign in [architecture-lab.md](../docs/architecture-lab.md), not a real "
            "chip. Settings not\nmentioned have their default values. Measured from `main` to the end, "
            "starting with empty\ncaches.\n",
            "## Lost cycles per instruction\n",
            table(["Program", "Instructions", "Result not ready", "Wrong path", "Instruction memory",
                   "Data memory", "Multiply, divide", "Total cycles"], parts)]

    rows = []
    for p in PROGRAMS:
        on, off = found["forwarding", p, "with"], found["forwarding", p, "without"]
        rows.append([p, f"{cpi(off):.3f}", f"{cpi(on):.3f}",
                     f"{100 * (1 - on['cycles'] / off['cycles']):.0f}%"])
    text += ["## Forwarding\n",
             table(["Program", "Cycles per instruction without", "With", "Cycles saved"], rows)]

    rows = [[p, *[f"{100 * (1 - r['mispredicted'] / r['branches']):.1f}%"
                  for r in (found["prediction", p, name] for name in PREDICTORS)]]
            for p in PROGRAMS]
    text += ["## Branches guessed correctly\n",
             table(["Program", "Never taken", "Always taken", "Taken if backward", "One bit",
                    "Two bits"], rows)]

    rows = [[p, *[f"{miss_rate(found['size', p, s]):.2f}%" for s in SIZES]]
            for p in ["sort", "matrix", "primes"]]
    text += ["## Data cache size and miss rate\n",
             table(["Program", *SIZE_NAMES], rows)]

    rows = [[{1: "1 (direct-mapped)", 128: "128 (fully associative)"}.get(w, w),
             f"{misses(found['ways', 'collide', str(w)]):,}",
             f"{miss_rate(found['ways', 'collide', str(w)]):.1f}%",
             f"{found['ways', 'collide', str(w)]['cycles']:,}"] for w in WAYS]
    text += ["## Associativity, for two arrays 4096 bytes apart\n",
             table(["Lines per set", "Misses", "Miss rate", "Cycles"], rows)]

    rows = [[p, *[f"{miss_rate(found['line', p, str(n)]):.1f}%" for n in LINES]]
            for p in ["rows", "columns"]]
    text += ["## Line size and direction, for adding up a 64 x 64 matrix\n",
             table(["Walking along", *[f"{n} bytes" for n in LINES]], rows)]

    rows = []
    for p in PROGRAMS:
        back, through = (found["writing", p, w]["dcache"]["traffic"] for w in ("back", "through"))
        rows.append([p, f"{back:,}", f"{through:,}"])
    text += ["## Bytes between data cache and memory\n",
             table(["Program", "Write-back", "Write-through"], rows)]
    (ROOT / "results" / "architecture.md").write_text("\n".join(text), encoding="utf-8", newline="\n")

    (figures / "cycles.svg").write_text(charts.stacked_bars(
        "Where the time goes",
        "Cycles per instruction on the default design. All five programs fit in the instruction "
        "cache.",
        [(p, [cpi(base[p]) - sum(per(base[p], c) for c in CAUSES if c != "fetch")]
          + [per(base[p], c) for c in ("data", "control", "memory", "execute")])
         for p in PROGRAMS],
        ["Working", "Result not ready", "Wrong path", "Data memory", "Multiply, divide"],
        "Cycles per instruction"), encoding="utf-8", newline="\n")
    (figures / "cache-size.svg").write_text(charts.lines(
        "How large does the data cache need to be?",
        "Share of loads and stores that miss, by cache size (32-byte lines, 2 ways)",
        SIZE_NAMES,
        [(p, [miss_rate(found["size", p, s]) for s in SIZES])
         for p in ["sort", "matrix", "primes"]], "Data cache size"), encoding="utf-8", newline="\n")
    (figures / "line-size.svg").write_text(charts.lines(
        "The same sum, in two directions",
        "Share of loads and stores that miss when adding up a 16 KiB matrix (4 KiB cache)",
        [f"{n} bytes" for n in LINES],
        [(p, [miss_rate(found["line", p, str(n)]) for n in LINES]) for p in ["rows", "columns"]],
        "Cache line size"), encoding="utf-8", newline="\n")
    print(f"{len(runs)} measurements written to results/architecture.md")


if __name__ == "__main__":
    main()
