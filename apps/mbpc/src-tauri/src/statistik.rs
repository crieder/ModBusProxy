// SPDX-License-Identifier: GPL-3.0-only
//! Nutzungsstatistik (Text dazu: ui/texte.js, „Info › Datenschutz“). Beim Start im Hintergrund und danach alle 3 h,
//! solange die App läuft: POST …/melden mit Kennung, Version und Laufzeit in Minuten seit der letzten Meldung in
//! diesem Lauf. Antworten werden nicht ausgewertet. Ausschalten sendet einmal …/loeschen und verwirft die Kennung;
//! klappt das mangels Netz nicht, holt der nächste Start die Löschbitte nach.
//! Zustand in <app_data_dir>/statistik.json, getrennt von den Serveradressen (die liegen im localStorage des Webviews).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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
    pub aktiv: bool,
    /// 32 Hex-Zeichen klein, entsteht beim ersten Senden
    pub installation: Option<String>,
    /// Kennung, deren Löschbitte noch nicht beim Server angekommen ist
    pub loeschen_offen: Option<String>,
}

impl Default for Zustand {
    fn default() -> Self {
        Zustand { aktiv: true, installation: None, loeschen_offen: None }
    }
}

pub struct Statistik {
    datei: Option<PathBuf>,
    version: String,
    zustand: Mutex<Zustand>,
    /// Zeitpunkt der letzten Meldung in diesem Lauf
    zuletzt: Mutex<Option<Instant>>,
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

/// Sendet; true, wenn der Server überhaupt geantwortet hat (Status egal)
fn senden(pfad: &str, body: &str) -> bool {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ZEITLIMIT))
        .http_status_as_error(false)
        .build()
        .into();
    agent
        .post(format!("{BASIS}/{pfad}"))
        .header("Content-Type", "application/json")
        .send(body)
        .is_ok()
}

impl Statistik {
    pub fn laden(datei: Option<PathBuf>, version: String) -> Arc<Self> {
        let zustand = datei
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Arc::new(Statistik { datei, version, zustand: Mutex::new(zustand), zuletzt: Mutex::new(None) })
    }

    fn speichern(&self, z: &Zustand) {
        if let Some(p) = &self.datei {
            if let Some(o) = p.parent() {
                let _ = std::fs::create_dir_all(o);
            }
            let _ = std::fs::write(p, serde_json::to_string(z).unwrap_or_default());
        }
    }

    fn sperre(&self) -> std::sync::MutexGuard<'_, Zustand> {
        self.zustand.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn aktiv(&self) -> bool {
        self.sperre().aktiv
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
            loop {
                s.melden();
                std::thread::sleep(ABSTAND);
            }
        });
    }

    fn melden(&self) {
        let id = {
            let mut z = self.sperre();
            if !z.aktiv {
                return;
            }
            match &z.installation {
                Some(id) => id.clone(),
                None => {
                    let id = neue_kennung();
                    z.installation = Some(id.clone());
                    self.speichern(&z);
                    id
                }
            }
        };
        let jetzt = Instant::now();
        let min = self.zuletzt.lock().map(|z| z.map_or(0, |t| laufzeit_min(jetzt - t))).unwrap_or(0);
        senden("melden", &body_melden(&id, &self.version, min));
        if let Ok(mut z) = self.zuletzt.lock() {
            *z = Some(jetzt);
        }
    }

    fn loeschen_nachholen(&self) {
        let Some(id) = self.sperre().loeschen_offen.clone() else { return };
        if senden("loeschen", &body_loeschen(&id)) {
            let mut z = self.sperre();
            if z.loeschen_offen.as_deref() == Some(&id) {
                z.loeschen_offen = None;
                self.speichern(&z);
            }
        }
    }

    /// Schalter „Nutzungsstatistik senden“
    pub fn setzen(self: &Arc<Self>, an: bool) {
        let mut z = self.sperre();
        if z.aktiv == an {
            return;
        }
        z.aktiv = an;
        if an {
            z.installation = Some(neue_kennung());
        } else if let Some(id) = z.installation.take() {
            z.loeschen_offen = Some(id);
        }
        self.speichern(&z);
        drop(z);
        if !an {
            let s = Arc::clone(self);
            std::thread::spawn(move || s.loeschen_nachholen());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn schalter_verwirft_und_erzeugt_kennung() {
        let datei = std::env::temp_dir().join(format!("mbpc-test-{}.json", neue_kennung()));
        let s = Statistik::laden(Some(datei.clone()), "0.1.0".into());
        assert!(s.aktiv());
        s.sperre().installation = Some("alt".into());
        // Ausschalten: Kennung weg, Löschbitte vorgemerkt (der Versand läuft im Thread und darf hier scheitern)
        {
            let mut z = s.sperre();
            z.aktiv = false;
            z.loeschen_offen = z.installation.take();
            s.speichern(&z);
        }
        let neu = Statistik::laden(Some(datei.clone()), "0.1.0".into());
        assert_eq!(*neu.sperre(), Zustand { aktiv: false, installation: None, loeschen_offen: Some("alt".into()) });
        // Wiedereinschalten (ohne Netz): neue Kennung
        neu.sperre().loeschen_offen = None;
        neu.setzen(true);
        let id = neu.sperre().installation.clone().unwrap();
        assert_ne!(id, "alt");
        assert_eq!(id.len(), 32);
        let _ = std::fs::remove_file(datei);
    }
}
