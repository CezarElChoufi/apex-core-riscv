"""Compare the APEX cache model with pycachesim, an independent simulator.

Runs guest programs, replays their loads and stores in pycachesim, and requires
the same number of read misses, write misses and dirty lines written back.

Needs: cargo, the programs built by guest_programs.py, and
pip install pycachesim.
"""

import json
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor

from common import BUILD, WORKERS, build_apex

try:
    from cachesim import Cache, CacheSimulator, MainMemory
except ImportError:
    sys.exit("error: this needs pycachesim: pip install pycachesim")

PROGRAMS = ["sort", "collide", "columns", "rows", "fibonacci"]
DESIGNS = [(size, line, ways, policy, write)
           for size, line, ways in [(1024, 16, 1), (4096, 32, 1), (4096, 32, 2), (4096, 32, 128),
                                    (8192, 64, 4), (512, 32, 4)]
           for policy in ("lru", "fifo")
           for write in ("back", "through")]
STEPS = 300_000  # of each program; enough to fill and reuse every cache


def theirs(accesses, size, line, ways, policy, write):
    """Read misses, write misses and written-back lines according to pycachesim."""
    back = write == "back"
    memory = MainMemory()
    cache = Cache("L1", size // line // ways, ways, line, policy.upper(),
                  write_back=back, write_allocate=back)
    memory.load_to(cache)
    memory.store_from(cache)
    simulator = CacheSimulator(cache, memory)
    misses = {"r": 0, "w": 0}
    for kind, address, count in accesses:
        # Ask first whether the line is there, then make the access.
        present = cache.backend.contains(address)
        misses[kind] += not present
        # In pycachesim 0.3.2, a store that hits does not count as a use of the
        # line, so its LRU order goes wrong. A load just before corrects that.
        if kind == "r" or present:
            simulator.load(address, length=count)
        if kind == "w":
            simulator.store(address, length=count)
    return misses["r"], misses["w"], cache.backend.EVICT_count if back else 0


def compare(job):
    program, apex = job
    elf = BUILD / "guest" / f"{program}.elf"
    trace = BUILD / f"{program}.accesses"
    problems = []
    accesses = None
    for size, line, ways, policy, write in DESIGNS:
        shape = f"{size}:{line}:{ways}:{policy}:{write}"
        done = subprocess.run([apex, "lab", elf, "--json", "--dcache", shape, "--max", str(STEPS),
                               "--accesses", trace], capture_output=True, text=True)
        ours = json.loads(done.stdout)["dcache"]
        if accesses is None:
            rows = (row.split() for row in trace.read_text().splitlines())
            accesses = [(kind, int(address, 16), int(count)) for kind, address, count in rows]
        mine = (ours["read_misses"], ours["write_misses"], ours["writebacks"])
        other = theirs(accesses, size, line, ways, policy, write)
        if mine != other:
            problems.append(f"{program} on {shape}: APEX {mine}, pycachesim {other}")
    trace.unlink()
    return len(accesses), problems


def main():
    apex = str(build_apex())
    with ProcessPoolExecutor(WORKERS) as pool:
        results = list(pool.map(compare, [(p, apex) for p in PROGRAMS]))
    problems = [p for _, found in results for p in found]
    total = sum(count for count, _ in results) * len(DESIGNS)
    print(f"{len(PROGRAMS)} programs on {len(DESIGNS)} cache designs, {total} accesses, "
          f"{len(problems)} differences")
    for problem in problems[:20]:
        print(f"  {problem}")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
