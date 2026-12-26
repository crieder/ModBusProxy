//! The application: devices, systems, persisted state, control actions, status.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::charge::{Charge, Origin};
use crate::config::Config;
use crate::device::{Device, MODES};
use crate::edition;
use crate::erweiterung::Erweiterung;
use crate::frame::{read_pdu, u16_at};
use crate::moduldaten::{Cec, Moduldaten};
use crate::netz;
use crate::persist::{self, Control, Switch};
use crate::neue_version::{self, NeueVersion};
use crate::statistik::{self, Statistik};
use crate::stats::Stats;
use crate::systems::{SystemItem, Systems};
use crate::util::{now_text, num, text, truthy, unix_now};

pub struct App {
    pub cfg: Config,
    pub devices: Vec<Arc<Device>>,
    pub systems: Arc<RwLock<Systems>>,
    pub stats: Arc<Mutex<Stats>>,
    switch: Mutex<Switch>,
    settings_path: PathBuf,
    control: Control,
    started: f64,
    pub(crate) events: Arc<Mutex<VecDeque<Value>>>,
    pub charge: Option<Arc<Charge>>,
    /// Admin networks in effect and where they come from ("umgebung", "einstellung", "datei").
    admin: RwLock<(Vec<String>, &'static str)>,
    /// Admin networks saved from the settings page (kept in einstellungen.json).
    admin_gespeichert: RwLock<Option<Vec<String>>>,
    pub statistik: Arc<Statistik>,
    /// Hint about a newer version (Windows app only).
    pub neue_version: Arc<NeueVersion>,
    /// Module list the user loads himself (all editions).
    pub moduldaten: Arc<Moduldaten>,
    /// Add-on of this build, if any.
    erweiterung: Option<Box<dyn Erweiterung>>,
}

pub(crate) fn push_event(events: &Mutex<VecDeque<Value>>, text: &str) {
    log::info!("Steuerung: {text}");
    let mut ev = events.lock().unwrap_or_else(|e| e.into_inner());
    ev.push_front(json!({"t": now_text(), "text": text}));
    ev.truncate(50);
}

pub type Reply = (u16, Value);

/// Paths of the per-device actions; any other unknown path answers 404.
const GERAET_PFADE: [&str; 8] =
    ["/api/prioritaet", "/api/modus", "/api/hauptschalter", "/api/ausfall", "/api/aktiv", "/api/neuverbinden", "/api/cache", "/api/lesen"];

pub(crate) fn err(code: u16, text: impl Into<String>) -> Reply {
    (code, json!({"error": text.into()}))
}

impl App {
    /// The app with the add-on built in (if any).
    pub fn new(cfg: Config) -> Result<Arc<App>, String> {
        let e = crate::zusatz::eingebaut(&cfg);
        App::mit(cfg, e)
    }

