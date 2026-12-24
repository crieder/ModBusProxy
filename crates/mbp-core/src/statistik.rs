//! Usage statistics: a short report shortly after the start and then every 3 hours.
//!
//! The report holds only product, a random installation id, version, minutes since the
//! last report, kind of installation and edition. The id lives in its own file
//! (`statistik-kennung`) and has nothing to do with Freischaltung, licence or customer
//! data. Switched off (MBP_STATISTIK=aus or setting `statistik`), the id is withdrawn
//! once and deleted; switched on again, a new id is made.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::util::{unix_now, write_atomic};

/// Environment variable; "aus", "0", "false", "off" switch the statistics off.
pub const ENV: &str = "MBP_STATISTIK";
/// Endpoint base; `/melden` and `/loeschen` are appended.
pub const BASIS: &str = "https://software.solutions.foryou.at/mbp/ping/v1";
const DATEI: &str = "statistik-kennung";
const PRODUKT: &str = "mbp";
/// Upper limit of `laufzeit_min` (14 days).
pub const MAX_MIN: u64 = 20160;
pub const ERSTE: Duration = Duration::from_secs(60);
pub const TAKT: Duration = Duration::from_secs(3 * 3600);
const TIMEOUT: Duration = Duration::from_secs(5);

/// Kind of installation as reported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Art {
    #[default]
    Docker,
    Windows,
}

impl Art {
    pub fn as_str(self) -> &'static str {
        match self {
            Art::Docker => "docker",
            Art::Windows => "windows",
        }
    }
}

/// Set by the embedding program before `App::new` (not part of the config file).
#[derive(Clone, Debug)]
pub struct StatistikCfg {
    pub art: Art,
    /// Endpoint base; `None` never sends anything (tests).
    pub basis: Option<String>,
}

impl Default for StatistikCfg {
    fn default() -> Self {
        StatistikCfg { art: Art::Docker, basis: Some(BASIS.into()) }
    }
}

/// MBP_STATISTIK says off.
pub fn env_aus(wert: Option<&str>) -> bool {
    wert.is_some_and(|w| ["aus", "0", "false", "off"].contains(&w.trim().to_ascii_lowercase().as_str()))
}

/// Whole minutes from `seit` to `jetzt`, limited to 0..=MAX_MIN.
pub fn laufzeit_min(seit: f64, jetzt: f64) -> u64 {
    (((jetzt - seit) / 60.0).floor().max(0.0) as u64).min(MAX_MIN)
}

pub fn melde_body(kennung: &str, art: Art, pro: bool, laufzeit: u64) -> String {
    json!({"produkt": PRODUKT, "installation": kennung, "version": crate::edition::VERSION, "laufzeit_min": laufzeit.min(MAX_MIN),
           "art": art.as_str(), "ausgabe": if pro { "pro" } else { "frei" }})
    .to_string()
}

pub fn loesch_body(kennung: &str) -> String {
    json!({"produkt": PRODUKT, "installation": kennung}).to_string()
}

fn ist_kennung(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn datei(dir: &Path) -> PathBuf {
    dir.join(DATEI)
}

/// Stored id, if valid.
pub fn gespeicherte_kennung(dir: &Path) -> Option<String> {
    let t = std::fs::read_to_string(datei(dir)).ok()?;
    let t = t.trim();
    ist_kennung(t).then(|| t.to_string())
}

/// Stored id, or a new random one (16 bytes, lower-case hex) written to its own file.
pub fn kennung(dir: &Path) -> Option<String> {
    if let Some(k) = gespeicherte_kennung(dir) {
        return Some(k);
    }
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).ok()?;
    let k: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let _ = std::fs::create_dir_all(dir);
    write_atomic(&datei(dir), k.as_bytes()).map_err(|e| log::debug!("Statistik: Kennung nicht gespeichert ({e})")).ok()?;
    Some(k)
}

/// Sends one POST; the answer is never evaluated.
pub trait Senden: Send + Sync {
    fn post(&self, url: &str, body: &str);
}

