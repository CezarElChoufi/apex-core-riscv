// The third view: measure a program on a hardware design of your choice.

import { $, el, grouped, hex } from "./dom";
import type { CacheStats, Emulator, Measurement, Report, Row } from "./emulator";

const CAUSES = [
  ["working", "Working"],
  ["data", "Result not ready"],
  ["control", "Wrong path"],
  ["memory", "Data memory"],
  ["execute", "Multiply, divide"],
  ["fetch", "Instruction memory"],
] as const;

type Settings = Record<string, string>;

/** Form fields that make up a design, with the values of the default one. */
const DEFAULTS: Settings = {
  "lab-program": "matrix",
  "cache-size": "4k",
  "cache-line": "32",
  "cache-ways": "2",
  "cache-replacement": "lru",
  "cache-write": "back",
  "code-cache": "4k",
  "memory-delay": "20",
  forwarding: "yes",
  predictor: "two-bit",
  multiply: "3",
  divide: "20",
};

/** Ready-made questions. Each sets up one run to compare with another. */
const QUESTIONS: [question: string, first: Settings, second: Settings][] = [
  ["What does forwarding gain?", { "lab-program": "divide", forwarding: "no" }, { "lab-program": "divide" }],
  ["Along the rows or down the columns?", { "lab-program": "columns" }, { "lab-program": "rows" }],
  [
    "Two arrays in the wrong places",
    { "lab-program": "collide", "cache-ways": "1" },
    { "lab-program": "collide" },
  ],
  [
    "Is write-back always better?",
    { "lab-program": "primes" },
    { "lab-program": "primes", "cache-write": "through" },
  ],
];

interface Run {
  settings: Settings;
  result: Measurement;
}

const cpi = (r: Report): number => r.cycles / r.instructions;
const misses = (c: CacheStats): number => c.read_misses + c.write_misses;
const share = (part: number, whole: number): string =>
  whole === 0 ? "-" : `${((100 * part) / whole).toFixed(1)}%`;

export class LabView {
  private current: Run | null = null;
  private kept: Run[] = [];
  private measured = false;
  /** Set while a ready-made question is on display. */
  private answer = "";
  /** Instructions per program. They are the same on every design. */
  private readonly lengths = new Map<string, number>();
  private readonly tip = $("tip");

  constructor(private readonly emulator: Emulator) {
    const programs = $<HTMLSelectElement>("lab-program");
    const names = emulator.programs().filter(([name]) => name !== "os" && name !== "hello");
    programs.append(...names.map(([name, about]) => el("option", { value: name }, `${name}: ${about}`)));
    this.fill(DEFAULTS);

    $("skip").addEventListener("change", () => this.measure());
    $("design").addEventListener("change", () => {
      this.answer = "";
      this.measure();
    });
    $("design").addEventListener("submit", (event) => event.preventDefault());
    $("keep").addEventListener("click", () => {
      if (this.current && !this.kept.includes(this.current)) this.kept.unshift(this.current);
      this.draw();
    });
    $("forget").addEventListener("click", () => {
      this.kept = [];
      this.answer = "";
      this.draw();
    });
    $("defaults").addEventListener("click", () => {
      this.answer = "";
      this.fill(DEFAULTS);
      this.measure();
    });
    $("copy").addEventListener("click", () => void this.copy());
    $("questions").append(
      ...QUESTIONS.map(([question, first, second]) => {
        const button = el("button", { type: "button" }, question);
        button.addEventListener("click", () => {
          this.fill({ ...DEFAULTS, ...first });
          this.measure();
          this.kept = this.current ? [this.current] : [];
          this.fill({ ...DEFAULTS, ...second });
          this.measure();
          this.answer = this.compare();
          this.draw();
        });
        return button;
      }),
    );
    this.explainBars();
  }

  /** The first measurement waits until someone looks. */
  show(): void {
    if (!this.measured) this.measure();
  }

  get settings(): Settings {
    return Object.fromEntries(
      Object.keys(DEFAULTS).map((id) => [id, $<HTMLSelectElement>(id).value]),
    );
  }

  fill(settings: Settings): void {
    for (const [id, value] of Object.entries(settings)) {
      if (id in DEFAULTS) $<HTMLSelectElement>(id).value = value;
    }
  }

