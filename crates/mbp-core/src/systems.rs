//! Maps client source IPs to smart-home system names.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RESERVED: [&str; 7] = ["alle", "keiner", "steuerseite", "mdp-steuerseite", "mbp-steuerseite", "keepalive", "intern"];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct SystemItem {
    pub name: String,
    #[serde(default)]
    pub ips: Vec<String>,
}

#[derive(Default)]
pub struct Systems {
    pub items: Vec<SystemItem>,
    by_ip: HashMap<String, String>,
}

impl Systems {
    pub fn new(items: Vec<SystemItem>) -> Self {
        let mut s = Systems::default();
        s.set(items);
        s
    }

    pub fn set(&mut self, items: Vec<SystemItem>) {
        self.by_ip = items.iter().flat_map(|s| s.ips.iter().map(|ip| (ip.clone(), s.name.clone()))).collect();
        self.items = items;
    }

    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|s| s.name.clone()).collect()
    }

    pub fn name(&self, ip: &str) -> String {
        self.by_ip.get(ip).cloned().unwrap_or_else(|| format!("unbekannt {ip}"))
    }

    /// Clean list or error text.
    pub fn validate(items: &Value) -> Result<Vec<SystemItem>, String> {
        let Some(list) = items.as_array().filter(|l| l.len() <= 12) else {
            return Err("höchstens 12 Systeme".into());
        };
        let (mut out, mut names, mut ips) = (Vec::new(), HashSet::new(), HashSet::new());
        for s in list {
            let name = crate::util::text(s.get("name")).trim().to_string();
            let low = name.to_lowercase();
            if name.is_empty() || name.chars().count() > 40 || RESERVED.contains(&low.as_str()) || low.starts_with("unbekannt") {
                return Err(format!("ungültiger Name „{name}“"));
            }
            if !names.insert(low) {
                return Err(format!("Name „{name}“ doppelt"));
            }
            let mut clean = Vec::new();
            for ip in s.get("ips").and_then(Value::as_array).into_iter().flatten() {
                let ip = crate::util::text(Some(ip)).trim().to_string();
                if ip.is_empty() {
                    continue;
                }
                let Ok(parsed) = ip.parse::<Ipv4Addr>() else {
                    return Err(format!("ungültige IP „{ip}“ bei {name}"));
                };
                let ip = parsed.to_string();
                if !ips.insert(ip.clone()) {
                    return Err(format!("IP {ip} ist mehreren Systemen zugeordnet"));
                }
                clean.push(ip);
            }
            out.push(SystemItem { name, ips: clean });
        }
        Ok(out)
    }
}
