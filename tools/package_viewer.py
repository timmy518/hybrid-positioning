"""Package the offline viewer and the local WebAssembly build into one HTML file."""
import base64
import hashlib
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "tools/viewer"
WASM = ROOT / "target/wasm32-unknown-unknown/release/examples/hp_web.wasm"
OUT = ROOT / "target/hybrid-positioning.html"


def digest(data):
    value = hashlib.sha256(data.encode("utf-8")).digest()
    return "'sha256-" + base64.b64encode(value).decode("ascii") + "'"


def main():
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else WASM
    binary = path.read_bytes()
    if not binary.startswith(b"\x00asm\x01\0\0\0"):
        raise SystemExit("expected the local hp_web.wasm build")
    page = (WEB / "index.html").read_text(encoding="utf-8")
    style = (WEB / "viewer.css").read_text(encoding="utf-8")
    names = re.findall(r'<script defer src="([^"]+)"></script>', page)
    if names != ["model.js", "charts.js", "demo.js", "viewer.js"]:
        raise SystemExit("review viewer script list")
    encoded = base64.b64encode(binary).decode("ascii")
    code = ['"use strict"', 'const hpBinary = Uint8Array.from(atob("' + encoded + '"), c => c.charCodeAt(0))']
    sample = (ROOT / "examples/replay/xyz.jsonl").read_text(encoding="utf-8")
    code.append("const hpExample = " + json.dumps(sample))
    for name in ["engine.js", *names]:
        code.append((WEB / name).read_text(encoding="utf-8"))
        page = page.replace(f'<script defer src="{name}"></script>', "")
    script = "\n;\n".join(code)
    if "</script" in script.lower() or "</style" in style.lower():
        raise SystemExit("unsafe HTML boundary")
    page = page.replace("script-src 'self'", f"script-src {digest(script)} 'wasm-unsafe-eval'")
    page = page.replace("style-src 'self'", "style-src " + digest(style))
    page = page.replace('<link rel="stylesheet" href="viewer.css">', f"<style>{style}</style>")
    page = page.replace("</body>", f"<script>{script}</script>\n</body>")
    OUT.parent.mkdir(exist_ok=True, parents=True)
    OUT.write_bytes(page.encode("utf-8"))
    print("Created", OUT, OUT.stat().st_size, "bytes")


if __name__ == "__main__":
    main()
