//! Failure log and hourly statistics per device and unit (evidence for the manufacturer).
//!
//! Every device request is counted; every failed one is appended to a daily CSV
//! (ausfaelle-YYYY-MM-DD.csv). Hourly figures per device and unit go to
//! stunden-YYYY-MM-DD.csv, rewritten whenever an hour is closed and on export.
//! File format is the same as in the Python version 1.x.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::util::{round_to, unix_now};

pub const FAIL_FIELDS: [&str; 12] = [
    "zeit", "geraet", "unit", "fc", "register", "anzahl", "art", "detail", "dauer_ms", "warten_ms", "client", "offene_anfragen",
];
pub const HOUR_FIELDS: [&str; 17] = [
    "datum", "stunde", "geraet", "unit", "anfragen", "ok", "fehler", "fehlerquote_pct", "reset", "timeout", "nicht_verbunden",
    "exception", "sonstige", "median_ms", "p95_ms", "laengste_serie", "verbindungsabbrueche",
];
const KINDS: [&str; 5] = ["reset", "timeout", "nicht_verbunden", "exception", "sonstige"];

pub fn fail_kind(err: &str) -> &'static str {
    if err.contains("Reset") || err.contains("reset") || err.contains("Broken pipe") || err.contains("IncompleteRead") {
        "reset"
    } else if err.contains("Timeout") || err.contains("timeout") {
        "timeout"
    } else if err.contains("not connected") {
        "nicht_verbunden"
    } else {
        "sonstige"
    }
}