struct Https(ureq::Agent);

impl Senden for Https {
    fn post(&self, url: &str, body: &str) {
        if let Err(e) = self.0.post(url).header("Content-Type", "application/json").send(body) {
            log::debug!("Statistik: {e}");
        }
    }
}

pub fn https() -> Box<dyn Senden> {
    Box::new(Https(crate::http::tls_agent(TIMEOUT, 0)))
}

pub struct Statistik {
    dir: PathBuf,
    art: Art,
    basis: Option<String>,
    env_aus: bool,
    einstellung: AtomicBool,
    /// Time of the last report (or start, or switching on).
    letzte: Mutex<f64>,
    /// One step at a time (periodic task and switching off).
    lauf: Mutex<()>,
    sender: Box<dyn Senden>,
}

impl Statistik {
    pub fn new(dir: &Path, cfg: &StatistikCfg, env_aus: bool, einstellung: bool, sender: Box<dyn Senden>) -> Statistik {
        Statistik {
            dir: dir.to_path_buf(),
            art: cfg.art,
            basis: cfg.basis.clone(),
            env_aus,
            einstellung: AtomicBool::new(einstellung),
            letzte: Mutex::new(unix_now()),
            lauf: Mutex::new(()),
            sender,
        }
    }

    pub fn an(&self) -> bool {
        !self.env_aus && self.einstellung()
    }

    pub fn einstellung(&self) -> bool {
        self.einstellung.load(Ordering::Relaxed)
    }

    /// Sends at all (endpoint set).
    pub fn aktiv(&self) -> bool {
        self.basis.is_some()
    }

    pub fn status(&self) -> Value {
        json!({"an": self.an(), "quelle": if self.env_aus { "umgebung" } else { "einstellung" }, "einstellung": self.einstellung(), "art": self.art.as_str()})
    }

    /// Changes the setting; true if it changed.
    pub fn setzen(&self, an: bool) -> bool {
        let alt = self.einstellung.swap(an, Ordering::Relaxed);
        if an && !alt {
            *self.letzte.lock().unwrap_or_else(|e| e.into_inner()) = unix_now();
        }
        alt != an
    }

    /// One step (blocking): report when on; when off, withdraw a stored id once and delete it.
    pub fn schritt(&self, pro: bool) {
        self.schritt_um(pro, unix_now());
    }

