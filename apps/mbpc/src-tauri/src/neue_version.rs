// SPDX-License-Identifier: GPL-3.0-only
//! Hinweis auf eine neue Version, nur unter Windows: beim Start und danach einmal am Tag holt ModBusProxy Client eine
//! kleine Datei, die nur die aktuelle Versionsnummer enthält. Übernommen wird nur diese Nummer nach strenger Prüfung,
//! die Adresse der Produktseite steht fest im Programm. Keine Kennung, nichts über Gerät oder Nutzer, kein Download.
//! Die Prüfung der Nummer ist dieselbe wie in `crates/mbp-core/src/neue_version.rs`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const QUELLE: &str = "https://software.solutions.foryou.at/mbpc/version.json";
pub const PRODUKTSEITE: &str = "https://software.solutions.foryou.at/modbusproxy/#client";
/// "aus", "0", "false", "off" schalten die Abfrage ab (Tests)
const ENV: &str = "MBP_UPDATEPRUEFUNG";
const ERSTE: Duration = Duration::from_secs(30);
const TAKT: Duration = Duration::from_secs(24 * 3600);
const ZEITLIMIT: Duration = Duration::from_secs(5);
const MAX_BYTES: u64 = 1024;

/// `MAJOR.MINOR.PATCH` mit optional `-alpha.N`, `-beta.N` oder `-rc.N`; `beta.1 < beta.2 < beta.10 < rc.1 < final`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    kern: (u32, u32, u32),
    stufe: (u8, u32),
}

impl Version {
    pub fn lesen(text: &str) -> Option<Version> {
        if text.is_empty() || text.len() > 32 || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
            return None;
        }
        let (kern, vor) = match text.split_once('-') {
            Some((k, v)) => (k, Some(v)),
            None => (text, None),
        };
        let zahl = |s: &str| (!s.is_empty() && s.len() <= 6 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))).then(|| s.parse::<u32>().ok()).flatten();
        let mut t = kern.split('.');
        let (a, b, c) = (zahl(t.next()?)?, zahl(t.next()?)?, zahl(t.next()?)?);
        if t.next().is_some() {
            return None;
        }
        let stufe = match vor {
            None => (3, 0),
            Some(v) => {
                let (name, n) = v.split_once('.')?;
                let s = match name {
                    "alpha" => 0,
                    "beta" => 1,
                    "rc" => 2,
                    _ => return None,
                };
                (s, zahl(n)?)
            }
        };
        Some(Version { kern: (a, b, c), stufe })
    }
}

/// „1.0.0-beta.1“ → „1.0.0 Beta 1“ (Fenstertitel)
pub fn anzeige(v: &str) -> String {
    match v.split_once('-') {
        Some((n, z)) => {
            let mut c = z.chars();
            let z: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
            format!("{n} {}", z.replace('.', " "))
        }
        None => v.to_string(),
    }
}

/// Die Version aus der Datei, wenn sie gültig und neuer als `eigene` ist
pub fn neuer_als(antwort: &str, eigene: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(antwort).ok()?;
    let text = v.get("version")?.as_str()?;
    (Version::lesen(text)? > Version::lesen(eigene)?).then(|| text.to_string())
}

