"""Writes THIRD-PARTY-NOTICES for the Windows program from `cargo metadata` (no extra tools).

Call: python third-party-notices.py   (from any folder; cargo and the crate sources in the registry are needed,
e.g. after `cargo check` in src-tauri)
Counted are the crates linked into the program for x86_64-pc-windows-msvc (normal dependencies, no build or
dev dependencies), without the own path crates. License texts come from the crate sources in the cargo registry.
"""
import hashlib
import json
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
TAURI = HERE / "src-tauri"
TARGET = "x86_64-pc-windows-msvc"
LICENSE_NAMES = ("license", "licence", "copying", "notice", "copyright", "unlicense")
# license files taken from the crate's repository where the published crate ships none (name or name prefix)
EXTRA = HERE / "third-party-extra"
# texts without a copyright line: a crate without its own file may use the same text from another crate
SHARED_TEXT = ("MPL-2.0", "Apache-2.0")

WEBVIEW2 = """Microsoft Edge WebView2 Runtime
-------------------------------
The program displays its windows with the Microsoft Edge WebView2 Runtime. WebView2 is not part of this
program: it is provided by Windows or downloaded by the installer from Microsoft and is subject to
Microsoft's own license terms (https://developer.microsoft.com/microsoft-edge/webview2/)."""


def metadata():
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET],
        cwd=TAURI, check=True, capture_output=True, text=True, encoding="utf-8",
    ).stdout
    return json.loads(out)


def linked(meta):
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, todo = set(), [root]
    while todo:
        pid = todo.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for d in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    pkgs = {p["id"]: p for p in meta["packages"]}
    return sorted((pkgs[i] for i in seen if pkgs[i]["source"]), key=lambda p: (p["name"].lower(), p["version"]))


def license_files(pkg):
    folder = Path(pkg["manifest_path"]).parent
    files = []
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.lower().startswith(LICENSE_NAMES):
            files.append(f)
    if pkg.get("license_file"):
        f = folder / pkg["license_file"]
        if f.is_file() and f not in files:
            files.append(f)
    return files


def main():
    pkgs = linked(metadata())
    texts, rows, by_license = {}, [], {}
    for p in pkgs:
        refs = []
        files = license_files(p) or [f for f in sorted(EXTRA.glob("*.txt")) if p["name"].startswith(f.stem)]
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").strip()
            key = hashlib.sha256(text.encode()).hexdigest()[:12]
            texts.setdefault(key, (f.name, p["name"], text))
            refs.append(key)
        if refs and len(refs) == 1:
            by_license.setdefault(p.get("license"), refs[0])
        rows.append((p, refs))
    for p, refs in rows:
        if not refs and p.get("license") in SHARED_TEXT and p.get("license") in by_license:
            refs.append(by_license[p["license"]])
    out = [
        "THIRD-PARTY NOTICES",
        "===================",
        "",
        "This program contains the third-party components listed below. Each is used under its own license;",
        "the license texts follow the list (identical texts are printed once and referenced by their id).",
        "",
        WEBVIEW2,
        "",
        f"Rust crates ({len(rows)})",
        "-" * 20,
    ]
    for p, refs in rows:
        lic = p.get("license") or "see license file"
        repo = p.get("repository") or ""
        ref = ", ".join(f"[{r}]" for r in refs) if refs else "(no license file in the crate; license per its manifest)"
        out.append(f"{p['name']} {p['version']} - {lic} - {repo} - {ref}")
        if "MPL" in lic:
            out.append(f"    Source code of this version: https://crates.io/crates/{p['name']}/{p['version']}")
    out += ["", "License texts", "-------------"]
    for key, (fname, first, text) in texts.items():
        out += ["", f"[{key}] {fname} (from {first})", "", text]
    (HERE / "THIRD-PARTY-NOTICES").write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(len(rows), "crates,", len(texts), "license texts")


if __name__ == "__main__":
    main()
