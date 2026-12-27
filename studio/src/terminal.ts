// A small text terminal: just enough of the real thing for APEX OS.

import { $ } from "./dom";

const MAX_LINES = 1000;

export class Terminal {
  private lines: string[] = [""];
  private column = 0;
  /** An escape sequence that has not arrived completely yet. */
  private pending = "";
  private changed = true;

  private readonly screen = $("screen");
  private readonly before = $("text-before");
  private readonly after = $("text-after");
  private readonly keys = $<HTMLTextAreaElement>("keys");

  constructor(private readonly send: (keys: string) => void) {
    // Typing goes to an invisible text field, which also brings up the
    // keyboard on phones.
    this.keys.addEventListener("input", () => {
      const text = this.keys.value.replace(/\r?\n/g, "\r");
      this.keys.value = "";
      if (text) this.send(text);
    });
    this.keys.addEventListener("keydown", (event) => {
      const key = this.special(event);
      if (key === null) return;
      event.preventDefault();
      this.send(key);
    });
    this.screen.addEventListener("click", () => {
      if (!getSelection()?.toString()) this.focus();
    });
  }

  focus(): void {
    this.keys.focus({ preventScroll: true });
  }

  /** Keys that do not simply insert text. */
  private special(event: KeyboardEvent): string | null {
    if (event.key === "Enter") return "\r";
    if (event.key === "Backspace") return "\b";
    if (event.ctrlKey && !event.altKey && !event.metaKey) {
      // Ctrl-C copies if something is selected, as people expect.
      if (event.key === "c" && !getSelection()?.toString()) return "\x03";
      if (event.key === "d") return "\x04";
    }
    return null;
  }

  clear(): void {
    this.lines = [""];
    this.column = 0;
    this.pending = "";
    this.changed = true;
  }

  write(text: string): void {
    if (!text) return;
    this.changed = true;
    for (const c of text) {
      if (this.pending || c === "\x1b") this.escape(c);
      else this.put(c);
    }
    if (this.lines.length > MAX_LINES) this.lines.splice(0, this.lines.length - MAX_LINES);
  }

  private put(c: string): void {
    const last = this.lines.length - 1;
    const line = this.lines[last] ?? "";
    if (c === "\n") this.lines.push("");
    else if (c === "\r") this.column = 0;
    else if (c === "\b") this.column = Math.max(0, this.column - 1);
    else if (c >= " ") {
      this.lines[last] = line.slice(0, this.column) + c + line.slice(this.column + 1);
      this.column++;
    }
  }

  private escape(c: string): void {
    this.pending += c;
    if (this.pending.length === 2 && c !== "[") this.pending = "";
    else if (this.pending.length > 2 && c >= "@") {
      if (this.pending === "\x1b[2J") this.lines = [""];
      if (this.pending === "\x1b[H") this.column = 0;
      this.pending = "";
    }
  }

  render(): void {
    if (!this.changed) return;
    this.changed = false;
    const s = this.screen;
    const follow = s.scrollHeight - s.scrollTop - s.clientHeight < 40;
    const last = this.lines[this.lines.length - 1] ?? "";
    const earlier = this.lines.slice(0, -1).map((line) => line.trimEnd() + "\n").join("");
    this.before.textContent = earlier + last.slice(0, this.column);
    this.after.textContent = last.slice(this.column).trimEnd();
    if (follow) s.scrollTop = s.scrollHeight;
  }

  /** The text on the screen, for tests. */
  get text(): string {
    return this.lines.join("\n");
  }
}