/// Number formatted like Python's str(float): always with a decimal point.
fn py_float(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 { format!("{x:.1}") } else { format!("{x}") }
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

fn csv_line(fields: &[String]) -> String {
    let mut l = fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(";");
    l.push_str("\r\n");
    l
}

#[derive(Default)]
struct Bucket {
    req: u64,
    ok: u64,
    kinds: [u64; 5],
    rtt: Vec<f64>,
    streak: u64,
    max_streak: u64,
    drops: u64,
    saved: Option<(String, String)>,
}

impl Bucket {
    fn kind(&mut self, k: &str) -> &mut u64 {
        let i = KINDS.iter().position(|x| *x == k).unwrap_or(4);
        &mut self.kinds[i]
    }

    fn from_row(r: &HashMap<&str, &str>) -> Option<Bucket> {
        let n = |k: &str| r.get(k).and_then(|v| if v.is_empty() { Some(0) } else { v.parse::<u64>().ok() });
        let mut b = Bucket { req: n("anfragen")?, ok: n("ok")?, ..Default::default() };
        for (i, k) in KINDS.iter().enumerate() {
            b.kinds[i] = n(k)?;
        }
        b.max_streak = n("laengste_serie")?;
        b.drops = n("verbindungsabbrueche")?;
        b.saved = Some((r.get("median_ms")?.to_string(), r.get("p95_ms")?.to_string()));
        Some(b)
    }

    fn row(&self, date: &str, hour: u8, dev: &str, unit: &str) -> Vec<String> {
        let mut s = self.rtt.clone();
        s.sort_by(f64::total_cmp);
        let err = self.req - self.ok;
        let quote = if self.req > 0 { py_float(round_to(100.0 * err as f64 / self.req as f64, 2)) } else { "0".into() };
        let (median, p95) = if s.is_empty() {
            self.saved.clone().unwrap_or_default()
        } else {
            let n = s.len();
            (py_float(round_to(s[n / 2], 1)), py_float(round_to(s[(n - 1).min((n as f64 * 0.95) as usize)], 1)))
        };
        let mut out = vec![
            date.to_string(),
            format!("{hour:02}"),
            dev.to_string(),
            unit.to_string(),
            self.req.to_string(),
            self.ok.to_string(),
            err.to_string(),
            quote,
        ];
        out.extend(self.kinds.iter().map(u64::to_string));
        out.extend([median, p95, self.max_streak.to_string(), self.drops.to_string()]);
        out
    }
}

type Key = (String, u8, String, String); // date, hour, device, unit

pub struct Stats {
    folder: PathBuf,
    buckets: HashMap<Key, Bucket>,
    first: HashMap<Key, (f64, u64)>,
    pub recent: Vec<Value>,
    current_hour: (String, u8),
}

fn hour_key() -> (String, u8) {
    let z = jiff::Zoned::now();
    (z.strftime("%Y-%m-%d").to_string(), z.hour() as u8)
}

fn stamp() -> (String, String) {
    let z = jiff::Zoned::now();
    (z.strftime("%Y-%m-%d %H:%M:%S%.3f").to_string(), z.strftime("%Y-%m-%d").to_string())
}

/// Unit as JSON: number if numeric, else text ("alle").
fn unit_json(u: &str) -> Value {
    u.parse::<i64>().map(Value::from).unwrap_or_else(|_| Value::from(u))
}

impl Stats {
    pub fn new(folder: impl AsRef<Path>) -> Stats {
        let folder = folder.as_ref().to_path_buf();
        let _ = std::fs::create_dir_all(&folder);
        let current_hour = hour_key();
        let mut s = Stats { folder, buckets: HashMap::new(), first: HashMap::new(), recent: Vec::new(), current_hour };
        let date = s.current_hour.0.clone();
        s.load(&date);
        s
    }

    /// Take over the hourly figures written before a restart (counts continue).
    fn load(&mut self, date: &str) {
        let Ok(text) = std::fs::read_to_string(self.folder.join(format!("stunden-{date}.csv"))) else { return };
        let mut lines = text.lines();
        let Some(head) = lines.next() else { return };
        let head: Vec<&str> = head.split(';').collect();
        for line in lines {
            let r: HashMap<&str, &str> = head.iter().copied().zip(line.split(';')).collect();
            let (Some(hour), Some(dev), Some(unit)) = (r.get("stunde").and_then(|h| h.parse().ok()), r.get("geraet"), r.get("unit")) else {
                continue;
            };
            if let Some(b) = Bucket::from_row(&r) {
                self.buckets.insert((date.to_string(), hour, dev.to_string(), unit.to_string()), b);
            }
        }
    }

    fn bucket(&mut self, dev: &str, unit: &str) -> &mut Bucket {
        let (date, hour) = hour_key();
        if (date.clone(), hour) != self.current_hour {
            let old = self.current_hour.0.clone();
            self.flush(Some(&old));
            self.current_hour = (date.clone(), hour);
            self.buckets.retain(|k, _| k.0 == date);
            self.first.retain(|k, _| k.0 == date);
        }
        let key = (date, hour, dev.to_string(), unit.to_string());
        self.first.entry(key.clone()).or_insert((unix_now(), 0)).1 += 1;
        self.buckets.entry(key).or_default()
    }

    pub fn ok(&mut self, dev: &str, unit: u8, rtt_ms: f64) {
        let b = self.bucket(dev, &unit.to_string());
        b.req += 1;
        b.ok += 1;
        b.streak = 0;
        b.rtt.push(rtt_ms);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fail(&mut self, dev: &str, unit: u8, fc: u8, addr: u16, count: u16, kind: &str, detail: &str, dur_ms: f64, wait_ms: f64, client: &str, pending: i64) {
        let b = self.bucket(dev, &unit.to_string());
        b.req += 1;
        *b.kind(kind) += 1;
        b.streak += 1;
        b.max_streak = b.max_streak.max(b.streak);
        let (zeit, day) = stamp();
        let detail: String = detail.chars().take(120).collect();
        let row = vec![
            zeit, dev.into(), unit.to_string(), fc.to_string(), addr.to_string(), count.to_string(), kind.into(), detail,
            py_float(round_to(dur_ms, 1)), py_float(round_to(wait_ms, 1)), client.into(), pending.to_string(),
        ];
        self.record(&day, row);
    }

    /// Connection to the device lost (counted per hour, logged as event).
    pub fn drop_conn(&mut self, dev: &str, why: &str) {
        self.bucket(dev, "alle").drops += 1;
        let (zeit, day) = stamp();
        let why: String = why.chars().take(120).collect();
        let row = vec![zeit, dev.into(), "alle".into(), "".into(), "".into(), "".into(), "verbindung_weg".into(), why, "".into(), "".into(), "".into(), "".into()];
        self.record(&day, row);
    }

    fn record(&mut self, day: &str, row: Vec<String>) {
        let path = self.folder.join(format!("ausfaelle-{day}.csv"));
        let new = !path.exists();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let mut text = String::new();
            if new {
                text.push_str(&csv_line(&FAIL_FIELDS.map(String::from)));
            }
            text.push_str(&csv_line(&row));
            let _ = f.write_all(text.as_bytes());
        }
        let mut m = Map::new();
        for (k, v) in FAIL_FIELDS.iter().zip(row) {
            let val = match *k {
                "unit" | "fc" | "register" | "anzahl" | "offene_anfragen" => v.parse::<i64>().map(Value::from).unwrap_or(Value::from(v)),
                "dauer_ms" | "warten_ms" => v.parse::<f64>().map(Value::from).unwrap_or(Value::from(v)),
                _ => Value::from(v),
            };
            m.insert((*k).into(), val);
        }
        self.recent.push(Value::Object(m));
        if self.recent.len() > 100 {
            let cut = self.recent.len() - 100;
            self.recent.drain(..cut);
        }
    }

    fn rows(&self, date: Option<&str>) -> Vec<Vec<String>> {
        let date = date.map(String::from).unwrap_or_else(|| hour_key().0);
        let mut keys: Vec<&Key> = self.buckets.keys().filter(|k| k.0 == date).collect();
        keys.sort();
        keys.into_iter().map(|k| self.buckets[k].row(&k.0, k.1, &k.2, &k.3)).collect()
    }

    /// Per device and unit, today: totals for the UI.
    pub fn day_summary(&self) -> Value {
        #[derive(Default)]
        struct T {
            anfragen: u64, ok: u64, fehler: u64, kinds: [u64; 4], abbrueche: u64, serie: u64, h0: u8, stunde: u64,
        }
        let mut tot: HashMap<(String, String), T> = HashMap::new();
        for ((d, h, dev, unit), b) in &self.buckets {
            if *d != self.current_hour.0 {
                continue;
            }
            let t = tot.entry((dev.clone(), unit.clone())).or_insert_with(|| T { h0: *h, ..Default::default() });
            t.h0 = t.h0.min(*h);
            if *h == self.current_hour.1 {
                t.stunde += b.req;
            }
            t.anfragen += b.req;
            t.ok += b.ok;
            t.fehler += b.req - b.ok;
            for i in 0..4 {
                t.kinds[i] += b.kinds[i];
            }
            t.abbrueche += b.drops;
            t.serie = t.serie.max(b.max_streak);
        }
        let now = unix_now();
        let z = jiff::Zoned::now();
        let in_hour = (z.minute() as f64 + z.second() as f64 / 60.0).max(1.0);
        let mut out: Vec<(String, String, Value)> = tot
            .into_iter()
            .map(|((dev, unit), t)| {
                let lv = self.first.get(&(self.current_hour.0.clone(), self.current_hour.1, dev.clone(), unit.clone()));
                let je_min_heute = round_to(t.anfragen as f64 / (((z.hour() as f64 - t.h0 as f64) * 60.0) + in_hour).max(1.0), 1);
                let je_min_stunde = match lv {
                    Some((t0, n)) => round_to(*n as f64 / ((now - t0) / 60.0).max(1.0), 1),
                    None => round_to(t.stunde as f64 / in_hour, 1),
                };
                let quote = if t.anfragen > 0 { round_to(100.0 * t.fehler as f64 / t.anfragen as f64, 2) } else { 0.0 };
                let v = json!({"geraet": dev, "unit": unit_json(&unit), "anfragen": t.anfragen, "ok": t.ok, "fehler": t.fehler,
                    "reset": t.kinds[0], "timeout": t.kinds[1], "nicht_verbunden": t.kinds[2], "exception": t.kinds[3],
                    "abbrueche": t.abbrueche, "laengste_serie": t.serie, "je_min_heute": je_min_heute,
                    "je_min_stunde": je_min_stunde, "fehlerquote_pct": quote});
                (dev, unit, v)
            })
            .collect();
        out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        Value::Array(out.into_iter().map(|x| x.2).collect())
    }

    pub fn flush(&self, date: Option<&str>) -> Option<PathBuf> {
        let date = date.map(String::from).unwrap_or_else(|| hour_key().0);
        let rows = self.rows(Some(&date));
        if rows.is_empty() {
            return None;
        }
        let path = self.folder.join(format!("stunden-{date}.csv"));
        let mut text = csv_line(&HOUR_FIELDS.map(String::from));
        for r in rows {
            text.push_str(&csv_line(&r));
        }
        crate::util::write_atomic(&path, text.as_bytes()).ok()?;
        Some(path)
    }

    /// CSV for download: kind "stunden" (live) or "ausfaelle" (file).
    pub fn csv_text(&self, kind: &str, date: &str) -> String {
        if kind == "stunden" {
            let mut text = csv_line(&HOUR_FIELDS.map(String::from));
            for r in self.rows(Some(date)) {
                text.push_str(&csv_line(&r));
            }
            return text;
        }
        std::fs::read_to_string(self.folder.join(format!("ausfaelle-{date}.csv"))).unwrap_or_else(|_| FAIL_FIELDS.join(";") + "\n")
    }
}
