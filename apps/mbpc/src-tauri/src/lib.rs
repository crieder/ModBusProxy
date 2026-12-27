// SPDX-License-Identifier: GPL-3.0-only
//! ModBusProxy Client (MBPC): reine Fernsteuerung für einen laufenden MBP (1.4.x, 1.5.x und 2.x). Kein eigener Proxy,
//! keine Abhängigkeit auf mbp-core. Der Startbildschirm (../ui) prüft die Adresse über `pruefen` und öffnet danach
//! die Steuerseite, die der MBP selbst ausliefert, im selben Webview. Die Steuerseite bekommt keine Befehle
//! (capabilities/default.json gilt nur für den lokalen Ursprung). Zurück geht es auf Android mit der Zurück-Geste
//! (Webview-Verlauf), auf dem Rechner über einen kleinen eingeblendeten Knopf (ZURUECK_SKRIPT). Auf Android meldet
//! LEISTEN_SKRIPT jeder Seite die Farben für Status- und Navigationsleiste (siehe android/MainActivity.kt).
//! Alle Texte stehen in ui/texte.js; hier gibt es nur Fehlercodes.

mod neue_version;
mod statistik;

use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use tauri::Manager;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Die einzige Stelle mit Name, Kurzname, ID und Version (siehe README)
const PRODUKT: &str = include_str!("../../produkt.json");

/// Port, wenn in der Adresse keiner steht (Standard von MBP 1.5.x und 2.0)
const STANDARD_PORT: u16 = 1500;
/// WebView2 start options for every window. Own options replace Tauri's (wry) default completely, so
/// its defaults (`--disable-features` list, autoplay) are carried along, one single `--disable-features` (only the last one
/// counts). No component downloads and no background requests to Microsoft servers; runtime updates
/// still come from the Windows Edge update service. All windows must use the same options, otherwise
/// a second window cannot share the WebView2 environment.
const WEBVIEW_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --disable-component-update --disable-background-networking";
/// Gesamtzeit für Verbinden, Anfrage und Antwort
const ZEITLIMIT: Duration = Duration::from_secs(8);
/// Obergrenze für die Antwort von /api/status
const MAX_ANTWORT: usize = 4 << 20;

#[derive(Serialize)]
struct Ergebnis {
    /// Bereinigte Adresse Host:Port, so wie sie gespeichert und geöffnet wird
    adresse: String,
    /// Auszug aus /api/status für die Erkennung in ui/erkennung.js (service, produkt, uptime_s)
    status: Value,
}

/// Fehler mit Code; die Texte dazu stehen in ui/texte.js
#[derive(Serialize, Debug, PartialEq)]
struct Fehler {
    /// format | port | keine_antwort | kein_mbp | kein_netz
    code: &'static str,
    /// Bereinigte Adresse, soweit lesbar (für die Fehlerzeile und das Eingabefeld)
    adresse: String,
}

fn fehler(code: &'static str, adresse: &str) -> Fehler {
    Fehler { code, adresse: adresse.to_string() }
}

#[tauri::command]
fn produkt() -> Value {
    serde_json::from_str(PRODUKT).unwrap_or_default()
}

/// Lizenztext von ModBusProxy Client (GPL-3.0) und die Drittlizenzen, beide in die App eingebettet (Info-Bereich)
#[tauri::command]
fn lizenztext(welcher: String) -> &'static str {
    match welcher.as_str() {
        "dritte" => include_str!("../../THIRD-PARTY-NOTICES"),
        "hinweise" => include_str!("../../NOTICE"),
        _ => include_str!("../../LICENSE"),
    }
}

/// Hinweis auf eine neue Version: { verfuegbar, an, version, url }; verfuegbar nur unter Windows
#[tauri::command]
fn update_status(n: tauri::State<'_, Arc<neue_version::NeueVersion>>) -> Value {
    n.status()
}

#[tauri::command]
fn update_setzen(an: bool, n: tauri::State<'_, Arc<neue_version::NeueVersion>>) {
    n.setzen(an);
}

/// Setzt auf jeder Seite die Version des Client, vor dem Laden der Seite; die Kopfzeile des MBP zeigt sie an
fn versions_skript(version: &str) -> String {
    format!("window.MBPC_VERSION = {version:?};")
}

/// Hinweis auf eine neuere Version des Client für die Kopfzeile des MBP; ohne Fund wird er entfernt
fn neu_skript(n: &neue_version::NeueVersion) -> String {
    match n.gefunden() {
        Some(v) => format!("window.MBPC_NEU = {{ version: {v:?}, url: {:?} }};", neue_version::PRODUKTSEITE),
        None => "delete window.MBPC_NEU;".to_string(),
    }
}

