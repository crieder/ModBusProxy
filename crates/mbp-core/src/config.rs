//! Configuration file (mbp.json), compatible with version 1.x. Unknown keys
//! (e.g. sections of the Pro edition) are ignored.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::demo::DemoSpec;
use crate::rules::WriteRule;

fn d_bind() -> String {
    "0.0.0.0".into()
}
fn d_status_port() -> u16 {
    8097
}
fn d_level() -> String {
    "INFO".into()
}
fn d_data() -> String {
    "/data".into()
}
fn d_admin() -> Vec<String> {
    vec!["127.0.0.1".into()]
}
fn d_port() -> u16 {
    502
}
fn d_true() -> bool {
    true
}
fn d_keiner() -> String {
    "keiner".into()
}
fn d_ka_s() -> f64 {
    10.0
}

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    #[serde(default = "d_bind")]
    pub bind: String,
    #[serde(default = "d_status_port")]
    pub status_port: u16,
    #[serde(default)]
    pub ui_port: Option<u16>,
    #[serde(default = "d_level")]
    pub log_level: String,
    #[serde(default)]
    pub defaults: Defaults,
    pub devices: Vec<DeviceCfg>,
    #[serde(default)]
    pub systems: Vec<SystemCfg>,
    #[serde(default = "d_data")]
    pub data_dir: String,
    #[serde(default)]
    pub stats_dir: Option<String>,
    /// Who may operate: CIDR nets or address prefixes (see [`crate::netz`]).
    #[serde(default = "d_admin")]
    pub admin_nets: Vec<String>,
    /// Own host names of the control page (reverse proxy, own domain), without port. Addresses,
    /// names without a dot and `.local`, `.lan`, `.internal`, `.home.arpa`, `.fritz.box` count as own anyway.
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// Usage statistics: kind of installation and endpoint, set in code by the
    /// embedding program (desktop app: `Art::Windows`), never read from the file.
    #[serde(skip)]
    pub statistik: crate::statistik::StatistikCfg,
    /// Test instance: nothing is ever written to a device.
    #[serde(default)]
    pub nur_lesen: bool,
    /// SAX grid charge by hand: master device and all storages.
    #[serde(default)]
    pub netzladung: Option<ChargeCfg>,
    /// Further sections, read by the add-on of the build (ignored without one).
    #[serde(flatten)]
    pub weitere: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChargeCfg {
    pub master: String,
    #[serde(default)]
    pub speicher: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Defaults {
    #[serde(default = "Defaults::ttl")]
    pub cache_ttl: f64,
    #[serde(default = "Defaults::timeout")]
    pub timeout: f64,
    #[serde(default = "Defaults::gap")]
    pub min_gap: f64,
    #[serde(default = "Defaults::backoff")]
    pub backoff_max: f64,
}

impl Defaults {
    fn ttl() -> f64 {
        1.5
    }
    fn timeout() -> f64 {
        3.0
    }
    fn gap() -> f64 {
        0.1
    }
    fn backoff() -> f64 {
        30.0
    }
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults { cache_ttl: 1.5, timeout: 3.0, min_gap: 0.1, backoff_max: 30.0 }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SystemCfg {
    pub name: String,
    #[serde(default)]
    pub ips: Vec<String>,
    #[serde(default)]
    pub fallback: Option<Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Keepalive {
    pub unit: u8,
    pub address: u16,
    #[serde(default = "d_ka_s")]
    pub s: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeviceCfg {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    pub host: String,
    #[serde(default = "d_port")]
    pub port: u16,
    pub listen: u16,
    #[serde(default)]
    pub timeout: Option<f64>,
    #[serde(default)]
    pub cache_ttl: Option<f64>,
    #[serde(default)]
    pub min_gap: Option<f64>,
    #[serde(default)]
    pub write_allow: Vec<WriteRule>,
    #[serde(default)]
    pub demo: HashMap<String, DemoSpec>,
    #[serde(default = "d_keiner")]
    pub write_priority: String,
    #[serde(default)]
    pub keepalive: Option<Keepalive>,
    #[serde(default)]
    pub writable: Option<bool>,
    #[serde(default)]
    pub registers: Vec<Value>,
    #[serde(default)]
    pub docs: Vec<Value>,
    #[serde(default)]
    pub hauptschalter: Option<serde_json::Map<String, Value>>,
    #[serde(default = "d_true")]
    pub enabled: bool,
}

impl Config {
    pub fn from_json(text: &str) -> Result<Config, String> {
        let cfg: Config = serde_json::from_str(text).map_err(|e| format!("Konfiguration ungültig: {e}"))?;
        let mut names = std::collections::HashSet::new();
        let mut ports = std::collections::HashSet::new();
        for d in &cfg.devices {
            if !names.insert(d.name.clone()) {
                return Err(format!("Gerätename {} doppelt", d.name));
            }
            if d.listen != 0 && !ports.insert(d.listen) {
                return Err(format!("Port {} doppelt", d.listen));
            }
        }
        Ok(cfg)
    }

    pub fn load(path: &str) -> Result<Config, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        Config::from_json(&text)
    }
}
