//! SAX grid charging ("Netzladung") by hand: started and ended on the control page or by the
//! switch of a smart-home system. No schedule, no rule that starts on its own.
//!
//! Start: FC16 to the master (unit 100): 40051 = 1, 40050 = 120, 40049 = -kW/13.8*10000 (max 8.1 kW).
//! Heartbeat: 40049 rewritten every 30 s, alternating raw / raw+1, so the device timeout (120 s)
//! never runs out while active. End: 100 % SOC on all storages, 6 h, discharge seen, or by hand ->
//! 40049 = 0, 40051 = 0, 40050 = 300. Never resumed after a restart. While active, the registers
//! belong to the proxy: writes of other systems to them are refused (see Device::write_refusal).
//! Ported from charge.py of version 1.5.0.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::Mutex as AMutex;

use crate::device::{Device, PANEL};
use crate::frame::{read_pdu, u16_at};
use crate::util::{now_text, unix_now};

pub const REG_POWER: u16 = 40049;
pub const REG_TIMEOUT: u16 = 40050;
pub const REG_MODE: u16 = 40051;
pub const REG_SOC: u16 = 40102;
pub const REG_W: u16 = 40029;
pub const UNIT: u8 = 100;
pub const KW_MIN: f64 = 0.5;
pub const KW_MAX: f64 = 8.1;
const REF_W: f64 = 13800.0;
const CAL_W: i32 = 1000;
const CAL_TOL: i32 = 15;

/// True if a write to these registers touches the charge registers 40049-40051 of the master.
pub fn owns(unit: u8, addr: u16, count: usize) -> bool {
    unit == UNIT && addr <= REG_MODE && addr as usize + count > REG_POWER as usize
}

/// Register value for a charge power in kW (negative = charge).
pub fn raw_for(kw: f64) -> i16 {
    -((kw * 1000.0 / REF_W * 10000.0).round() as i16)
}

fn fc16(addr: u16, value: i16) -> Vec<u8> {
    let a = addr.to_be_bytes();
    let v = value.to_be_bytes();
    vec![16, a[0], a[1], 0, 1, 2, v[0], v[1]]
}

/// Who started the running charge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Origin {
    Page,
    Automatic,
}

#[derive(Default)]
struct Run {
    active: bool,
    origin: Option<Origin>,
    full: bool,
    kw: Option<f64>,
    raw: Option<i16>,
    started: Option<f64>,
    beats: u64,
    end: Option<String>,
    discharge_seen: u32,
    socs: BTreeMap<String, i64>,
}

#[derive(Default, Clone)]
struct Cal {
    since: Option<f64>,
    way: Option<&'static str>,
    running: bool,
    w: Option<i32>,
}

pub type Events = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Charge {
    pub master: Arc<Device>,
    pub storages: Vec<Arc<Device>>,
    /// Test instance: never write anything, start and stop are refused.
    pub read_only: bool,
    pub heartbeat: Duration,
    pub max_s: f64,
    pub cal_s: f64,
    run: Mutex<Run>,
    cal: Mutex<Vec<(String, Cal)>>,
    op: AMutex<()>,
    generation: AtomicU64,
    events: Events,
}

impl Charge {
    pub fn new(master: Arc<Device>, storages: Vec<Arc<Device>>, read_only: bool, events: Events) -> Arc<Charge> {
        Self::timed(master, storages, read_only, events, Duration::from_secs(30), 600.0)
    }

    /// Like `new`, with heartbeat interval and calibration time set (tests).
    pub fn timed(master: Arc<Device>, storages: Vec<Arc<Device>>, read_only: bool, events: Events, heartbeat: Duration, cal_s: f64) -> Arc<Charge> {
        let cal = storages.iter().map(|d| (d.name.clone(), Cal::default())).collect();
        let c = Arc::new(Charge {
            master,
            storages,
            read_only,
            heartbeat,
            max_s: 6.0 * 3600.0,
            cal_s,
            run: Mutex::new(Run::default()),
            cal: Mutex::new(cal),
            op: AMutex::new(()),
            generation: AtomicU64::new(0),
            events,
        });
        c.master.st().charge_hold = false;
        c
    }

