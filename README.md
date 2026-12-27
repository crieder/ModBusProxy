# MBP – ModBusProxy

<img src="docs/logo/modbusproxy-128.png" alt="ModBusProxy-Logo" width="96" height="96">

[Deutsch](#deutsch) · [English](#english)

## Deutsch

MBP ist ein Modbus-TCP-Proxy für Smarthome-Systeme. Er hält je Gerät (Wechselrichter, Speicher, Zähler) genau eine dauerhafte Verbindung und lässt bis zu drei Smarthome-Systeme darüber lesen und schreiben. Sie können so dasselbe Gerät abfragen, ohne sich gegenseitig zu stören.

Der Quelltext ist offen (PolyForm Shield 1.0.0). Das ist keine Open-Source-Lizenz, siehe [Lizenzen](#lizenzen).

### Funktionen der freien Ausgabe

- Eine Verbindung je Gerät, Anfragen strikt nacheinander, kurzer Zwischenspeicher und Zusammenfassen gleicher Leseanfragen.
- Erkennung der Smarthome-Systeme an ihrer IP-Adresse, mit Ersatzwerten, wenn ein Gerät kurz nicht antwortet.
- Schreibschutz: Schreiben nur auf freigegebene Register (Allow-List), nur bei Geräten, die als beschreibbar markiert sind, und nur mit eingeschaltetem Schreibschalter.
- Schreibrecht je Gerät für höchstens ein Smarthome-System (Priorität). Alle anderen Systeme lesen nur.
- Steuerseite im Browser (in der Beispielkonfiguration Port 1500) mit Status, Einstellungen, Registerübersicht und Export, dazu eine Status-Schnittstelle (`/api/status`).
- Ausfall-Statistik und Latenz je Gerät, als CSV-Datei je Tag.
- Demo-Modus mit plausiblen Testwerten und Netzladung von Hand für Speicher.
- Moduldatenbank: durchsuchbare Liste von PV-Modulen, die Du selbst lädst oder als Datei (CSV, Excel) importierst. Die Moduldatenbank enthält keine Daten der California Energy Commission (CEC). Wer die CEC-Modulliste nutzen möchte, lädt sie im Programm selbst direkt bei der CEC herunter, auf Knopfdruck oder auf Wunsch automatisch. Dafür gelten die Nutzungsbedingungen der CEC.

### Grenzen der freien Ausgabe

- Höchstens 3 Geräte. Mehrere Speicher im Verbund zählen als ein Gerät. Eingetragene, aber deaktivierte Geräte zählen mit.
- Höchstens 3 Smarthome-Systeme.
- Je Gerät darf höchstens ein System schreiben.
- Mehr Geräte und weitere Funktionen gibt es in einer getrennten Erweiterung. Sie ist nicht Teil dieses Repositorys.

### Installation mit Docker

1. Image bauen: `docker build -f docker/Dockerfile -t mbp:2.0.0 .`
2. Im Ordner `docker/` die Datei `mbp.beispiel.json` nach `config/mbp.json` kopieren und Geräte, Systeme und erlaubte Netze (`admin_nets`) anpassen.
3. Starten: `docker compose -f docker/compose.yaml up -d`
4. Steuerseite öffnen: `http://<Host>:1500/`

Die Vorlage [`docker/compose.yaml`](docker/compose.yaml) nutzt `network_mode: host`, weil MBP die Smarthome-Systeme an ihrer IP-Adresse erkennt. Die Konfiguration wird nur gelesen (`/config`), Einstellungen und Statistik liegen in `/data`.

Bedienen darf nur, wer aus einem erlaubten Netz kommt. Zusätzlich lehnt MBP Bedienungen ab, die eine fremde Webseite im Browser auslöst. Als eigene Adresse gelten IP-Adressen, Namen ohne Punkt und Namen auf `.local`, `.lan`, `.internal`, `.home.arpa` und `.fritz.box` (z. B. `nas.fritz.box`). Erreichst Du die Steuerseite über einen Reverse Proxy oder eine eigene Domain, trag den Namen ohne Port in `allowed_hosts` ein, z. B. `"allowed_hosts": ["mbp.example.org"]`. Ist ein Name nicht eingetragen, sagt die Steuerseite beim Schalten, welcher Name fehlt; öffne ModBusProxy dann über die IP-Adresse oder trag den Namen ein. Loxone, ioBroker und Skripte sind davon nicht betroffen.

### Windows-App

[`apps/mbp-desktop`](apps/mbp-desktop) ist MBP als Windows-Programm. Der Proxy läuft im Programm selbst, die Steuerseite öffnet sich im Fenster, und ein Symbol im Infobereich zeigt den Zustand. Bauen mit tauri-cli 2: `cargo tauri build` im Ordner `apps/mbp-desktop/src-tauri`.

Die Windows-App fragt beim Start und einmal am Tag nur die aktuelle Versionsnummer ab (`/mbp/version.json`, ohne Kennung) und zeigt bei einer neueren Version einen Hinweis mit Link zur Produktseite. Heruntergeladen wird nichts. Abschalten in den Einstellungen („Nach neuen Versionen suchen“) oder mit `MBP_UPDATEPRUEFUNG=aus`. Im Docker-Betrieb fragt MBP nie nach.

### ModBusProxy Client (MBPC) – Fernsteuerung für Android

[`apps/mbpc`](apps/mbpc) ist ModBusProxy Client, eine schlanke App zur Fernsteuerung eines laufenden MBP, zuerst für Android. Sie hat keinen eigenen Proxy: Du gibst die Adresse deines MBP ein, die App prüft sie und öffnet die Steuerseite des Servers. ModBusProxy Client steht unter der GPL-3.0. Hinweise zum Bauen stehen in [`apps/mbpc/README.md`](apps/mbpc/README.md).

### Aufbau

| Crate | Inhalt |
|---|---|
| `crates/mbp-core` | Modbus-TCP-Codec, Geräte-Engine (Zwischenspeicher, Zusammenfassen, strikte Reihenfolge), Allow-List, Priorität, Demo, Statistik, Latenz, Einstellungen, Grenzen der Ausgabe |
| `crates/mbp-web` | HTTP für Status, Export und Bedienung (`/api/...`, Alias `/api/v1/...`) |
| `crates/mbp-server` | Programm für Docker (`MBP_CONFIG`, Standard `/config/mbp.json`) |

Name, Kürzel und technische Kennung stehen nur in `produkt.toml`.

### Bauen und testen

```
cargo test -p mbp-core -p mbp-web -p mbp-server
cargo build --release -p mbp-server
```


Das Linux-Programm entsteht im mehrstufigen Docker-Build (`docker/Dockerfile`, `rust:1-alpine` mit gcc). Das fertige Image enthält nur das statische Programm.

### Hinweis zu SolarEdge

MBP ist ein unabhängiges Projekt und nicht mit SolarEdge Technologies verbunden. Der Name SolarEdge dient nur als Hinweis auf die Kompatibilität. Die freie Ausgabe spricht Wechselrichter nur lokal über Modbus TCP an und meldet sich bei keinem Herstellerportal an. Software, die sich mit dem Zugang der Web-App beim Monitoring-Portal des Herstellers anmeldet, kann gegen dessen Nutzungsbedingungen verstoßen. Das Risiko, etwa eine Sperre des Kontos, trägt der Nutzer.

### Beiträge

Fehlermeldungen und Vorschläge sind als Issue willkommen. Für Pull Requests gilt die Beitragserklärung in [CONTRIBUTING.md](CONTRIBUTING.md).

### Lizenzen

Dieses Repository enthält Teile unter verschiedenen Lizenzen. MBP (alle Dateien außer apps/mbpc) steht unter PolyForm Shield 1.0.0, siehe LICENSE. Das ist keine Open-Source-Lizenz. ModBusProxy Client (apps/mbpc) steht unter der GPL-3.0, siehe apps/mbpc/LICENSE. Name und Logo von MBP und ModBusProxy Client stehen unter keiner dieser Lizenzen, siehe LOGO-LICENSE.txt. Rechtliche Hinweise stehen in NOTICE, fremde Komponenten in THIRD-PARTY-NOTICES.

Dateien: [LICENSE](LICENSE), [apps/mbpc/LICENSE](apps/mbpc/LICENSE), [LOGO-LICENSE.txt](LOGO-LICENSE.txt), [NOTICE](NOTICE), [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).

## English

MBP is a Modbus TCP proxy for smart home systems. It keeps exactly one persistent connection per device (inverter, storage, meter) and lets up to three smart home systems read and write through it. They can poll the same device without getting in each other's way.

The source code is available (PolyForm Shield 1.0.0). This is not an open source license, see [Licenses](#licenses).

### Features of the free edition

- One connection per device, requests handled strictly one after another, a short cache and merging of identical read requests.
- Smart home systems are recognized by their IP address, with fallback values when a device briefly does not answer.
- Write protection: writes only to allowed registers (allow list), only on devices marked as writable, and only with the write switch on.
- Write access per device for at most one smart home system (priority). All other systems can only read.
- Control page in the browser (port 1500 in the sample configuration) with status, settings, register overview and export, plus a status interface (`/api/status`).
- Failure statistics and latency per device, as one CSV file per day.
- Demo mode with plausible test values, and manual grid charging for storage systems.
- Module database: a searchable list of PV modules that you download yourself or import as a file (CSV, Excel). The module database contains no data from the California Energy Commission (CEC). If you want to use the CEC module list, the program downloads it for you directly from the CEC, on request or automatically if you turn that on. The CEC's conditions of use apply.

### Limits of the free edition

- At most 3 devices. Several storage units in one cluster count as one device. Devices that are configured but disabled count too.
- At most 3 smart home systems.
- At most one system may write to each device.
- More devices and further features are available in a separate extension. It is not part of this repository.

### Installation with Docker

1. Build the image: `docker build -f docker/Dockerfile -t mbp:2.0.0 .`
2. In the `docker/` folder, copy `mbp.beispiel.json` to `config/mbp.json` and adjust devices, systems and allowed networks (`admin_nets`).
3. Start: `docker compose -f docker/compose.yaml up -d`
4. Open the control page: `http://<host>:1500/`

The template [`docker/compose.yaml`](docker/compose.yaml) uses `network_mode: host` because MBP recognizes the smart home systems by their IP address. The configuration is mounted read-only (`/config`); settings and statistics are kept in `/data`.

Only callers from an allowed network may operate MBP. In addition, MBP refuses actions triggered by a foreign website in the browser. IP addresses, names without a dot and names ending in `.local`, `.lan`, `.internal`, `.home.arpa` and `.fritz.box` (e.g. `nas.fritz.box`) count as its own address. If you reach the control page through a reverse proxy or your own domain, add the name without port to `allowed_hosts`, e.g. `"allowed_hosts": ["mbp.example.org"]`. If a name is not listed, the control page tells you which name is missing when you switch something; open ModBusProxy by its IP address or add the name. Loxone, ioBroker and scripts are not affected.

### Windows app

[`apps/mbp-desktop`](apps/mbp-desktop) is MBP as a Windows program. The proxy runs inside the program, the control page opens in its window, and an icon in the notification area shows the status. Build with tauri-cli 2: `cargo tauri build` in `apps/mbp-desktop/src-tauri`.

The Windows app fetches only the current version number at startup and once a day (`/mbp/version.json`, no ID) and shows a hint with a link to the product page if a newer version exists. Nothing is downloaded. Turn it off in the settings (“Check for new versions”) or with `MBP_UPDATEPRUEFUNG=aus`. In Docker, MBP never checks.

### ModBusProxy Client (MBPC) – remote control for Android

[`apps/mbpc`](apps/mbpc) is ModBusProxy Client, a lightweight app to remote-control a running MBP, for Android first. It has no proxy of its own: you enter the address of your MBP, the app checks it and opens the server's control page. ModBusProxy Client is licensed under the GPL-3.0. Build notes are in [`apps/mbpc/README.md`](apps/mbpc/README.md).

### Structure

| Crate | Contents |
|---|---|
| `crates/mbp-core` | Modbus TCP codec, device engine (cache, merging, strict ordering), allow list, priority, demo, statistics, latency, settings, edition limits |
| `crates/mbp-web` | HTTP for status, export and control (`/api/...`, alias `/api/v1/...`) |
| `crates/mbp-server` | Program for Docker (`MBP_CONFIG`, default `/config/mbp.json`) |

The name, short name and technical ID are defined only in `produkt.toml`.

### Build and test

```
cargo test -p mbp-core -p mbp-web -p mbp-server
cargo build --release -p mbp-server
```

The Linux program is built in the multi-stage Docker build (`docker/Dockerfile`, `rust:1-alpine` with gcc). The final image contains only the static program.

### Note on SolarEdge

MBP is an independent project and is not affiliated with SolarEdge Technologies. The SolarEdge name is used only to describe compatibility. The free edition talks to inverters only locally via Modbus TCP and does not sign in to any manufacturer portal. Software that signs in to the manufacturer's monitoring portal using the access of its web app may violate the manufacturer's terms of use. You bear the risk, for example an account suspension.

### Contributing

Bug reports and suggestions are welcome as issues. Pull requests are subject to the contributor agreement in [CONTRIBUTING.md](CONTRIBUTING.md).

### Licenses

This repository contains parts under different licenses. MBP (all files except apps/mbpc) is licensed under PolyForm Shield 1.0.0, see LICENSE. This is not an open source license. ModBusProxy Client (apps/mbpc) is licensed under the GPL-3.0, see apps/mbpc/LICENSE. The MBP and ModBusProxy Client names and logos are not covered by either license, see LOGO-LICENSE.txt. Legal notices are in NOTICE, third-party components in THIRD-PARTY-NOTICES.

Files: [LICENSE](LICENSE), [apps/mbpc/LICENSE](apps/mbpc/LICENSE), [LOGO-LICENSE.txt](LOGO-LICENSE.txt), [NOTICE](NOTICE), [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
