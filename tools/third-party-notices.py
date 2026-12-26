"""Writes THIRD-PARTY-NOTICES of the mbp program (free edition) from `cargo metadata` (no extra tools).

Call: python3 tools/third-party-notices.py   (from any folder; cargo and the crate sources in the registry are
needed, e.g. after `cargo build`). Counted are the crates of mbp-core, mbp-web and mbp-server without the Cargo
feature "pro", for all target platforms, normal and build dependencies (no dev dependencies), without own path
crates. License texts come from the crate sources in the cargo registry.
"""
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
START = ("mbp-core", "mbp-web", "mbp-server")
LICENSE_NAMES = ("license", "licence", "copying", "notice", "copyright", "unlicense")

HEAD = """THIRD-PARTY NOTICES
===================

MBP (ModBusProxy), free edition, contains the following third-party Rust crates. This list covers
the crates that are built into the mbp program (packages mbp-core, mbp-web and mbp-server, without
the Cargo feature "pro"), for all target platforms, including build-time crates.

Where a crate is offered under a choice of licenses ("A OR B"), MBP uses it under the MIT license
if MIT is one of the choices, otherwise under the first license listed. The license and notice
files shipped with each crate are reproduced in full in the section "License texts" below; identical
texts are printed once and referenced as [Tn].

The apps under apps/ (desktop app and MBPC) have their own notices.

Crates
------
"""


def crates():
    # `cargo tree` with -p unifies features only over these packages (cargo metadata would add the
    # Pro crates that another workspace member switches on)
    tree = subprocess.run(["cargo", "tree", "-e", "normal,build", "--target", "all", "--prefix", "none", "--format", "{p}"]
                          + [a for s in START for a in ("-p", s)], cwd=ROOT, check=True, capture_output=True, text=True,
                          encoding="utf-8").stdout
    wanted = {tuple(line.split(" ")[:2]) for line in tree.splitlines() if line.strip()}
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=ROOT, check=True,
                                     capture_output=True, text=True, encoding="utf-8").stdout)
    pkgs = [p for p in meta["packages"] if p["source"] and (p["name"], "v" + p["version"]) in wanted]
    return sorted(pkgs, key=lambda p: (p["name"].lower(), p["version"]))


def license_files(pkg):
    folder = Path(pkg["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(LICENSE_NAMES)]
    if pkg.get("license_file"):
        f = folder / pkg["license_file"]
        if f.is_file() and f not in files:
            files.append(f)
    return files


def main():
    texts, out = {}, [HEAD]
    for p in crates():
        refs = []
        for f in license_files(p):
            text = f.read_text(encoding="utf-8", errors="replace").strip()
            key = hashlib.sha256(text.encode()).hexdigest()
            if key not in texts:
                texts[key] = (f"T{len(texts) + 1}", f.name, text)
            refs.append(f"{f.name} [{texts[key][0]}]")
        out.append(f"{p['name']} {p['version']}")
        out.append(f"  License: {p.get('license') or 'see license file'}")
        if p.get("repository"):
            out.append(f"  Source: {p['repository']}")
        out.append("  License files: " + (", ".join(refs) if refs else "none in the crate; license per its manifest"))
        out.append("")
    out += ["License texts", "-------------"]
    for tid, fname, text in texts.values():
        out += ["", f"==== [{tid}] ({fname}) ====", "", text]
    (ROOT / "THIRD-PARTY-NOTICES").write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(len(out), "lines,", len(texts), "license texts")


if __name__ == "__main__":
    main()
