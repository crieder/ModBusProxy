//! One device: persistent connection, strictly serialised requests, cache,
//! coalescing, write path and the client side (listener per device).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::{BoxFuture, Shared};
use serde_json::{Map, Value, json};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex as AMutex, Notify, watch};
use tokio::time::{sleep, timeout};

use crate::config::{Defaults, DeviceCfg, Keepalive};
use crate::demo::Demo;
use crate::frame::*;
use crate::latency::Latency;
use crate::rules::{WriteRule, parse_write, write_ack, write_allowed};
use crate::stats::{Stats, fail_kind};
use crate::systems::Systems;
use crate::util::{now_text, unix_now};

pub const MODES: [&str; 3] = ["normal", "getrennt", "demo"];
pub const PANEL: &str = "MBP-Steuerseite";

#[derive(Clone, Debug, PartialEq)]
pub struct DevErr(pub String);

impl std::fmt::Display for DevErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type Key = (u8, Vec<u8>);
type ReadFut = Shared<BoxFuture<'static, Result<Vec<u8>, DevErr>>>;

/// Main/standby switch written by the proxy itself (control page).
#[derive(Clone, Debug)]
pub struct MainSwitch {
    pub raw: Map<String, Value>,
    pub unit: u8,
    pub addr: u16,
    pub fc: u8,
    pub ein: i64,
    pub aus: i64,
    pub ein_lesen: Option<Vec<i64>>,
    pub aus_lesen: Option<Vec<i64>>,
    pub aus_label: String,
}

impl MainSwitch {
    pub fn parse(raw: &Map<String, Value>) -> Option<MainSwitch> {
        let i = |k: &str| raw.get(k).and_then(Value::as_i64);
        let list = |k: &str| raw.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect());
        Some(MainSwitch {
            raw: raw.clone(),
            unit: i("unit")? as u8,
            addr: i("addr")? as u16,
            fc: i("fc").unwrap_or(6) as u8,
            ein: i("ein_wert")?,
            aus: i("aus_wert")?,
            ein_lesen: list("ein_lesen"),
            aus_lesen: list("aus_lesen"),
            aus_label: raw.get("aus_label").and_then(Value::as_str).unwrap_or("Aus").to_string(),
        })
    }

    pub fn state(&self, v: Option<i64>) -> Option<bool> {
        let v = v?;
        match &self.ein_lesen {
            Some(ein) => {
                if ein.contains(&v) {
                    Some(true)
                } else if self.aus_lesen.clone().unwrap_or_else(|| vec![self.aus]).contains(&v) {
                    Some(false)
                } else {
                    None
                }
            }
            None => Some(v != self.aus),
        }
    }
}

macro_rules! counters {
    ($($f:ident),*) => {
        #[derive(Default, Clone)]
        pub struct Counters { $(pub $f: u64),* }
        impl Counters {
            fn insert_into(&self, m: &mut Map<String, Value>) { $(m.insert(stringify!($f).into(), json!(self.$f));)* }
        }
    };
}
counters!(connects, disconnects, client_requests, device_requests, cache_hits, coalesced, errors, device_exceptions,
          writes_ok, writes_rejected, demo_requests, cut_offs, retries_ok, keepalives, fallback_values);

/// Mutable state, guarded by a plain mutex that is never held across an await.
pub struct State {
    pub title: String,
    pub host: String,
    pub ttl: f64,
    pub gap: f64,
    pub writable: bool,
    pub priority: String,
    /// "alle" from an older config or steuerung.json was turned into "keiner" (shown once in the UI).
    pub priority_migrated: bool,
    pub modes: BTreeMap<String, String>,
    pub fallback: BTreeMap<String, Value>,
    pub enabled: bool,
    pub writes_enabled: bool,
    /// Grid charge of the proxy is running: registers 40049-40051 of unit 100 belong to it.
    pub charge_hold: bool,
    /// Test instance (config "nur_lesen"): no write ever reaches the device.
    pub locked: bool,
    pub main_free: bool,
    pub main_val: Option<i64>,
    pub keepalive_s: Option<f64>,
    pub last_error: Option<String>,
    pub connected_since: Option<f64>,
    pub stats: Counters,
    pub last_writes: VecDeque<Value>,
    pub latency: Latency,
    pub cache: HashMap<Key, (Instant, Vec<u8>)>,
    last_good: HashMap<Key, (Instant, Vec<u8>)>,
    last_io: Option<Instant>,
}

