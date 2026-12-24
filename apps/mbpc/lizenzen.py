# SPDX-License-Identifier: GPL-3.0-only
"""Erzeugt THIRD-PARTY-NOTICES aus den Rust-Crates, die in die Android-App gehen, und dem Android-Abschnitt.

Aufruf: python lizenzen.py  (im Ordner apps/mbpc; braucht nur cargo, kein Netz, wenn die Crates im Cache liegen)
- Crates: `cargo tree` je Android-Ziel, nur normale Abhängigkeiten ohne Proc-Macros (die laufen nur beim Bauen).
- Lizenztexte: LICENSE*/COPYING*/NOTICE* aus dem Crate-Ordner in ~/.cargo/registry. Gleiche Texte stehen einmal
  im Anhang und werden je Crate über ihre Nummer genannt. Fehlt ein Text, nimmt das Skript den SPDX-Standardtext
  aus dem Anhang, sofern er schon von einem anderen Crate vorliegt.
- Android-Seite: android/android-lizenzen.txt (von Hand gepflegt, mit android/lizenzen.ps1 auf dem Build-Rechner prüfen).
"""
import hashlib
import json
import re
import subprocess
from pathlib import Path

HIER = Path(__file__).resolve().parent
TAURI = HIER / "src-tauri"
ZIELE = ["aarch64-linux-android", "armv7-linux-androideabi", "i686-linux-android", "x86_64-linux-android"]
DATEIMUSTER = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)", re.I)
# Copyright-Zeilen aus den Lizenztexten: nur echte Vermerke, keine Sätze der Lizenz („copyright license to …“,
# „(c) You must retain …“) und keine Vorlagen mit Platzhaltern („Copyright [yyyy] [name …]“)
VERMERK = re.compile(r"^\s*(Copyright\b|©|\([cC]\)\s*\d)")
VORLAGE = re.compile(r"[\[{<]\s*(yyyy|year)", re.I)


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=TAURI, check=True, capture_output=True, text=True,
                          encoding="utf-8").stdout


def crates():
    namen = set()
    for ziel in ZIELE:
        aus = cargo("tree", "--target", ziel, "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}")
        for zeile in aus.splitlines():
            teile = zeile.split()
            if len(teile) >= 2 and teile[0] != "mbpc":
                namen.add((teile[0], teile[1].lstrip("v")))
    return namen


def normal(text):
    return re.sub(r"\s+", " ", text).strip()


def main():
    meta = json.loads(cargo("metadata", "--format-version", "1", "--locked"))
    pakete = {(p["name"], p["version"]): p for p in meta["packages"]}
    texte = {}        # Hash -> (Nummer, Titel, Text)
    nach_lizenz = {}  # SPDX-Kennung (einzeln) -> Nummer eines Standardtexts
    eintraege = []
    for name, version in sorted(crates()):
        p = pakete[(name, version)]
        ordner = Path(p["manifest_path"]).parent
        lizenz = p.get("license") or "siehe Lizenzdatei"
        nummern = []
        for datei in sorted(f for f in ordner.iterdir() if f.is_file() and DATEIMUSTER.match(f.name)):
            text = datei.read_text(encoding="utf-8", errors="replace").strip()
            h = hashlib.sha256(normal(text).encode()).hexdigest()
            if h not in texte:
                texte[h] = (len(texte) + 1, f"{name} {version}: {datei.name}", text)
            nummern.append(texte[h][0])
            if datei.name.upper().endswith(("APACHE", "APACHE-2.0", "APACHE2")) or "Apache License" in text[:200]:
                nach_lizenz.setdefault("Apache-2.0", texte[h][0])
        copyright = sorted({z.strip() for h in nummern for z in [*texte_nach_nummer(texte, h).splitlines()]
                            if VERMERK.match(z) and not VORLAGE.search(z)})
        eintraege.append((name, version, lizenz, p.get("repository") or "", p.get("authors") or [], copyright, nummern))

    zeilen = [
        "THIRD-PARTY-NOTICES – ModBusProxy Client",
        "",
        "ModBusProxy Client selbst steht unter der GPL-3.0 (siehe LICENSE). Die App enthält die folgenden Komponenten Dritter",
        "unter ihren eigenen Lizenzen.",
        "",
        "=" * 100,
        "TEIL 1: Rust-Crates (im nativen Teil der App, alle Android-Ziele)",
        "=" * 100,
        "",
    ]
    for name, version, lizenz, repo, autoren, copyright, nummern in eintraege:
        zeilen.append(f"{name} {version}")
        zeilen.append(f"  Lizenz: {lizenz}")
        if repo:
            zeilen.append(f"  Quelle: {repo}")
        if "MPL" in lizenz:
            zeilen.append(f"  Quellcode dieser Version: https://crates.io/crates/{name}/{version}" + (f" (Repository: {repo})" if repo else ""))
        if autoren:
            zeilen.append(f"  Autoren: {', '.join(autoren)}")
        for c in copyright:
            zeilen.append(f"  {c}")
        if not nummern:
            # ohne eigene Lizenzdatei: Text eines Crates aus derselben Quelle, sonst mit derselben Lizenz
            gleich = next((e for e in eintraege if e[6] and repo and e[3] == repo and e[2] == lizenz), None) or next(
                (e for e in eintraege if e[6] and e[2] == lizenz), None)
            if gleich:
                nummern = gleich[6]
            elif "Apache-2.0" in lizenz and "Apache-2.0" in nach_lizenz:
                nummern = [nach_lizenz["Apache-2.0"]]
        zeilen.append(f"  Lizenztext: {', '.join(f'[{n}]' for n in nummern) if nummern else 'Standardtext der genannten SPDX-Lizenz'}")
        zeilen.append("")

    zeilen += ["=" * 100, "TEIL 2: Android", "=" * 100, ""]
    # Zeilen mit „#“ sind Notizen für die Pflege der Datei und kommen nicht in die App
    android = (HIER / "android" / "android-lizenzen.txt").read_text(encoding="utf-8").splitlines()
    zeilen.append("\n".join(z for z in android if not z.startswith("#")).strip())
    zeilen += ["", "=" * 100, "ANHANG: Lizenztexte", "=" * 100, ""]
    for nummer, titel, text in sorted(texte.values()):
        zeilen += [f"[{nummer}] {titel}", "-" * 100, text, ""]
    (HIER / "THIRD-PARTY-NOTICES").write_text("\n".join(zeilen) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(eintraege)} Crates, {len(texte)} Lizenztexte")


def texte_nach_nummer(texte, nummer):
    return next(t for n, _, t in texte.values() if n == nummer)


if __name__ == "__main__":
    main()