pub struct NeueVersion {
    datei: Option<PathBuf>,
    eigene: String,
    verfuegbar: bool,
    an: Mutex<bool>,
    gefunden: Mutex<Option<String>>,
    rueckmeldung: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl NeueVersion {
    pub fn laden(datei: Option<PathBuf>, eigene: String) -> Arc<Self> {
        let an = datei
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("an").and_then(|a| a.as_bool()))
            .unwrap_or(true);
        let aus = std::env::var(ENV).is_ok_and(|w| ["aus", "0", "false", "off"].contains(&w.trim().to_ascii_lowercase().as_str()));
        Arc::new(NeueVersion { datei, eigene, verfuegbar: cfg!(windows) && !aus, an: Mutex::new(an), gefunden: Mutex::new(None), rueckmeldung: OnceLock::new() })
    }

    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({ "verfuegbar": self.verfuegbar, "an": self.an(), "version": self.gefunden(), "url": PRODUKTSEITE })
    }

    /// Wird aufgerufen, wenn sich der Fund ändert (neue Version gefunden oder Hinweis weg)
    pub fn bei_aenderung(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.rueckmeldung.set(Box::new(f));
    }

    fn merken(&self, neu: Option<String>) {
        let alt = std::mem::replace(&mut *self.gefunden.lock().unwrap_or_else(|e| e.into_inner()), neu.clone());
        if alt != neu {
            if let Some(f) = self.rueckmeldung.get() {
                f();
            }
        }
    }

    fn an(&self) -> bool {
        *self.an.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Die gefundene neuere Version, nur solange die Suche an ist
    pub fn gefunden(&self) -> Option<String> {
        if !self.verfuegbar || !self.an() {
            return None;
        }
        self.gefunden.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn setzen(self: &Arc<Self>, an: bool) {
        *self.an.lock().unwrap_or_else(|e| e.into_inner()) = an;
        if !an {
            self.merken(None);
        }
        if let Some(p) = &self.datei {
            if let Some(o) = p.parent() {
                let _ = std::fs::create_dir_all(o);
            }
            let _ = std::fs::write(p, serde_json::json!({ "an": an }).to_string());
        }
        if an && self.verfuegbar {
            let s = Arc::clone(self);
            std::thread::spawn(move || s.schritt());
        }
    }

    /// Eigener Thread: verzögert den Start nicht, ohne Internet findet er einfach nichts
    pub fn starten(self: &Arc<Self>) {
        if !self.verfuegbar {
            return;
        }
        let s = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(ERSTE);
            loop {
                s.schritt();
                std::thread::sleep(TAKT);
            }
        });
    }

    fn schritt(&self) {
        if !self.an() {
            return;
        }
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(ZEITLIMIT)).max_redirects(0).http_status_as_error(false).build().into();
        // nur Programmname und Version, keine Cookies, keine Kennung
        let ua = format!("ModBusProxy Client/{}", self.eigene);
        let Ok(mut r) = agent.get(QUELLE).header("User-Agent", &ua).call() else { return };
        if r.status() != 200 {
            return;
        }
        let Ok(text) = r.body_mut().with_config().limit(MAX_BYTES).read_to_string() else { return };
        self.merken(neuer_als(&text, &self.eigene));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reihenfolge_der_vorabversionen() {
        let v = |t: &str| Version::lesen(t).unwrap();
        let reihe = ["0.1.0", "1.0.0-alpha.3", "1.0.0-beta.1", "1.0.0-beta.2", "1.0.0-beta.10", "1.0.0-rc.1", "1.0.0", "1.0.1-beta.1", "1.0.1", "1.1.0"];
        for w in reihe.windows(2) {
            assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
        }
        for falsch in ["", "1.0", "v1.0.0", "1.0.0-beta", "1.0.0-Beta.1", "01.0.0", "1.0.0-beta.01", "<b>1.0.0</b>", "1.0.0 "] {
            assert!(Version::lesen(falsch).is_none(), "{falsch:?}");
        }
    }

    #[test]
    fn hinweis_nur_auf_neuere_gueltige_version() {
        assert_eq!(neuer_als(r#"{"version":"1.0.0-beta.2"}"#, "1.0.0-beta.1").as_deref(), Some("1.0.0-beta.2"));
        assert_eq!(neuer_als(r#"{"version":"1.0.0"}"#, "1.0.0-beta.10").as_deref(), Some("1.0.0"));
        assert_eq!(neuer_als(r#"{"version":"1.0.0-beta.1"}"#, "1.0.0-beta.1"), None);
        assert_eq!(neuer_als(r#"{"version":"javascript:alert(1)"}"#, "1.0.0-beta.1"), None);
        assert_eq!(neuer_als("kein json", "1.0.0-beta.1"), None);
        assert_eq!(anzeige("1.0.0-beta.1"), "1.0.0 Beta 1");
        assert_eq!(anzeige("1.0.0"), "1.0.0");
    }
}
