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

pub async fn start() -> Result<Server, String> {
    let dir = base_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crate::logfile::init(&log_path());
    let path = dir.join(format!("{}.json", edition::ID));
    ensure_config(&dir, &path);
    let shown = path.to_string_lossy().into_owned();
    let mut cfg = mbp_core::config::Config::load(&shown)?;
    log::set_max_level(cfg.log_level.parse().unwrap_or(LevelFilter::Info));
    log::info!("{} {} startet ({shown})", edition::NAME, edition::VERSION);
    let ui_port = cfg.ui_port.ok_or_else(|| format!("{shown}: ui_port fehlt (Steuerseite)"))?;
    // usage statistics report this installation as the Windows app
    cfg.statistik.art = mbp_core::statistik::Art::Windows;
    let app = mbp_core::App::new(cfg)?;
    let bind = app.cfg.bind.clone();
    let started = async {
        app.start().await?;
        mbp_web::serve(app.clone(), format!("{bind}:{}", app.cfg.status_port), false).await?;
        mbp_web::serve(app.clone(), format!("{bind}:{ui_port}"), true).await
    };
    started.await?;
    let url = format!("http://{}:{ui_port}/", local_host(&bind));
    Ok(Server { app, url })
}
