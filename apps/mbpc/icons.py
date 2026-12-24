# SPDX-License-Identifier: GPL-3.0-only
"""Erzeugt die App-Icons aus den freigegebenen Icon-Dateien (Pillow).

Aufruf: python icons.py
Quellen: $MBP_ICON_DIR/mbp-icon-1024.png (Desktop, Android vor 8.0) und
         $MBPC_ICON_DIR/ic_launcher_*-432.png (adaptives Icon, 108 dp)
Ziel: src-tauri/icons/ (Desktop) und src-tauri/icons/android/mipmap-* (von android-init.ps1 übernommen).
Die XML dazu liegt in android/res/mipmap-anydpi-v26/.
"""
import os
from pathlib import Path

from PIL import Image

ICON = Path(os.environ["MBP_ICON_DIR"])  # Ordner mit dem freigegebenen Programm-Icon
ADAPTIV = Path(os.environ["MBPC_ICON_DIR"])  # Ordner mit den Ebenen des adaptiven Android-Icons
ZIEL = Path(__file__).resolve().parent / "src-tauri" / "icons"

# Android-Dichte: Launcher 48 dp, Ebenen des adaptiven Icons 108 dp
DICHTEN = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
EBENEN = ("foreground", "background", "monochrome")


def groesse(bild, px):
    return bild if bild.width == px else bild.resize((px, px), Image.LANCZOS)


def main():
    bild = Image.open(ICON / "mbp-icon-1024.png").convert("RGBA")
    ebenen = {e: Image.open(ADAPTIV / f"ic_launcher_{e}-432.png").convert("RGBA") for e in EBENEN}
    ZIEL.mkdir(parents=True, exist_ok=True)
    for name, px in {"32x32.png": 32, "128x128.png": 128, "128x128@2x.png": 256, "icon.png": 512}.items():
        groesse(bild, px).save(ZIEL / name, optimize=True)
    bild.save(ZIEL / "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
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
