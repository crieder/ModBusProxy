//! Hint about a newer version (Windows app only, never Docker): at the start and then once a day
//! MBP fetches a small file holding nothing but the current version number. Only that number is
//! taken over, after a strict check; the link to the product page is fixed in the program.
//! No installation id, nothing about the device or the user is sent. Nothing is downloaded or
//! installed. Without internet the check simply finds nothing.

use std::sync::Mutex;
use std::time::Duration;

/// Environment variable; "aus", "0", "false", "off" switch the check off (tests).
pub const ENV: &str = "MBP_UPDATEPRUEFUNG";

/// Environment value "aus", "0", "false" or "off" switches the version check off.
pub fn env_aus(wert: Option<&str>) -> bool {
    wert.is_some_and(|w| ["aus", "0", "false", "off"].contains(&w.trim().to_ascii_lowercase().as_str()))
}
pub const QUELLE: &str = "https://software.solutions.foryou.at/mbp/version.json";
/// Product page the hint links to; never taken from the file.
pub const PRODUKTSEITE: &str = "https://software.solutions.foryou.at/modbusproxy/";
pub const ERSTE: Duration = Duration::from_secs(30);
pub const TAKT: Duration = Duration::from_secs(24 * 3600);
const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BYTES: u64 = 1024;

/// `MAJOR.MINOR.PATCH` with an optional `-alpha.N`, `-beta.N` or `-rc.N`; ordered so that
/// `beta.1 < beta.2 < beta.10 < rc.1 < final`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    kern: (u32, u32, u32),
    /// (stage, number); a final release is (3, 0), above every pre-release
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

/// The version from the file, if it is valid and newer than `eigene`.
pub fn neuer_als(antwort: &str, eigene: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(antwort).ok()?;
    let text = v.get("version")?.as_str()?;
    (Version::lesen(text)? > Version::lesen(eigene)?).then(|| text.to_string())
}

pub struct NeueVersion {
    quelle: Option<String>,
    an: Mutex<bool>,
    gefunden: Mutex<Option<String>>,
}

impl NeueVersion {
    /// `quelle` `None` never asks (Docker, tests).
    pub fn new(quelle: Option<String>, an: bool) -> Self {
        NeueVersion { quelle, an: Mutex::new(an), gefunden: Mutex::new(None) }
    }

    pub fn verfuegbar(&self) -> bool {
        self.quelle.is_some()
    }

    pub fn einstellung(&self) -> bool {
        *self.an.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn setzen(&self, an: bool) -> bool {
        let mut g = self.an.lock().unwrap_or_else(|e| e.into_inner());
        let neu = *g != an;
        *g = an;
        if !an {
            *self.gefunden.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        neu
    }

    /// The newer version found, only while the check is on.
    pub fn gefunden(&self) -> Option<String> {
        if !self.einstellung() {
            return None;
        }
        self.gefunden.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// One check; blocking, at most 5 s. Errors leave the last result as it is.
    pub fn schritt(&self) {
        let Some(q) = &self.quelle else { return };
        if !self.einstellung() {
            return;
        }
        let agent = crate::http::tls_agent(TIMEOUT, 0);
        // only the program name and version, no cookies, no installation id
        let Ok(mut r) = agent.get(q).header("User-Agent", concat!("ModBusProxy/", env!("CARGO_PKG_VERSION"))).call() else { return };
        if r.status() != 200 {
            return;
        }
        let Ok(text) = r.body_mut().with_config().limit(MAX_BYTES).read_to_string() else { return };
        *self.gefunden.lock().unwrap_or_else(|e| e.into_inner()) = neuer_als(&text, crate::edition::VERSION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(t: &str) -> Version {
        Version::lesen(t).unwrap()
    }

    #[test]
    fn beta_versions_order_numerically_and_below_the_final() {
        let reihe = ["1.9.9", "2.0.0-alpha.3", "2.0.0-beta.1", "2.0.0-beta.2", "2.0.0-beta.10", "2.0.0-rc.1", "2.0.0", "2.0.1-beta.1", "2.0.1", "2.1.0", "10.0.0"];
        for w in reihe.windows(2) {
            assert!(v(w[0]) < v(w[1]), "{} < {}", w[0], w[1]);
        }
        assert_eq!(v("2.0.0-beta.1"), v("2.0.0-beta.1"));
    }

    #[test]
    fn only_strict_version_numbers_are_taken() {
        for falsch in ["", "2.0", "2.0.0.0", "v2.0.0", "2.0.0-beta", "2.0.0-beta.", "2.0.0-Beta.1", "2.0.0-dev.1", "02.0.0", "2.0.0-beta.01",
                       "2.0.0 ", "2.0.0-beta.1+x", "<b>2.0.0</b>", "9999999.0.0", "2.0.0-beta.1-x", "1.0.0-beta.1.2"] {
            assert!(Version::lesen(falsch).is_none(), "{falsch:?}");
        }
    }

    #[test]
    fn the_hint_names_only_a_newer_valid_version() {
        assert_eq!(neuer_als(r#"{"version":"2.0.0-beta.2"}"#, "2.0.0-beta.1").as_deref(), Some("2.0.0-beta.2"));
        assert_eq!(neuer_als(r#"{"version":"2.0.0"}"#, "2.0.0-beta.10").as_deref(), Some("2.0.0"));
        assert_eq!(neuer_als(r#"{"version":"2.0.0-beta.1"}"#, "2.0.0-beta.1"), None);
        assert_eq!(neuer_als(r#"{"version":"2.0.0-beta.10"}"#, "2.0.0"), None);
        assert_eq!(neuer_als(r#"{"version":"javascript:alert(1)"}"#, "2.0.0-beta.1"), None);
        assert_eq!(neuer_als(r#"{"version":3}"#, "2.0.0-beta.1"), None);
        assert_eq!(neuer_als("kein json", "2.0.0-beta.1"), None);
    }

    #[test]
    fn switched_off_or_without_source_nothing_is_shown() {
        let n = NeueVersion::new(None, true);
        n.schritt();
        assert!(!n.verfuegbar() && n.gefunden().is_none());
        let n = NeueVersion::new(Some("https://example.invalid/".into()), true);
        *n.gefunden.lock().unwrap() = Some("9.0.0".into());
        assert!(n.setzen(false));
        assert!(n.gefunden().is_none());
        n.setzen(true);
        assert!(n.gefunden().is_none(), "the old result is not kept after switching off");
    }
}
