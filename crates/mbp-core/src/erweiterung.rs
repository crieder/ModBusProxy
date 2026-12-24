//! Extension point. A build may bring one add-on that hooks into the app and the web
//! server through this trait; the default build has none, and every hook has a neutral
//! default. Which add-on is built in is decided in one place, the module `zusatz`.

use std::any::Any;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::Value;

use crate::app::{App, Reply};
use crate::config::Config;
use crate::device::Device;
use crate::edition;

/// HTTP request as the web server hands it to the add-on (`/api/v1` already folded).
pub struct Anfrage<'a> {
    pub methode: &'a str,
    pub pfad: &'a str,
    pub query: &'a str,
    pub body: &'a [u8],
    pub peer: &'a str,
}

impl Anfrage<'_> {
    /// Value of a query parameter, percent-decoded.
    pub fn param(&self, key: &str) -> Option<String> {
        crate::util::query(self.query, key)
    }
}

/// HTTP answer of the add-on.
pub struct Antwort {
    pub code: u16,
    pub art: &'static str,
    pub inhalt: Vec<u8>,
}

impl Antwort {
    pub fn json(code: u16, v: &Value) -> Antwort {
        Antwort { code, art: "application/json", inhalt: serde_json::to_vec_pretty(v).unwrap_or_default() }
    }
    pub fn text(code: u16, art: &'static str, s: String) -> Antwort {
        Antwort { code, art, inhalt: s.into_bytes() }
    }
}

pub trait Erweiterung: Send + Sync + 'static {
    /// For the add-on to find its own state again.
    fn as_any(&self) -> &dyn Any;
    /// Once while the app is built: devices exist, nothing runs yet.
    /// An error stops the start (e.g. a section of the config that cannot be read).
    fn einrichten(&mut self, _cfg: &Config, _devices: &[Arc<Device>], _data: &Path, _events: &Mutex<VecDeque<Value>>) -> Result<(), String> {
        Ok(())
    }
    /// Unlocked: the app reports `pro` and the add-on is in effect.
    fn freigeschaltet(&self) -> bool {
        false
    }
    /// Highest number of device units; `None` = unlimited.
    fn max_geraete(&self) -> Option<usize> {
        Some(edition::FREI_GERAETE)
    }
    /// Highest number of systems; `None` = unlimited.
    fn max_systeme(&self) -> Option<usize> {
        Some(edition::FREI_SYSTEME)
    }
    /// Further devices that count as storage (one unit together).
    fn speicher(&self) -> Vec<String> {
        Vec::new()
    }
    /// Background tasks, after the devices have started.
    fn start(&self, _app: &Arc<App>) -> Result<(), String> {
        Ok(())
    }
    /// Every 30 s from the app tick.
    fn takt(&self, _app: &App) {}
    /// On shutdown: write what is kept in memory.
    fn sichern(&self) {}
    /// Adds its fields to the status.
    fn status(&self, _app: &App, _v: &mut Value) {}
    /// Control action (POST); `None` = not a path of the add-on.
    fn aktion(&self, _app: &App, _pfad: &str, _req: &Value) -> Option<Reply> {
        None
    }
    /// Script appended to app.js (inside its closure).
    fn skript(&self) -> &'static str {
        ""
    }
    /// Style sheet appended to app.css.
    fn stil(&self) -> &'static str {
        ""
    }
    /// Further page paths of the control page (split at `/`).
    fn seite(&self, _teile: &[&str], _geraete: &[(String, &str)]) -> bool {
        false
    }
    /// Larger body and longer time to receive it for a path (uploads).
    fn grenze(&self, _pfad: &str) -> Option<(usize, u64)> {
        None
    }
    /// HTTP route; `None` = not a path of the add-on.
    fn route<'a>(&'a self, _app: &'a App, _a: Anfrage<'a>) -> Option<BoxFuture<'a, Antwort>> {
        None
    }
}
