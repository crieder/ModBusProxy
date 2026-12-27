// SPDX-License-Identifier: GPL-3.0-only
//! Nutzungsstatistik (Text dazu nur in NOTICE). Kein Schalter und kein Hinweis.
//! Beim Start im Hintergrund und danach alle 3 h, solange die App läuft: POST …/melden mit Kennung, Version und
//! Laufzeit in Minuten seit der letzten Meldung in diesem Lauf. Die Kennung entsteht bei der ersten Meldung.
//! Frühere Widersprüche gelten still weiter, eine neue Kennung entsteht dann nicht: der frühere Schalter
//! (`aktiv: false`; eine damals offene Löschbitte holt der Start nach, erledigt nur bei 2xx oder 410), eine nach dem
//! früheren Hinweis gelöschte Kennung (`hinweis` ohne `installation`) und die Antwort HTTP 410 mit
//! `{"status":"widersprochen"}`. Jede andere Antwort ohne 2xx gilt als fehlgeschlagene Meldung und wird beim nächsten
//! Mal wiederholt.
//! Zustand in <app_data_dir>/statistik.json, getrennt von den Serveradressen (die liegen im localStorage des Webviews).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BASIS: &str = "https://software.solutions.foryou.at/mbpc/ping/v1";
const ABSTAND: Duration = Duration::from_secs(3 * 3600);
const ZEITLIMIT: Duration = Duration::from_secs(5);
const MAX_LAUFZEIT_MIN: u64 = 20_160;
const MAX_BODY: usize = 512;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Zustand {
    /// false: der frühere Schalter war aus, das gilt als Widerspruch weiter
    pub aktiv: bool,
    /// Früher: Hinweis mit „OK“ bestätigt. Ohne `installation` heißt das: Kennung nach einem Widerspruch gelöscht
    pub hinweis: bool,
    /// Der Server hat mit 410 `widersprochen` geantwortet (Widerspruch über das Impressum)
    pub widersprochen: bool,
    /// 32 Hex-Zeichen klein, entsteht bei der ersten Meldung
    pub installation: Option<String>,
    /// Kennung, deren Löschbitte noch nicht beim Server angekommen ist
    pub loeschen_offen: Option<String>,
}

impl Default for Zustand {
    fn default() -> Self {
        Zustand { aktiv: true, hinweis: false, widersprochen: false, installation: None, loeschen_offen: None }
    }
}

impl Zustand {
    fn widersprochen(&self) -> bool {
        !self.aktiv || self.widersprochen || (self.hinweis && self.installation.is_none())
    }
}

/// Antwort des Servers: Status und Text, `None` ohne Antwort
pub type Antwort = Option<(u16, String)>;
type Sender = Box<dyn Fn(&str, &str) -> Antwort + Send + Sync>;

pub struct Statistik {
    datei: Option<PathBuf>,
    version: String,
    zustand: Mutex<Zustand>,
    /// Zustandsdatei vorhanden, aber unlesbar oder beschädigt: nichts senden, nichts überschreiben
    unlesbar: bool,
    /// Zeitpunkt der letzten Meldung in diesem Lauf
    zuletzt: Mutex<Option<Instant>>,
    /// Der Melde-Thread läuft schon
    laeuft: AtomicBool,
    sender: Sender,
}

pub fn neue_kennung() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("Zufallszahlen");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Gerundete Minuten, begrenzt auf 0..=20160
pub fn laufzeit_min(d: Duration) -> u64 {
    ((d.as_secs() + 30) / 60).min(MAX_LAUFZEIT_MIN)
}

pub fn body_melden(installation: &str, version: &str, laufzeit_min: u64) -> String {
    let b = serde_json::json!({
        "produkt": "mbpc",
        "installation": installation,
        "version": version,
        "laufzeit_min": laufzeit_min.min(MAX_LAUFZEIT_MIN),
    })
    .to_string();
    debug_assert!(b.len() <= MAX_BODY);
    b
}

pub fn body_loeschen(installation: &str) -> String {
    serde_json::json!({ "produkt": "mbpc", "installation": installation }).to_string()
}

