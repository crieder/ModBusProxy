//! Module data (all editions): a searchable list of PV modules that the user loads himself.
//!
//! MBP ships no module data (licence terms of the sources). The user presses "Jetzt laden" (MBP fetches
//! the list straight from the source) or imports a file he downloaded. The source is an adapter ([`Quelle`]), so it can
//! be replaced; its name appears only in the mandatory notice.
//!
//! Files in the data directory:
//! * `module-aktuell.json`  active list (written atomically)
//! * `module-vorher.json`   the list before the last change (at most two lists are kept)
//! * `module-eigene.json`   modules the user entered; never touched by loading
//! * `moduldaten.json`      settings and last result (automatic update, error, fallback)
//!
//! Checks before a list is used: format (header with manufacturer, model and power), at least one module, shrinks by at
//! most 10 %, then a probe load of the written file. A failed probe falls back to the previous list.

use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::util::{local_time, unix_now, write_atomic};

const MAX_BYTES: u64 = 64 << 20;
/// Automatic check at most once a week; with ETag/If-Modified-Since
/// an unchanged list costs one short answer.
const WOCHE: f64 = 7.0 * 86400.0;
/// Notice shown when the source refuses automatic downloads (HTTP 401, 403, 429, 451).
pub const GESPERRT: &str = "Die CEC lässt den automatischen Abruf derzeit nicht zu. Lade die Liste auf energy.ca.gov herunter und importiere sie hier.";

/// Where a list comes from; replaceable.
pub trait Quelle: Send + Sync {
    /// Name for the mandatory notice only.
    fn name(&self) -> &str;
    fn url(&self) -> &str;
}

/// California Energy Commission, Solar Equipment Lists, PV modules (full data as Excel).
pub struct Cec;

