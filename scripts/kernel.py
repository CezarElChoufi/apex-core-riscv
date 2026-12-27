"""Build APEX OS and test it by talking to its shell, on APEX and on QEMU.

With --update, also replace guest/prebuilt/apex-os.elf, the copy that is built
into the apex command.

Needs: cargo, clang, ld.lld. Uses qemu-system-riscv32 if it is installed.
"""

import argparse
import re
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

from common import BUILD, ROOT, WORKERS, build_apex, build_guest

PREBUILT = ROOT / "guest" / "prebuilt" / "apex-os.elf"
PROMPT = r"apex> $"


class Failed(Exception):
    pass


class Session:
    """A running emulator whose console we can type on and read."""

    def __init__(self, command):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL)
        self.output = ""
        self.changed = threading.Condition()
        threading.Thread(target=self._collect, daemon=True).start()
        self.wait_for(PROMPT)

    def _collect(self):
        while data := self.process.stdout.read1():
            with self.changed:
                self.output += data.decode("ascii", "replace").replace("\r", "")
                self.changed.notify()

    def type(self, text):
        """Send keys. Whole lines only: the apex console reads line by line."""
        self.process.stdin.write(text.encode() + b"\n")
        self.process.stdin.flush()

    def wait_for(self, pattern, timeout=10):
        """Wait for output that matches, then return and forget everything so far."""
        with self.changed:
            if not self.changed.wait_for(lambda: re.search(pattern, self.output), timeout):
                raise Failed(f"waited for {pattern!r}, got:\n{self.output[-600:]}")
            seen, self.output = self.output, ""
            return seen

    def run(self, line, timeout=10):
        """Type a command and return everything it printed."""
        self.type(line)
        text = self.wait_for(PROMPT, timeout)
        return re.sub(PROMPT, "", text).removeprefix(line + "\n")

    def tasks(self):
        """The output of the tasks command as {id: (name, state, cpu ms)}."""
        rows = re.findall(r"^ *(\d+)  (\S+) +(.*?) +(\d+) +\d+ +\d+$", self.run("tasks"), re.M)
        return {int(i): (name, state, int(ms)) for i, name, state, ms in rows}

    def exit_code(self):
        return self.process.wait(timeout=20)


def expect(condition, message):
    if not condition:
        raise Failed(message)


def expect_equal(got, wanted):
    expect(got == wanted, f"wanted {wanted!r}, got {got!r}")


def test_commands(s, _):
    expect_equal(s.run("echo one   two"), "one two\n")
    expect_equal(s.run(""), "")
    expect_equal(s.run("   "), "")
    expect_equal(s.run("nonsense"), "nonsense: no such command; try help\n")
    text = s.run("help")
    for word in ["tasks", "slice", "shutdown", "primes", "race"]:
        expect(re.search(rf"^  {word} ", text, re.M), f"help does not mention {word}")
    for wrong in ["primes x", "primes 1 2", "primes 99999999999", "slice 99", "kill", "kill x"]:
        expect("usage:" in s.run(wrong), f"{wrong!r} was accepted")
    expect_equal(s.run("kill 0"), "cannot stop task 0\n")
    expect_equal(s.run("kill 1"), "cannot stop task 1\n")


def test_line_editing(s, _):
    expect(s.run("ecko\b\bho yes").endswith("\nyes\n"), "backspace")
    expect(s.run("echo a\033[Ab").endswith("ab\n"), "an arrow key left something behind")
    expect("no such command" in s.run("x" * 200), "a very long line")


def test_calculation(s, _):
    # Known values of the prime-counting function.
    expect_equal(s.run("primes 100"), "25 primes below 100\n")
    expect_equal(s.run("primes 10000"), "1229 primes below 10000\n")


def test_faults_stop_only_the_task(s, _):
    expect("load from an address where nothing exists, address 90000000" in s.run("crash"), "0")
    expect("illegal instruction" in s.run("crash 1"), "1")
    expect("it does not hold this lock" in s.run("crash 4"), "4")
    expect_equal(sorted(s.tasks()), [0, 1])


def test_a_lock_survives_its_owner(s, _):
    for _ in range(2):  # the second time works only if the lock was released
        text = s.run("crash 3")
        expect("crashing with a lock in hand" in text and "stopped" in text, text)


def test_stack_overflow(s, _):
    s.type("crash 2")
    s.wait_for(r"kernel panic: a task used more stack than it has\ntask \d+ \(crash\)")
    expect_equal(s.exit_code(), 1)


def test_switches_keep_all_registers(s, _):
    expect_equal(s.run("registers"), "0 wrong values after 2000 task switches\n")