/// Nur HTTP 410 mit dem Text `{"status":"widersprochen"}` ist ein Widerspruch, eine andere 410 (etwa eine
/// Fehlerseite) eine fehlgeschlagene Meldung
pub fn ist_widerspruch(a: &Antwort) -> bool {
    matches!(a, Some((410, t)) if serde_json::from_str::<Value>(t).is_ok_and(|v| v["status"] == "widersprochen"))
}

/// Sendet über HTTPS
fn senden(pfad: &str, body: &str) -> Antwort {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ZEITLIMIT))
        .http_status_as_error(false)
        .build()
        .into();
    let mut r = agent
        .post(format!("{BASIS}/{pfad}"))
        .header("Content-Type", "application/json")
        .send(body)
        .ok()?;
    let code = r.status().as_u16();
    Some((code, r.body_mut().with_config().limit(4096).read_to_string().unwrap_or_default()))
}

impl Statistik {
    pub fn laden(datei: Option<PathBuf>, version: String) -> Arc<Self> {
        Self::mit_sender(datei, version, Box::new(senden))
    }

    fn mit_sender(datei: Option<PathBuf>, version: String, sender: Sender) -> Arc<Self> {
        // nur eine fehlende Datei gilt als neue Installation
        let gelesen = match datei.as_ref().map(std::fs::read_to_string) {
            None => Ok(None),
            Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Some(Err(_)) => Err(()),
            Some(Ok(t)) => serde_json::from_str::<Zustand>(&t).map(Some).map_err(|_| ()),
        };
        let unlesbar = gelesen.is_err();
        Arc::new(Statistik {
            datei,
            version,
            zustand: Mutex::new(gelesen.ok().flatten().unwrap_or_default()),
            unlesbar,
            zuletzt: Mutex::new(None),
            laeuft: AtomicBool::new(false),
            sender,
        })
    }

    fn speichern(&self, z: &Zustand) -> Result<(), String> {
        let Some(p) = &self.datei else { return Err("kein Datenordner".into()) };
        if self.unlesbar {
            return Err("Zustandsdatei unlesbar".into());
        }
        if let Some(o) = p.parent() {
            let _ = std::fs::create_dir_all(o);
        }
        std::fs::write(p, serde_json::to_string(z).unwrap_or_default()).map_err(|e| e.to_string())
    }

    fn sperre(&self) -> std::sync::MutexGuard<'_, Zustand> {
        self.zustand.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn an(&self) -> bool {
        !self.unlesbar && !self.sperre().widersprochen()
    }

    /// Hintergrund-Thread: offene Löschbitte nachholen, dann melden und alle 3 h wiederholen
    pub fn starten(self: &Arc<Self>) {
        // ring als Krypto für rustls (ureq ohne eigenen Provider, kein aws-lc/cmake für Android nötig). Seit rustls
        // 0.23.48 als veraltet markiert, weil ring keine Post-Quanten-Verfahren hat; für den Statistik-Ping unerheblich.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let s = Arc::clone(self);
        std::thread::spawn(move || {
            s.loeschen_nachholen();
            s.schleife();
        });
    }

    /// Meldet alle 3 h, solange nicht widersprochen ist; läuft höchstens einmal
    fn schleife(&self) {
        if !self.an() || self.laeuft.swap(true, Ordering::SeqCst) {
            return;
        }
        while self.melden() {
            std::thread::sleep(ABSTAND);
        }
    }

    /// Gespeicherte Kennung oder eine neue; None nach einem Widerspruch oder wenn sie sich nicht speichern lässt
    /// (ohne feste Kennung wird nichts gesendet)
    fn kennung(&self) -> Option<String> {
        let mut z = self.sperre();
        if self.unlesbar || z.widersprochen() {
            return None;
        }
        if let Some(id) = &z.installation {
            return Some(id.clone());
        }
        let id = neue_kennung();
        z.installation = Some(id.clone());
        if self.speichern(&z).is_err() {
            z.installation = None;
            return None;
        }
        Some(id)
    }

