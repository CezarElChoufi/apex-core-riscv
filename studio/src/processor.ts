// The second view: one instruction at a time.

import { $, el, grouped, hex } from "./dom";
import { type Emulator, Pause, type State } from "./emulator";

const ABI_NAMES = (
  "zero ra sp gp tp t0 t1 t2 s0 s1 a0 a1 a2 a3 a4 a5 a6 a7 s2 s3 s4 s5 s6 s7 s8 s9 s10 s11 t3 t4 t5 t6"
).split(" ");
const LISTING_ROWS = 18;
const MEMORY_BYTES = 128;
const FOREVER = 1e15;

export class ProcessorView {
  private running = false;
  /** Steps still owed at slow speeds, as a fraction. */
  private owed = 0;
  private lastFrame = 0;
  private listingFrom = 0;
  private output = "";
  private memoryAt: string = "sp";
  private readonly program = $<HTMLSelectElement>("program");
  private readonly speed = $<HTMLSelectElement>("rate");

  constructor(private readonly emulator: Emulator) {
    const names = emulator.programs().filter(([name]) => name !== "os");
    this.program.append(...names.map(([name, about]) => el("option", { value: name }, `${name}: ${about}`)));
    this.program.value = "sum";
    this.program.addEventListener("change", () => this.load());

    $("controls").addEventListener("submit", (event) => event.preventDefault());
    $("step").addEventListener("click", () => {
      this.running = false;
      this.advance(1);
      this.draw();
    });
    $("run").addEventListener("click", () => {
      this.running = !this.running;
      this.owed = 1;
      this.draw();
    });
    $("reset").addEventListener("click", () => this.load());
    $("listing").addEventListener("click", (event) => {
      const row = (event.target as HTMLElement).closest<HTMLElement>("[data-addr]");
      if (!row) return;
      emulator.toggleBreakpoint(Number(row.dataset["addr"]));
      this.draw();
    });
    const place = $<HTMLInputElement>("address");
    $("memory-form").addEventListener("submit", (event) => {
      event.preventDefault();
      this.memoryAt = place.value.trim() || "sp";
      this.draw();
    });
    this.load();
  }

  private load(): void {
    this.running = false;
    this.output = "";
    this.emulator.load(this.program.value);
    // Skip the start-up code, so that the first thing to see is the program.
    const main = this.emulator.find("main");
    if (main !== null) {
      this.emulator.toggleBreakpoint(main);
      this.emulator.run(FOREVER, 1_000_000);
      this.emulator.toggleBreakpoint(main);
    }
    this.draw();
  }

  show(): void {
    this.lastFrame = 0;
    this.draw();
  }

  private advance(steps: number): void {
    const pause = this.emulator.run(FOREVER, steps);
    if (pause === Pause.Breakpoint || pause === Pause.Finished) this.running = false;
    this.output = (this.output + this.emulator.console().replaceAll("\r", "")).slice(-2000);
  }

  frame(now: number): void {
    const elapsed = this.lastFrame ? Math.min(now - this.lastFrame, 100) : 0;
    this.lastFrame = now;
    if (!this.running) return;
    const rate = Number(this.speed.value);
    if (rate === 0) {
      const deadline = performance.now() + 10;
      while (this.running && performance.now() < deadline) this.advance(50_000);
    } else {
      this.owed += (elapsed / 1000) * rate;
      const steps = Math.floor(this.owed);
      if (steps === 0) return;
      this.owed -= steps;
      this.advance(steps);
    }
    this.draw();
  }

  private draw(): void {
    const state = this.emulator.state();
    const off = state.stopped !== null;
    $("run").textContent = this.running ? "Pause" : "Run";
    $<HTMLButtonElement>("run").disabled = off;
    $<HTMLButtonElement>("step").disabled = off;
    $("steps").textContent = `${grouped(state.steps)} instructions so far`;
    this.drawInstruction(state);
    this.drawListing(state);
    this.drawRegisters(state);
    this.drawMemory(state);
    $("output").textContent = this.output || "Nothing printed yet.";
  }

  private drawInstruction({ next, stopped, pc, place }: State): void {
    $("where").textContent = `${hex(pc)}${place ? `, ${place}` : ""}`;
    if (stopped !== null || !next) {
      $("instruction").textContent = "Finished";
      $("meaning").textContent = `${stopped ?? "There is no instruction here"}. Reset to start again.`;
      $("bits").replaceChildren();
      return;
    }
    $("instruction").textContent = next.text;
    $("meaning").textContent = next.meaning;
    $("bits").replaceChildren(
      ...next.fields.map(({ name, bits }) =>
        el("div", { style: `flex-grow:${bits.length}` }, el("b", {}, bits), el("span", {}, name)),
      ),
    );
  }

  private drawListing(state: State): void {
    const row = (state.pc - this.listingFrom) / 4;
    if (row < 0 || row > LISTING_ROWS - 3) this.listingFrom = Math.max(0x80000000, state.pc - 8);
    const marks = new Set(state.breakpoints);
    $("listing").replaceChildren(
      ...this.emulator.listing(this.listingFrom, LISTING_ROWS).flatMap(([addr, , text, label]) => {
        const here = addr === state.pc && state.stopped === null;
        const line = el(
          "button",
          {
            type: "button",
            class: `line${here ? " here" : ""}${marks.has(addr) ? " mark" : ""}`,
            "data-addr": String(addr),
            "aria-pressed": String(marks.has(addr)),
            title: "Set or remove a breakpoint",
          },
          el("span", {}, hex(addr)),
          el("span", {}, text),
        );
        return label ? [el("div", { class: "label" }, label), line] : [line];
      }),
    );
  }

  private drawRegisters({ regs, last }: State): void {
    const changed = last?.write?.[0];
    $("registers").replaceChildren(
      ...regs.map((value, n) =>
        el(
          "div",
          { class: n === changed ? "changed" : value === 0 ? "zero" : "" },
          el("span", {}, `x${n}`, " ", el("small", {}, ABI_NAMES[n] ?? "")),
          el("b", { title: `${value | 0}` }, hex(value)),
        ),
      ),
    );
  }

  private drawMemory({ regs, last }: State): void {
    const named = ABI_NAMES.indexOf(this.memoryAt);
    const start = named >= 0 ? regs[named] : (this.emulator.find(this.memoryAt) ?? undefined);
    const box = $("memory");
    const from = ((start ?? 0) & ~15) >>> 0;
    const bytes = start === undefined ? new Uint8Array() : this.emulator.memory(from, MEMORY_BYTES);
    if (bytes.length === 0) {
      box.textContent = `There is no memory to show at ${this.memoryAt}.`;
      return;
    }
    const touched = (addr: number): boolean =>
      !!last?.mem && addr >= last.mem.addr && addr < last.mem.addr + last.mem.bytes;
    const width = box.clientWidth < 420 ? 8 : 16;
    const rows: Node[] = [];
    for (let i = 0; i < bytes.length; i += width) {
      const cells = [...bytes.subarray(i, i + width)].map((byte, n) =>
        el("span", touched(from + i + n) ? { class: "touched" } : {}, hex(byte, 2)),
      );
      rows.push(el("div", {}, el("small", {}, hex(from + i)), ...cells));
    }
    box.replaceChildren(...rows);
  }
}