  private measure(): void {
    this.measured = true;
    const s = this.settings;
    const bytes = (text = ""): number => parseInt(text) * (text.endsWith("k") ? 1024 : 1);
    const line = s["cache-line"] ?? "32";
    const size = s["cache-size"] ?? "4k";
    const ways = s["cache-ways"] === "all" ? String(bytes(size) / bytes(line)) : s["cache-ways"];
    const code = s["code-cache"] ?? "4k";
    const program = s["lab-program"] ?? "sum";
    const middle = $<HTMLSelectElement>("skip").value === "middle";
    const measure = (): Measurement =>
      this.emulator.measure({
        program,
        // The two directions are compared without the code that fills the matrix.
        from: ["rows", "columns"].includes(program) ? "add_up" : "main",
        timeline: "30",
        skip: String(middle ? Math.floor((this.lengths.get(program) ?? 0) / 2) : 0),
        dcache: size === "none" ? "none" : [size, line, ways, s["cache-replacement"], s["cache-write"]].join(":"),
        icache: code === "none" ? "none" : `${code}:32:2`,
        miss: s["memory-delay"] ?? "20",
        forwarding: s["forwarding"] ?? "yes",
        predictor: s["predictor"] ?? "two-bit",
        multiply: s["multiply"] ?? "3",
        divide: s["divide"] ?? "20",
      });
    try {
      let result = measure();
      if (middle && !this.lengths.has(program)) {
        // Only now is it known where the middle is.
        this.lengths.set(program, result.report.instructions);
        result = measure();
      }
      this.current = { settings: s, result };
      $("problem").hidden = true;
    } catch (error) {
      $("problem").textContent = `This design cannot be built: ${(error as Error).message}.`;
      $("problem").hidden = false;
    }
    this.draw();
  }

  /** What makes this run different from the default design. */
  private describe({ settings }: Run): string {
    const size = (v: string): string => (v.endsWith("k") ? v.replace("k", " KiB") : `${v}-byte`);
    const names: Record<string, (value: string) => string> = {
      "cache-size": (v) => (v === "none" ? "perfect data memory" : `a ${size(v)} data cache`),
      "cache-line": (v) => `${v}-byte lines`,
      "cache-ways": (v) =>
        v === "1" ? "a direct-mapped cache" : v === "all" ? "a fully associative cache" : `${v} lines per set`,
      "cache-replacement": () => "FIFO replacement",
      "cache-write": () => "a write-through cache",
      "code-cache": (v) => (v === "none" ? "perfect instruction memory" : `a ${size(v)} instruction cache`),
      "memory-delay": (v) => `a memory delay of ${v}`,
      forwarding: () => "no forwarding",
      predictor: (v) => `${v.replace("-", " ")} branch prediction`,
      multiply: (v) => `${v}-cycle multiplication`,
      divide: (v) => `${v}-cycle division`,
    };
    const changes = Object.entries(names)
      .filter(([id]) => settings[id] !== DEFAULTS[id])
      .map(([id, name]) => name(settings[id] ?? ""));
    return changes.join(", ") || "the default design";
  }

  /** The two runs of a question in one sentence, such as "rows is 5.2 times as fast". */
  private compare(): string {
    const [now, before] = [this.current, this.kept[0]];
    if (!now || !before) return "";
    const ratio = before.result.report.cycles / now.result.report.cycles;
    const [a, b] = [now, before].map((run) => run.settings["lab-program"]);
    const speed = `${ratio.toFixed(1)} times as fast`;
    if (a !== b) return `${a} is ${speed} as ${b}`;
    return `${a} is ${speed} with ${this.describe(now)} as with ${this.describe(before)}`;
  }

  private draw(): void {
    if (!this.current) return;
    const { report } = this.current.result;
    const runs = [this.current, ...this.kept.filter((run) => run !== this.current)];
    $("finding").textContent =
      this.answer || `${this.current.settings["lab-program"]} needs ${cpi(report).toFixed(2)} cycles per instruction`;
    this.drawBars(runs);
    this.drawTable(runs);
    this.drawPipeline(this.current.result.timeline);
    $<HTMLButtonElement>("keep").disabled = this.kept.includes(this.current);
    $<HTMLButtonElement>("forget").disabled = this.kept.length === 0;
  }

  /** Cycles per instruction by cause. All runs share one scale. */
  private drawBars(runs: Run[]): void {
    const largest = Math.max(...runs.map((run) => cpi(run.result.report)));
    $("bars").replaceChildren(
      ...runs.map((run) => {
        const { report } = run.result;
        const lost = Object.values(report.lost).reduce((a, b) => a + b, 0);
        const parts = { working: report.cycles - lost, ...report.lost };
        const bar = el("div", { class: "bar", style: `width:${(82 * cpi(report)) / largest}%` });
        for (const [cause, name] of CAUSES) {
          const cycles = parts[cause];
          if (cycles / report.cycles < 0.002) continue;
          const label = `${(cycles / report.instructions).toFixed(3)} ${name}, ${share(cycles, report.cycles)} of all cycles`;
          bar.append(
            el("i", { class: cause, style: `flex-grow:${cycles}`, tabindex: "0", role: "img", "aria-label": label }),
          );
        }
        return el(
          "div",
          { class: "run" },
          el("div", {}, el("b", {}, run.settings["lab-program"] ?? ""), " with ", this.describe(run)),
          el("div", { class: "measure" }, bar, el("b", {}, cpi(report).toFixed(2))),
        );
      }),
    );
  }