    /// Eine Meldung; false, wenn ab jetzt nichts mehr gesendet wird
    fn melden(&self) -> bool {
        let Some(id) = self.kennung() else { return false };
        let jetzt = Instant::now();
        let min = self.zuletzt.lock().map(|z| z.map_or(0, |t| laufzeit_min(jetzt - t))).unwrap_or(0);
        let a = (self.sender)("melden", &body_melden(&id, &self.version, min));
        if ist_widerspruch(&a) {
            // Widerspruch über das Impressum: Der Server hat die Daten schon gelöscht
            let mut z = self.sperre();
            z.widersprochen = true;
            z.installation = None;
            let _ = self.speichern(&z);
            return false;
        }
        if matches!(a, Some((200..=299, _)))
            && let Ok(mut z) = self.zuletzt.lock()
        {
            *z = Some(jetzt);
        }
        true
    }

    fn loeschen_nachholen(&self) {
        let Some(id) = self.sperre().loeschen_offen.clone() else { return };
        // nur 2xx (oder 410) heißt gelöscht; 404 und alles andere: beim nächsten Start wieder
        if matches!((self.sender)("loeschen", &body_loeschen(&id)), Some((200..=299 | 410, _))) {
            let mut z = self.sperre();
            if z.loeschen_offen.as_deref() == Some(&id) {
                z.loeschen_offen = None;
                let _ = self.speichern(&z);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zählender Test-Sender mit einstellbarer Antwort
    #[derive(Clone)]
    struct Mitschrift(Arc<Mutex<Vec<(String, String)>>>, Arc<Mutex<Antwort>>);

    impl Mitschrift {
        fn neu() -> Self {
            Mitschrift(Arc::default(), Arc::new(Mutex::new(Some((204, String::new())))))
        }
        fn sender(&self) -> Sender {
            let m = self.clone();
            Box::new(move |p, b| {
                m.0.lock().unwrap().push((p.to_string(), b.to_string()));
                m.1.lock().unwrap().clone()
            })
        }
        fn antwort(&self, a: Antwort) {
            *self.1.lock().unwrap() = a;
        }
        fn zahl(&self) -> usize {
            self.0.lock().unwrap().len()
        }
    }

    fn datei() -> PathBuf {
        std::env::temp_dir().join(format!("mbpc-test-{}.json", neue_kennung()))
    }

    #[test]
    fn body_melden_aufbau() {
        let id = neue_kennung();
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        let b = body_melden(&id, "0.1.0", 180);
        assert!(b.len() <= MAX_BODY);
        let v: serde_json::Value = serde_json::from_str(&b).unwrap();
        let mut felder: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        felder.sort();
        assert_eq!(felder, ["installation", "laufzeit_min", "produkt", "version"]);
        assert_eq!(v["produkt"], "mbpc");
        assert_eq!(v["installation"], id.as_str());
        assert_eq!(v["laufzeit_min"], 180);
        assert!(!b.contains("ausgabe"));
        assert!(body_melden(&id, "0.1.0", 99_999).contains("\"laufzeit_min\":20160"));
    }

    #[test]
    fn body_loeschen_aufbau() {
        let v: serde_json::Value = serde_json::from_str(&body_loeschen("ab")).unwrap();
        assert_eq!(v, serde_json::json!({ "produkt": "mbpc", "installation": "ab" }));
    }

    #[test]
    fn laufzeit_begrenzt_und_gerundet() {
        assert_eq!(laufzeit_min(Duration::ZERO), 0);
        assert_eq!(laufzeit_min(Duration::from_secs(29)), 0);
        assert_eq!(laufzeit_min(Duration::from_secs(30)), 1);
        assert_eq!(laufzeit_min(Duration::from_secs(3 * 3600)), 180);
        assert_eq!(laufzeit_min(Duration::from_secs(30 * 86_400)), 20_160);
    }

    #[test]
    fn widerspruch_nur_410_mit_text() {
        assert!(ist_widerspruch(&Some((410, r#"{"status":"widersprochen"}"#.into()))));
        for a in [None, Some((410, String::new())), Some((410, "<html>Gone</html>".into())), Some((200, r#"{"status":"widersprochen"}"#.into()))] {
            assert!(!ist_widerspruch(&a), "{a:?}");
        }
    }

    #[test]
    fn sendet_ohne_hinweis() {
        let d = datei();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(s.an());
        assert!(s.melden());
        let k = s.sperre().installation.clone().unwrap();
        assert_eq!(k.len(), 32);
        assert_eq!(m.0.lock().unwrap()[0], ("melden".to_string(), body_melden(&k, "0.1.0", 0)));
        // die Kennung bleibt über den Neustart
        let neu = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(neu.melden());
        assert_eq!(neu.sperre().installation.as_deref(), Some(k.as_str()));
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn kaputte_datei_bleibt() {
        // beschädigte Zustandsdatei: nichts senden, nichts überschreiben
        let d = datei();
        std::fs::write(&d, "{kaputt").unwrap();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(!s.an());
        assert!(!s.melden());
        s.loeschen_nachholen();
        assert_eq!(m.zahl(), 0);
        assert_eq!(std::fs::read_to_string(&d).unwrap(), "{kaputt");
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn update_behaelt_kennung() {
        let d = datei();
        std::fs::write(&d, r#"{"aktiv":true,"hinweis":true,"installation":"0123456789abcdef0123456789abcdef","loeschen_offen":null}"#).unwrap();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(s.melden());
        assert!(m.0.lock().unwrap()[0].1.contains("0123456789abcdef0123456789abcdef"));
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn geloeschte_kennung_bleibt_weg() {
        // früher bestätigt, Kennung nach einem Widerspruch gelöscht: nichts senden, keine neue Kennung
        let d = datei();
        std::fs::write(&d, r#"{"aktiv":true,"hinweis":true,"installation":null,"loeschen_offen":null}"#).unwrap();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(!s.an());
        s.schleife();
        assert!(!s.melden());
        assert_eq!(m.zahl(), 0);
        assert!(s.sperre().installation.is_none());
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn alter_widerspruch_gilt() {
        // früherer Schalter aus: keine Kennung, nichts gesendet außer der offenen Löschbitte
        let d = datei();
        std::fs::write(&d, r#"{"aktiv":false,"installation":null,"loeschen_offen":"alt"}"#).unwrap();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(!s.an());
        s.loeschen_nachholen();
        s.schleife();
        assert!(!s.melden());
        assert_eq!(*m.0.lock().unwrap(), vec![("loeschen".to_string(), body_loeschen("alt"))]);
        let neu = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert_eq!(*neu.sperre(), Zustand { aktiv: false, hinweis: false, widersprochen: false, installation: None, loeschen_offen: None });
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn loeschbitte_nur_bei_2xx_erledigt() {
        let d = datei();
        std::fs::write(&d, r#"{"aktiv":false,"installation":null,"loeschen_offen":"alt"}"#).unwrap();
        let m = Mitschrift::neu();
        for a in [None, Some((404, String::new())), Some((500, String::new()))] {
            m.antwort(a);
            Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender()).loeschen_nachholen();
            let neu = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
            assert_eq!(neu.sperre().loeschen_offen.as_deref(), Some("alt"), "bleibt offen");
        }
        m.antwort(Some((204, String::new())));
        Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender()).loeschen_nachholen();
        assert!(Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender()).sperre().loeschen_offen.is_none());
        assert_eq!(m.zahl(), 4);
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn server_widerspruch_410() {
        let d = datei();
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        // 410 ohne den Text: fehlgeschlagen, es geht weiter
        m.antwort(Some((410, "<html>Gone</html>".into())));
        assert!(s.melden());
        assert!(s.melden());
        assert!(s.an());
        // 410 mit dem Text: widersprochen, Kennung weg, nichts mehr, auch nach dem Neustart
        m.antwort(Some((410, r#"{"status":"widersprochen"}"#.into())));
        assert!(!s.melden());
        assert_eq!(m.zahl(), 3);
        assert!(!s.an() && s.sperre().installation.is_none());
        m.antwort(Some((204, String::new())));
        assert!(!s.melden());
        let neu = Statistik::mit_sender(Some(d.clone()), "0.1.0".into(), m.sender());
        assert!(neu.sperre().installation.is_none());
        neu.schleife();
        assert!(!neu.melden());
        assert_eq!(m.zahl(), 3);
        let _ = std::fs::remove_file(d);
    }

    #[test]
    fn ohne_speicher_nichts_gesendet() {
        // ohne Datenordner keine feste Kennung: nichts senden
        let m = Mitschrift::neu();
        let s = Statistik::mit_sender(None, "0.1.0".into(), m.sender());
        assert!(!s.melden());
        assert_eq!(m.zahl(), 0);
    }
}
