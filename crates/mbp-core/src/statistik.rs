//! Usage statistics: a short report about a minute after the start and then every 3 hours.
//!
//! The report holds only product, a random installation id, version, minutes since the
//! last report, kind of installation and edition. The id lives in its own file
//! (`statistik-kennung`) and has nothing to do with Freischaltung, licence or customer
//! data. There is no switch and no notice; the passage under Info > Datenschutz says what is sent.
//! Earlier objections stay valid silently and no new id is made: an old setting
//! `statistik: false` (former switch; a stored id is withdrawn once, retried until it went
//! through), an id deleted after the former notice was confirmed (`hinweis` in
//! `nutzungsstatistik.json` without an id file), or the server answering HTTP 410 with
//! `{"status":"widersprochen"}` (marked as `widersprochen`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use crate::util::{unix_now, write_atomic};

/// Endpoint base; `/melden` and `/loeschen` are appended.
pub const BASIS: &str = "https://software.solutions.foryou.at/mbp/ping/v1";
const DATEI: &str = "statistik-kennung";
/// Former notice confirmation and objection by the server.
const ZUSTAND: &str = "nutzungsstatistik.json";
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
    // an existing but unreadable or invalid id file is never replaced
    if datei(dir).exists() {
        return None;
    }
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).ok()?;
    let k: String = b.iter().map(|x| format!("{x:02x}")).collect();
    let _ = std::fs::create_dir_all(dir);
    write_atomic(&datei(dir), k.as_bytes()).map_err(|e| log::debug!("Statistik: Kennung nicht gespeichert ({e})")).ok()?;
    Some(k)
}

/// Answer of the server: status code and body, or `None` without an answer.
pub type Antwort = Option<(u16, String)>;

/// Sends one POST.
pub trait Senden: Send + Sync {
    fn post(&self, url: &str, body: &str) -> Antwort;
}

/// Only HTTP 410 with the body `{"status":"widersprochen"}` is an objection; any other 410
/// (an error page, say) is a failed report and is tried again later.
pub fn ist_widerspruch(a: &Antwort) -> bool {
    matches!(a, Some((410, b)) if serde_json::from_str::<Value>(b).is_ok_and(|v| v["status"] == "widersprochen"))
}

fn ok(a: &Antwort) -> bool {
    matches!(a, Some((200..=299, _)))
}

struct Https(ureq::Agent);

impl Senden for Https {
    fn post(&self, url: &str, body: &str) -> Antwort {
        match self.0.post(url).header("Content-Type", "application/json").send(body) {
            Ok(mut r) => {
                let code = r.status().as_u16();
                Some((code, r.body_mut().with_config().limit(4096).read_to_string().unwrap_or_default()))
            }
            Err(e) => {
                log::debug!("Statistik: {e}");
                None
            }
        }
    }
}

pub fn https() -> Box<dyn Senden> {
    Box::new(Https(crate::http::tls_agent(TIMEOUT, 0)))
}

/// State file: `Ok(Null)` if missing, `Err` if present but unreadable or damaged (then nothing is sent or overwritten).
fn zustand_lesen(dir: &Path) -> Result<Value, ()> {
    match std::fs::read_to_string(dir.join(ZUSTAND)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(_) => Err(()),
        Ok(t) => serde_json::from_str::<Value>(&t).ok().filter(Value::is_object).ok_or(()),
    }
}

pub struct Statistik {
    dir: PathBuf,
    art: Art,
    basis: Option<String>,
    /// Old setting `statistik: false` (former switch): an objection that stays valid.
    alt_aus: bool,
    /// Server answered 410 `widersprochen`, or the id was deleted earlier.
    server_aus: AtomicBool,
    /// Time of the last report (or start).
    letzte: Mutex<f64>,
    /// One step at a time.
    lauf: Mutex<()>,
    sender: Box<dyn Senden>,
}

impl Statistik {
    /// `einstellung` is the stored setting `statistik` (true if missing); false is an old objection.
    pub fn new(dir: &Path, cfg: &StatistikCfg, einstellung: bool, sender: Box<dyn Senden>) -> Statistik {
        let gelesen = zustand_lesen(dir);
        let z = gelesen.clone().unwrap_or(Value::Null);
        let gesetzt = |f: &str| z.get(f).is_some_and(|v| !v.is_null());
        // former notice confirmed but no id: the id was deleted after an objection, no new one
        let geloescht = gesetzt("hinweis") && !datei(dir).exists();
        // damaged state file: an earlier objection may be lost, so nothing is sent
        let unlesbar = gelesen.is_err();
        Statistik {
            dir: dir.to_path_buf(),
            art: cfg.art,
            basis: cfg.basis.clone(),
            alt_aus: !einstellung,
            server_aus: AtomicBool::new(gesetzt("widersprochen") || geloescht || unlesbar),
            letzte: Mutex::new(unix_now()),
            lauf: Mutex::new(()),
            sender,
        }
    }

