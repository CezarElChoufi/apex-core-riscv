// The first view: APEX OS in a terminal, and who has the processor.

import { $, el, grouped } from "./dom";
import { Emulator, Pause, type Switch, TICKS_PER_MS } from "./emulator";
import { Terminal } from "./terminal";

/** Time per frame the emulator may use. The rest is for drawing. */
const BUDGET_MS = 10;
const STEPS_PER_SLICE = 100_000;
/** Guest time shown in the scheduler view. */
const WINDOW_TICKS = 500 * TICKS_PER_MS;

const SUGGESTIONS: [command: string, about: string][] = [
  ["help", "Everything the shell can do"],
  ["race", "Two tasks overwrite each other's work, then a lock prevents it"],
  ["spin &", "An endless loop in the background. The shell still answers"],
  ["tasks", "Who is running, and how much processor time they used"],
  ["crash", "A program fails. The system stops it and carries on"],
  ["primes 50000", "A calculation without a pause"],
];

export class SystemView {
  private readonly terminal: Terminal;
  private readonly switches: Switch[] = [];
  /** Guest time that should have been reached by now. */
  private target = 0;
  private lastFrame = 0;
  private finished = false;
  private speed = { steps: 0, since: 0, text: "" };

  constructor(private readonly emulator: Emulator) {
    this.terminal = new Terminal((keys) => this.type(keys));
    $("suggestions").append(
      ...SUGGESTIONS.map(([command, about]) => {
        const button = el("button", { type: "button" }, el("code", {}, command), el("span", {}, about));
        button.addEventListener("click", () => {
          this.type(command + "\r");
          this.focus();
        });
        return el("li", {}, button);
      }),
    );
    $("restart").addEventListener("click", () => {
      this.start();
      this.focus();
    });
    $("interrupt").addEventListener("click", () => {
      this.type("\x03");
      this.focus();
    });
    this.start();
  }

  private start(): void {
    this.emulator.load("os");
    this.terminal.clear();
    this.switches.length = 0;
    this.target = 0;
    this.finished = false;
    this.speed = { steps: 0, since: performance.now(), text: "" };
    $("powered-off").hidden = true;
    this.type("help\r");
  }

  type(keys: string): void {
    if (!this.finished) this.emulator.type(keys);
  }

  show(): void {
    this.lastFrame = 0;
    this.focus();
  }

  /** Back to typing. Not on touch screens, where it would open the keyboard. */
  private focus(): void {
    if (matchMedia("(hover: hover)").matches) this.terminal.focus();
  }

  /** Let guest time catch up with real time, as far as the budget allows. */
  frame(now: number): void {
    const elapsed = this.lastFrame ? Math.min(now - this.lastFrame, 100) : 16;
    this.lastFrame = now;
    if (!this.finished) {
      this.target += elapsed * TICKS_PER_MS;
      const deadline = performance.now() + BUDGET_MS;
      let pause = Pause.Steps;
      while (pause === Pause.Steps && performance.now() < deadline) {
        pause = this.emulator.run(this.target, STEPS_PER_SLICE);
      }
      this.finished = pause === Pause.Finished;
      this.terminal.write(this.emulator.console());
      this.draw(now);
    }
    this.terminal.render();
  }

  private draw(now: number): void {
    const state = this.emulator.state();
    // If the guest cannot keep up, its clock runs slow instead of piling up work.
    this.target = Math.min(this.target, state.time + 50 * TICKS_PER_MS);

    if (now - this.speed.since > 1000) {
      const perSecond = ((state.steps - this.speed.steps) / (now - this.speed.since)) * 1000;
      const text = perSecond < 1e6 ? "mostly asleep" : `${(perSecond / 1e6).toFixed(0)} million per second`;
      this.speed = { steps: state.steps, since: now, text };
    }
    $("clock").textContent = `${(state.time / TICKS_PER_MS / 1000).toFixed(1)} s`;
    $("executed").textContent = grouped(state.steps);
    $("interrupts").textContent = grouped(state.interrupts);
    $("speed").textContent = this.speed.text || "starting";
    if (this.finished) {
      $("off-reason").textContent = `Machine off: ${state.stopped ?? "stopped"}.`;
      $("powered-off").hidden = false;
    }
    this.schedule(state.time);
  }

  /** One row per task, one bar for every turn it had. */
  private schedule(time: number): void {
    const fresh = this.emulator.switches();
    // The first of these may repeat the last one we already have.
    if (fresh[0]?.[0] === this.switches[this.switches.length - 1]?.[0]) fresh.shift();
    this.switches.push(...fresh);
    const from = time - WINDOW_TICKS;
    while ((this.switches[1]?.[0] ?? Infinity) <= from) this.switches.shift();

    const rows = new Map<number, { name: string; bars: [number, number][] }>();
    this.switches.forEach(([start, id, name], i) => {
      const end = this.switches[i + 1]?.[0] ?? time;
      const row = rows.get(id) ?? { name, bars: [] };
      const left = Math.max(start, from) - from;
      const bar = row.bars[row.bars.length - 1];
      const right = end - from;
      // Join turns that are too close together to see apart.
      if (bar && left - bar[1] < WINDOW_TICKS / 1500) bar[1] = right;
      else row.bars.push([left, right]);
      rows.set(id, row);
    });

    const running = this.switches[this.switches.length - 1]?.[1];
    const percent = (ticks: number): string => `${((100 * ticks) / WINDOW_TICKS).toFixed(2)}%`;
    const shown = [...rows].sort(([a], [b]) => a - b).slice(0, 8);
    $("schedule").replaceChildren(
      ...shown.map(([id, { name, bars }]) => {
        const track = el("div", { class: "track" });
        for (const [left, right] of bars) {
          track.append(el("i", { style: `left:${percent(left)};width:${percent(right - left)}` }));
        }
        const share = bars.reduce((sum, [left, right]) => sum + right - left, 0) / WINDOW_TICKS;
        const kind = id === 0 ? "idle" : id === running ? "running" : "";
        return el(
          "div",
          { class: `task ${kind}` },
          el("span", { class: "who" }, name, " ", el("small", {}, id)),
          track,
          el("span", { class: "share" }, `${Math.round(100 * share)}%`),
        );
      }),
    );
  }

  /** For tests. */
  get text(): string {
    return this.terminal.text;
  }
}