    /// Builds the app with the given add-on; the limits of devices and systems are checked first.
    pub fn mit(cfg: Config, mut erweiterung: Option<Box<dyn Erweiterung>>) -> Result<Arc<App>, String> {
        let (max_g, max_s) = match &erweiterung {
            Some(e) => (e.max_geraete(), e.max_systeme()),
            None => (Some(edition::FREI_GERAETE), Some(edition::FREI_SYSTEME)),
        };
        let speicher = speicher_namen(&cfg, erweiterung.as_deref());
        edition::check_count(edition::einheiten(cfg.devices.iter().map(|d| d.name.as_str()), &speicher), max_g)?;
        edition::check_systems(cfg.systems.len(), max_s)?;
        let devices: Vec<Arc<Device>> = cfg.devices.iter().map(|d| Device::new(d, &cfg.defaults)).collect();
        let items: Vec<SystemItem> = cfg.systems.iter().map(|s| SystemItem { name: s.name.clone(), ips: s.ips.clone() }).collect();
        for d in &devices {
            for s in &cfg.systems {
                if let Some(fb) = &s.fallback {
                    d.st().fallback.insert(s.name.clone(), fb.clone());
                }
            }
        }
        let data = PathBuf::from(&cfg.data_dir);
        let _ = std::fs::create_dir_all(&data);
        let stats = Arc::new(Mutex::new(Stats::new(cfg.stats_dir.clone().map(PathBuf::from).unwrap_or_else(|| data.join("statistik")))));
        for d in &devices {
            let _ = d.sink.set(stats.clone());
        }
        let switch = Switch::load(data.join("schalter.json"), &devices);
        let mut systems = Systems::new(items);
        let settings_path = data.join("einstellungen.json");
        let saved = persist::settings_load(&settings_path);
        if let Some(list) = saved.get("systeme").filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
            && let Ok(clean) = Systems::validate(list)
        {
            systems.set(clean);
        }
        if let Some(Value::Object(g)) = saved.get("geraete") {
            for (name, s) in g {
                if let Some(d) = devices.iter().find(|d| d.name == *name)
                    && let Err(e) = persist::apply_device(d, s)
                {
                    log::warn!("{name}: gespeicherte Einstellung ungültig ({e})");
                }
            }
        }
        let control = Control::load(data.join("steuerung.json"), &devices);
        let admin_gespeichert = saved.get("admin_nets").and_then(|v| netz::aus_wert(v).ok());
        let admin = match netz::aus_umgebung(std::env::var(netz::ENV).ok().as_deref()) {
            Some(Err(e)) => return Err(format!("{}: {e}", netz::ENV)),
            Some(Ok(n)) => (n, "umgebung"),
            None => match &admin_gespeichert {
                Some(n) => (n.clone(), "einstellung"),
                None => (cfg.admin_nets.clone(), "datei"),
            },
        };
        let statistik = Arc::new(Statistik::new(
            &data,
            &cfg.statistik,
            statistik::env_aus(std::env::var(statistik::ENV).ok().as_deref()),
            saved.get("statistik").and_then(Value::as_bool).unwrap_or(true),
            statistik::https(),
        ));
        // Windows app only and not in tests (no statistics endpoint there either), switchable off by MBP_UPDATEPRUEFUNG=aus
        let frage = cfg.statistik.art == statistik::Art::Windows
            && cfg.statistik.basis.is_some()
            && !statistik::env_aus(std::env::var(neue_version::ENV).ok().as_deref());
        let neue_version = Arc::new(NeueVersion::new(
            frage.then(|| neue_version::QUELLE.to_string()),
            saved.get("updatepruefung").and_then(Value::as_bool).unwrap_or(true),
        ));
        if cfg.nur_lesen {
            for d in &devices {
                d.st().locked = true;
            }
        }
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let charge = match &cfg.netzladung {
            None => None,
            Some(c) => {
                let find = |n: &str| devices.iter().find(|d| d.name == n).cloned().ok_or_else(|| format!("Netzladung: unbekanntes Gerät {n}"));
                let master = find(&c.master)?;
                let storages = if c.speicher.is_empty() { vec![master.clone()] } else { c.speicher.iter().map(|n| find(n)).collect::<Result<Vec<_>, _>>()? };
                let ev = events.clone();
                Some(Charge::new(master, storages, cfg.nur_lesen, Arc::new(move |t: &str| push_event(&ev, t))))
            }
        };
        let (moduldaten, md_event) = Moduldaten::new(&data, Box::new(Cec));
        if let Some(e) = md_event {
            push_event(&events, &e);
        }
        if let Some(e) = erweiterung.as_mut() {
            e.einrichten(&cfg, &devices, &data, &events)?;
        }
        Ok(Arc::new(App {
            cfg,
            devices,
            systems: Arc::new(RwLock::new(systems)),
            stats,
            switch: Mutex::new(switch),
            settings_path,
            control,
            started: unix_now(),
            events,
            charge,
            admin: RwLock::new(admin),
            admin_gespeichert: RwLock::new(admin_gespeichert),
            statistik,
            neue_version,
            moduldaten: Arc::new(moduldaten),
            erweiterung,
        }))
    }

    /// Pro functions unlocked. The UI never derives this itself.
    pub fn pro(&self) -> bool {
        self.erweiterung.as_ref().is_some_and(|e| e.freigeschaltet())
    }

    /// Add-on of this build, if any.
    pub fn erweiterung(&self) -> Option<&dyn Erweiterung> {
        self.erweiterung.as_deref()
    }

    /// Device units as counted for the limit (storage cluster = 1).
    pub fn einheiten(&self) -> usize {
        edition::einheiten(self.devices.iter().map(|d| d.name.as_str()), &speicher_namen(&self.cfg, self.erweiterung()))
    }