    /// Earlier objection on record (old setting, deleted id or server).
    pub fn widersprochen(&self) -> bool {
        self.alt_aus || self.server_aus.load(Ordering::Relaxed)
    }

    /// The old setting `statistik: false`, kept in the settings file so an update never turns it on.
    pub fn alter_widerspruch(&self) -> bool {
        self.alt_aus
    }

    /// Reports are sent.
    pub fn an(&self) -> bool {
        !self.widersprochen()
    }

    /// Sends at all (endpoint set).
    pub fn aktiv(&self) -> bool {
        self.basis.is_some()
    }

    pub fn status(&self) -> Value {
        json!({"an": self.an(), "art": self.art.as_str()})
    }

    fn zustand_merken(&self, feld: &str) -> Result<(), String> {
        // a damaged state file is not overwritten
        let mut z = zustand_lesen(&self.dir).map_err(|_| "Zustandsdatei unlesbar".to_string())?;
        if !z.is_object() {
            z = json!({});
        }
        z[feld] = json!(unix_now().round() as i64);
        let _ = std::fs::create_dir_all(&self.dir);
        write_atomic(&self.dir.join(ZUSTAND), format!("{z:#}\n").as_bytes()).map_err(|e| format!("Nicht gespeichert: {e}"))
    }

    /// Objection on record in the state file (saved now if missing); false if it cannot be saved.
    fn vermerkt(&self) -> bool {
        match zustand_lesen(&self.dir) {
            Ok(z) if ["widersprochen", "hinweis"].iter().any(|f| z.get(*f).is_some_and(|v| !v.is_null())) => true,
            Ok(_) => self.zustand_merken("widersprochen").is_ok(),
            Err(()) => false,
        }
    }

    /// One step (blocking): report when on; after an objection, withdraw a stored id once.
    pub fn schritt(&self, pro: bool) {
        self.schritt_um(pro, unix_now());
    }