    fn schritt_um(&self, pro: bool, jetzt: f64) {
        let Some(basis) = &self.basis else { return };
        let _l = self.lauf.lock().unwrap_or_else(|e| e.into_inner());
        if self.an() {
            let Some(k) = kennung(&self.dir) else { return };
            let min = {
                let mut l = self.letzte.lock().unwrap_or_else(|e| e.into_inner());
                let m = laufzeit_min(*l, jetzt);
                *l = jetzt;
                m
            };
            self.sender.post(&format!("{basis}/melden"), &melde_body(&k, self.art, pro, min));
        } else if let Some(k) = gespeicherte_kennung(&self.dir) {
            self.sender.post(&format!("{basis}/loeschen"), &loesch_body(&k));
            let _ = std::fs::remove_file(datei(&self.dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default, Clone)]
    struct Mitschrift(Arc<Mutex<Vec<(String, String)>>>);

    impl Senden for Mitschrift {
        fn post(&self, url: &str, body: &str) {
            self.0.lock().unwrap().push((url.to_string(), body.to_string()));
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mbp-statistik-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn cfg() -> StatistikCfg {
        StatistikCfg { art: Art::Windows, basis: Some("http://test.invalid/ping".into()) }
    }

    #[test]
    fn body_aufbau() {
        let k = "0123456789abcdef0123456789abcdef";
        let b = melde_body(k, Art::Docker, false, 99_999);
        assert!(b.len() <= 512);
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(
            v,
            json!({"produkt": "mbp", "installation": k, "version": crate::edition::VERSION, "laufzeit_min": MAX_MIN, "art": "docker", "ausgabe": "frei"})
        );
        let v: Value = serde_json::from_str(&melde_body(k, Art::Windows, true, 5)).unwrap();
        assert_eq!((v["art"].clone(), v["ausgabe"].clone(), v["laufzeit_min"].clone()), (json!("windows"), json!("pro"), json!(5)));
        assert_eq!(serde_json::from_str::<Value>(&loesch_body(k)).unwrap(), json!({"produkt": "mbp", "installation": k}));
    }

    #[test]
    fn laufzeit_begrenzt() {
        assert_eq!(laufzeit_min(1000.0, 1000.0 + 59.9), 0);
        assert_eq!(laufzeit_min(1000.0, 1000.0 + 180.0 * 60.0), 180);
        assert_eq!(laufzeit_min(0.0, 100.0 * 86400.0), MAX_MIN);
        assert_eq!(laufzeit_min(5000.0, 1000.0), 0);
    }

    #[test]
    fn umgebung_abschalten() {
        for w in ["aus", "AUS", "0", "false", "off", " Off "] {
            assert!(env_aus(Some(w)), "{w}");
        }
        for w in [None, Some(""), Some("an"), Some("1"), Some("true")] {
            assert!(!env_aus(w), "{w:?}");
        }
    }

    #[test]
    fn kennungsdatei_eigen_und_stabil() {
        let d = tmp("kennung");
        let k = kennung(&d).unwrap();
        assert!(ist_kennung(&k));
        assert_eq!(kennung(&d).unwrap(), k);
        assert_eq!(std::fs::read_to_string(d.join("statistik-kennung")).unwrap(), k);
        std::fs::write(d.join("statistik-kennung"), "kaputt").unwrap();
        let neu = kennung(&d).unwrap();
        assert!(ist_kennung(&neu) && neu != k);
    }

    #[test]
    fn melden_abschalten_widerrufen() {
        let d = tmp("ablauf");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), false, true, Box::new(m.clone()));
        let t0 = *s.letzte.lock().unwrap();
        s.schritt_um(false, t0 + 125.0);
        let k = gespeicherte_kennung(&d).unwrap();
        {
            let log = m.0.lock().unwrap();
            assert_eq!(log[0].0, "http://test.invalid/ping/melden");
            let v: Value = serde_json::from_str(&log[0].1).unwrap();
            assert_eq!((v["installation"].clone(), v["laufzeit_min"].clone(), v["art"].clone()), (json!(k), json!(2), json!("windows")));
        }
        // off: withdraw once, id deleted, nothing more afterwards
        assert!(s.setzen(false));
        assert!(!s.setzen(false));
        s.schritt_um(false, t0 + 200.0);
        s.schritt_um(false, t0 + 300.0);
        {
            let log = m.0.lock().unwrap();
            assert_eq!(log.len(), 2);
            assert_eq!(log[1], ("http://test.invalid/ping/loeschen".into(), loesch_body(&k)));
        }
        assert!(gespeicherte_kennung(&d).is_none());
        // on again: new id
        s.setzen(true);
        s.schritt(false);
        assert_ne!(gespeicherte_kennung(&d).unwrap(), k);
        assert_eq!(m.0.lock().unwrap().len(), 3);
    }

    #[test]
    fn umgebung_hat_vorrang() {
        let d = tmp("umgebung");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("statistik-kennung"), "0123456789abcdef0123456789abcdef").unwrap();
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, true, Box::new(m.clone()));
        assert!(!s.an());
        assert_eq!(s.status(), json!({"an": false, "quelle": "umgebung", "einstellung": true, "art": "windows"}));
        s.schritt(false);
        s.schritt(false);
        let log = m.0.lock().unwrap();
        assert_eq!(log.len(), 1);
        assert!(log[0].0.ends_with("/loeschen"));
    }

    #[test]
    fn ohne_endpunkt_nichts() {
        let d = tmp("ohne");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &StatistikCfg { basis: None, ..cfg() }, false, true, Box::new(m.clone()));
        s.schritt(false);
        assert!(m.0.lock().unwrap().is_empty() && !d.join("statistik-kennung").exists());
    }
}