    /// True if a storage cluster counts as one unit.
    pub fn verbund(&self) -> bool {
        edition::verbund(self.devices.iter().map(|d| d.name.as_str()), &speicher_namen(&self.cfg, self.erweiterung()))
    }

    /// Highest number of systems; `None` = unlimited.
    pub fn max_systeme(&self) -> Option<usize> {
        self.erweiterung.as_ref().map_or(Some(edition::FREI_SYSTEME), |e| e.max_systeme())
    }

    /// Highest number of devices; `None` = unlimited.
    pub fn max_geraete(&self) -> Option<usize> {
        self.erweiterung.as_ref().map_or(Some(edition::FREI_GERAETE), |e| e.max_geraete())
    }

    pub fn produkt(&self) -> Value {
        let mut p = json!({"name": edition::NAME, "kuerzel": edition::KUERZEL, "id": edition::ID, "version": edition::VERSION,
               "untertitel": edition::UNTERTITEL, "pro_kuerzel": edition::PRO_KUERZEL, "pro_url": edition::PRO_URL, "pro": self.pro(),
               "lizenz": crate::zusatz::LIZENZ});
        if let Some(v) = self.neue_version.gefunden() {
            // the address is fixed in the program, only the checked number comes from the file
            p["neu"] = json!({"version": v, "url": neue_version::PRODUKTSEITE});
        }
        p
    }

    /// Writes everything kept in memory to disk (on shutdown).
    pub fn sichern(&self) {
        self.stats.lock().unwrap_or_else(|e| e.into_inner()).flush(None);
        if let Some(e) = &self.erweiterung {
            e.sichern();
        }
    }

    /// `peer` may operate (POST).
    pub fn admin_erlaubt(&self, peer: &str) -> bool {
        netz::erlaubt(&self.admin.read().unwrap_or_else(|e| e.into_inner()).0, peer)
    }

    /// Admin networks in effect and their source.
    pub fn admin_status(&self) -> Value {
        let a = self.admin.read().unwrap_or_else(|e| e.into_inner());
        json!({"netze": a.0, "quelle": a.1})
    }

    pub fn device(&self, name: &str) -> Option<&Arc<Device>> {
        self.devices.iter().find(|d| d.name == name)
    }

    pub(crate) fn sys(&self) -> std::sync::RwLockReadGuard<'_, Systems> {
        self.systems.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn event(&self, text: &str) {
        push_event(&self.events, text);
    }

    fn switch(&self) -> std::sync::MutexGuard<'_, Switch> {
        self.switch.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save_settings(&self) {
        let items = serde_json::to_value(&self.sys().items).unwrap_or(Value::Null);
        let mut extra = serde_json::Map::new();
        extra.insert("statistik".into(), json!(self.statistik.einstellung()));
        extra.insert("updatepruefung".into(), json!(self.neue_version.einstellung()));
        if let Some(n) = &*self.admin_gespeichert.read().unwrap_or_else(|e| e.into_inner()) {
            extra.insert("admin_nets".into(), json!(n));
        }
        persist::settings_save(&self.settings_path, &items, &self.devices, extra);
    }

    /// Start connections, keepalives, Modbus listeners and the periodic tick.
    pub async fn start(self: &Arc<Self>) -> Result<(), String> {
        for d in &self.devices {
            let addr = format!("{}:{}", self.cfg.bind, d.listen);
            let listener = TcpListener::bind(&addr).await.map_err(|e| format!("{}: {addr}: {e}", d.name))?;
            let (host, prio) = {
                let st = d.st();
                (st.host.clone(), st.priority.clone())
            };
            log::info!("{}: listening on {addr} -> {host}:{} (write rules: {}, priority: {prio})", d.name, d.port, d.rules.len());
            tokio::spawn(d.clone().run());
            tokio::spawn(d.clone().keep_warm());
            tokio::spawn(d.clone().serve(listener, self.systems.clone()));
        }
        if let Some(e) = &self.erweiterung {
            e.start(self)?;
        }
        let me = self.clone();
        tokio::spawn(async move { me.tick().await });
        if self.statistik.aktiv() {
            tokio::spawn(self.clone().statistik_lauf());
        }
        if self.neue_version.verfuegbar() {
            tokio::spawn(self.clone().versions_lauf());
        }
        Ok(())
    }