impl Quelle for Cec {
    fn name(&self) -> &str {
        "California Energy Commission"
    }
    fn url(&self) -> &str {
        "https://solarequipment.energy.ca.gov/Home/DownloadtoExcel?filename=PVModuleList"
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Modul {
    pub hersteller: String,
    pub typ: String,
    pub wp: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vmp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imp: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zellen: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technik: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Paket {
    /// Date of the list (dd.mm.yyyy), from the file, else from the download, else the load date.
    pub stand: String,
    pub geladen: String,
    /// "direkt" or "datei"
    pub herkunft: String,
    pub module: Vec<Modul>,
}

#[derive(Default, Serialize, Deserialize)]
struct Einst {
    #[serde(default)]
    auto: bool,
    #[serde(default)]
    letzte_pruefung: f64,
    #[serde(default)]
    fehler: Option<String>,
    /// reason when the new list could not be used and the previous one is active again
    #[serde(default)]
    zurueck: Option<String>,
    /// automatic update failed and the card was not looked at yet
    #[serde(default)]
    hinweis: bool,
    /// validators of the last list from the source; the automatic check loads only a changed list
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    last_modified: Option<String>,
    /// the source refused the download: automatic update is off until the user turns it on again
    #[serde(default)]
    gesperrt: bool,
    /// the notice before the first automatic update was confirmed once
    #[serde(default)]
    bestaetigt: bool,
}

/// A list fetched from the source.
struct Abruf {
    daten: Vec<u8>,
    stand: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
}

#[derive(Default)]
struct Lauf {
    aktiv: bool,
    schritt: String,
    bytes: u64,
    total: Option<u64>,
}

pub struct Moduldaten {
    dir: PathBuf,
    quelle: Box<dyn Quelle>,
    aktiv: RwLock<Option<Arc<Paket>>>,
    eigene: RwLock<Vec<Modul>>,
    einst: Mutex<Einst>,
    lauf: Mutex<Lauf>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_json<T: for<'de> Deserialize<'de>>(p: &std::path::Path) -> Option<T> {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

impl Moduldaten {
    /// Loads the active list; when it is unreadable the previous one is used again. Returns the event text of a fallback.
    pub fn new(dir: &std::path::Path, quelle: Box<dyn Quelle>) -> (Moduldaten, Option<String>) {
        let m = Moduldaten {
            dir: dir.to_path_buf(),
            quelle,
            aktiv: RwLock::new(None),
            eigene: RwLock::new(read_json(&dir.join("module-eigene.json")).unwrap_or_default()),
            einst: Mutex::new(read_json(&dir.join("moduldaten.json")).unwrap_or_default()),
            lauf: Mutex::new(Lauf::default()),
        };
        let mut ev = None;
        let akt = m.file("aktuell");
        if akt.exists() {
            match read_json::<Paket>(&akt) {
                Some(p) => *m.aktiv.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(p)),
                None => ev = m.fall_back("Die aktive Liste ließ sich beim Start nicht lesen."),
            }
        }
        (m, ev)
    }

    fn file(&self, n: &str) -> PathBuf {
        self.dir.join(format!("module-{n}.json"))
    }

    fn save_einst(&self, e: &Einst) {
        if let Ok(t) = serde_json::to_vec_pretty(e) {
            let _ = write_atomic(&self.dir.join("moduldaten.json"), &t);
        }
    }

    fn fall_back(&self, grund: &str) -> Option<String> {
        let p: Paket = read_json(&self.file("vorher"))?;
        let _ = std::fs::rename(self.file("vorher"), self.file("aktuell"));
        let stand = p.stand.clone();
        *self.aktiv.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(p));
        let mut e = lock(&self.einst);
        e.zurueck = Some(grund.to_string());
        e.fehler = None;
        // the list of the validators is no longer active: the next check must load it in full again
        (e.etag, e.last_modified) = (None, None);
        self.save_einst(&e);
        Some(format!("Moduldaten: neue Liste nicht verwendbar, zurück auf den Stand vom {stand}"))
    }

    pub fn quelle(&self) -> &str {
        self.quelle.name()
    }

    pub fn aktiv(&self) -> Option<Arc<Paket>> {
        self.aktiv.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn busy(&self) -> bool {
        lock(&self.lauf).aktiv
    }

    fn step(&self, s: &str) {
        lock(&self.lauf).schritt = s.to_string();
    }

    /// Takes a list (file or download) through the checks and makes it active.
    pub fn uebernehmen(&self, bytes: &[u8], herkunft: &str, stand_http: Option<String>) -> Result<usize, String> {
        self.step("Prüfe Liste …");
        if bytes.is_empty() {
            return Err("Die Datei ist leer.".into());
        }
        if bytes.len() as u64 > MAX_BYTES {
            return Err("Die Datei ist zu groß.".into());
        }
        let (module, stand_datei) = parse(bytes)?;
        if let Some(cur) = self.aktiv() {
            let (alt, neu) = (cur.module.len() as f64, module.len() as f64);
            if neu < alt * 0.9 {
                let pct = ((1.0 - neu / alt) * 100.0).round();
                return Err(format!("Die neue Liste hat {pct} % weniger Module als die bisherige. Das wirkt unvollständig."));
            }
        }
        let n = module.len();
        self.step(&format!("Übernehme {} Module …", crate::util::thousands(n as f64)));
        let now = unix_now();
        let p = Paket {
            stand: stand_datei.or(stand_http).unwrap_or_else(|| local_time(now, "%d.%m.%Y")),
            geladen: local_time(now, "%d.%m.%Y %H:%M"),
            herkunft: herkunft.into(),
            module,
        };
        let text = serde_json::to_vec(&p).map_err(|e| e.to_string())?;
        let akt = self.file("aktuell");
        if akt.exists() {
            std::fs::rename(&akt, self.file("vorher")).map_err(|e| format!("Nicht übernommen: {e}"))?;
        }
        write_atomic(&akt, &text).map_err(|e| format!("Nicht übernommen: {e}"))?;
        // probe load of what was written
        match read_json::<Paket>(&akt) {
            Some(back) if back.module.len() == n => {
                *self.aktiv.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(back));
                let mut e = lock(&self.einst);
                e.fehler = None;
                e.zurueck = None;
                self.save_einst(&e);
                Ok(n)
            }
            _ => {
                self.fall_back("Die geschriebene Liste ließ sich nicht wieder lesen.");
                Err("Die neue Liste ließ sich nicht verwenden.".into())
            }
        }
    }

    fn fail(&self, msg: &str, auto: bool) {
        let mut e = lock(&self.einst);
        e.fehler = Some(msg.to_string());
        if auto {
            e.hinweis = true;
        }
        self.save_einst(&e);
    }

    /// Starts a download from the source in the background. `auto`: started by the weekly check.
    pub fn laden(self: &Arc<Self>, auto: bool, event: impl Fn(&str) + Send + 'static) -> Result<(), String> {
        {
            let mut l = lock(&self.lauf);
            if l.aktiv {
                return Err("Es wird schon geladen.".into());
            }
            *l = Lauf { aktiv: true, schritt: "Lade Liste …".into(), bytes: 0, total: None };
        }
        {
            let mut e = lock(&self.einst);
            e.letzte_pruefung = unix_now();
            self.save_einst(&e);
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let r = me.fetch(auto).and_then(|a| {
                let Some(a) = a else { return Ok(None) };
                let n = me.uebernehmen(&a.daten, "direkt", a.stand)?;
                let mut e = lock(&me.einst);
                (e.etag, e.last_modified) = (a.etag, a.last_modified);
                me.save_einst(&e);
                Ok(Some(n))
            });
            if r.is_ok() {
                // a direct download worked (200 or 304): the source allows it again
                let mut s = lock(&me.einst);
                if s.gesperrt {
                    s.gesperrt = false;
                    me.save_einst(&s);
                }
            }
            match r {
                Ok(Some(n)) => event(&format!("Moduldaten geladen: {} Module", crate::util::thousands(n as f64))),
                Ok(None) => log::info!("Moduldaten: keine neue Liste bei der Quelle"),
                Err(e) if e == GESPERRT => {
                    let mut s = lock(&me.einst);
                    (s.gesperrt, s.auto, s.fehler) = (true, false, None);
                    s.hinweis |= auto;
                    me.save_einst(&s);
                    drop(s);
                    event(&format!("Moduldaten: {e}"));
                }
                Err(e) => {
                    me.fail(&e, auto);
                    event(&format!("Moduldaten: {e}"));
                }
            }
            *lock(&me.lauf) = Lauf::default();
        });
        Ok(())
    }

    /// `bedingt` (automatic check): ask only for a changed list; `None` = unchanged (HTTP 304).
    fn fetch(&self, bedingt: bool) -> Result<Option<Abruf>, String> {
        const NO: &str = "Die Liste ließ sich nicht laden. Die Quelle antwortet nicht.";
        let agent = crate::http::tls_agent(Duration::from_secs(300), 5);
        // neutral identification: program name and version only
        let mut req = agent.get(self.quelle.url()).header("User-Agent", concat!("ModBusProxy/", env!("CARGO_PKG_VERSION")));
        if bedingt {
            let e = lock(&self.einst);
            if let Some(v) = &e.etag {
                req = req.header("If-None-Match", v);
            }
            if let Some(v) = &e.last_modified {
                req = req.header("If-Modified-Since", v);
            }
        }
        let mut res = req.call().map_err(|e| {
            log::warn!("Moduldaten: {e}");
            NO.to_string()
        })?;
        if bedingt && res.status().as_u16() == 304 {
            return Ok(None);
        }
        if matches!(res.status().as_u16(), 401 | 403 | 429 | 451) {
            log::warn!("Moduldaten: HTTP {}, Abruf nicht zugelassen", res.status());
            return Err(GESPERRT.into());
        }
        if res.status().as_u16() != 200 {
            log::warn!("Moduldaten: HTTP {}", res.status());
            return Err(NO.into());
        }
        let hdr = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
        let total = hdr("content-length").and_then(|v| v.parse::<u64>().ok());
        let (etag, last_modified) = (hdr("etag"), hdr("last-modified"));
        let stand = last_modified.as_deref().and_then(|v| jiff::fmt::rfc2822::parse(v).ok()).map(|z| z.strftime("%d.%m.%Y").to_string());
        if total.is_some_and(|t| t > MAX_BYTES) {
            return Err("Die Datei ist zu groß.".into());
        }
        lock(&self.lauf).total = total;
        let mut rd = res.body_mut().with_config().limit(MAX_BYTES).reader();
        let mut out = Vec::with_capacity(total.unwrap_or(1 << 20) as usize);
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = rd.read(&mut buf).map_err(|e| {
                log::warn!("Moduldaten: {e}");
                NO.to_string()
            })?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            lock(&self.lauf).bytes = out.len() as u64;
        }
        Ok(Some(Abruf { daten: out, stand, etag, last_modified }))
    }

    /// Import of a file the user downloaded himself.
    pub fn datei(&self, bytes: &[u8]) -> Result<usize, String> {
        {
            let mut l = lock(&self.lauf);
            if l.aktiv {
                return Err("Es wird schon geladen.".into());
            }
            *l = Lauf { aktiv: true, ..Lauf::default() };
        }
        let r = self.uebernehmen(bytes, "datei", None);
        match &r {
            // an imported list replaces the one of the validators: the next check loads the source in full
            Ok(_) => {
                let mut e = lock(&self.einst);
                (e.etag, e.last_modified) = (None, None);
                self.save_einst(&e);
            }
            Err(e) => self.fail(e, false),
        }
        *lock(&self.lauf) = Lauf::default();
        r
    }

    /// Back to the previous list; the current one is discarded. The validators stay on purpose: the user
    /// rejected that list, so the automatic check must not bring the same one back at once (only a changed one).
    pub fn vorher(&self) -> Result<(), String> {
        if self.busy() {
            return Err("Es wird gerade geladen.".into());
        }
        let p: Paket = read_json(&self.file("vorher")).ok_or("Es gibt keinen vorigen Stand.")?;
        std::fs::rename(self.file("vorher"), self.file("aktuell")).map_err(|e| format!("Nicht zurückgekehrt: {e}"))?;
        *self.aktiv.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(p));
        let mut e = lock(&self.einst);
        e.fehler = None;
        e.zurueck = None;
        self.save_einst(&e);
        Ok(())
    }

