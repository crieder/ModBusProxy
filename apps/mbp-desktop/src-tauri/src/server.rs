//! The MBP server inside the desktop process: data folder, config template, start and clean shutdown
//! (same steps as crates/mbp-server/src/main.rs).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use log::LevelFilter;
use mbp_core::edition;

pub struct Server {
    app: Arc<mbp_core::App>,
    /// Address of the control page for the webview
    pub url: String,
}

impl Server {
    /// Save statistics and data, as the headless server does on SIGTERM.
    pub fn shutdown(&self) {
        self.app.sichern();
        log::info!("beendet");
        log::logger().flush();
    }

    /// (connected, unreachable) among the enabled devices, for the tray tooltip.
    pub fn counts(&self) -> (usize, usize) {
        let on: Vec<bool> = self.app.devices.iter().filter(|d| d.st().enabled).map(|d| d.is_connected()).collect();
        let ok = on.iter().filter(|c| **c).count();
        (ok, on.len() - ok)
    }

    /// Any system (smart home etc.) currently connected to one of the proxy ports.
    pub fn has_clients(&self) -> bool {
        self.app.devices.iter().any(|d| d.client_count() > 0)
    }
}

/// Settings of the desktop shell itself (not the proxy config): `desktop.json` beside it.
pub fn flag(key: &str) -> bool {
    std::fs::read_to_string(base_dir().join("desktop.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v[key].as_bool())
        .unwrap_or(false)
}

pub fn set_flag(key: &str) {
    let path = base_dir().join("desktop.json");
    let mut v = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    v[key] = true.into();
    if let Err(e) = std::fs::write(&path, v.to_string()) {
        log::warn!("{}: {e}", path.display());
    }
}

/// `%APPDATA%\<KUERZEL>` (MBP), all data of the desktop app lives below it.
pub fn base_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(edition::KUERZEL)
}

/// The log file: `%APPDATA%\MBP\logs\<id>.log`.
pub fn log_path() -> PathBuf {
    base_dir().join("logs").join(format!("{}.log", edition::ID))
}

/// Neutral first-start config: no devices, no systems, control page only from this PC.
fn template(dir: &Path) -> String {
    let sub = |s: &str| dir.join(s).to_string_lossy().into_owned();
    let v = serde_json::json!({
        "log_level": "INFO",
        "defaults": { "cache_ttl": 1.5, "timeout": 3.0, "min_gap": 0.0, "backoff_max": 30 },
        "systems": [],
        "admin_nets": ["127.0.0.1"],
        "bind": "0.0.0.0",
        "status_port": 8098,
        "ui_port": 1500,
        "data_dir": sub("daten"),
        "stats_dir": sub("statistik"),
        "devices": []
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

/// Writes the template only if no config exists (create_new: never overwrites).
fn ensure_config(dir: &Path, path: &Path) {
    let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(path) else {
        return;
    };
    match f.write_all(template(dir).as_bytes()) {
        Ok(()) => log::info!("Erststart: Vorlage {} geschrieben", path.display()),
        Err(e) => log::error!("{}: {e}", path.display()),
    }
}

/// Host the webview uses for the control page: loopback when listening on all addresses.
fn local_host(bind: &str) -> &str {
    match bind {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        b => b,
    }
}

/// Where a failed start comes from; the start error page picks reason, solution and path from it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ursache {
    /// more devices than the edition allows
    Geraete,
    /// config file is not valid JSON (line, column)
    Datei(usize, usize),
    /// another problem in the config file
    Einstellung,
    /// outside the config file (port in use, folder not writable …)
    Sonst,
}

pub struct StartFehler {
    pub ursache: Ursache,
    /// short German reason for the page: never a path or an "os error"
    pub grund: String,
    /// original text for the log and the page's details
    pub text: String,
}

impl StartFehler {
    /// The original text is also the reason (German, without path).
    fn neu(ursache: Ursache, text: impl Into<String>) -> Self {
        let text = text.into();
        StartFehler { ursache, grund: text.clone(), text }
    }

    fn mit_grund(ursache: Ursache, grund: &str, text: impl Into<String>) -> Self {
        StartFehler { ursache, grund: grund.into(), text: text.into() }
    }
}

/// A failed listen: the port is taken (WSAEADDRINUSE 10048 / EADDRINUSE) or something else.
fn aus_start(text: String) -> StartFehler {
    let belegt = ["os error 10048", "os error 98", "os error 48"].iter().any(|c| text.contains(c));
    let grund = if belegt { "Ein benötigter Anschluss (Port) ist schon belegt." } else { "Beim Start ist ein Fehler aufgetreten." };
    StartFehler::mit_grund(Ursache::Sonst, grund, text)
}

/// Classifies an error of `Config::load`: serde reports "… at line L column C".
fn aus_konfig(text: String) -> StartFehler {
    let pos = text.rfind(" at line ").and_then(|i| {
        let mut w = text[i + 9..].split_whitespace();
        let zeile = w.next()?.parse().ok()?;
        (w.next()? == "column").then_some(())?;
        Some((zeile, w.next()?.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?))
    });
    match pos {
        Some((z, s)) if text.starts_with("Konfiguration ungültig") => StartFehler::neu(Ursache::Datei(z, s), text),
        // the file itself cannot be read ("<path>: <io error>")
        _ if text.contains("os error") => StartFehler::mit_grund(Ursache::Einstellung, "Die Einstellungsdatei kann nicht gelesen werden.", text),
        _ => StartFehler::neu(Ursache::Einstellung, text),
    }
}

/// The config file `%APPDATA%\MBP\<id>.json`.
pub fn config_path() -> PathBuf {
    base_dir().join(format!("{}.json", edition::ID))
}

pub async fn start() -> Result<Server, StartFehler> {
    let dir = base_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| StartFehler::mit_grund(Ursache::Sonst, "Der Datenordner kann nicht angelegt werden.", format!("{}: {e}", dir.display())))?;
    crate::logfile::init(&log_path());
    let path = config_path();
    ensure_config(&dir, &path);
    let shown = path.to_string_lossy().into_owned();
    let mut cfg = mbp_core::config::Config::load(&shown).map_err(aus_konfig)?;
    log::set_max_level(cfg.log_level.parse().unwrap_or(LevelFilter::Info));
    log::info!("{} {} startet ({shown})", edition::NAME, edition::VERSION);
    let ui_port = cfg.ui_port.ok_or_else(|| {
        StartFehler::mit_grund(Ursache::Einstellung, "In der Einstellungsdatei fehlt „ui_port“ (Steuerseite).", format!("{shown}: ui_port fehlt (Steuerseite)"))
    })?;
    // usage statistics report this installation as the Windows app
    cfg.statistik.art = mbp_core::statistik::Art::Windows;
    // App::new only checks the config (device and system limits, names, ports)
    let app = mbp_core::App::new(cfg).map_err(|e| {
        let u = if e.contains("Geräte eingetragen") { Ursache::Geraete } else { Ursache::Einstellung };
        StartFehler::neu(u, e)
    })?;
    let bind = app.cfg.bind.clone();
    // All ports first, before anything listens: if a later step failed, the listeners of this attempt
    // would stay bound and "Erneut versuchen" would then fail on our own ports.
    let ports = app.devices.iter().map(|d| d.listen).chain([app.cfg.status_port, ui_port]).filter(|p| *p != 0);
    for p in ports {
        let a = format!("{bind}:{p}");
        drop(std::net::TcpListener::bind(&a).map_err(|e| aus_start(format!("{a}: {e}")))?);
    }
    let started = async {
        app.start().await?;
        mbp_web::serve(app.clone(), format!("{bind}:{}", app.cfg.status_port), false).await?;
        mbp_web::serve(app.clone(), format!("{bind}:{ui_port}"), true).await
    };
    started.await.map_err(aus_start)?;
    let url = format!("http://{}:{ui_port}/", local_host(&bind));
    Ok(Server { app, url })
}

#[cfg(test)]
mod tests {
    use super::{Ursache, aus_konfig};

    /// G240: the example shown on the control page, pasted between the brackets of "devices" in the
    /// first-start template, loads as one device and the app accepts it; two entries without a comma
    /// end on the start error page as a file error with line and column.
    #[test]
    fn beispiel_der_steuerseite_in_leerer_einstellungsdatei() {
        let js = include_str!("../../../../crates/mbp-web/ui/app.js");
        let i = js.find("const bsp = '").expect("Beispiel in app.js") + 13;
        let bsp = js[i..i + js[i..].find("';").expect("Ende des Beispiels")].replace("\\n", "\n");
        let dir = std::env::temp_dir().join(format!("mbp-beispiel-{}", std::process::id()));
        let vorlage = super::template(&dir);
        let mit = vorlage.replace("\"devices\": []", &format!("\"devices\": [\n{bsp}\n]"));
        assert_ne!(mit, vorlage, "Vorlage enthält \"devices\": []");
        let mut cfg = mbp_core::config::Config::from_json(&mit).expect("Beispiel lädt");
        assert_eq!(cfg.devices.len(), 1);
        let d = &cfg.devices[0];
        assert_eq!((d.name.as_str(), d.host.as_str(), d.port, d.listen, d.enabled), ("Wechselrichter", "192.0.2.10", 502, 1501, true));
        cfg.statistik.basis = None;
        let app = mbp_core::App::new(cfg).expect("App nimmt das Beispiel an");
        assert_eq!(app.devices.len(), 1);
        let falsch = vorlage.replace("\"devices\": []", &format!("\"devices\": [\n{bsp}\n{bsp}\n]"));
        let e = aus_konfig(mbp_core::config::Config::from_json(&falsch).err().expect("ohne Komma ungültig"));
        assert!(matches!(e.ursache, Ursache::Datei(_, _)), "Startfehlerseite mit Zeile und Spalte");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn konfig_fehler_einordnen() {
        let e = aus_konfig("Konfiguration ungültig: expected value at line 1 column 15".into());
        assert_eq!(e.ursache, Ursache::Datei(1, 15));
        assert_eq!(aus_konfig("Gerätename A doppelt".into()).ursache, Ursache::Einstellung);
        let e = aus_konfig("C:\\x\\mbp.json: Zugriff verweigert (os error 5)".into());
        assert_eq!((e.ursache, e.grund.as_str()), (Ursache::Einstellung, "Die Einstellungsdatei kann nicht gelesen werden."));
        let e = super::aus_start("http 0.0.0.0:1500: Normalerweise darf jede Socketadresse … (os error 10048)".into());
        assert!(e.grund.contains("schon belegt") && !e.grund.contains("os error"));
    }
}