    /// Version check in its own task: never delays the start, without internet it finds nothing.
    async fn versions_lauf(self: Arc<Self>) {
        let mut warte = neue_version::ERSTE;
        loop {
            tokio::time::sleep(warte).await;
            warte = neue_version::TAKT;
            let n = self.neue_version.clone();
            let _ = tokio::task::spawn_blocking(move || n.schritt()).await;
        }
    }

    /// Usage statistics in its own task: never delays the start, answers are ignored.
    async fn statistik_lauf(self: Arc<Self>) {
        let mut warte = statistik::ERSTE;
        loop {
            tokio::time::sleep(warte).await;
            warte = statistik::TAKT;
            let me = self.clone();
            let _ = tokio::task::spawn_blocking(move || me.statistik.schritt(me.pro())).await;
        }
    }

    async fn tick(self: Arc<Self>) {
        let mut n = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            self.switch().apply(&self.devices);
            n += 1;
            if n.is_multiple_of(10) {
                self.stats.lock().unwrap_or_else(|e| e.into_inner()).flush(None);
            }
            for d in &self.devices {
                let _ = d.read_main().await;
            }
            if let Some(c) = &self.charge {
                c.watch_calibration().await;
            }
            if self.moduldaten.auto_faellig(unix_now()) {
                let ev = self.events.clone();
                let _ = self.moduldaten.laden(true, move |t| push_event(&ev, t));
            }
            if let Some(e) = &self.erweiterung {
                e.takt(&self);
            }
        }
    }

    pub fn status(&self) -> Value {
        let (schalter, wirksam) = {
            let mut sw = self.switch();
            sw.apply(&self.devices);
            let w = sw.effective(&self.devices);
            (sw.state(), w)
        };
        let mut schalter = schalter;
        schalter["wirksam"] = json!(wirksam);
        let (names, items) = {
            let s = self.sys();
            (s.names(), serde_json::to_value(&s.items).unwrap_or(Value::Null))
        };
        let (statistik, ausfaelle) = {
            let s = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            (s.day_summary(), Value::Array(s.recent.iter().rev().take(15).cloned().collect()))
        };
        let mut v = json!({
            "service": format!("{}-modbus-proxy", edition::ID),
            "produkt": self.produkt(),
            "geraete_max": self.max_geraete(),
            "geraete_einheiten": self.einheiten(),
            "geraete_verbund": self.verbund(),
            "systeme_max": self.max_systeme(),
            "uptime_s": (unix_now() - self.started) as i64,
            "schalter": schalter,
            "systems": names,
            "systeme": items,
            "devices": self.devices.iter().map(|d| d.status()).collect::<Vec<_>>(),
            "events": self.events.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect::<Vec<_>>(),
            "statistik": statistik,
            "ausfaelle": ausfaelle,
            "netzladung": self.charge.as_ref().map(|c| c.status()),
            "nur_lesen": self.cfg.nur_lesen,
            "admin": self.admin_status(),
            "nutzungsstatistik": self.statistik.status(),
            "neue_version": json!({"verfuegbar": self.neue_version.verfuegbar(), "an": self.neue_version.einstellung(), "version": self.neue_version.gefunden()}),
            "moduldaten": self.moduldaten.status(),
        });
        if let Some(e) = &self.erweiterung {
            e.status(self, &mut v);
        }
        v
    }

    pub fn health(&self) -> bool {
        self.devices.iter().all(|d| d.is_connected())
    }

    pub fn export(&self, kind: &str, date: &str) -> Result<String, String> {
        if !(kind == "stunden" || kind == "ausfaelle") || !(date.len() == 10 && date.as_bytes()[4] == b'-') {
            return Err("art stunden|ausfaelle, tag JJJJ-MM-TT".into());
        }
        Ok(self.stats.lock().unwrap_or_else(|e| e.into_inner()).csv_text(kind, date))
    }

