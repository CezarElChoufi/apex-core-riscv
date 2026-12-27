// The WebAssembly module, wrapped so that the rest of the page never sees a
// pointer. Everything it reports comes from the same Rust code as the `apex`
// command.

export const TICKS_PER_MS = 10_000;

export const enum Pause {
  Time = 0,
  Steps = 1,
  Breakpoint = 2,
  Finished = 3,
}

export interface State {
  pc: number;
  regs: number[];
  time: number;
  steps: number;
  interrupts: number;
  exceptions: number;
  place: string | null;
  stopped: string | null;
  breakpoints: number[];
  next: {
    word: number;
    text: string;
    meaning: string;
    fields: { name: string; bits: string }[];
  } | null;
  last: {
    pc: number;
    write: [number, number] | null;
    mem: { addr: number; bytes: number; store: boolean } | null;
    event: string | null;
  } | null;
}

export type Line = [addr: number, word: number, text: string, label: string | null];
export type Switch = [time: number, id: number, name: string];

export interface CacheStats {
  reads: number;
  read_misses: number;
  writes: number;
  write_misses: number;
  evictions: number;
  writebacks: number;
  traffic: number;
}

export interface Report {
  instructions: number;
  exceptions: number;
  cycles: number;
  lost: { data: number; control: number; fetch: number; memory: number; execute: number };
  branches: number;
  mispredicted: number;
  icache: CacheStats | null;
  dcache: CacheStats | null;
}

/** pc, text, then the cycle in which it entered IF, ID, EX, MEM and WB. */
export type Row = [number, string, number, number, number, number, number];

export interface Measurement {
  report: Report;
  timeline: Row[];
}

interface Exports {
  memory: WebAssembly.Memory;
  studio_buffer(length: number): number;
  studio_length(): number;
  studio_programs(): number;
  studio_load(): number;
  studio_reset(): void;
  studio_run(until: number, steps: number): number;
  studio_type(): void;
  studio_console(): number;
  studio_state(): number;
  studio_switches(): number;
  studio_listing(addr: number, count: number): number;
  studio_memory(addr: number, count: number): number;
  studio_breakpoint(addr: number): void;
  studio_find(): number;
  studio_measure(): number;
}

export class Emulator {
  private constructor(private readonly wasm: Exports) {}

  /** Each emulator has its own memory, so machines cannot disturb each other. */
  static async create(module: WebAssembly.Module): Promise<Emulator> {
    const instance = await WebAssembly.instantiate(module);
    return new Emulator(instance.exports as unknown as Exports);
  }

  private send(text: string): void {
    const bytes = new TextEncoder().encode(text);
    const at = this.wasm.studio_buffer(bytes.length);
    new Uint8Array(this.wasm.memory.buffer, at, bytes.length).set(bytes);
  }

  private bytes(at: number): Uint8Array {
    // A copy: the original is overwritten by the next call.
    return new Uint8Array(this.wasm.memory.buffer, at, this.wasm.studio_length()).slice();
  }

  private json<T>(at: number): T {
    return JSON.parse(new TextDecoder().decode(this.bytes(at))) as T;
  }

  programs(): [name: string, about: string][] {
    return this.json(this.wasm.studio_programs());
  }

  load(program: string): void {
    this.send(program);
    if (!this.wasm.studio_load()) throw new Error(`no program named ${program}`);
  }

  reset(): void {
    this.wasm.studio_reset();
  }

  run(until: number, steps: number): Pause {
    return this.wasm.studio_run(until, steps);
  }

  type(keys: string): void {
    this.send(keys);
    this.wasm.studio_type();
  }

  console(): string {
    return new TextDecoder("latin1").decode(this.bytes(this.wasm.studio_console()));
  }

  state(): State {
    return this.json(this.wasm.studio_state());
  }

  switches(): Switch[] {
    return this.json(this.wasm.studio_switches());
  }

  listing(addr: number, count: number): Line[] {
    return this.json(this.wasm.studio_listing(addr, count));
  }

  /** Empty if any of it is not RAM. */
  memory(addr: number, count: number): Uint8Array {
    return this.bytes(this.wasm.studio_memory(addr, count));
  }

  toggleBreakpoint(addr: number): void {
    this.wasm.studio_breakpoint(addr);
  }

  /** The address of a symbol or hexadecimal number, or null. */
  find(place: string): number | null {
    this.send(place);
    const addr = this.wasm.studio_find();
    return addr < 0 ? null : addr;
  }

  measure(settings: Record<string, string>): Measurement {
    this.send(Object.entries(settings).map(([name, value]) => `${name}=${value}`).join("\n"));
    const answer = this.json<Measurement | { error: string }>(this.wasm.studio_measure());
    if ("error" in answer) throw new Error(answer.error);
    return answer;
  }
}