    /// Turning it on confirms the notice. After a refusal of the source it checks again at once.
    pub fn set_auto(&self, an: bool) {
        let mut e = lock(&self.einst);
        if an && !e.auto {
            e.letzte_pruefung = if e.gesperrt { 0.0 } else { unix_now() };
            (e.gesperrt, e.bestaetigt) = (false, true);
        }
        e.auto = an;
        self.save_einst(&e);
    }

    /// Deletes the loaded and the previous list and turns automatic update off, or it would come back by itself.
    pub fn loeschen(&self) -> Result<(), String> {
        if self.busy() {
            return Err("Es wird gerade geladen.".into());
        }
        for n in ["aktuell", "vorher"] {
            let f = self.file(n);
            if f.exists() {
                std::fs::remove_file(&f).map_err(|e| format!("Nicht gelöscht: {e}"))?;
            }
        }
        *self.aktiv.write().unwrap_or_else(|e| e.into_inner()) = None;
        let mut e = lock(&self.einst);
        (e.auto, e.etag, e.last_modified, e.fehler, e.zurueck, e.hinweis) = (false, None, None, None, None, false);
        self.save_einst(&e);
        Ok(())
    }

    /// The card was looked at: the warning dot goes away.
    pub fn gesehen(&self) {
        let mut e = lock(&self.einst);
        if e.hinweis {
            e.hinweis = false;
            self.save_einst(&e);
        }
    }