    fn run(&self) -> std::sync::MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_active(&self) -> bool {
        self.run().active
    }

    fn set_active(&self, on: bool) {
        self.run().active = on;
        self.master.st().charge_hold = on;
    }

    fn event(&self, text: &str) {
        (self.events)(text);
    }

    /// Smart-home system that holds the charge by its own switch (last ok write of 40051 = 1).
    pub fn foreign(&self) -> Option<String> {
        let st = self.master.st();
        for w in st.last_writes.iter().rev() {
            let (Some(unit), Some(addr)) = (w["unit"].as_u64(), w["addr"].as_u64()) else { continue };
            let vals = w["values"].as_array().cloned().unwrap_or_default();
            let reg = REG_MODE as u64;
            if unit != UNIT as u64 || addr > reg || addr + vals.len() as u64 <= reg || w["result"] != "ok" {
                continue;
            }
            let sys = w["system"].as_str().unwrap_or("");
            if sys == PANEL {
                return None;
            }
            return (vals[(reg - addr) as usize].as_u64() == Some(1)).then(|| sys.to_string());
        }
        None
    }

    pub fn status(&self) -> Value {
        let foreign = self.foreign();
        let r = self.run();
        let control = match (r.active, r.origin) {
            (true, Some(Origin::Automatic)) => json!({"art": "automatik"}),
            (true, _) => json!({"art": "seite"}),
            _ => foreign.map_or(json!({"art": "niemand"}), |s| json!({"art": "system", "system": s})),
        };
        self.status_with(&r, control)
    }

