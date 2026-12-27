"""Build APEX Studio into one HTML file that runs without a server.

The result, studio/apex-studio.html, contains everything: the emulator as
WebAssembly, the programs, the fonts and the interface. Open it with a double
click.

With --test, also try it out in a browser and compare it with the apex command.

Needs: cargo with the wasm32-unknown-unknown target, node and npm. The tests also
need Playwright.
"""

import argparse
import base64
import re
import subprocess
import sys

from common import ROOT, build_apex, check, tool

STUDIO = ROOT / "studio"
FONTS = {"Red Hat Display": "red-hat-display", "Red Hat Text": "red-hat-text",
         "Red Hat Mono": "red-hat-mono"}


def encode(path):
    return base64.b64encode(path.read_bytes()).decode()


def font(family, package):
    file = (STUDIO / "node_modules" / "@fontsource-variable" / package / "files"
            / f"{package}-latin-wght-normal.woff2")
    return (f'@font-face{{font-family:"{family}";font-weight:300 900;font-display:swap;'
            f'src:url(data:font/woff2;base64,{encode(file)}) format("woff2")}}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--test", action="store_true")
    args = parser.parse_args()

    target = "wasm32-unknown-unknown"
    check([tool("cargo"), "build", "--quiet", "--profile", "web", "-p", "apex-web",
           "--target", target], cwd=ROOT)
    if not (STUDIO / "node_modules").exists():
        check([tool("npm"), "ci"], cwd=STUDIO)
    npx = tool("npx")
    check([npx, "tsc", "--noEmit"], cwd=STUDIO)
    script = check([npx, "esbuild", "src/main.ts", "--bundle", "--format=esm", "--target=es2022",
                    "--charset=utf8", "--log-level=warning"], cwd=STUDIO)

    parts = {
        "STYLE": "/* Red Hat fonts: The Red Hat Project Authors, SIL Open Font License 1.1 */\n"
                 + "\n".join(font(*f) for f in FONTS.items()) + "\n"
                 + (STUDIO / "style.css").read_text(encoding="utf-8"),
        "MODULE": encode(ROOT / "target" / target / "web" / "apex_web.wasm"),
        "SCRIPT": "\n" + script.replace("</script", r"<\/script"),
    }
    page = (STUDIO / "index.html").read_text(encoding="utf-8")
    page = re.sub(r"/\*(STYLE|MODULE|SCRIPT)\*/", lambda m: parts[m[1]], page)
    out = STUDIO / "apex-studio.html"
    out.write_text(page, encoding="utf-8", newline="\n")
    print(f"studio/apex-studio.html: {out.stat().st_size // 1024} KiB")
    if args.test:
        build_apex()
        sys.exit(subprocess.run([tool("node"), STUDIO / "tests" / "studio.test.cjs"]).returncode)


if __name__ == "__main__":
    main()