/// Prüft, ob unter der Adresse ein MBP antwortet. Läuft im Rust-Teil, weil der MBP keine CORS-Kopfzeilen sendet.
#[tauri::command(async)]
fn pruefen(adresse: String) -> Result<Ergebnis, Fehler> {
    let adresse = bereinigen(&adresse).map_err(|(code, a)| fehler(code, &a))?;
    let status = status_holen(&adresse)?;
    let ist_mbp = status["service"].as_str().is_some_and(|s| s.ends_with("-modbus-proxy"));
    if !ist_mbp {
        return Err(fehler("kein_mbp", &adresse));
    }
    let mut auszug = serde_json::Map::new();
    for k in ["service", "produkt", "uptime_s"] {
        if let Some(v) = status.get(k) {
            auszug.insert(k.into(), v.clone());
        }
    }
    Ok(Ergebnis { adresse, status: Value::Object(auszug) })
}

/// Erlaubt: Name (RFC 1123, auch „localhost“ und Namen ohne Punkt), IPv4 (jede Zahl 0–255), IPv6 und [IPv6], je wahlweise
/// mit :Port (1–65535, IPv6 nur in Klammern), http:// davor und Pfad dahinter. Ohne Port kommt STANDARD_PORT dazu.
/// Im Fehlerfall kommen Code (format | port) und die gekürzte Eingabe zurück.
fn bereinigen(eingabe: &str) -> Result<String, (&'static str, String)> {
    let mut a = eingabe.trim();
    if a.len() >= 7 && a[..7].eq_ignore_ascii_case("http://") {
        a = &a[7..];
    }
    let anderes_schema = a.contains("://");
    let a = a.split(['/', '?', '#']).next().unwrap_or("");
    let falsch = |code| Err((code, a.to_string()));
    if anderes_schema {
        return falsch("format");
    }
    if a.parse::<std::net::Ipv6Addr>().is_ok() {
        return Ok(format!("[{a}]:{STANDARD_PORT}"));
    }
    let (host, port) = if let Some(rest) = a.strip_prefix('[') {
        let Some((v6, nach)) = rest.split_once(']') else { return falsch("format") };
        if v6.parse::<std::net::Ipv6Addr>().is_err() {
            return falsch("format");
        }
        match nach {
            "" => (&a[..v6.len() + 2], None),
            p if p.starts_with(':') => (&a[..v6.len() + 2], Some(&p[1..])),
            _ => return falsch("format"),
        }
    } else {
        match a.split_once(':') {
            Some((_, p)) if p.contains(':') => return falsch("format"),
            Some((h, p)) => (h, Some(p)),
            None => (a, None),
        }
    };
    if !host.starts_with('[') && !host_gueltig(host) {
        return falsch("format");
    }
    let port = match port {
        None => STANDARD_PORT,
        Some(p) => match p.parse::<u16>() {
            Ok(n) if n > 0 && p.chars().all(|c| c.is_ascii_digit()) => n,
            _ => return falsch("port"),
        },
    };
    Ok(format!("{host}:{port}"))
}

