"""Produce a notice bundle from the locked Windows Cargo dependency graph."""
import json
from pathlib import Path
import subprocess
import sys

repo = Path(__file__).resolve().parents[1]
meta = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", "x86_64-pc-windows-msvc"
], cwd=repo))
supplements = repo / "docs" / "licenses"
notices = {}
index = []

def add(name, path):
    text = path.read_text(encoding="utf-8-sig", errors="replace").strip()
    if not text:
        raise ValueError(f"Empty notice for {name}")
    notices.setdefault(text, set()).add(name)

for crate in sorted(meta["packages"], key=lambda c: (c["name"], c["version"])):
    if crate["source"] is None:
        continue
    name = crate["name"]
    title = name + " " + crate["version"]
    root = Path(crate["manifest_path"]).parent
    index.append(f"{title}    {crate['license'] or 'see notices'}")
    files = [p for p in root.iterdir() if p.is_file() and p.name.upper().startswith(
        ("LICENSE", "LICENCE", "COPYING", "NOTICE"))]
    if name in {"ecolor", "egui", "egui-winit", "emath", "epaint", "epaint_default_fonts"}:
        files.append(supplements / "egui.txt")
    if name == "epaint_default_fonts":
        files.extend((root / "fonts").glob("*.txt"))
    if name == "clipboard-win":
        files.append(supplements / "Boost.txt")
    if name == "profiling":
        files.append(supplements / "profiling.txt")
    if name == "egui-phosphor":
        files.append(supplements / "Phosphor.txt")
    if name == "libgit2-sys":
        files.extend([root / "libgit2" / p for p in
                      ("COPYING", "deps/llhttp/LICENSE-MIT", "deps/zlib/LICENSE")])
    if not files:
        raise ValueError(f"Review license for {title}")
    for path in sorted(files):
        add(title, path)

header = ["GitLuneo for Windows", "Third-party notices", "",
          "The Windows Cargo graph includes some build-time tools.",
          "The license of each component applies to that component.", "",
          "SQLite is in the public domain.", "https://sqlite.org/copyright.html", ""]
for text, names in notices.items():
    index.extend(["", "=" * 70, ", ".join(sorted(names)), "", text])
Path(sys.argv[1]).write_text("\n".join(header + index) + "\n", encoding="utf-8")
