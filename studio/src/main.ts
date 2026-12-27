import { $ } from "./dom";
import { Emulator } from "./emulator";
import { LabView } from "./lab";
import { ProcessorView } from "./processor";
import { SystemView } from "./system";

const VIEWS = ["system", "processor", "lab"] as const;
type View = (typeof VIEWS)[number];

interface Saved {
  program?: string;
  lab?: Record<string, string>;
}

/** Present when the page runs as a Claude artifact: keeps settings over an update. */
interface Hot {
  data?: Saved;
  snapshot?(save: () => Saved): void;
}

function decodeModule(): Uint8Array<ArrayBuffer> {
  const text = atob($("module").textContent?.trim() ?? "");
  return Uint8Array.from(text, (c) => c.charCodeAt(0));
}

async function start(): Promise<void> {
  const module = await WebAssembly.compile(decodeModule());
  const [first, second, third] = await Promise.all([
    Emulator.create(module),
    Emulator.create(module),
    Emulator.create(module),
  ]);
  const hot = (window as { claude?: { hot?: Hot } }).claude?.hot;
  const saved = hot?.data ?? {};

  const system = new SystemView(first);
  const processor = new ProcessorView(second);
  const lab = new LabView(third);
  if (saved.lab) lab.fill(saved.lab);
  hot?.snapshot?.(() => ({ lab: lab.settings }));

  const views = { system, processor, lab };
  let active: View = "system";
  const select = (): void => {
    const wanted = location.hash.slice(1) as View;
    active = VIEWS.includes(wanted) ? wanted : "system";
    for (const name of VIEWS) {
      $(`view-${name}`).hidden = name !== active;
      $(`to-${name}`).ariaCurrent = name === active ? "page" : null;
    }
    scrollTo(0, 0);
    views[active].show();
  };
  addEventListener("hashchange", select);
  $("loading").remove();
  select();

  // Only the visible view runs, so a hidden one costs nothing.
  const frame = (now: number): void => {
    if (active === "system") system.frame(now);
    if (active === "processor") processor.frame(now);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

start().catch((error: unknown) => {
  const message = error instanceof Error ? error.message : String(error);
  document.getElementById("loading")?.remove();
  $("failure").textContent = `APEX Studio could not start: ${message}`;
  $("failure").hidden = false;
});