/// IPv4 in Punktschreibweise, sobald nur Ziffern und Punkte vorkommen, sonst ein Name nach RFC 1123:
/// Teile mit 1–63 Zeichen aus Buchstaben, Ziffern und „-“, nicht mit „-“ am Anfang oder Ende, gesamt höchstens 253.
fn host_gueltig(host: &str) -> bool {
    if host.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return host.parse::<std::net::Ipv4Addr>().is_ok();
    }
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|t| {
            (1..=63).contains(&t.len())
                && !t.starts_with('-')
                && !t.ends_with('-')
                && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

fn status_holen(adresse: &str) -> Result<Value, Fehler> {
    let ende = Instant::now() + ZEITLIMIT;
    let rest = || ende.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    let keine_antwort = || fehler("keine_antwort", adresse);
    let netz = |e: std::io::Error| match e.kind() {
        ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown => fehler("kein_netz", adresse),
        _ => keine_antwort(),
    };
    let ziel = adresse.to_socket_addrs().map_err(netz)?.next().ok_or_else(keine_antwort)?;
    let mut s = TcpStream::connect_timeout(&ziel, rest()).map_err(netz)?;
    s.set_write_timeout(Some(rest())).map_err(netz)?;
    write!(s, "GET /api/status HTTP/1.1\r\nHost: {adresse}\r\nAccept: application/json\r\nConnection: close\r\n\r\n")
        .map_err(netz)?;
    let mut roh = Vec::new();
    let mut puffer = [0u8; 16 * 1024];
    loop {
        if Instant::now() >= ende {
            return Err(keine_antwort());
        }
        s.set_read_timeout(Some(rest())).map_err(netz)?;
        match s.read(&mut puffer) {
            Ok(0) => break,
            Ok(n) if roh.len() + n <= MAX_ANTWORT => roh.extend_from_slice(&puffer[..n]),
            Ok(_) => return Err(fehler("kein_mbp", adresse)),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(netz(e)),
        }
    }
    let kein_mbp = || fehler("kein_mbp", adresse);
    let text = String::from_utf8_lossy(&roh);
    let (kopf, rumpf) = text.split_once("\r\n\r\n").ok_or_else(kein_mbp)?;
    if kopf.split_whitespace().nth(1) != Some("200") {
        return Err(kein_mbp());
    }
    serde_json::from_str(rumpf).map_err(|_| kein_mbp())
}

/// Nur auf dem Rechner: Knopf zurück zum Startbildschirm in jeder fremden Seite (Android hat die Zurück-Geste)
#[cfg(desktop)]
const ZURUECK_SKRIPT: &str = r#"(function () {
  if (window.top !== window || location.href.indexOf(__START__) === 0) return;
  var name = /^de\b/i.test(navigator.language || 'de') ? 'Zur\u00fcck zur Verbindung' : 'Back to connection';
  function knopf() {
    if (document.getElementById('mbpc-zurueck')) return;
    var b = document.createElement('button');
    b.id = 'mbpc-zurueck';
    b.type = 'button';
    b.textContent = '\u2190';
    b.setAttribute('aria-label', name);
    b.title = name;
    b.addEventListener('click', function () { location.href = __START__; });
    // Eigener Platz vorn in der Kopfzeile des MBP; ohne Kopfzeile unten links
    var leiste = document.querySelector('body > header .hbar');
    if (leiste) {
      b.style.cssText = 'flex:none;width:32px;height:32px;border-radius:16px;border:1px solid rgba(255,255,255,.35);' +
        'background:transparent;color:inherit;font:18px/1 system-ui,sans-serif;cursor:pointer';
      leiste.insertBefore(b, leiste.firstChild);
    } else {
      b.style.cssText = 'position:fixed;left:12px;bottom:12px;z-index:2147483647;width:40px;height:40px;' +
        'border-radius:20px;border:1px solid rgba(127,127,127,.4);background:rgba(127,127,127,.25);' +
        'color:inherit;font:20px/1 system-ui,sans-serif;cursor:pointer;opacity:.75';
      document.body.appendChild(b);
    }
  }
  if (document.body) knopf(); else document.addEventListener('DOMContentLoaded', knopf);
})();"#;

/// Meldet dem Android-Teil (MbpcLeiste in MainActivity.kt) die Farben hinter Status- und Navigationsleiste: oben den
/// Kopf der Seite (`body > header`, auf der Steuerseite Navy), sonst den Seitengrund; unten den Seitengrund. Meldet
/// erneut, wenn die Seite hell/dunkel wechselt. Ohne die Brücke (Rechner) tut das Skript nichts.
const LEISTEN_SKRIPT: &str = r#"(function () {
  var L = window.MbpcLeiste;
  if (!L || window.__mbpcLeiste) return;
  window.__mbpcLeiste = 1;
  function grund(el) {
    var c = el ? getComputedStyle(el).backgroundColor : '';
    return c && c !== 'transparent' && c !== 'rgba(0, 0, 0, 0)' ? c : '';
  }
  function melden() {
    var unten = grund(document.body) || grund(document.documentElement) || 'rgb(255, 255, 255)';
    L.farben(grund(document.querySelector('body > header')) || unten, unten);
  }
  melden();
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', melden);
  new MutationObserver(melden).observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'class'] });
})();"#;

/// Ursprung des lokalen Startbildschirms (Tauri 2: Windows über http, macOS/Linux über eigenes Schema)
#[cfg(all(desktop, windows))]
const START_URL: &str = "http://tauri.localhost/";
#[cfg(all(desktop, not(windows)))]
const START_URL: &str = "tauri://localhost/";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![produkt, pruefen, lizenztext, update_status, update_setzen])
        .setup(|app| {
            let datei = app.path().app_data_dir().ok().map(|d| d.join("statistik.json"));
            let version = produkt()["version"].as_str().unwrap_or_default().to_string();
            let s = statistik::Statistik::laden(datei, version.clone());
            s.starten();
            app.manage(s);
            let n = neue_version::NeueVersion::laden(app.path().app_data_dir().ok().map(|d| d.join("updatepruefung.json")), version.clone());
            // Ändert sich der Fund, gleich im offenen Fenster nachziehen: Startseite und verbundene MBP-Seite
            let griff = app.handle().clone();
            let schwach = Arc::downgrade(&n);
            n.bei_aenderung(move || {
                let (Some(n), Some(w)) = (schwach.upgrade(), griff.get_webview_window("main")) else { return };
                let _ = w.eval(format!("{} if (typeof updateSchalter === 'function') updateSchalter();", neu_skript(&n)));
            });
            n.starten();
            app.manage(Arc::clone(&n));
            let fenster = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("index.html".into()))
                .additional_browser_args(WEBVIEW_ARGS)
                .initialization_script(versions_skript(&version))
                .on_page_load(move |w, p| {
                    if p.event() == tauri::webview::PageLoadEvent::Finished {
                        let _ = w.eval(LEISTEN_SKRIPT);
                        let _ = w.eval(neu_skript(&n));
                    }
                });
            #[cfg(desktop)]
            let fenster = {
                let name = produkt()["name"].as_str().unwrap_or("ModBusProxy Client").to_string();
                let skript = ZURUECK_SKRIPT.replace("__START__", &format!("{START_URL:?}"));
                fenster.title(&name).inner_size(1100.0, 760.0).initialization_script(&skript)
            };
            let _w = fenster.build()?;
            #[cfg(desktop)]
            in_arbeitsbereich(&_w);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ModBusProxy Client konnte nicht starten");
}