  /** Show the numbers behind a part of a bar, for mouse, touch and keyboard. */
  private explainBars(): void {
    const show = (event: Event): void => {
      const label = (event.target as HTMLElement).getAttribute?.("aria-label");
      if (!label) return void (this.tip.hidden = true);
      const [value = "", ...rest] = label.split(" ");
      this.tip.replaceChildren(el("b", {}, value), " ", rest.join(" "));
      this.tip.hidden = false;
      const box = (event.target as HTMLElement).getBoundingClientRect();
      const left = Math.min(box.left, innerWidth - this.tip.offsetWidth - 12);
      this.tip.style.left = `${Math.max(12, left)}px`;
      this.tip.style.top = `${box.bottom + 8}px`;
    };
    const hide = (): void => void (this.tip.hidden = true);
    const bars = $("bars");
    for (const name of ["pointerover", "focusin"]) bars.addEventListener(name, show);
    for (const name of ["pointerleave", "focusout"]) bars.addEventListener(name, hide);
    addEventListener("scroll", hide, { passive: true });
  }

  private rows(runs: Run[]): [string, string[]][] {
    const each = (f: (r: Report) => string): string[] => runs.map((run) => f(run.result.report));
    const cache = (c: CacheStats | null, f: (c: CacheStats) => string): string => (c ? f(c) : "-");
    return [
      ["Instructions", each((r) => grouped(r.instructions))],
      ["Cycles", each((r) => grouped(r.cycles))],
      ["Cycles per instruction", each((r) => cpi(r).toFixed(3))],
      ["Lost: result not ready", each((r) => grouped(r.lost.data))],
      ["Lost: wrong path", each((r) => grouped(r.lost.control))],
      ["Lost: data memory", each((r) => grouped(r.lost.memory))],
      ["Lost: multiply, divide", each((r) => grouped(r.lost.execute))],
      ["Lost: instruction memory", each((r) => grouped(r.lost.fetch))],
      ["Branches guessed wrong", each((r) => share(r.mispredicted, r.branches))],
      ["Loads and stores that miss", each((r) => cache(r.dcache, (c) => share(misses(c), c.reads + c.writes)))],
      ["Bytes moved, data cache", each((r) => cache(r.dcache, (c) => grouped(c.traffic)))],
    ];
  }

  private drawTable(runs: Run[]): void {
    const head = runs.map((run) =>
      el("th", { scope: "col" }, run.settings["lab-program"] ?? "", el("small", {}, this.describe(run))),
    );
    const body = this.rows(runs).map(([name, values]) =>
      el("tr", {}, el("th", { scope: "row" }, name), ...values.map((value) => el("td", {}, value))),
    );
    $("numbers").replaceChildren(
      el("thead", {}, el("tr", {}, el("td", {}), ...head)),
      el("tbody", {}, ...body),
    );
  }

  /** The classic diagram: a row per instruction, a column per cycle. */
  private drawPipeline(rows: Row[]): void {
    const names = ["IF", "ID", "EX", "MEM", "WB"];
    const first = rows[0]?.[2] ?? 1;
    const last = Math.max(...rows.map((row) => row[6]), first);
    const lines = rows.map(([pc, text, ...entered]) => {
      const track = el("div", { class: "cycles" });
      names.forEach((name, stage) => {
        const from = entered[stage] ?? 0;
        const until = entered[stage + 1] ?? from + 1;
        const at = (cycle: number): string => `--c:${cycle - first}`;
        track.append(el("i", { style: at(from) }, name));
        if (until - from > 1) {
          track.append(el("i", { class: "wait", style: `${at(from + 1)};--n:${until - from - 1}` }));
        }
      });
      return el("div", { class: "row" }, el("code", { title: hex(pc) }, text), track);
    });
    const box = $("pipeline");
    box.style.setProperty("--cycles", String(last - first + 1));
    box.replaceChildren(...lines);
  }

  private async copy(): Promise<void> {
    if (!this.current) return;
    const runs = [this.current, ...this.kept.filter((run) => run !== this.current)];
    const cell = (text: string): string => `"${text.replaceAll('"', '""')}"`;
    const head = ["", ...runs.map((run) => `${run.settings["lab-program"]}, ${this.describe(run)}`)];
    const lines = [head, ...this.rows(runs).map(([name, values]) => [name, ...values])];
    const button = $("copy");
    try {
      await navigator.clipboard.writeText(lines.map((line) => line.map(cell).join(",")).join("\n"));
      button.textContent = "Copied";
    } catch {
      button.textContent = "Copying is not allowed here";
    }
    setTimeout(() => (button.textContent = "Copy as CSV"), 2000);
  }
}
