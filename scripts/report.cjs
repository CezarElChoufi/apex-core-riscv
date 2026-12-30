// Turns the chapters in docs/report into one PDF: docs/APEX-Core-Report.pdf.
//
// Needs: Node.js, `npm ci` in studio/, Playwright, and pdftotext (from Poppler)
// for the page numbers in the table of contents.

const { execFileSync } = require("node:child_process");
const { mkdirSync, readdirSync, readFileSync, writeFileSync } = require("node:fs");
const { createRequire } = require("node:module");
const { join, normalize, relative } = require("node:path");
const { pathToFileURL } = require("node:url");
const { chromium } = require("playwright");

const ROOT = join(__dirname, "..");
const { Marked } = createRequire(join(ROOT, "studio", "package.json"))("marked");
const CHAPTERS = join(ROOT, "docs", "report");
const OUT = join(ROOT, "docs", "APEX-Core-Report.pdf");
const REPOSITORY = "https://github.com/CezarElChoufi/apex-core-riscv/blob/main/";
const FONTS = join(ROOT, "studio", "node_modules", "@fontsource-variable");

const escape = (text) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
const slug = (text) => text.toLowerCase().replace(/[^a-z0-9 -]/g, "").replaceAll(" ", "-");

/** All headings of level 1 and 2, in order: {level, text, id, page}. */
const headings = [];

function chapter(file) {
  const name = file.replace(".md", "");
  // The PDF has one table of contents for everything.
  const source = readFileSync(join(CHAPTERS, file), "utf8")
    .replace(/\*\*Contents\*\*\n\n(?:\d+\. .*\n)+\n/, "");
  const marked = new Marked({
    renderer: {
      heading({ tokens, depth, text }) {
        const id = `${name}-${slug(text)}`;
        if (depth <= 2) headings.push({ level: depth, text: text.replaceAll("`", ""), id });
        return `<h${depth} id="${id}">${this.parser.parseInline(tokens)}</h${depth}>`;
      },
      link({ href, tokens }) {
        const inner = this.parser.parseInline(tokens);
        let target = href;
        if (href.startsWith("#")) target = `#${name}-${href.slice(1)}`;
        else if (/^\d\d-[\w-]+\.md$/.test(href)) target = `#${href.replace(".md", "")}`;
        else if (!/^https?:/.test(href)) {
          target = REPOSITORY + relative(ROOT, normalize(join(CHAPTERS, href))).replaceAll("\\", "/");
        }
        return `<a href="${escape(target)}">${inner}</a>`;
      },
      image({ href, text }) {
        return `<img src="${pathToFileURL(join(CHAPTERS, href)).href}" alt="${escape(text)}">`;
      },
    },
  });
  return `<section id="${name}">${marked.parse(source)}</section>`;
}

function contents() {
  const rows = headings.map(({ level, text, id, page }) =>
    `<li class="l${level}"><a href="#${id}">${escape(text)}</a><span>${page ?? ""}</span></li>`);
  return `<nav><h1 class="plain">Contents</h1><ol>${rows.join("")}</ol></nav>`;
}

const font = (family, name) => `@font-face { font-family: "${family}"; font-weight: 300 900;
  src: url("${pathToFileURL(join(FONTS, name, "files", `${name}-latin-wght-normal.woff2`)).href}"); }`;