#[cfg(desktop)]
/// Start window never larger than the work area (without the taskbar) and fully inside it: otherwise
/// buttons at the bottom sit behind the taskbar on small screens (G241). A maximized window stays as it is.
fn in_arbeitsbereich(w: &tauri::WebviewWindow) {
    if w.is_maximized().unwrap_or(false) {
        return;
    }
    let Some(m) = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten()) else { return };
    let a = m.work_area();
    let (Ok(aussen), Ok(innen), Ok(pos)) = (w.outer_size(), w.inner_size(), w.outer_position()) else { return };
    let (bw, bh) = (aussen.width.min(a.size.width), aussen.height.min(a.size.height));
    if (bw, bh) != (aussen.width, aussen.height) {
        let _ = w.set_size(tauri::PhysicalSize::new(innen.width.saturating_sub(aussen.width - bw), innen.height.saturating_sub(aussen.height - bh)));
    }
    let max_x = a.position.x + (a.size.width - bw) as i32;
    let max_y = a.position.y + (a.size.height - bh) as i32;
    let (x, y) = (pos.x.clamp(a.position.x, max_x), pos.y.clamp(a.position.y, max_y));
    if (x, y) != (pos.x, pos.y) {
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_bereinigen() {
        assert_eq!(bereinigen(" http://192.0.2.20:2500/ ").unwrap(), "192.0.2.20:2500");
        assert_eq!(bereinigen("HTTP://mbp.local").unwrap(), "mbp.local:1500");
        assert_eq!(bereinigen("192.0.2.20").unwrap(), "192.0.2.20:1500");
        assert_eq!(bereinigen("[fe80::1]").unwrap(), "[fe80::1]:1500");
        assert_eq!(bereinigen("[fe80::1]:80").unwrap(), "[fe80::1]:80");
        assert_eq!(bereinigen("localhost").unwrap(), "localhost:1500");
        assert_eq!(bereinigen("mbp:2500").unwrap(), "mbp:2500");
        assert_eq!(bereinigen("[::1]:1500").unwrap(), "[::1]:1500");
        assert_eq!(bereinigen("fe80::1").unwrap(), "[fe80::1]:1500");
        assert_eq!(bereinigen("255.255.255.255:65535").unwrap(), "255.255.255.255:65535");
        assert_eq!(bereinigen("a-1.example.com:1").unwrap(), "a-1.example.com:1");
        let lang = ["a".repeat(63), "b".repeat(63), "c".repeat(63), "d".repeat(61)].join(".");
        assert_eq!(lang.len(), 253);
        assert!(bereinigen(&lang).is_ok());
        let zu_lang = format!("{lang}x");
        let teil_zu_lang = "a".repeat(64);
        let format = [
            "", "  ", "https://x", "fe80::1:", "a b", "-x.lan", "x-.lan", "a..b", "[zz]:1", "[::1]x", "192.0.2.300",
            "192.0.2", "192.0.2.1.5", "256.0.0.1", "01.2.3.4", "host_1", "x.", &teil_zu_lang, &zu_lang,
        ];
        for falsch in format {
            assert_eq!(bereinigen(falsch).unwrap_err().0, "format", "{falsch}");
        }
        for falsch in ["host:0", "host:99999", "host:70000", "host:+1", "host:", "192.0.2.20:0", "[::1]:65536", "x:1a"] {
            assert_eq!(bereinigen(falsch).unwrap_err().0, "port", "{falsch}");
        }
        assert_eq!(bereinigen("192.0.2.300:1500").unwrap_err(), ("format", "192.0.2.300:1500".to_string()));
    }

    #[test]
    fn keine_antwort_auf_geschlossenem_port() {
        let frei = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = frei.local_addr().unwrap().to_string();
        drop(frei);
        assert_eq!(status_holen(&adresse).unwrap_err().code, "keine_antwort");
    }
}