def test_locks(s, machine):
    text = s.run("race", timeout=60)
    expect("with a lock: counted to 1000000, 0 lost" in text, text)
    # QEMU looks for interrupts only between short runs of instructions, so
    # there the version without a lock may be lucky.
    lost = int(re.search(r"without a lock: .* (\d+) lost", text)[1])
    expect(lost > 0 or machine == "QEMU", "nothing was lost without a lock")


def test_preemption(s, _):
    s.run("spin &")
    s.run("spin &")
    s.run("count 4")  # two seconds in which both compete for the processor
    spins = {i: ms for i, (name, _, ms) in s.tasks().items() if name == "spin"}
    expect_equal(len(spins), 2)
    low, high = sorted(spins.values())
    expect(low > 500 and high < 1.2 * low, f"unfair: {low} ms and {high} ms")
    for i in spins:
        expect_equal(s.run(f"kill {i}"), "")
    expect_equal(sorted(s.tasks()), [0, 1])


def test_ctrl_c(s, _):
    # The race program has two tasks of its own, which must go as well.
    for program in ["spin", "race"]:
        s.type(program)
        time.sleep(0.05)
        s.type("\x03")
        s.type("echo back again")
        text = s.wait_for("back again\n" + PROMPT)
        expect("^C\n" in text, f"{program} was not interrupted")
    expect_equal(sorted(s.tasks()), [0, 1])


def test_sleep(s, _):
    seconds = lambda: float(re.search(r"([\d.]+) seconds", s.run("uptime"))[1])
    before = seconds()
    expect_equal(s.run("count 4"), "count 1\ncount 2\ncount 3\ncount 4\n")
    took = seconds() - before
    expect(2.0 <= took < 2.3, f"four half-second sleeps took {took} s")
    idle_ms = s.tasks()[0][2]
    expect(idle_ms > 1800, f"the processor was idle for only {idle_ms} ms")


def test_too_many_tasks(s, _):
    for _ in range(14):
        expect("started" in s.run("spin &"), "there should be room for 14")
    expect_equal(s.run("spin &"), "too many tasks\n")
    s.run(f"kill {max(s.tasks())}")
    expect("started" in s.run("spin &"), "a freed slot should be used again")


def test_typing_under_load(s, _):
    """Reading keys that are already there must not cost a turn each."""
    for _ in range(10):
        s.run("spin &")
    start = time.monotonic()
    s.run("echo " + "x" * 60)
    took = time.monotonic() - start
    expect(took < 2, f"one line took {took:.1f} s with ten busy tasks")


def test_time_slice(s, _):
    expect_equal(s.run("slice"), "each task runs for up to 10000 microseconds\n")
    expect_equal(s.run("slice 500"), "each task runs for up to 500 microseconds\n")
    expect_equal(s.run("primes 1000"), "168 primes below 1000\n")


def test_shutdown(s, _):
    s.type("shutdown")
    s.wait_for("Goodbye.")
    expect_equal(s.exit_code(), 0)


TESTS = [f for name, f in list(globals().items()) if name.startswith("test_")]


def run_test(job):
    machine, command, test = job
    session = None
    try:
        session = Session(command)
        test(session, machine)
        return machine, test, None
    except (Failed, subprocess.TimeoutExpired, OSError) as problem:
        return machine, test, str(problem)
    finally:
        if session:
            session.process.kill()


def build(kernel, out):
    lib = ROOT / "guest" / "lib"
    return build_guest([*sorted(kernel.glob("*.S")), *sorted(kernel.glob("*.c")),
                        lib / "console.c", lib / "memory.c"], out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update", action="store_true")
    args = parser.parse_args()

    elf = build(ROOT / "guest" / "kernel", BUILD / "guest" / "apex-os.elf")
    if args.update:
        shutil.copyfile(elf, PREBUILT)
    elif not PREBUILT.exists() or PREBUILT.read_bytes() != elf.read_bytes():
        print("note: guest/prebuilt/apex-os.elf differs from this build. Either the kernel "
              "changed (use --update) or it was built with another version of clang.")

    machines = {"APEX": [str(build_apex()), "console", str(elf)]}
    if qemu := shutil.which("qemu-system-riscv32"):
        machines["QEMU"] = [qemu, "-M", "virt", "-bios", "none", "-display", "none",
                            "-monitor", "none", "-serial", "stdio", "-kernel", str(elf)]
    jobs = [(m, command, test) for test in TESTS for m, command in machines.items()]
    with ThreadPoolExecutor(WORKERS) as pool:
        results = list(pool.map(run_test, jobs))

    failed = [r for r in results if r[2]]
    for m in machines:
        mine = [r for r in results if r[0] == m]
        print(f"{m}: {sum(not r[2] for r in mine)} of {len(mine)} kernel tests passed")
    for machine, test, problem in failed:
        print(f"FAILED on {machine}: {test.__name__}: {problem}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