    pub fn apply_settings(&self, req: &Value) -> Reply {
        let admin_neu = match req.get("admin_nets") {
            None => None,
            Some(_) if self.admin.read().unwrap_or_else(|e| e.into_inner()).1 == "umgebung" => {
                return err(400, format!("Admin-Netze sind durch {} festgelegt", netz::ENV));
            }
            Some(v) => match netz::aus_wert(v) {
                Ok(n) => Some(n),
                Err(e) => return err(400, e),
            },
        };
        let statistik_neu = match req.get("statistik") {
            None => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(v @ (Value::String(_) | Value::Number(_))) => Some(truthy(Some(v)) && !statistik::env_aus(Some(&text(Some(v))))),
            Some(_) => return err(400, "statistik: true|false"),
        };
        let pruefung_neu = match req.get("updatepruefung") {
            None => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => return err(400, "updatepruefung: true|false"),
        };
        if let Some(list) = req.get("systeme") {
            let clean = match Systems::validate(list) {
                Ok(c) => c,
                Err(e) => return err(400, e),
            };
            if let Err(e) = edition::check_systems(clean.len(), self.max_systeme()) {
                return err(400, e);
            }
            let gone: Vec<String> = {
                let mut s = self.systems.write().unwrap_or_else(|e| e.into_inner());
                let old = s.names();
                s.set(clean);
                let new = s.names();
                old.into_iter().filter(|n| !new.contains(n)).collect()
            };
            for d in &self.devices {
                d.rename_clients(&self.sys());
                let mut st = d.st();
                for n in &gone {
                    st.modes.remove(n);
                    st.fallback.remove(n);
                }
                if gone.contains(&st.priority) {
                    st.priority = "keiner".into();
                }
            }
            self.control.save(&self.devices);
        }
        if let Some(Value::Object(g)) = req.get("geraete") {
            for (name, s) in g {
                let Some(d) = self.device(name) else { return err(400, format!("unbekanntes Gerät {name}")) };
                if persist::apply_device(d, s).is_err() {
                    return err(400, format!("ungültiger Wert bei {name}"));
                }
                if let Some(c) = &self.charge
                    && Arc::ptr_eq(&c.master, d)
                    && c.is_active()
                    && !d.st().writable
                {
                    d.st().writable = true;
                    return err(400, format!("{name}: erst die Netzladung beenden"));
                }
            }
        }
        if let Some(n) = admin_neu {
            self.event(&format!("Admin-Netze → {}", n.join(", ")));
            *self.admin.write().unwrap_or_else(|e| e.into_inner()) = (n.clone(), "einstellung");
            *self.admin_gespeichert.write().unwrap_or_else(|e| e.into_inner()) = Some(n);
        }
        if let Some(an) = statistik_neu
            && self.statistik.setzen(an)
        {
            self.event(&format!("Nutzungsstatistik {}", if an { "eingeschaltet" } else { "ausgeschaltet" }));
            // withdraw at once, not only at the next periodic step
            if !an
                && self.statistik.aktiv()
                && let Ok(h) = tokio::runtime::Handle::try_current()
            {
                let s = self.statistik.clone();
                h.spawn_blocking(move || s.schritt(false));
            }
        }
        if let Some(an) = pruefung_neu
            && self.neue_version.setzen(an)
        {
            self.event(&format!("Suche nach neuen Versionen {}", if an { "eingeschaltet" } else { "ausgeschaltet" }));
            if an
                && self.neue_version.verfuegbar()
                && let Ok(h) = tokio::runtime::Handle::try_current()
            {
                let n = self.neue_version.clone();
                h.spawn_blocking(move || n.schritt());
            }
        }
        self.save_settings();
        let mut parts = vec![format!("{} Systeme", self.sys().items.len())];
        parts.extend(self.devices.iter().map(|d| format!("{} {}", d.name, if d.st().writable { "beschreibbar" } else { "nur lesen" })));
        self.event(&format!("Einstellungen gespeichert: {}", parts.join(", ")));
        (200, json!({"ok": true}))
    }

    /// Module list: load from the source, back to the previous list, automatic update, notice seen.
    fn moduldaten_aktion(&self, req: &Value) -> Reply {
        let md = &self.moduldaten;
        let r = match req["aktion"].as_str() {
            Some("laden") => {
                let ev = self.events.clone();
                md.laden(false, move |t| push_event(&ev, t))
            }
            Some("vorher") => md.vorher().inspect(|_| self.event("Moduldaten: zurück auf den vorigen Stand")),
            Some("auto") => {
                md.set_auto(truthy(req.get("an")));
                Ok(())
            }
            Some("loeschen") => md.loeschen().inspect(|_| self.event("Moduldaten: Liste gelöscht, automatische Aktualisierung aus")),
            Some("gesehen") => {
                md.gesehen();
                Ok(())
            }
            _ => Err("Unbekannte Aktion.".into()),
        };
        match r {
            Ok(()) => (200, md.status()),
            Err(e) => err(400, e),
        }
    }