impl State {
    fn mode(&self, system: &str) -> &str {
        self.modes.get(system).map(String::as_str).unwrap_or("normal")
    }

    fn push_write(&mut self, entry: Value) {
        if self.last_writes.len() == 30 {
            self.last_writes.pop_front();
        }
        self.last_writes.push_back(entry);
    }
}

struct ClientEntry {
    ip: String,
    port: u16,
    system: String,
    since: f64,
    requests: u64,
    last: Option<f64>,
    kill: Arc<Notify>,
}

struct Conn {
    stream: Option<TcpStream>,
    tid: u16,
}

pub struct Device {
    pub name: String,
    pub port: u16,
    pub listen: u16,
    pub timeout: Duration,
    backoff_max: f64,
    pub rules: Vec<WriteRule>,
    pub demo: Mutex<Demo>,
    pub keepalive: Option<Keepalive>,
    registers: Value,
    docs: Value,
    pub main: Option<MainSwitch>,
    pub st: Mutex<State>,
    conn: AMutex<Conn>,
    connected: watch::Sender<bool>,
    enable_changed: Notify,
    pending: AtomicI64,
    inflight: Mutex<HashMap<Key, ReadFut>>,
    clients: Mutex<HashMap<u64, ClientEntry>>,
    next_client: AtomicU64,
    pub sink: OnceLock<Arc<Mutex<Stats>>>,
}

fn pdu_addr_count(pdu: &[u8]) -> (u16, u16) {
    if pdu.len() >= 5 { (u16_at(pdu, 1), u16_at(pdu, 3)) } else { (0, 0) }
}

impl Device {
    pub fn new(cfg: &DeviceCfg, defaults: &Defaults) -> Arc<Device> {
        let main = cfg.hauptschalter.as_ref().and_then(MainSwitch::parse);
        let main_free = cfg.hauptschalter.as_ref().and_then(|m| m.get("freigegeben")).and_then(Value::as_bool).unwrap_or(false);
        let state = State {
            title: cfg.title.clone().unwrap_or_else(|| cfg.name.clone()),
            host: cfg.host.clone(),
            ttl: cfg.cache_ttl.unwrap_or(defaults.cache_ttl),
            gap: cfg.min_gap.unwrap_or(defaults.min_gap),
            writable: cfg.writable.unwrap_or(!cfg.write_allow.is_empty()),
            priority: if cfg.write_priority == "alle" { "keiner".into() } else { cfg.write_priority.clone() },
            priority_migrated: cfg.write_priority == "alle",
            modes: BTreeMap::new(),
            fallback: BTreeMap::new(),
            enabled: cfg.enabled,
            writes_enabled: true,
            charge_hold: false,
            locked: false,
            main_free,
            main_val: None,
            keepalive_s: cfg.keepalive.as_ref().map(|k| k.s),
            last_error: None,
            connected_since: None,
            stats: Counters::default(),
            last_writes: VecDeque::new(),
            latency: Latency::default(),
            cache: HashMap::new(),
            last_good: HashMap::new(),
            last_io: None,
        };
        Arc::new(Device {
            name: cfg.name.clone(),
            port: cfg.port,
            listen: cfg.listen,
            timeout: Duration::from_secs_f64(cfg.timeout.unwrap_or(defaults.timeout)),
            backoff_max: defaults.backoff_max,
            rules: cfg.write_allow.clone(),
            demo: Mutex::new(Demo::new(&cfg.demo)),
            keepalive: cfg.keepalive.clone(),
            registers: Value::Array(cfg.registers.clone()),
            docs: Value::Array(cfg.docs.clone()),
            main,
            st: Mutex::new(state),
            conn: AMutex::new(Conn { stream: None, tid: 0 }),
            connected: watch::channel(false).0,
            enable_changed: Notify::new(),
            pending: AtomicI64::new(0),
            inflight: Mutex::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
            next_client: AtomicU64::new(1),
            sink: OnceLock::new(),
        })
    }

