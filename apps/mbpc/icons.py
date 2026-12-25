# SPDX-License-Identifier: GPL-3.0-only
"""Erzeugt die App-Icons aus den freigegebenen Icon-Dateien (Pillow).

Aufruf: python icons.py
Quelle: $MBPC_ICON_DIR = Logo-Ordner modbusproxy-client (png/ und modbusproxy-client.ico 1:1 kopiert,
        android/ic_launcher_*-432.png = Ebenen des adaptiven Icons, 108 dp)
Ziel: src-tauri/icons/ (Desktop) und src-tauri/icons/android/mipmap-* (von android-init.ps1 übernommen).
Die XML dazu liegt in android/res/mipmap-anydpi-v26/.
"""
import os
import shutil
from pathlib import Path

from PIL import Image

ICON = Path(os.environ["MBPC_ICON_DIR"])  # Ordner mit dem freigegebenen Logo des ModBusProxy Client
ADAPTIV = ICON / "android"  # Ebenen des adaptiven Android-Icons
ZIEL = Path(__file__).resolve().parent / "src-tauri" / "icons"

# Android-Dichte: Launcher 48 dp, Ebenen des adaptiven Icons 108 dp
DICHTEN = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
EBENEN = ("foreground", "background", "monochrome")


def groesse(bild, px):
    return bild if bild.width == px else bild.resize((px, px), Image.LANCZOS)


def main():
    bild = Image.open(ICON / "png" / "modbusproxy-client-1024.png").convert("RGBA")
    ebenen = {e: Image.open(ADAPTIV / f"ic_launcher_{e}-432.png").convert("RGBA") for e in EBENEN}
    ZIEL.mkdir(parents=True, exist_ok=True)
    # Desktop-Größen liegen fertig vor und werden unverändert übernommen
    for name, px in {"32x32.png": 32, "128x128.png": 128, "128x128@2x.png": 256, "icon.png": 512}.items():
        shutil.copyfile(ICON / "png" / f"modbusproxy-client-{px}.png", ZIEL / name)
    shutil.copyfile(ICON / "modbusproxy-client.ico", ZIEL / "icon.ico")
    for dichte, f in DICHTEN.items():
        ordner = ZIEL / "android" / f"mipmap-{dichte}"
        ordner.mkdir(parents=True, exist_ok=True)
        launcher = groesse(bild, round(48 * f))
        launcher.save(ordner / "ic_launcher.png", optimize=True)
        launcher.save(ordner / "ic_launcher_round.png", optimize=True)
        for e, quelle in ebenen.items():
            groesse(quelle, round(108 * f)).save(ordner / f"ic_launcher_{e}.png", optimize=True)
    print("Icons in", ZIEL)


if __name__ == "__main__":
    main()