    pub fn hinweis(&self) -> bool {
        lock(&self.einst).hinweis
    }

    /// Weekly check, called from the app tick.
    pub fn auto_faellig(&self, now: f64) -> bool {
        let e = lock(&self.einst);
        e.auto && now - e.letzte_pruefung >= WOCHE && !self.busy()
    }

    /// Remembers modules entered by hand that the list does not know (matched by manufacturer and type).
    pub fn eigene_merken(&self, m: &[Modul]) {
        let mut eig = self.eigene.write().unwrap_or_else(|e| e.into_inner());
        let akt = self.aktiv();
        let mut neu = false;
        for x in m {
            let known = |l: &[Modul]| l.iter().any(|y| same(y, x));
            if !known(&eig) && !akt.as_ref().is_some_and(|p| known(&p.module)) {
                eig.push(x.clone());
                neu = true;
            }
        }
        if neu && let Ok(t) = serde_json::to_vec_pretty(&*eig) {
            let _ = write_atomic(&self.file("eigene"), &t);
        }
    }

    /// Search: own modules first, then the list; every word must occur. At most 50 rows, plus the total count.
    pub fn suche(&self, q: &str) -> Value {
        let words: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
        if q.trim().chars().count() < 2 {
            return json!({"treffer": 0, "module": []});
        }
        let hit = |m: &Modul| {
            let s = format!("{} {}", m.hersteller, m.typ).to_lowercase();
            words.iter().all(|w| s.contains(w.as_str()))
        };
        let eig = self.eigene.read().unwrap_or_else(|e| e.into_inner());
        let akt = self.aktiv();
        let mut rows = Vec::new();
        let mut n = 0usize;
        for (m, own) in eig.iter().map(|m| (m, true)).chain(akt.iter().flat_map(|p| p.module.iter()).map(|m| (m, false))) {
            if hit(m) {
                n += 1;
                if rows.len() < 50 {
                    let mut v = json!(m);
                    v["eigen"] = json!(own);
                    rows.push(v);
                }
            }
        }
        json!({"treffer": n, "module": rows})
    }

