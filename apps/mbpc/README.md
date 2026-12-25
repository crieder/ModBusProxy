# ModBusProxy Client (MBPC)

<img src="docs/logo/modbusproxy-client-128.png" alt="ModBusProxy-Client-Logo" width="96" height="96">

SPDX-License-Identifier: GPL-3.0-only (Text in `LICENSE`)

Reine Fernsteuerung für einen laufenden MBP, Tauri 2, Ziel zuerst Android, iOS später. Kein eigener Proxy, keine
Abhängigkeit auf `mbp-core`. Geht mit allen Server-Varianten: 1.4.x (`mdp-modbus-proxy`), 1.5.x (Python-Container)
und 2.x (Rust-Container, Windows-App), weil die App nur die Steuerseite lädt, die der Server selbst ausliefert.

Ablauf:
Startbildschirm „Mit MBP verbinden“ → Adresse (`host:port`, IPv4, Hostname, `[IPv6]:port`, `http://` wird entfernt,
ohne Port gilt `:1500`) → Prüfung `GET http://<adresse>/api/status` mit 8 s Zeitlimit im Rust-Teil (der MBP sendet
keine CORS-Kopfzeilen; `service` muss auf `-modbus-proxy` enden) → die Adresse rückt an die Spitze von „Zuletzt
verbunden“ (localStorage, höchstens 5, mit Zeitpunkt und erkannter Variante) → die Steuerseite öffnet sich im selben
Webview. Beim App-Start verbindet die App direkt mit der letzten Adresse. Zurück: Android-Zurück-Geste auf der
obersten Seite der Steuerseite; auf dem Rechner ein kleiner Knopf ← unten links. Die Steuerseite darf keine
App-Befehle aufrufen (Capability nur für den lokalen Ursprung).

## Eine Stelle je Sache

- **Name:** `produkt.json` (`name` = „ModBusProxy Client“, `kurz` = internes Kürzel „MBPC“, `id`, `version`, `quell_tag` für den
  Quellcode-Link) für UI-Texte (`{name}`), Info-Bereich und Fenstertitel.
  Zweite Stelle: `src-tauri/tauri.conf.json` (`productName`, `identifier`, `version`), weil Tauri dort feste Werte
  braucht (daraus wird auch `app_name` auf Android); `build.rs` bricht ab, wenn beide nicht übereinstimmen.
- **Texte:** `ui/texte.js`. Rust liefert nur Fehlercodes (`format`, `keine_antwort`, `kein_mbp`, `kein_netz`).
- **Farben und Maße:** `ui/app.css` unter `:root`; für Android dieselben Namen in `android/res/values*/mbpc_colors.xml`.
- **Variantenerkennung:** `ui/erkennung.js` (reine Funktion `erkennen(status)` → `{mbp, variante, version, pro}`).

## Dateien

- `ui/` Startbildschirm (Vanilla HTML/CSS/JS, kein npm), `ui/icon.svg` = freigegebenes Icon, unverändert.
- `src-tauri/` Rust-Teil: Befehle `produkt`, `pruefen` in `src/lib.rs`.
- `icons.py` übernimmt die Desktop-Icons unverändert und erzeugt die Ebenen des adaptiven Android-Icons
  (Vordergrund, Hintergrund, Monochrom) je Dichte, alles aus dem Logo-Ordner `modbusproxy-client` in der Umgebungsvariable
  `MBPC_ICON_DIR` (`png/`, `modbusproxy-client.ico`, `android/ic_launcher_*-432.png`);
  `android/res/mipmap-anydpi-v26/` verweist darauf.
- `android/android-init.ps1` legt `src-tauri/gen/android` an (`cargo tauri android init`) und passt es an:
  Farben, Klartext-HTTP (network security config + `usesCleartextTraffic` auch im Release), System-Leisten, Icons,
  `uiMode` in `configChanges` (Wechsel hell/dunkel ohne Neuaufbau, der Verlauf für die Zurück-Geste bleibt) und die
  eigene `android/MainActivity.kt`: Edge-to-Edge mit Abständen aus den WindowInsets; Farben und Symbolfarbe der
  System-Leisten meldet jede Seite über `LEISTEN_SKRIPT` (`src/lib.rs`, nach jedem Seitenaufruf).
- `tests/` node-Tests der Erkennung mit zwei reduzierten Fixtures (1.5.5 und 2.0.0).

## Info-Bereich und Lizenzen

- Link „Info“ unten auf dem Startbildschirm: Name, Version, Copyright, GPL-Hinweis, Lizenztext (`LICENSE`),
  Quellcode (`https://github.com/crieder/ModBusProxy/tree/<quell_tag>`), Drittlizenzen (`THIRD-PARTY-NOTICES`),
  Platz für „Datenschutz“ (folgt). `LICENSE` und `THIRD-PARTY-NOTICES` sind in die App eingebettet (Befehl `lizenztext`).
- `THIRD-PARTY-NOTICES` erzeugt `python lizenzen.py` (Rust-Crates aller Android-Ziele aus `cargo tree`/`cargo metadata`,
  Lizenztexte aus `~/.cargo/registry`) plus `android/android-lizenzen.txt`. Nach jeder Änderung an den
  Abhängigkeiten neu erzeugen.
- Android-Bibliotheken: Der Abschnitt in `android/android-lizenzen.txt` ist vorläufig. Nach `android-init.ps1`
  listet `android/lizenzen.ps1` die echten Gradle-Abhängigkeiten (releaseRuntimeClasspath); dann die Datei abgleichen
  und `lizenzen.py` erneut laufen lassen.

## Nutzungsstatistik

- `src-tauri/src/statistik.rs`: beim Start im Hintergrund und danach alle 3 h `POST
  https://software.solutions.foryou.at/mbpc/ping/v1/melden` mit `produkt`, `installation` (16 Zufallsbytes hex),
  `version` (aus `produkt.json`) und `laufzeit_min` (Minuten seit der letzten Meldung in diesem Lauf, 0..20160).
  Zeitlimit 5 s, Antworten werden nicht ausgewertet.
- Schalter „Nutzungsstatistik senden“ im Info-Bereich (Standard an). Aus: einmal `…/loeschen`, Kennung verworfen;
  ohne Netz holt der nächste Start die Löschbitte nach. Wieder an: neue Kennung.
- Zustand in `<app_data_dir>/statistik.json`, getrennt von den Serveradressen (localStorage).
- Im Rust-Teil statt per fetch, weil Kennung und Zustand ohnehin in den App-Datenordner gehören und so keine
  CSP-Ausnahme und keine CORS-Freigabe am Server nötig sind. HTTPS mit ureq 3 + rustls (ring, webpki-roots),
  ohne OpenSSL und ohne aws-lc (kein cmake für Android).
- Datenschutzerklärung DE/EN in `ui/texte.js` (`dse_de`, `dse_en`), angezeigt unter „Info › Datenschutz“ in der
  Sprache der App (`<html lang>`), nicht der Systemsprache.

## Prüfen und bauen

- `node --test tests` (in `apps/mbpc`), `cargo test` bzw. `cargo check` in `src-tauri`.
- Android: tauri-cli 2, JDK 17, Android SDK 34 + NDK 27 (`ANDROID_HOME`, `NDK_HOME`), `rustup target add
  aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`, dann
  `android/android-init.ps1` und `cargo tauri android build --debug` (Debug-Signatur).