    fn schritt_um(&self, pro: bool, jetzt: f64) {
        let Some(basis) = &self.basis else { return };
        let _l = self.lauf.lock().unwrap_or_else(|e| e.into_inner());
        if self.widersprochen() {
            // old switch: ask the server to delete. Done only with 2xx (or 410); 404 means
            // wrong address or product not set up, nothing deleted: the id is kept and the request repeated later
            if let Some(k) = gespeicherte_kennung(&self.dir) {
                // the objection must be on record before the id goes, otherwise a restart would make a new one
                if !self.alt_aus && !self.vermerkt() {
                    return;
                }
                let a = self.sender.post(&format!("{basis}/loeschen"), &loesch_body(&k));
                if ok(&a) || matches!(a, Some((410, _))) {
                    let _ = std::fs::remove_file(datei(&self.dir));
                }
            }
        } else if self.an() {
            let Some(k) = kennung(&self.dir) else { return };
            let min = laufzeit_min(*self.letzte.lock().unwrap_or_else(|e| e.into_inner()), jetzt);
            let a = self.sender.post(&format!("{basis}/melden"), &melde_body(&k, self.art, pro, min));
            if ist_widerspruch(&a) {
                // objection via the legal notice: the server already deleted the data
                self.server_aus.store(true, Ordering::Relaxed);
                // the id goes only once the objection is on record, otherwise a restart would make a new one
                match self.zustand_merken("widersprochen") {
                    Ok(()) => {
                        let _ = std::fs::remove_file(datei(&self.dir));
                    }
                    Err(e) => log::warn!("Statistik: Widerspruch {e}"),
                }
                log::info!("Nutzungsstatistik: widersprochen, MBP sendet nichts mehr");
            } else if ok(&a) {
                *self.letzte.lock().unwrap_or_else(|e| e.into_inner()) = jetzt;
            }
            // any other answer: failed, the run time adds up until the next report goes through
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Counting test sender; answers with the set answer (default 204).
    #[derive(Clone)]
    struct Mitschrift(Arc<Mutex<Vec<(String, String)>>>, Arc<Mutex<Antwort>>);

    impl Default for Mitschrift {
        fn default() -> Self {
            Mitschrift(Arc::default(), Arc::new(Mutex::new(Some((204, String::new())))))
        }
    }

    impl Mitschrift {
        fn antwort(&self, a: Antwort) {
            *self.1.lock().unwrap() = a;
        }
        fn zahl(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }

    impl Senden for Mitschrift {
        fn post(&self, url: &str, body: &str) -> Antwort {
            self.0.lock().unwrap().push((url.to_string(), body.to_string()));
            self.1.lock().unwrap().clone()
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

    const K: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn body_aufbau() {
        let b = melde_body(K, Art::Docker, false, 99_999);
        assert!(b.len() <= 512);
        let v: Value = serde_json::from_str(&b).unwrap();
        assert_eq!(
            v,
            json!({"produkt": "mbp", "installation": K, "version": crate::edition::VERSION, "laufzeit_min": MAX_MIN, "art": "docker", "ausgabe": "frei"})
        );
        let v: Value = serde_json::from_str(&melde_body(K, Art::Windows, true, 5)).unwrap();
        assert_eq!((v["art"].clone(), v["ausgabe"].clone(), v["laufzeit_min"].clone()), (json!("windows"), json!("pro"), json!(5)));
        assert_eq!(serde_json::from_str::<Value>(&loesch_body(K)).unwrap(), json!({"produkt": "mbp", "installation": K}));
    }

    #[test]
    fn laufzeit_begrenzt() {
        assert_eq!(laufzeit_min(1000.0, 1000.0 + 59.9), 0);
        assert_eq!(laufzeit_min(1000.0, 1000.0 + 180.0 * 60.0), 180);
        assert_eq!(laufzeit_min(0.0, 100.0 * 86400.0), MAX_MIN);
        assert_eq!(laufzeit_min(5000.0, 1000.0), 0);
    }

    #[test]
    fn widerspruch_nur_410_mit_koerper() {
        assert!(ist_widerspruch(&Some((410, r#"{"status":"widersprochen"}"#.into()))));
        assert!(ist_widerspruch(&Some((410, r#"{ "status": "widersprochen", "x": 1 }"#.into()))));
        for a in [
            None,
            Some((410, String::new())),
            Some((410, "<html>Gone</html>".into())),
            Some((410, r#"{"status":"fehler"}"#.into())),
            Some((200, r#"{"status":"widersprochen"}"#.into())),
            Some((500, String::new())),
        ] {
            assert!(!ist_widerspruch(&a), "{a:?}");
        }
    }

    #[test]
    fn kennungsdatei_eigen_und_stabil() {
        let d = tmp("kennung");
        let k = kennung(&d).unwrap();
        assert!(ist_kennung(&k));
        assert_eq!(kennung(&d).unwrap(), k);
        assert_eq!(std::fs::read_to_string(d.join("statistik-kennung")).unwrap(), k);
    }

    #[test]
    fn sendet_ohne_hinweis() {
        let d = tmp("sofort");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        assert!(s.an() && !s.widersprochen());
        assert_eq!(s.status(), json!({"an": true, "art": "windows"}));
        let t0 = *s.letzte.lock().unwrap();
        s.schritt_um(false, t0 + 125.0);
        let k = gespeicherte_kennung(&d).unwrap();
        let log = m.0.lock().unwrap();
        assert_eq!(log[0].0, "http://test.invalid/ping/melden");
        let v: Value = serde_json::from_str(&log[0].1).unwrap();
        assert_eq!((v["installation"].clone(), v["laufzeit_min"].clone(), v["art"].clone()), (json!(k), json!(2), json!("windows")));
    }

    #[test]
    fn update_behaelt_kennung() {
        // earlier version: id and confirmed notice exist; the id stays and reports go on
        let d = tmp("update");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("statistik-kennung"), K).unwrap();
        std::fs::write(d.join(ZUSTAND), r#"{"hinweis": 1}"#).unwrap();
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        assert!(s.an());
        s.schritt(false);
        assert_eq!(gespeicherte_kennung(&d).as_deref(), Some(K), "bisherige Kennung bleibt");
        assert_eq!(m.zahl(), 1);
    }

    #[test]
    fn geloeschte_kennung_bleibt_weg() {
        // former notice confirmed, id deleted after an objection: nothing sent, no new id
        let d = tmp("geloescht");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(ZUSTAND), r#"{"hinweis": 1}"#).unwrap();
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        assert!(s.widersprochen() && !s.an());
        s.schritt(false);
        assert_eq!(m.zahl(), 0);
        assert!(gespeicherte_kennung(&d).is_none());
    }

    #[test]
    fn unlesbarer_zustand_sendet_nichts() {
        // damaged state file: nothing sent, the file and the id stay as they are
        let d = tmp("kaputt");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(ZUSTAND), "{kaputt").unwrap();
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        assert!(s.widersprochen() && !s.an());
        s.schritt(false);
        assert_eq!(m.zahl(), 0);
        assert!(!datei(&d).exists());
        assert_eq!(std::fs::read_to_string(d.join(ZUSTAND)).unwrap(), "{kaputt");
    }

    #[test]
    fn ungueltige_kennungsdatei_bleibt() {
        let d = tmp("kennung-ungueltig");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(datei(&d), "xyz").unwrap();
        assert!(kennung(&d).is_none());
        assert_eq!(std::fs::read_to_string(datei(&d)).unwrap(), "xyz");
    }

    #[test]
    fn alter_widerspruch_gilt() {
        // former switch off (setting false), id already withdrawn: no id, nothing sent
        let d = tmp("alt");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), false, Box::new(m.clone()));
        assert!(s.widersprochen() && s.alter_widerspruch() && !s.an());
        for _ in 0..3 {
            s.schritt(false);
        }
        assert_eq!(m.zahl(), 0);
        assert!(!d.join("statistik-kennung").exists());
        assert_eq!(s.status(), json!({"an": false, "art": "windows"}));
    }

    #[test]
    fn alter_schalter_widerruft_kennung() {
        let d = tmp("widerruf");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("statistik-kennung"), K).unwrap();
        let m = Mitschrift::default();
        // without an answer the withdrawal is tried again
        m.antwort(None);
        let s = Statistik::new(&d, &cfg(), false, Box::new(m.clone()));
        assert!(!s.an() && s.widersprochen());
        s.schritt(false);
        assert!(gespeicherte_kennung(&d).is_some());
        // 404 (wrong address, nothing deleted): id kept, tried again
        m.antwort(Some((404, String::new())));
        s.schritt(false);
        assert!(gespeicherte_kennung(&d).is_some());
        // 500: likewise kept, tried again
        m.antwort(Some((500, String::new())));
        s.schritt(false);
        assert!(gespeicherte_kennung(&d).is_some());
        m.antwort(Some((204, String::new())));
        s.schritt(false);
        s.schritt(false);
        {
            let log = m.0.lock().unwrap();
            assert_eq!(log.len(), 4);
            assert!(log.iter().all(|(u, b)| u.ends_with("/loeschen") && b == &loesch_body(K)), "nie /melden");
        }
        assert!(gespeicherte_kennung(&d).is_none());
    }

    #[test]
    fn server_widerspruch_410() {
        let d = tmp("410");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        // 410 without the body: failed, tried again
        m.antwort(Some((410, "<html>Gone</html>".into())));
        s.schritt(false);
        assert!(!s.widersprochen() && gespeicherte_kennung(&d).is_some());
        s.schritt(false);
        assert_eq!(m.zahl(), 2);
        // 410 with the body: objection, id gone, nothing sent anymore, also after a restart
        m.antwort(Some((410, r#"{"status":"widersprochen"}"#.into())));
        s.schritt(false);
        assert_eq!(m.zahl(), 3);
        assert!(s.widersprochen() && !s.an());
        assert!(gespeicherte_kennung(&d).is_none());
        m.antwort(Some((204, String::new())));
        s.schritt(false);
        s.schritt(false);
        assert_eq!(m.zahl(), 3);
        assert!(gespeicherte_kennung(&d).is_none(), "keine neue Kennung");
        let s2 = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        assert!(s2.widersprochen());
        s2.schritt(false);
        assert_eq!(m.zahl(), 3);
        assert!(gespeicherte_kennung(&d).is_none());
    }

    #[test]
    fn fehlschlag_zaehlt_laufzeit_weiter() {
        let d = tmp("fehl");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &cfg(), true, Box::new(m.clone()));
        let t0 = *s.letzte.lock().unwrap();
        m.antwort(Some((503, String::new())));
        s.schritt_um(false, t0 + 60.0);
        m.antwort(Some((200, String::new())));
        s.schritt_um(false, t0 + 180.0);
        s.schritt_um(false, t0 + 240.0);
        let log = m.0.lock().unwrap();
        let min: Vec<Value> = log.iter().map(|(_, b)| serde_json::from_str::<Value>(b).unwrap()["laufzeit_min"].clone()).collect();
        assert_eq!(min, vec![json!(1), json!(3), json!(1)]);
    }

    #[test]
    fn ohne_endpunkt_nichts() {
        let d = tmp("ohne");
        let m = Mitschrift::default();
        let s = Statistik::new(&d, &StatistikCfg { basis: None, ..cfg() }, true, Box::new(m.clone()));
        s.schritt(false);
        assert_eq!(m.zahl(), 0);
    }
}