    /// Whether manufacturer and type are in the active list or among the own modules.
    pub fn bekannt(&self, hersteller: &str, typ: &str) -> bool {
        let x = Modul { hersteller: hersteller.into(), typ: typ.into(), ..Modul::default() };
        self.eigene.read().unwrap_or_else(|e| e.into_inner()).iter().any(|y| same(y, &x)) || self.aktiv().is_some_and(|p| p.module.iter().any(|y| same(y, &x)))
    }

    pub fn status(&self) -> Value {
        let l = lock(&self.lauf);
        let e = lock(&self.einst);
        let akt = self.aktiv();
        let vorher: Option<Paket> = if self.file("vorher").exists() { read_json(&self.file("vorher")) } else { None };
        let meta = |p: &Paket| json!({"stand": p.stand, "geladen": p.geladen, "anzahl": p.module.len(), "herkunft": p.herkunft});
        let zustand = if l.aktiv {
            "laedt"
        } else if e.zurueck.is_some() {
            "zurueckgefallen"
        } else if e.fehler.is_some() {
            "fehler"
        } else if akt.is_some() {
            "aktiv"
        } else {
            "leer"
        };
        json!({
            "zustand": zustand,
            "quelle": self.quelle.name(),
            "aktiv": akt.as_deref().map(meta),
            "vorher": vorher.as_ref().map(meta),
            "eigene": self.eigene.read().unwrap_or_else(|e| e.into_inner()).len(),
            "fehler": e.fehler,
            "grund": e.zurueck,
            "schritt": if l.aktiv { Some(l.schritt.clone()) } else { None },
            "bytes": l.bytes,
            "total": l.total,
            "auto": e.auto,
            "naechste": if e.auto { Some(local_time(e.letzte_pruefung + WOCHE, "%d.%m.%Y")) } else { None },
            "hinweis": e.hinweis,
            "gesperrt": e.gesperrt,
            "bestaetigt": e.bestaetigt,
        })
    }
}

fn same(a: &Modul, b: &Modul) -> bool {
    a.hersteller.trim().eq_ignore_ascii_case(b.hersteller.trim()) && a.typ.trim().eq_ignore_ascii_case(b.typ.trim())
}

const FORMAT: &str = "Die Datei hat nicht das erwartete Format.";

/// Rows of the first sheet (xlsx, xls, ods) or of a CSV/TSV file.
fn rows(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    use calamine::Reader;
    if bytes.starts_with(b"PK") || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let mut wb = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| FORMAT.to_string())?;
        let range = wb.worksheet_range_at(0).ok_or(FORMAT)?.map_err(|_| FORMAT.to_string())?;
        return Ok(range.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect());
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(), // Latin-1
    };
    // separator: the one with the most fields in a single line near the top (a title line alone has none)
    let widest = |c: char| text.lines().take(60).map(|l| l.matches(c).count()).max().unwrap_or(0);
    let sep = [',', ';', '\t'].into_iter().rev().max_by_key(|c| widest(*c)).unwrap_or(',');
    Ok(text.lines().map(|l| csv_line(l, sep)).collect())
}

fn csv_line(l: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut q) = (Vec::new(), String::new(), false);
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if q && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' => q = !q,
            c if c == sep && !q => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

fn num(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    t.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)
}