    pub fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_connected(&self) -> bool {
        *self.connected.borrow()
    }

    pub async fn wait_connected(&self, within: Duration) -> bool {
        let mut rx = self.connected.subscribe();
        timeout(within, rx.wait_for(|v| *v)).await.is_ok_and(|r| r.is_ok())
    }

    fn sink(&self) -> Option<std::sync::MutexGuard<'_, Stats>> {
        self.sink.get().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()))
    }

    // ---- connection management --------------------------------------------------
    pub async fn run(self: Arc<Self>) {
        let mut delay = 1.0f64;
        loop {
            if !self.st().enabled {
                self.st().last_error = Some("deaktiviert (Steuerseite)".into());
                self.enable_changed.notified().await;
                continue;
            }
            let host = self.st().host.clone();
            let stream = match timeout(self.timeout, TcpStream::connect((host.as_str(), self.port))).await {
                Ok(Ok(s)) => s,
                res => {
                    let e = match res {
                        Ok(Err(e)) => io_error_text(&e),
                        _ => "TimeoutError".into(),
                    };
                    self.st().last_error = Some(format!("{} connect: {e}", now_text()));
                    log::warn!("{}: connect to {}:{} failed ({e}), retry in {:.0}s", self.name, host, self.port, delay);
                    sleep(Duration::from_secs_f64(delay)).await;
                    delay = (delay * 2.0).min(self.backoff_max);
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            self.conn.lock().await.stream = Some(stream);
            {
                let mut st = self.st();
                st.stats.connects += 1;
                st.connected_since = Some(unix_now());
            }
            self.connected.send_replace(true);
            log::info!("{}: connected to {}:{}", self.name, host, self.port);
            let mut rx = self.connected.subscribe();
            let _ = rx.wait_for(|v| !*v).await;
            self.conn.lock().await.stream = None; // closes the socket, frees the device slot
            delay = 1.0;
            let why = self.st().last_error.clone().unwrap_or_default();
            if let Some(mut s) = self.sink() {
                s.drop_conn(&self.name, &why);
            }
        }
    }

    /// Mark the link as lost; the connection task closes the socket and reconnects.
    fn mark_lost(&self, why: &str) {
        let was = self.is_connected();
        {
            let mut st = self.st();
            if was {
                st.stats.disconnects += 1;
            }
            st.last_error = Some(format!("{} {why}", now_text()));
            st.connected_since = None;
            st.cache.clear();
        }
        if was {
            log::warn!("{}: connection lost ({why})", self.name);
        }
        self.connected.send_replace(false);
    }

    pub fn reconnect(&self) {
        self.mark_lost("neu verbinden (Steuerseite)");
    }

    pub fn set_enabled(&self, on: bool) {
        self.st().enabled = on;
        if !on {
            self.mark_lost("deaktiviert (Steuerseite)");
        }
        self.enable_changed.notify_one();
    }

    /// Read a cheap register when the link has been idle, so the device does not drop it.
    pub async fn keep_warm(self: Arc<Self>) {
        let Some(ka) = self.keepalive.clone() else { return };
        let pdu = read_pdu(3, ka.address, 1);
        loop {
            sleep(Duration::from_secs(1)).await;
            let (idle, every) = {
                let st = self.st();
                (st.last_io.map_or(f64::MAX, |t| t.elapsed().as_secs_f64()), st.keepalive_s.unwrap_or(10.0))
            };
            if self.is_connected() && idle >= every && self.transact(ka.unit, &pdu, "Keepalive").await.is_ok() {
                self.st().stats.keepalives += 1;
            }
        }
    }

    fn record_fail(&self, unit: u8, pdu: &[u8], err: Result<&str, u8>, t_io: Instant, wait: f64, who: &str) {
        let Some(mut s) = self.sink() else { return };
        let fc = pdu.first().copied().unwrap_or(0);
        let (addr, cnt) = pdu_addr_count(pdu);
        let count = if is_read(fc) || fc == 15 || fc == 16 { cnt } else { 1 };
        let (kind, detail) = match err {
            Ok(text) => (fail_kind(text), text.to_string()),
            Err(code) => ("exception", format!("0x{code:02X}")),
        };
        let dur = t_io.elapsed().as_secs_f64() * 1000.0;
        s.fail(&self.name, unit, fc, addr, count, kind, &detail, dur, wait * 1000.0, who, self.pending.load(Ordering::Relaxed));
    }

    /// Send one request to the device, strictly serialised. Returns the response PDU.
    pub async fn transact(&self, unit: u8, pdu: &[u8], who: &str) -> Result<Vec<u8>, DevErr> {
        let t_q = Instant::now();
        self.pending.fetch_add(1, Ordering::Relaxed);
        struct Dec<'a>(&'a AtomicI64);
        impl Drop for Dec<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let _dec = Dec(&self.pending);
        let mut c = self.conn.lock().await;
        let wait = t_q.elapsed().as_secs_f64();
        self.st().latency.add("warten", wait);
        if !self.is_connected() || c.stream.is_none() {
            self.record_fail(unit, pdu, Ok("not connected"), Instant::now(), wait, who);
            return Err(DevErr("not connected".into()));
        }
        let (gap, last_io) = {
            let st = self.st();
            (st.gap, st.last_io)
        };
        if let Some(last) = last_io {
            let left = gap - last.elapsed().as_secs_f64();
            if left > 0.0 {
                sleep(Duration::from_secs_f64(left)).await;
            }
        }
        c.tid = c.tid.wrapping_add(1);
        let tid = c.tid;
        self.st().stats.device_requests += 1;
        let t_io = Instant::now();
        let frame = build_frame(tid, unit, pdu);
        let name = &self.name;
        let stream = c.stream.as_mut().expect("checked above");
        let res = timeout(self.timeout, async {
            stream.write_all(&frame).await?;
            loop {
                let (rtid, _, resp) = read_frame(stream).await?;
                if rtid == tid {
                    return Ok::<_, std::io::Error>(resp);
                }
                log::warn!("{name}: discarding stale response tid={rtid} (want {tid})");
            }
        })
        .await;
        let now = Instant::now();
        self.st().last_io = Some(now);
        let resp = match res {
            Ok(Ok(r)) if !r.is_empty() => r,
            other => {
                let text = match other {
                    Ok(Err(e)) => io_error_text(&e),
                    Ok(Ok(_)) => "empty response".into(),
                    Err(_) => "TimeoutError".into(),
                };
                self.record_fail(unit, pdu, Ok(&text), t_io, wait, who);
                c.stream = None;
                drop(c);
                self.mark_lost(&format!("io: {text}"));
                return Err(DevErr(text));
            }
        };
        let rtt = (now - t_io).as_secs_f64();
        self.st().latency.add("geraet", rtt);
        if resp[0] & 0x80 != 0 {
            self.st().stats.device_exceptions += 1;
            self.record_fail(unit, pdu, Err(resp.get(1).copied().unwrap_or(0)), t_io, wait, who);
        } else if let Some(mut s) = self.sink() {
            s.ok(&self.name, unit, rtt * 1000.0);
        }
        Ok(resp)
    }

    /// Like transact, but a broken link is rebuilt and the request sent up to `tries` more times.
    pub async fn transact_retry(&self, unit: u8, pdu: &[u8], who: &str, tries: u32) -> Result<Vec<u8>, DevErr> {
        for left in (0..=tries).rev() {
            match self.transact(unit, pdu, who).await {
                Ok(r) => {
                    if left < tries {
                        self.st().stats.retries_ok += 1;
                    }
                    return Ok(r);
                }
                Err(e) => {
                    if left == 0 || !self.st().enabled {
                        return Err(e);
                    }
                    if !self.wait_connected(self.timeout).await {
                        return Err(DevErr("not connected".into()));
                    }
                }
            }
        }
        Err(DevErr("not connected".into()))
    }

    // ---- main switch --------------------------------------------------------------
    pub fn main_state(&self) -> Option<bool> {
        self.main.as_ref()?.state(self.st().main_val)
    }

    pub async fn read_main(&self) -> Result<(), DevErr> {
        let Some(m) = &self.main else { return Ok(()) };
        if !self.st().enabled || !self.is_connected() {
            return Ok(());
        }
        let resp = self.transact(m.unit, &read_pdu(3, m.addr, 1), "Hauptschalter").await?;
        self.st().main_val = if resp[0] & 0x80 != 0 || resp.len() < 4 { None } else { Some(u16_at(&resp, 2) as i64) };
        Ok(())
    }

    pub async fn set_main(&self, on: bool) -> Result<(), DevErr> {
        let m = self.main.as_ref().ok_or_else(|| DevErr("kein Hauptschalter".into()))?;
        if self.st().locked {
            return Err(DevErr("Testinstanz: Schreiben ist abgeschaltet".into()));
        }
        let value = if on { m.ein } else { m.aus };
        let v = (value & 0xFFFF) as u16;
        let mut pdu = vec![if m.fc == 6 { 6 } else { 16 }];
        pdu.extend_from_slice(&m.addr.to_be_bytes());
        if m.fc != 6 {
            pdu.extend_from_slice(&1u16.to_be_bytes());
            pdu.push(2);
        }
        pdu.extend_from_slice(&v.to_be_bytes());
        let resp = self.transact(m.unit, &pdu, PANEL).await?;
        let ok = resp[0] & 0x80 == 0;
        let code = resp.get(1).copied().unwrap_or(0);
        self.log_write(PANEL, m.unit, m.fc, m.addr, &[v], if ok { "ok".into() } else { format!("Geräte-Exception {code}") }, "-");
        if !ok {
            return Err(DevErr(format!("Gerät lehnt {}={value} ab (Exception {code})", m.addr)));
        }
        sleep(Duration::from_millis(500)).await;
        self.read_main().await
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log_write(&self, system: &str, unit: u8, fc: u8, addr: u16, values: &[u16], result: String, client: &str) {
        let entry = json!({"t": now_text(), "system": system, "client": client, "unit": unit, "fc": fc, "addr": addr,
                           "values": values, "result": result});
        let mut st = self.st();
        if result == "ok" {
            st.stats.writes_ok += 1;
        } else if result.starts_with("abgewiesen") {
            st.stats.writes_rejected += 1;
        }
        if result == "ok" {
            log::info!("{}: WRITE {entry}", self.name);
        } else {
            log::warn!("{}: WRITE {entry}", self.name);
        }
        st.push_write(entry);
    }

    // ---- request handling -----------------------------------------------------------
    pub fn mode(&self, system: &str) -> String {
        self.st().mode(system).to_string()
    }

    /// Serve one client request. `system` is the smart-home system of the client.
    pub async fn handle(self: &Arc<Self>, unit: u8, pdu: &[u8], system: &str, client: &str) -> Vec<u8> {
        self.st().stats.client_requests += 1;
        let Some(&fc) = pdu.first() else { return exception_pdu(0, EX_ILLEGAL_FUNCTION) };
        let demo = self.st().mode(system) == "demo";
        let res = if is_read(fc) {
            if pdu.len() != 5 {
                return exception_pdu(fc, EX_ILLEGAL_VALUE);
            }
            if demo {
                self.st().stats.demo_requests += 1;
                return self.demo.lock().unwrap_or_else(|e| e.into_inner()).read(unit, pdu);
            }
            if !self.st().enabled { Err(DevErr("deaktiviert".into())) } else { self.read_with_fallback(unit, pdu, system).await }
        } else if is_write(fc) {
            self.write(unit, fc, pdu, client, system, demo).await
        } else {
            self.st().stats.errors += 1;
            return exception_pdu(fc, EX_ILLEGAL_FUNCTION);
        };
        res.unwrap_or_else(|_| {
            self.st().stats.errors += 1;
            exception_pdu(fc, EX_GATEWAY_TARGET)
        })
    }

    pub fn fallback_for(&self, system: &str) -> Value {
        self.st().fallback.get(system).cloned().unwrap_or_else(|| json!({"art": "durchreichen"}))
    }

    async fn read_with_fallback(self: &Arc<Self>, unit: u8, pdu: &[u8], system: &str) -> Result<Vec<u8>, DevErr> {
        let fb = self.fallback_for(system);
        let art = fb.get("art").and_then(Value::as_str).unwrap_or("durchreichen");
        let tries = if art == "wiederholen" { fb.get("versuche").and_then(Value::as_u64).unwrap_or(2) as u32 } else { 1 };
        match self.read(unit, pdu, system, tries).await {
            Ok(r) => Ok(r),
            Err(e) => {
                if art == "letzter" {
                    let max_age = fb.get("max_alter").and_then(Value::as_f64).unwrap_or(30.0);
                    let mut st = self.st();
                    if let Some((t, resp)) = st.last_good.get(&(unit, pdu.to_vec())).cloned()
                        && t.elapsed().as_secs_f64() <= max_age
                    {
                        st.stats.fallback_values += 1;
                        return Ok(resp);
                    }
                }
                Err(e)
            }
        }
    }

    async fn read(self: &Arc<Self>, unit: u8, pdu: &[u8], who: &str, tries: u32) -> Result<Vec<u8>, DevErr> {
        let t0 = Instant::now();
        let key: Key = (unit, pdu.to_vec());
        {
            let mut st = self.st();
            let ttl = st.ttl;
            if let Some((t, resp)) = st.cache.get(&key).cloned()
                && t0.duration_since(t).as_secs_f64() <= ttl
            {
                st.stats.cache_hits += 1;
                st.latency.add("gesamt_cache", t0.elapsed().as_secs_f64());
                return Ok(resp);
            }
        }
        if tries > 1 {
            return self.read_device(key, who.to_string(), tries, t0).await;
        }
        let fut = {
            let mut inflight = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(f) = inflight.get(&key) {
                self.st().stats.coalesced += 1;
                f.clone()
            } else {
                let me = self.clone();
                let k = key.clone();
                let who = who.to_string();
                let f = async move {
                    let r = me.read_device(k.clone(), who, 1, t0).await;
                    me.inflight.lock().unwrap_or_else(|e| e.into_inner()).remove(&k);
                    r
                }
                .boxed()
                .shared();
                inflight.insert(key, f.clone());
                f
            }
        };
        fut.await
    }

    async fn read_device(&self, key: Key, who: String, tries: u32, t0: Instant) -> Result<Vec<u8>, DevErr> {
        let resp = self.transact_retry(key.0, &key.1, &who, tries).await?;
        let mut st = self.st();
        if resp[0] & 0x80 == 0 {
            let now = Instant::now();
            st.cache.insert(key.clone(), (now, resp.clone()));
            st.last_good.insert(key, (now, resp.clone()));
        }
        st.latency.add("gesamt_geraet", t0.elapsed().as_secs_f64());
        Ok(resp)
    }

    pub fn write_refusal(&self, unit: u8, fc: u8, addr: u16, values: &[u16], system: &str) -> Option<String> {
        let st = self.st();
        if st.locked {
            return Some("abgewiesen: Testinstanz, Schreiben abgeschaltet".into());
        }
        if st.charge_hold && system != PANEL && crate::charge::owns(unit, addr, values.len()) {
            return Some("abgewiesen: Netzladung des Proxys aktiv, Register gehören dem Proxy".into());
        }
        if !st.writable {
            return Some("abgewiesen: Gerät ist in den Einstellungen nicht beschreibbar".into());
        }
        if !write_allowed(&self.rules, unit, fc, addr, values) {
            return Some("abgewiesen: nicht in der Allow-List".into());
        }
        if !st.writes_enabled {
            return Some("abgewiesen: Schreib-Schalter aus/Pause".into());
        }
        if st.priority == "keiner" {
            return Some("abgewiesen: Priorität = kein System".into());
        }
        if system != st.priority {
            return Some(format!("abgewiesen: Priorität hat {}", st.priority));
        }
        None
    }

    async fn write(&self, unit: u8, fc: u8, pdu: &[u8], client: &str, system: &str, demo: bool) -> Result<Vec<u8>, DevErr> {
        let Ok((addr, values)) = parse_write(fc, pdu) else {
            self.st().stats.writes_rejected += 1;
            return Ok(exception_pdu(fc, EX_ILLEGAL_VALUE));
        };
        let entry = |result: &str| {
            json!({"t": now_text(), "system": system, "client": client, "unit": unit, "fc": fc, "addr": addr,
                   "values": values, "result": result})
        };
        if demo {
            self.demo.lock().unwrap_or_else(|e| e.into_inner()).write(unit, addr, &values);
            let e = entry("Demo: nur im Proxy gespeichert, nicht ans Gerät");
            log::info!("{}: WRITE {e}", self.name);
            self.st().push_write(e);
            return Ok(write_ack(fc, pdu));
        }
        if let Some(refusal) = self.write_refusal(unit, fc, addr, &values, system) {
            let e = entry(&refusal);
            log::warn!("{}: WRITE {e}", self.name);
            let mut st = self.st();
            st.stats.writes_rejected += 1;
            st.push_write(e);
            return Ok(exception_pdu(fc, EX_ILLEGAL_ADDRESS));
        }
        let resp = match self.transact(unit, pdu, system).await {
            Ok(r) => r,
            Err(err) => {
                let e = entry(&format!("Gerätefehler: {err}"));
                log::warn!("{}: WRITE {e}", self.name);
                self.st().push_write(e);
                return Err(err);
            }
        };
        let ok = resp[0] & 0x80 == 0;
        let result = if ok {
            "ok".to_string()
        } else {
            format!("Geräte-Exception {}", resp.get(1).map_or("?".to_string(), |c| c.to_string()))
        };
        let e = entry(&result);
        log::info!("{}: WRITE {e}", self.name);
        let mut st = self.st();
        if ok {
            st.stats.writes_ok += 1;
        }
        st.push_write(e);
        st.cache.retain(|k, _| k.0 != unit);
        Ok(resp)
    }

    // ---- client side --------------------------------------------------------------
    /// Close all connections of a system to this device.
    pub fn cut(&self, system: &str) -> usize {
        let n = {
            let clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            clients.values().filter(|c| c.system == system).inspect(|c| c.kill.notify_one()).count()
        };
        self.st().stats.cut_offs += n as u64;
        n
    }

    /// New system names after a settings change.
    pub fn rename_clients(&self, systems: &Systems) {
        for c in self.clients.lock().unwrap_or_else(|e| e.into_inner()).values_mut() {
            c.system = systems.name(&c.ip);
        }
    }

    pub fn client_count(&self) -> usize {
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub async fn serve(self: Arc<Self>, listener: TcpListener, systems: Arc<RwLock<Systems>>) {
        loop {
            match listener.accept().await {
                Ok((s, _)) => {
                    let me = self.clone();
                    let sys = systems.clone();
                    tokio::spawn(async move { me.serve_client(s, sys).await });
                }
                Err(e) => {
                    log::warn!("{}: accept failed: {e}", self.name);
                    sleep(Duration::from_millis(200)).await;
                }
            }
        }
    }

    pub async fn serve_client(self: Arc<Self>, stream: TcpStream, systems: Arc<RwLock<Systems>>) {
        let peer = stream.peer_addr().ok();
        let ip = peer.map(|p| p.ip().to_string()).unwrap_or_else(|| "?".into());
        let port = peer.map(|p| p.port()).unwrap_or(0);
        let system = systems.read().unwrap_or_else(|e| e.into_inner()).name(&ip);
        if self.mode(&system) == "getrennt" {
            log::info!("{}: refused {ip} ({system}): getrennt", self.name);
            self.st().stats.cut_offs += 1;
            return;
        }
        let _ = stream.set_nodelay(true);
        let id = self.next_client.fetch_add(1, Ordering::Relaxed);
        let kill = Arc::new(Notify::new());
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).insert(
            id,
            ClientEntry { ip: ip.clone(), port, system: system.clone(), since: unix_now(), requests: 0, last: None, kill: kill.clone() },
        );
        log::info!("{}: client {ip}:{port} ({system}) connected", self.name);
        let (mut rd, mut wr) = stream.into_split();
        let addr = format!("{ip}:{port}");
        loop {
            let frame = tokio::select! {
                f = read_frame(&mut rd) => f,
                _ = kill.notified() => break,
            };
            let (tid, unit, pdu) = match frame {
                Ok(f) => f,
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::InvalidData {
                        log::warn!("{}: client {ip} sent garbage ({e}), closing", self.name);
                    }
                    break;
                }
            };
            let system = {
                let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
                let Some(c) = clients.get_mut(&id) else { break };
                c.requests += 1;
                c.last = Some(unix_now());
                c.system.clone()
            };
            if self.mode(&system) == "getrennt" {
                break;
            }
            let resp = tokio::select! {
                r = self.handle(unit, &pdu, &system, &addr) => r,
                _ = kill.notified() => break,
            };
            if wr.write_all(&build_frame(tid, unit, &resp)).await.is_err() {
                break;
            }
        }
        let system = self.clients.lock().unwrap_or_else(|e| e.into_inner()).remove(&id).map(|c| c.system).unwrap_or(system);
        log::info!("{}: client {ip}:{port} ({system}) disconnected", self.name);
    }

    pub fn status(&self) -> Value {
        let clients: Vec<Value> = {
            let c = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            c.values()
                .map(|c| json!({"ip": c.ip, "port": c.port, "system": c.system, "since": c.since, "requests": c.requests, "last": c.last}))
                .collect()
        };
        let connected = self.is_connected();
        let st = self.st();
        let main = self.main.as_ref().map(|m| {
            let mut raw = m.raw.clone();
            raw.insert("stand".into(), json!(m.state(st.main_val)));
            raw.insert("wert".into(), json!(st.main_val));
            raw.insert("freigegeben".into(), json!(st.main_free));
            Value::Object(raw)
        });
        let mut out = Map::new();
        let mut put = |k: &str, v: Value| {
            out.insert(k.into(), v);
        };
        put("id", json!(crate::edition::slug(&self.name)));
        put("typ", json!(crate::edition::device_type(&self.name)));
        put("name", json!(self.name));
        put("title", json!(st.title));
        put("target", json!(format!("{}:{}", st.host, self.port)));
        put("listen", json!(self.listen));
        put("enabled", json!(st.enabled));
        put("fallback", json!(st.fallback));
        put("writable", json!(st.writable));
        put("min_gap_ms", json!((st.gap * 1000.0).round() as i64));
        put("keepalive_s", json!(st.keepalive_s));
        put("registers", self.registers.clone());
        put("docs", self.docs.clone());
        put("hauptschalter", main.unwrap_or(Value::Null));
        put("connected", json!(connected));
        put("connected_since", json!(st.connected_since));
        put("writes_enabled", json!(st.writes_enabled));
        put("priority", json!(st.priority));
        put("priority_migrated", json!(st.priority_migrated));
        put("modes", json!(st.modes));
        put("last_error", json!(st.last_error));
        put("cache_ttl", json!(st.ttl));
        put("clients", Value::Array(clients));
        put("write_rules", Value::Array(self.rules.iter().map(WriteRule::describe).collect()));
        put("latency_ms", st.latency.summary());
        st.stats.insert_into(&mut out);
        out.insert("last_writes".into(), Value::Array(st.last_writes.iter().cloned().collect()));
        Value::Object(out)
    }
}