    fn status_with(&self, r: &Run, control: Value) -> Value {
        let cal: serde_json::Map<String, Value> = self
            .cal
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(n, c)| (n.clone(), json!({"seit": c.since, "richtung": c.way, "laeuft": c.running, "w": c.w})))
            .collect();
        let rest = r.started.filter(|_| r.active).map(|s| (self.max_s - (unix_now() - s)).max(0.0) as i64);
        json!({
            "master": self.master.name,
            "aktiv": r.active, "vollladung": r.active && r.full, "kw": r.kw, "rohwert": r.raw, "seit": r.started,
            "rest_s": rest, "heartbeats": r.beats, "letztes_ende": r.end, "soc": r.socs,
            "kalibrierung": cal, "kal_min_s": self.cal_s, "max_s": self.max_s,
            "speicher": self.storages.iter().map(|d| d.name.clone()).collect::<Vec<_>>(),
            "kw_min": KW_MIN, "kw_max": KW_MAX, "kontrolle": control, "nur_lesen": self.read_only,
        })
    }

    async fn write(&self, addr: u16, value: i16) -> Result<(), String> {
        if self.read_only || self.master.st().locked {
            return Err("Testinstanz: Schreiben ist abgeschaltet".into());
        }
        let resp = self.master.transact(UNIT, &fc16(addr, value), PANEL).await.map_err(|e| e.0)?;
        let ok = resp[0] & 0x80 == 0;
        let code = resp.get(1).copied().unwrap_or(0);
        let result = if ok { "ok".to_string() } else { format!("Geräte-Exception {code}") };
        self.master.log_write(PANEL, UNIT, 16, addr, &[value as u16], result, "-");
        if ok { Ok(()) } else { Err(format!("Gerät lehnt {addr}={value} ab (Exception {code})")) }
    }

    async fn read_s16(&self, dev: &Device, addr: u16) -> Result<i16, String> {
        let resp = dev.transact(UNIT, &read_pdu(3, addr, 1), PANEL).await.map_err(|e| e.0)?;
        if resp[0] & 0x80 != 0 || resp.len() < 4 {
            return Err(format!("{}: Exception beim Lesen von {addr}", dev.name));
        }
        Ok(u16_at(&resp, 2) as i16)
    }

    /// Start by hand (`full` = "Vollladung": all storages to 100 %). Returns an error text.
    pub async fn start(self: &Arc<Self>, kw: Option<f64>, full: bool, origin: Origin) -> Result<(), String> {
        let _op = self.op.lock().await;
        if self.is_active() {
            return Err("läuft bereits".into());
        }
        let kw = if full { Some(kw.unwrap_or(KW_MAX)) } else { kw };
        let Some(kw) = kw.filter(|k| k.is_finite()) else { return Err("Leistung fehlt".into()) };
        if !(KW_MIN..=KW_MAX).contains(&kw) {
            return Err(format!("Leistung muss zwischen {KW_MIN} und {KW_MAX} kW liegen"));
        }
        if self.read_only {
            return Err("Testinstanz: Schreiben ist abgeschaltet".into());
        }
        {
            let st = self.master.st();
            if !st.writable {
                return Err(format!("{} ist in den Einstellungen nicht beschreibbar", self.master.name));
            }
            if !st.writes_enabled {
                return Err("Schreibzugriffe sind gesperrt (Aus oder Pause)".into());
            }
        }
        if !self.master.is_connected() {
            return Err("Master nicht verbunden".into());
        }
        let raw = raw_for(kw);
        let res = async {
            if self.read_s16(&self.master, REG_MODE).await? == 1 {
                return Err("ein anderes System hält die Netzladung (40051 = 1)".to_string());
            }
            {
                let mut r = self.run();
                *r = Run { end: r.end.take(), ..Run::default() };
                r.origin = Some(origin);
                r.full = full;
                r.kw = Some(kw);
                r.raw = Some(raw);
                r.started = Some(unix_now());
            }
            self.set_active(true); // from here on, other writers are refused
            self.write(REG_MODE, 1).await?;
            self.write(REG_TIMEOUT, 120).await?;
            self.write(REG_POWER, raw).await
        }
        .await;
        if let Err(e) = res {
            let was = self.is_active();
            self.set_active(false);
            if was {
                self.end_writes().await;
            }
            self.event(&format!("Netzladung: Start fehlgeschlagen ({e})"));
            return Err(format!("Start fehlgeschlagen: {e}"));
        }
        let what = if full { "Vollladung" } else { "Netzladung" };
        self.event(&format!("{what} gestartet: {kw:.1} kW (Rohwert {raw})"));
        let gen_now = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let me = self.clone();
        tokio::spawn(async move { me.heartbeat_loop(gen_now).await });
        Ok(())
    }

    /// End by hand. Works also when a smart-home system holds the charge by its switch.
    pub async fn stop(&self, reason: &str) -> Result<(), String> {
        let _op = self.op.lock().await;
        self.stop_locked(reason).await
    }

    async fn stop_locked(&self, reason: &str) -> Result<(), String> {
        let foreign = if self.is_active() { None } else { self.foreign() };
        if !self.is_active() && foreign.is_none() {
            return Err("läuft nicht".into());
        }
        if self.read_only {
            return Err("Testinstanz: Schreiben ist abgeschaltet".into());
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.set_active(false);
        self.end_writes().await;
        let reason = match &foreign {
            Some(s) => format!("{reason} (gestartet über {s})"),
            None => reason.to_string(),
        };
        self.run().end = Some(format!("{}: {reason}", now_text()));
        self.event(&format!("Netzladung beendet: {reason}"));
        Ok(())
    }

    async fn end_writes(&self) {
        for (addr, value) in [(REG_POWER, 0), (REG_MODE, 0), (REG_TIMEOUT, 300)] {
            for attempt in 1..=3 {
                match self.write(addr, value).await {
                    Ok(()) => break,
                    Err(e) => {
                        log::warn!("Netzladung: end write {addr}={value} failed ({e}), attempt {attempt}");
                        tokio::time::sleep(Duration::from_millis(if cfg!(test) { 10 } else { 2000 })).await;
                    }
                }
            }
        }
    }

    async fn heartbeat_loop(self: Arc<Self>, generation: u64) {
        let alive = || self.generation.load(Ordering::SeqCst) == generation && self.is_active();
        loop {
            tokio::time::sleep(self.heartbeat).await;
            let _op = self.op.lock().await;
            if !alive() {
                return;
            }
            if !self.master.st().writes_enabled {
                let _ = self.stop_locked("Schreibzugriffe gesperrt (Aus oder Pause)").await;
                return;
            }
            let (started, raw, beats) = {
                let mut r = self.run();
                r.beats += 1;
                (r.started.unwrap_or_else(unix_now), r.raw.unwrap_or(0), r.beats)
            };
            if unix_now() - started >= self.max_s {
                let _ = self.stop_locked("6 h erreicht").await;
                return;
            }
            if let Err(e) = self.write(REG_POWER, raw + (beats % 2) as i16).await {
                log::warn!("Netzladung: heartbeat failed: {e}");
            }
            let mut socs = BTreeMap::new();
            let mut ok = true;
            for d in &self.storages {
                match self.read_s16(d, REG_SOC).await {
                    Ok(s) => {
                        socs.insert(d.name.clone(), s as i64);
                    }
                    Err(e) => {
                        log::warn!("Netzladung: check failed: {e}");
                        ok = false;
                    }
                }
            }
            self.run().socs = socs.clone();
            if ok && !socs.is_empty() && socs.values().all(|s| *s >= 100) {
                let _ = self.stop_locked("100 % an allen Speichern").await;
                return;
            }
            if let Ok(w) = self.read_s16(&self.master, REG_W).await {
                let discharge = unix_now() - started > 90.0 && w > 500;
                let seen = {
                    let mut r = self.run();
                    r.discharge_seen = if discharge { r.discharge_seen + 1 } else { 0 };
                    r.discharge_seen
                };
                if seen >= 2 {
                    let _ = self.stop_locked(&format!("Speicher entlädt statt zu laden (40029 = {w} W)")).await;
                    return;
                }
            }
        }
    }

    /// Read only: a storage that charges/discharges at exactly 1000 W for 10 min is calibrating.
    pub async fn watch_calibration(&self) {
        let now = unix_now();
        let mut raw: Vec<Option<i32>> = Vec::new();
        for d in &self.storages {
            let resp = d.handle(UNIT, &read_pdu(3, REG_W, 1), PANEL, "-").await; // cached read
            raw.push((resp[0] & 0x80 == 0 && resp.len() >= 4).then(|| u16_at(&resp, 2) as i16 as i32));
        }
        // the master reports the sum of all storages
        if let Some(mi) = self.storages.iter().position(|d| Arc::ptr_eq(d, &self.master)) {
            let others: Vec<Option<i32>> = raw.iter().enumerate().filter(|(i, _)| *i != mi).map(|(_, v)| *v).collect();
            if !others.is_empty() {
                raw[mi] = match (raw[mi], others.iter().copied().collect::<Option<Vec<i32>>>()) {
                    (Some(m), Some(o)) => Some(m - o.iter().sum::<i32>()),
                    _ => None,
                };
            }
        }
        let mut cal = self.cal.lock().unwrap_or_else(|e| e.into_inner());
        let mut msgs = Vec::new();
        for ((name, c), w) in cal.iter_mut().zip(raw) {
            c.w = w;
            let way = w.filter(|w| ((w.abs() - CAL_W).abs()) <= CAL_TOL).map(|w| if w > 0 { "entlädt" } else { "lädt" });
            if way.is_some() && way == c.way {
                if !c.running && now - c.since.unwrap_or(now) >= self.cal_s {
                    c.running = true;
                    msgs.push(format!("{name}: Kalibrierung läuft vermutlich ({} mit 1000 W seit 10 min)", way.unwrap_or("")));
                }
                continue;
            }
            if c.running {
                msgs.push(format!("{name}: Kalibrierung beendet oder unterbrochen (40029 = {} W)", w.map_or("–".into(), |v| v.to_string())));
            }
            *c = Cal { since: way.map(|_| now), way, running: false, w };
        }
        drop(cal);
        for m in msgs {
            self.event(&m);
        }
    }
}
