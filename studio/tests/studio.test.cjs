// Drives the finished page in a real browser and compares it with the apex
// command and the published results. Run it through scripts/studio.py --test.

const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { pathToFileURL } = require("node:url");
const { chromium } = require("playwright");

const ROOT = join(__dirname, "..", "..");
const PAGE = pathToFileURL(join(ROOT, "studio", "apex-studio.html")).href;
const APEX = join(ROOT, "target", "release", process.platform === "win32" ? "apex.exe" : "apex");

const screen = (page) => page.locator("#screen pre").innerText();
const until = (page, text, timeout = 15000) =>
  page.waitForFunction(
    (t) => document.querySelector("#screen pre").textContent.includes(t), text, { timeout });

async function command(page, line) {
  await page.keyboard.type(line);
  await page.keyboard.press("Enter");
}

const tests = {
  async "the operating system boots and answers"(page) {
    await until(page, "Boot complete.");
    await command(page, "echo typed in a browser");
    await until(page, "\ntyped in a browser\n");
    await command(page, "ecko");
    await until(page, "ecko: no such command");
    await page.keyboard.type("ecko");
    await page.keyboard.press("Backspace");
    await page.keyboard.press("Backspace");
    await command(page, "ho fixed");
    await until(page, "\nfixed\n");
  },

  async "a suggestion runs its command"(page) {
    await page.click("#suggestions button:has-text('crash')");
    await until(page, "(crash) stopped: load from an address where nothing exists");
    await command(page, "echo alive");
    await until(page, "\nalive\n");
  },

  async "the scheduler view shows two loops taking turns"(page) {
    await command(page, "spin &");
    await command(page, "spin &");
    await page.waitForFunction(() => {
      const shares = [...document.querySelectorAll(".task")]
        .filter((t) => t.textContent.startsWith("spin"))
        .map((t) => parseInt(t.querySelector(".share").textContent));
      return shares.length === 2 && shares.every((s) => s >= 45 && s <= 55);
    }, null, { timeout: 15000 });
    const bars = await page.locator(".task:has-text('spin') .track i").count();
    assert.ok(bars > 30, `half a second holds about 50 turns, not ${bars}`);
  },

  async "Ctrl-C reaches the guest, by key and by button"(page) {
    for (const press of [() => page.keyboard.press("Control+c"), () => page.click("#interrupt")]) {
      await command(page, "clear");
      await command(page, "spin");
      await page.waitForFunction(() => /^spin/.test(document.querySelector(".running")?.textContent ?? ""));
      await press();
      await until(page, "^C\napex> ");
    }
  },

  async "shutdown switches off and the button switches on"(page) {
    await command(page, "shutdown");
    await page.waitForSelector("#powered-off:not([hidden])");
    assert.match(await page.innerText("#off-reason"), /exited successfully/);
    await page.click("#restart");
    await until(page, "Boot complete.");
    await command(page, "echo again");
    await until(page, "\nagain\n");
  },

  async "stepping shows what the processor really does"(page) {
    await page.click("#to-processor");
    assert.equal(await page.innerText("#instruction"), "addi x5, x0, 100");
    assert.equal(await page.innerText("#meaning"), "Puts the number 100 in x5.");
    const bits = (await page.locator("#bits b").allInnerTexts()).join("");
    assert.equal(parseInt(bits, 2), 0x06400293);
    await page.click("#step");
    assert.equal(await page.innerText(".line.here span:last-child"), "addi x10, x0, 0");
    assert.match(await page.innerText("#registers .changed"), /x5 t0\s*00000064/);
  },

  async "a program ends with the same registers as in the apex command"(page) {
    await page.click("#to-processor");
    await page.selectOption("#rate", "0");
    for (const program of ["sum", "divide", "hello"]) {
      await page.selectOption("#program", program);
      await page.click("#run");
      await page.waitForFunction(() => document.querySelector("#instruction").textContent === "Finished");
      const shown = (await page.locator("#registers b").allInnerTexts()).join(" ");
      const output = require("node:child_process").spawnSync(APEX, ["run", program, "--regs"], { encoding: "utf8" });
      const real = [...output.stderr.matchAll(/x\d+\/\w+ +([0-9a-f]{8})/g)].map((m) => m[1]).join(" ");
      assert.equal(shown, real, program);
      if (program === "hello") {
        assert.equal((await page.innerText("#output")).trim(), output.stdout.replaceAll("\r", "").trim());
      }
    }
  },

  async "a breakpoint stops the program"(page) {
    await page.click("#to-processor");
    await page.selectOption("#rate", "0");
    const line = page.locator(".line", { hasText: "lui x6" });
    await line.click();
    await page.click("#run");
    await page.waitForFunction(() => document.querySelector("#instruction").textContent.startsWith("lui x6"));
    // The loop is over: 5050 is in x10.
    assert.match(await page.innerText("#registers"), /x10 a0\s*000013ba/);
  },

  async "memory can be inspected by register, name and address"(page) {
    await page.click("#to-processor");
    for (const [place, start] of [["main", "80000580"], ["0x80000000", "80000000"], ["ra", "80000030"]]) {
      await page.fill("#address", place);
      await page.keyboard.press("Enter");
      assert.equal(await page.locator("#memory small").first().innerText(), start, place);
    }
    await page.fill("#address", "0x10000000");
    await page.keyboard.press("Enter");
    assert.match(await page.innerText("#memory"), /no memory to show/);
  },

  async "the lab shows the published results"(page) {
    await page.click("#to-lab");
    const rows = readFileSync(join(ROOT, "results", "architecture.csv"), "utf8").trim().split("\n");
    const names = rows[0].split(",");
    let checked = 0;
    for (const row of rows.slice(1)) {
      const r = Object.fromEntries(row.split(",").map((cell, i) => [names[i], cell]));
      if (r.experiment === "breakdown") await page.selectOption("#forwarding", "yes");
      else if (r.setting === "without") await page.selectOption("#forwarding", "no");
      else continue;
      await page.selectOption("#lab-program", r.program);
      const table = await page.innerText("#numbers");
      const number = (name) => table.match(new RegExp(`^${name}\\s+([\\d,]+)`, "m"))[1].replaceAll(",", "");
      assert.equal(number("Cycles"), r.cycles, row);
      assert.equal(number("Lost: data memory"), r.lost_memory, row);
      assert.equal(number("Bytes moved, data cache"), r.data_traffic_bytes, row);
      checked++;
    }
    assert.equal(checked, 10);
  },

  async "each question is answered in one sentence"(page) {
    await page.click("#to-lab");
    const answers = [];
    for (const button of await page.locator("#questions button").all()) {
      await button.click();
      answers.push(await page.innerText("#finding"));
      assert.equal(await page.locator(".run").count(), 2);
    }
    assert.deepEqual(answers, [
      "divide is 1.5 times as fast with the default design as with no forwarding",
      "rows is 3.3 times as fast as columns",
      "collide is 5.1 times as fast with the default design as with a direct-mapped cache",
      "primes is 2.2 times as fast with a write-through cache as with the default design",
    ]);
  },

  async "an impossible design is explained"(page) {
    await page.click("#to-lab");
    await page.selectOption("#cache-size", "512");
    await page.selectOption("#cache-line", "128");
    await page.selectOption("#cache-ways", "8");
    assert.match(await page.innerText("#problem"), /8 ways of 128 bytes do not fit in 512 bytes/);
    await page.click("#defaults");
    assert.ok(await page.isHidden("#problem"));
  },

  async "the pipeline diagram matches the apex command"(page) {
    await page.click("#to-lab");
    await page.selectOption("#lab-program", "collide");
    await page.selectOption("#skip", "start");
    const text = execFileSync(APEX, ["lab", "collide", "--from", "main", "--timeline", "30"], { encoding: "utf8" });
    // Column at which each row begins, in cycles after the first.
    const real = text.split("\n").filter((l) => /^8000/.test(l)).map((l) => (l.indexOf("IF", 36) - 36) / 4);
    const shown = await page.locator(".row").evaluateAll((rows) =>
      rows.map((row) => Number(row.querySelector("i").style.getPropertyValue("--c"))));
    assert.equal(real.length, 30);
    assert.deepEqual(shown, real);
  },

  async "nothing is wider than a phone"(page) {
    await page.setViewportSize({ width: 360, height: 740 });
    for (const view of ["system", "processor", "lab"]) {
      await page.click(`#to-${view}`);
      const width = await page.evaluate(() => document.documentElement.scrollWidth);
      assert.equal(width, 360, view);
    }
  },
};

(async () => {
  const browser = await chromium.launch();
  let failed = 0;
  const run = async ([name, test]) => {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    const errors = [];
    const requests = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
    page.on("request", (r) => /^(https?|wss?):/.test(r.url()) && requests.push(r.url()));
    try {
      await page.goto(PAGE);
      await page.waitForSelector("#view-system:not([hidden])");
      await test(page);
      assert.deepEqual(errors, []);
      assert.deepEqual(requests, [], "the page must not need the internet");
    } catch (error) {
      failed++;
      console.log(`FAILED: ${name}\n${error.message}`);
    }
    await page.close();
  };
  const queue = Object.entries(tests);
  await Promise.all([1, 2, 3].map(async () => {
    for (let next = queue.shift(); next; next = queue.shift()) await run(next);
  }));
  await browser.close();
  const count = Object.keys(tests).length;
  console.log(`Studio: ${count - failed} of ${count} browser tests passed`);
  process.exit(failed ? 1 : 0);
})();