/// A date in the rows above the header ("updated 12/16/2026", "as of 2026-12-16",
/// "Data has not changed since December 21, 2026"); returned as dd.mm.yyyy.
fn date_in(s: &str) -> Option<String> {
    const MONTHS: [&str; 12] =
        ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let words: Vec<&str> = s.split_whitespace().collect();
    for w in words.windows(3) {
        let (Some(m), day, year) = (MONTHS.iter().position(|m| w[0].eq_ignore_ascii_case(m)), w[1].trim_end_matches(','), w[2].trim_end_matches(|c: char| !c.is_ascii_digit())) else {
            continue;
        };
        if (1..=2).contains(&day.len()) && day.chars().all(|c| c.is_ascii_digit()) && year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("{day:0>2}.{:02}.{year}", m + 1));
        }
    }
    let b = s.as_bytes();
    for i in 0..b.len() {
        let rest = &s[i..];
        let digits = |t: &str| t.chars().all(|c| c.is_ascii_digit()) && !t.is_empty();
        if let Some(t) = rest.get(..10) {
            let p: Vec<&str> = t.split('-').collect();
            if p.len() == 3 && p[0].len() == 4 && p.iter().all(|x| digits(x)) {
                return Some(format!("{}.{}.{}", p[2], p[1], p[0]));
            }
        }
        if i > 0 && b[i - 1].is_ascii_digit() {
            continue;
        }
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '/')).unwrap_or(rest.len());
        let p: Vec<&str> = rest[..end].split('/').collect();
        if p.len() == 3 && p[2].len() == 4 && p[..2].iter().all(|x| (1..=2).contains(&x.len())) && p.iter().all(|x| digits(x)) {
            return Some(format!("{:0>2}.{:0>2}.{}", p[1], p[0], p[2]));
        }
    }
    None
}

/// Finds the header row and reads the modules. Columns are found by name, so title or note rows above do not matter.
pub fn parse(bytes: &[u8]) -> Result<(Vec<Modul>, Option<String>), String> {
    let rows = rows(bytes)?;
    let low = |r: &Vec<String>| r.iter().map(|c| c.trim().to_lowercase()).collect::<Vec<_>>();
    // exact name first, then a cell that contains it
    fn find(head: &[String], names: &[&str]) -> Option<usize> {
        names.iter().find_map(|n| head.iter().position(|c| c == n).or_else(|| head.iter().position(|c| c.contains(n))))
    }
    // header = first row with manufacturer, model and power in three different cells; a note row that only
    // mentions "manufacturer" and "model" in one sentence (CEC, rows 6 and 14) is skipped
    let key = |head: &[String]| match (find(head, &["manufacturer"]), find(head, &["model number", "model"]), find(head, &["nameplate pmax", "pmax", "power"])) {
        (Some(h), Some(t), Some(w)) if h != t && h != w && t != w => Some((h, t, w)),
        _ => None,
    };
    let (hi, (ch, ct, cw)) = rows.iter().take(60).enumerate().find_map(|(i, r)| key(&low(r)).map(|k| (i, k))).ok_or(FORMAT)?;
    let head = low(&rows[hi]);
    let col = |names: &[&str]| find(&head, names);
    let (cvoc, cisc) = (col(&["nameplate voc", "voc"]), col(&["nameplate isc", "isc"]));
    let (cvmp, cimp) = (col(&["nameplate vpmax", "vpmax", "vmp"]), col(&["nameplate ipmax", "ipmax", "imp"]));
    let (cz, ctech) = (col(&["n_s", "cells"]), col(&["technology"]));
    // CEC: N_s = cells in series per string, N_p = parallel strings; all cells = N_s × N_p (G282: 18 × 6 = 108)
    let cp = head.iter().position(|c| c == "n_p");
    let stand = rows[..hi].iter().find_map(|r| date_in(&r.join(" ")));
    let cell = |r: &Vec<String>, c: Option<usize>| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut out = Vec::new();
    for r in &rows[hi + 1..] {
        let h = cell(r, Some(ch));
        let mut t = cell(r, Some(ct));
        if let Some(i) = t.find('{') {
            t.truncate(i); // text in curly brackets is not part of the model number (CEC)
        }
        let t = t.trim().to_string();
        let Some(wp) = num(&cell(r, Some(cw))) else { continue };
        if h.is_empty() || t.is_empty() || wp > 2000.0 {
            continue;
        }
        let tech = cell(r, ctech);
        out.push(Modul {
            hersteller: h,
            typ: t,
            wp,
            voc: num(&cell(r, cvoc)),
            isc: num(&cell(r, cisc)),
            vmp: num(&cell(r, cvmp)),
            imp: num(&cell(r, cimp)),
            zellen: num(&cell(r, cz)).map(|s| (s * num(&cell(r, cp)).filter(|p| *p >= 1.0).unwrap_or(1.0)) as u32),
            technik: (!tech.is_empty()).then_some(tech),
        });
    }
    if out.is_empty() {
        return Err(FORMAT.into());
    }
    Ok((out, stand))
}