const STYLE = `
${font("Red Hat Display", "red-hat-display")}
${font("Red Hat Text", "red-hat-text")}
${font("Red Hat Mono", "red-hat-mono")}
@page { size: A4; margin: 21mm 20mm 20mm;
  @bottom-left { content: "APEX Core"; font: 8.5pt "Red Hat Text"; color: #55618a; }
  @bottom-right { content: counter(page); font: 8.5pt "Red Hat Text"; color: #55618a; } }
@page cover { margin: 0; @bottom-left { content: none; } @bottom-right { content: none; } }
* { box-sizing: border-box; }
body { margin: 0; color: #15203d; font: 10.2pt/1.5 "Red Hat Text", "DejaVu Sans", sans-serif; }
h1, h2, h3 { font-family: "Red Hat Display", sans-serif; color: #0b1f4b; line-height: 1.15; break-after: avoid; }
h1 { font-size: 25pt; margin: 0 0 14pt; break-before: page; }
h2 { font-size: 14.5pt; margin: 20pt 0 6pt; }
h3 { font-size: 11.5pt; margin: 14pt 0 4pt; }
p, ul, ol { margin: 0 0 7.5pt; orphans: 3; widows: 3; }
ul, ol { padding-left: 16pt; }
li { margin-bottom: 2.5pt; }
a { color: #1757ac; text-decoration: none; }
code { font-family: "Red Hat Mono", "DejaVu Sans Mono", monospace; font-size: 0.92em; }
pre { margin: 0 0 9pt; padding: 7pt 9pt; background: #eef1f8; border-radius: 3pt; font-size: 7.6pt; line-height: 1.42; white-space: pre; break-inside: avoid; }
pre code { font-size: inherit; }
table { width: 100%; border-collapse: collapse; margin: 2pt 0 10pt; font-size: 8.9pt; line-height: 1.35; break-inside: avoid; }
th, td { padding: 3.6pt 6pt; border-bottom: 0.6pt solid #c9d0e0; vertical-align: top; text-align: left; }
th { font-weight: 650; color: #0b1f4b; border-bottom: 1pt solid #0b1f4b; }
th:first-child, td:first-child { padding-left: 0; }
th:last-child, td:last-child { padding-right: 0; }
[align="right"] { text-align: right; }
img { display: block; max-width: 100%; max-height: 165mm; margin: 4pt auto 10pt; break-inside: avoid; }
blockquote { margin: 0 0 8pt; padding: 0 0 0 12pt; border-left: 2pt solid #e0115f; font-weight: 600; }
.cover { page: cover; position: relative; width: 210mm; height: 296.9mm; background: #0b1f4b; color: #fff; padding: 34mm 20mm 0; overflow: hidden; }
.cover h1 { break-before: auto; color: #fff; font-size: 58pt; margin: 0 0 8mm; }
.cover p { font-size: 16pt; line-height: 1.4; max-width: 160mm; text-wrap: balance; margin: 0 0 7mm; }
.cover small { font-size: 11pt; color: #b4c0de; }
.cover img { position: absolute; left: 20mm; top: 158mm; width: 170mm; max-width: none; max-height: none; border-radius: 2mm; box-shadow: 0 0 0 0.4mm #33467a; margin: 0; }
nav ol { list-style: none; padding: 0; margin: 0; columns: 2; column-gap: 12mm; font-size: 8.2pt; line-height: 1.25; }
nav li { display: flex; justify-content: space-between; gap: 6pt; margin: 0 0 1.7pt; break-inside: avoid; }
nav a { color: inherit; }
nav .l1 { font-weight: 700; color: #0b1f4b; margin-top: 6pt; font-size: 9pt; break-after: avoid; }
nav span { font-variant-numeric: tabular-nums; }
`;

const COVER = `<div class="cover"><h1>APEX Core</h1>
<p>A computer built in software: processor, operating system, and a laboratory that shows where every cycle goes</p>
<p><small>A project by Cezar El Choufi<br>Built with the AI assistant Claude<br>December 2026</small></p>
<img src="${pathToFileURL(join(ROOT, "docs", "figures", "studio-system.png")).href}" alt="APEX OS in the browser"></div>`;

(async () => {
  const body = readdirSync(CHAPTERS).filter((f) => /^\d\d-.*\.md$/.test(f)).sort().map(chapter).join("\n");
  const build = join(ROOT, "build", "report.html");
  mkdirSync(join(ROOT, "build"), { recursive: true });
  const browser = await chromium.launch();

  const print = async () => {
    writeFileSync(build, `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>APEX Core</title>
<style>${STYLE}</style></head><body>${COVER}${contents()}${body}</body></html>`);
    const page = await browser.newPage();
    await page.goto(pathToFileURL(build).href);
    await page.evaluate(() => document.fonts.ready);
    // Code must never run off the page.
    const wide = await page.evaluate(() => {
      document.body.style.width = "170mm";
      const found = [...document.querySelectorAll("pre")].filter((p) => p.scrollWidth > p.clientWidth + 1);
      document.body.style.width = "";
      return found.map((p) => p.textContent.slice(0, 90));
    });
    if (wide.length) throw new Error(`too wide for the page:\n${wide.join("\n---\n")}`);
    await page.pdf({ path: OUT, preferCSSPageSize: true, printBackground: true, tagged: true, outline: true });
    await page.close();
  };

  // Print once to find out on which page each heading lands, then again with
  // the numbers filled in. The contents take the same space both times.
  await print();
  const plain = (text) => text.normalize("NFKC").replace(/\s+/g, " ").trim();
  const pages = execFileSync("pdftotext", ["-layout", OUT, "-"], { encoding: "utf8", maxBuffer: 1 << 26 })
    .split("\f").map((page) => plain(page));
  let at = pages.findIndex((page, i) => i > 1 && page.startsWith(plain(headings[0].text)));
  for (const heading of headings) {
    const found = pages.findIndex((page, i) => i >= at && page.includes(plain(heading.text)));
    if (found < 0) throw new Error(`no page has the heading ${heading.text}`);
    heading.page = found + 1;
    at = found;
  }
  await print();
  await browser.close();
  console.log(`docs/APEX-Core-Report.pdf: ${pages.length - 1} pages, ${headings.length} headings`);
})();
