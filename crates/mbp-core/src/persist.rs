//! Persisted state in the data folder (same files and format as version 1.x):
//! steuerung.json (priority, modes, fallback, enabled per device),
//! einstellungen.json (systems, per-device options), schalter.json (write switch).

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};

use crate::device::{Device, MODES};
use crate::util::{num, unix_now, write_atomic};

fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn save_json(path: &Path, v: &Value, what: &str) {
    let text = serde_json::to_string_pretty(v).unwrap_or_default();
    if let Err(e) = write_atomic(path, text.as_bytes()) {
        log::warn!("{what} not saved: {e}");
    }
}

/// Priority, client modes, fallback and enabled per device.
pub struct Control {
    pub path: PathBuf,
}

impl Control {
    pub fn load(path: PathBuf, devices: &[Arc<Device>]) -> Control {
        if let Value::Object(data) = read_json(&path) {
            for (name, s) in data {
                let Some(d) = devices.iter().find(|d| d.name == name) else { continue };
                let mut st = d.st();
                if let Some(p) = s.get("priority").and_then(Value::as_str) {
                    if p == "alle" {
                        st.priority = "keiner".into();
                        st.priority_migrated = true;
                    } else {
                        st.priority = p.to_string();
                        st.priority_migrated = false;
                    }
                }
                if let Some(Value::Object(m)) = s.get("modes") {
                    st.modes = m
                        .iter()
                        .filter_map(|(k, v)| v.as_str().filter(|v| MODES.contains(v)).map(|v| (k.clone(), v.to_string())))
                        .collect();
                }
                if let Some(Value::Object(f)) = s.get("fallback") {
                    for (k, v) in f {
                        st.fallback.insert(k.clone(), v.clone());
                    }
                }
                if let Some(e) = s.get("enabled").and_then(Value::as_bool) {
                    st.enabled = e;
                }
            }
        }
        Control { path }
    }

    pub fn save(&self, devices: &[Arc<Device>]) {
        let mut data = Map::new();
        for d in devices {
            let st = d.st();
            data.insert(
                d.name.clone(),
                json!({"priority": st.priority, "modes": st.modes, "fallback": st.fallback, "enabled": st.enabled}),
            );
        }
        save_json(&self.path, &Value::Object(data), "control state");
    }
}

/// Apply per-device options from the settings page. Errors name the bad field.
pub fn apply_device(d: &Device, s: &Value) -> Result<(), String> {
    let mut reconnect = false;
    {
        let mut st = d.st();
        if let Some(t) = s.get("title") {
            let title: String = crate::util::text(Some(t)).trim().chars().take(40).collect();
            if title.is_empty() {
                return Err("title".into());
            }
            st.title = title;
        }
        if let Some(h) = s.get("host") {
            let h = crate::util::text(Some(h)).trim().to_string();
            if h != st.host {
                st.host = h.parse::<Ipv4Addr>().map_err(|_| "host")?.to_string();
                reconnect = true;
            }
        }
        if let Some(w) = s.get("writable") {
            st.writable = crate::util::truthy(Some(w));
        }
        if s.get("cache_ttl").is_some() {
            st.ttl = num(s.get("cache_ttl")).ok_or("cache_ttl")?.clamp(0.0, 10.0);
        }
        if s.get("min_gap_ms").is_some() {
            st.gap = (num(s.get("min_gap_ms")).ok_or("min_gap_ms")?.trunc().clamp(0.0, 2000.0)) / 1000.0;
        }
        if s.get("hauptschalter").is_some() && d.main.is_some() {
            st.main_free = crate::util::truthy(s.get("hauptschalter"));
        }
        if s.get("keepalive_s").is_some() && d.keepalive.is_some() {
            st.keepalive_s = Some(num(s.get("keepalive_s")).ok_or("keepalive_s")?.clamp(0.0, 600.0));
        }
    }
    if reconnect {
        d.reconnect();
    }
    Ok(())
}

pub fn settings_load(path: &Path) -> Value {
    read_json(path)
}

/// `extra`: further top-level keys (usage statistics, admin networks).
pub fn settings_save(path: &Path, systems: &Value, devices: &[Arc<Device>], extra: Map<String, Value>) {
    let mut geraete = Map::new();
    for d in devices {
        let st = d.st();
        let mut g = json!({"title": st.title, "host": st.host, "writable": st.writable, "cache_ttl": st.ttl,
                           "min_gap_ms": (st.gap * 1000.0).round() as i64});
        if let Some(k) = st.keepalive_s
            && d.keepalive.is_some()
        {
            g["keepalive_s"] = json!(k);
        }
        if d.main.is_some() {
            g["hauptschalter"] = json!(st.main_free);
        }
        geraete.insert(d.name.clone(), g);
    }
    let mut v = Map::new();
    v.insert("systeme".into(), systems.clone());
    v.insert("geraete".into(), Value::Object(geraete));
    v.extend(extra);
    save_json(path, &Value::Object(v), "settings");
}

/// Ein/Aus/Pause for the write path (reads always keep running).
pub struct Switch {
    path: PathBuf,
    pub stellung: String,
    pub bis: Option<f64>,
}

impl Switch {
    pub fn load(path: PathBuf, devices: &[Arc<Device>]) -> Switch {
        let v = read_json(&path);
        let mut s = Switch {
            path,
            stellung: v.get("stellung").and_then(Value::as_str).unwrap_or("ein").to_string(),
            bis: v.get("bis").and_then(Value::as_f64),
        };
        s.apply(devices);
        s
    }

    pub fn effective(&mut self, devices: &[Arc<Device>]) -> String {
        if self.stellung == "pause" && self.bis.is_some_and(|b| unix_now() >= b) {
            self.set("ein", None, devices);
        }
        self.stellung.clone()
    }

    pub fn apply(&mut self, devices: &[Arc<Device>]) {
        let on = self.effective(devices) == "ein";
        for d in devices {
            d.st().writes_enabled = on;
        }
    }

    pub fn set(&mut self, stellung: &str, bis: Option<f64>, devices: &[Arc<Device>]) {
        self.stellung = stellung.to_string();
        self.bis = bis;
        save_json(&self.path, &self.state(), "switch state");
        log::info!("switch -> {stellung} bis={bis:?}");
        for d in devices {
            d.st().writes_enabled = stellung == "ein";
        }
    }

    pub fn state(&self) -> Value {
        json!({"stellung": self.stellung, "bis": self.bis})
    }
}