    /// Control actions (POST). Paths as in version 1.x; the add-on comes first.
    pub async fn action(&self, path: &str, req: &Value) -> Reply {
        if let Some(r) = self.erweiterung.as_ref().and_then(|e| e.aktion(self, path, req)) {
            return r;
        }
        match path {
            "/schalter" => {
                let st = text(req.get("stellung"));
                let bis = num(req.get("bis"));
                if !["ein", "aus", "pause"].contains(&st.as_str()) || (st == "pause" && !truthy(req.get("bis"))) {
                    return err(400, "stellung ein|aus|pause (pause braucht bis = Unix-Zeit)");
                }
                let bis = if st == "pause" { bis } else { None };
                let changed = {
                    let sw = self.switch();
                    sw.stellung != st || sw.bis != bis
                };
                if changed {
                    self.event(&format!("Schreib-Schalter → {st}"));
                }
                let mut sw = self.switch();
                sw.set(&st, bis, &self.devices);
                return (200, sw.state());
            }
            "/api/einstellungen" => return self.apply_settings(req),
            "/api/moduldaten" => return self.moduldaten_aktion(req),
            "/api/netzladung" => {
                let Some(c) = &self.charge else { return err(400, "Netzladung nicht eingerichtet") };
                let res = match text(req.get("aktion")).as_str() {
                    "start" => c.start(num(req.get("kw")), false, Origin::Page).await,
                    "voll" => c.start(num(req.get("kw")), true, Origin::Page).await,
                    "stop" => c.stop("von Hand beendet").await,
                    _ => return err(400, "aktion start|voll|stop"),
                };
                return match res {
                    Ok(()) => (200, c.status()),
                    Err(e) => err(400, e),
                };
            }
            "/api/statistik" => {
                let f = self.stats.lock().unwrap_or_else(|e| e.into_inner()).flush(None);
                return (200, json!({"datei": f.map(|p| p.to_string_lossy().to_string())}));
            }
            p if !GERAET_PFADE.contains(&p) => return err(404, "not found"),
            _ => {}
        }
        let Some(d) = self.device(&text(req.get("geraet"))).cloned() else { return err(400, "unbekanntes Gerät") };
        match path {
            "/api/prioritaet" => {
                let p = text(req.get("prioritaet"));
                if !(p == "keiner" || self.sys().names().contains(&p)) {
                    return err(400, "Schreibrecht: keiner oder genau ein System");
                }
                {
                    let mut st = d.st();
                    st.priority = p.clone();
                    st.priority_migrated = false;
                }
                self.control.save(&self.devices);
                self.event(&format!("{}: Schreibrecht → {p}", d.name));
                (200, json!({"priority": p}))
            }
            "/api/modus" => {
                let (system, m) = (text(req.get("system")), text(req.get("modus")));
                if !MODES.contains(&m.as_str()) || system.is_empty() {
                    return err(400, "modus normal|getrennt|demo");
                }
                if m == "normal" {
                    d.st().modes.remove(&system);
                } else {
                    d.st().modes.insert(system.clone(), m.clone());
                }
                let n = if m == "getrennt" || m == "demo" { d.cut(&system) } else { 0 };
                self.control.save(&self.devices);
                let extra = if n > 0 { format!(" ({n} Verbindung(en) getrennt)") } else { String::new() };
                self.event(&format!("{}: {system} → {m}{extra}", d.name));
                (200, json!({"modus": m, "getrennt": n}))
            }
            "/api/hauptschalter" => {
                let Some(main) = d.main.clone() else { return err(400, "Gerät hat keinen Hauptschalter") };
                {
                    let st = d.st();
                    if st.locked {
                        return err(400, "Testinstanz: Schreiben ist abgeschaltet");
                    }
                    if !st.main_free {
                        return err(400, "Hauptschalter ist in den Einstellungen nicht freigegeben");
                    }
                    if !st.writes_enabled {
                        return err(400, "Schreib-Schalter steht auf Aus/Pause");
                    }
                    if !st.enabled {
                        return err(400, "Gerät nicht verbunden");
                    }
                }
                if !d.is_connected() {
                    return err(400, "Gerät nicht verbunden");
                }
                let on = truthy(req.get("ein"));
                let label = if on { "Ein".to_string() } else { main.aus_label.clone() };
                if let Err(e) = d.set_main(on).await {
                    self.event(&format!("{}: Hauptschalter {label} fehlgeschlagen ({e})", d.name));
                    return err(400, e.0);
                }
                let val = d.st().main_val;
                self.event(&format!("{}: Hauptschalter → {label} (Rückmeldung {})", d.name, val.map_or("None".into(), |v| v.to_string())));
                (200, json!({"stand": d.main_state(), "wert": val}))
            }
            "/api/ausfall" => {
                let (system, art) = (text(req.get("system")), text(req.get("art")));
                if !["durchreichen", "letzter", "wiederholen"].contains(&art.as_str()) || system.is_empty() {
                    return err(400, "art durchreichen|letzter|wiederholen");
                }
                let mut fb = json!({"art": art});
                let mut extra = String::new();
                if art == "letzter" {
                    let v = num(req.get("max_alter")).unwrap_or(30.0).trunc().clamp(1.0, 600.0) as i64;
                    fb["max_alter"] = json!(v);
                    extra = format!(" (bis {v} s)");
                }
                if art == "wiederholen" {
                    let v = num(req.get("versuche")).unwrap_or(2.0).trunc().clamp(1.0, 5.0) as i64;
                    fb["versuche"] = json!(v);
                    extra = format!(" ({v}×)");
                }
                d.st().fallback.insert(system.clone(), fb.clone());
                self.control.save(&self.devices);
                self.event(&format!("{}: {system} bei Ausfall → {art}{extra}", d.name));
                (200, fb)
            }
            "/api/aktiv" => {
                let on = truthy(req.get("aktiv"));
                d.set_enabled(on);
                self.control.save(&self.devices);
                self.event(&format!("{}: Geräteverbindung {}", d.name, if on { "aktiviert" } else { "deaktiviert" }));
                (200, json!({"aktiv": on}))
            }
            "/api/neuverbinden" => {
                d.reconnect();
                self.event(&format!("{}: Geräteverbindung neu aufbauen", d.name));
                (200, json!({"ok": true}))
            }
            "/api/cache" => {
                d.st().cache.clear();
                self.event(&format!("{}: Cache geleert", d.name));
                (200, json!({"ok": true}))
            }
            "/api/lesen" => {
                let (Some(unit), Some(addr)) = (num(req.get("unit")), num(req.get("adresse"))) else {
                    return err(400, "unit, adresse, anzahl, fc");
                };
                let fc = num(req.get("fc")).unwrap_or(3.0);
                let n = num(req.get("anzahl")).unwrap_or(1.0);
                if !(fc == 3.0 || fc == 4.0) || !(1.0..=16.0).contains(&n) || !(0.0..=65535.0).contains(&addr) || !(0.0..=255.0).contains(&unit) {
                    return err(400, "nur FC3/FC4, 1-16 Register");
                }
                let (unit, addr, n) = (unit as u8, addr as u16, n as u16);
                let resp = d.handle(unit, &read_pdu(fc as u8, addr, n), "Steuerseite", "-").await;
                if resp[0] & 0x80 != 0 {
                    return (200, json!({"fehler": format!("Modbus-Exception 0x{:02X}", resp.get(1).copied().unwrap_or(0))}));
                }
                let werte: Vec<Value> = (0..n as usize)
                    .filter(|i| resp.len() >= 4 + 2 * i)
                    .map(|i| {
                        let v = u16_at(&resp, 2 + 2 * i);
                        json!({"adresse": addr as usize + i, "u16": v, "s16": v as i16})
                    })
                    .collect();
                (200, json!({"werte": werte}))
            }
            _ => err(404, "not found"),
        }
    }
}

/// Devices named as storage (grid charge section and add-on).
fn speicher_namen(cfg: &Config, e: Option<&dyn Erweiterung>) -> Vec<String> {
    let mut v: Vec<String> = cfg.netzladung.iter().flat_map(|n| n.speicher.iter().cloned()).collect();
    v.extend(e.map(|e| e.speicher()).unwrap_or_default());
    v
}
