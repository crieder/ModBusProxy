//! Tests against a simulated Modbus-TCP device (no real hardware).
//! Ported 1:1 from the Python test suite of version 1.5.0 (without the Pro parts).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use mbp_core::config::{Config, Defaults, DeviceCfg};
use mbp_core::demo::{Demo, DemoSpec};
use mbp_core::device::Device;
use mbp_core::App;
use mbp_core::frame::*;
use mbp_core::rules::{WriteRule, write_allowed};
use mbp_core::stats::Stats;
use mbp_core::systems::{SystemItem, Systems};
use serde_json::json;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

/// Minimal Modbus-TCP slave: holding registers, counts requests and parallel requests.
#[derive(Default)]
struct Fake {
    regs: Mutex<HashMap<u16, u16>>,
    requests: AtomicUsize,
    active: AtomicUsize,
    max_parallel: AtomicUsize,
    clients: AtomicUsize,
    writes: Mutex<Vec<(u16, Vec<u16>)>>,
    kill: Notify,
}

impl Fake {
    fn reg(&self, a: u16) -> u16 {
        *self.regs.lock().unwrap().get(&a).unwrap_or(&0)
    }
    fn set(&self, a: u16, v: u16) {
        self.regs.lock().unwrap().insert(a, v);
    }
}

async fn fake_on(listener: TcpListener, f: Arc<Fake>) {
    loop {
        let Ok((s, _)) = listener.accept().await else { return };
        let f = f.clone();
        tokio::spawn(async move {
            f.clients.fetch_add(1, Ordering::SeqCst);
            let (mut r, mut w) = s.into_split();
            loop {
                let frame = tokio::select! { fr = read_frame(&mut r) => fr, _ = f.kill.notified() => break };
                let Ok((tid, unit, pdu)) = frame else { break };
                f.requests.fetch_add(1, Ordering::SeqCst);
                let a = f.active.fetch_add(1, Ordering::SeqCst) + 1;
                f.max_parallel.fetch_max(a, Ordering::SeqCst);
                sleep(Duration::from_millis(20)).await;
                f.active.fetch_sub(1, Ordering::SeqCst);
                let fc = pdu[0];
                let resp = match fc {
                    3 | 4 => {
                        let (addr, qty) = (u16_at(&pdu, 1), u16_at(&pdu, 3));
                        let mut r = vec![fc, (2 * qty) as u8];
                        for i in 0..qty {
                            r.extend_from_slice(&f.reg(addr + i).to_be_bytes());
                        }
                        r
                    }
                    6 => {
                        f.set(u16_at(&pdu, 1), u16_at(&pdu, 3));
                        pdu.clone()
                    }
                    16 => {
                        let (addr, qty) = (u16_at(&pdu, 1), u16_at(&pdu, 3));
                        let vals: Vec<u16> = (0..qty).map(|i| u16_at(&pdu, 6 + 2 * i as usize)).collect();
                        for (i, v) in vals.iter().enumerate() {
                            f.set(addr + i as u16, *v);
                        }
                        f.writes.lock().unwrap().push((addr, vals));
                        pdu[..5].to_vec()
                    }
                    _ => vec![fc | 0x80, 1],
                };
                if w.write_all(&build_frame(tid, unit, &resp)).await.is_err() {
                    break;
                }
            }
            f.clients.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

async fn start_fake(f: Arc<Fake>) -> (u16, tokio::task::JoinHandle<()>) {
    for i in 0..200 {
        f.set(i, i);
    }
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    (port, tokio::spawn(fake_on(l, f)))
}

fn dev_cfg(port: u16, extra: serde_json::Value) -> DeviceCfg {
    let mut v = json!({"name": "A", "host": "127.0.0.1", "port": port, "listen": 0});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

fn defaults(ttl: f64) -> Defaults {
    Defaults { cache_ttl: ttl, timeout: 1.0, min_gap: 0.0, backoff_max: 30.0 }
}

struct Rig {
    fake: Arc<Fake>,
    fake_task: tokio::task::JoinHandle<()>,
    dev: Arc<Device>,
    port: u16,
}

async fn rig() -> Rig {
    let fake = Arc::new(Fake::default());
    let (fport, fake_task) = start_fake(fake.clone()).await;
    let cfg = dev_cfg(fport, json!({"write_priority": "Loxone", "write_allow": [{"unit": 100, "fc": [6], "address": 41, "count": 1, "min": 0, "max": 100}]}));
    let dev = Device::new(&cfg, &defaults(0.5));
    tokio::spawn(dev.clone().run());
    assert!(dev.wait_connected(Duration::from_secs(3)).await);
    let systems = Arc::new(RwLock::new(Systems::new(vec![SystemItem { name: "Loxone".into(), ips: vec!["127.0.0.1".into()] }])));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(dev.clone().serve(l, systems));
    Rig { fake, fake_task, dev, port }
}

async fn client_request(port: u16, unit: u8, pdu: &[u8], tid: u16) -> (u16, u8, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(&build_frame(tid, unit, pdu)).await.unwrap();
    timeout(Duration::from_secs(5), read_frame(&mut s)).await.unwrap().unwrap()
}

fn w6(addr: u16, v: u16) -> Vec<u8> {
    let mut p = vec![6];
    p.extend_from_slice(&addr.to_be_bytes());
    p.extend_from_slice(&v.to_be_bytes());
    p
}

fn regs(fc: u8, vals: &[u16]) -> Vec<u8> {
    let mut r = vec![fc, (2 * vals.len()) as u8];
    for v in vals {
        r.extend_from_slice(&v.to_be_bytes());
    }
    r
}

#[tokio::test]
async fn read_passthrough() {
    let r = rig().await;
    let (tid, unit, resp) = client_request(r.port, 64, &read_pdu(3, 10, 3), 77).await;
    assert_eq!((tid, unit), (77, 64));
    assert_eq!(resp, regs(3, &[10, 11, 12]));
}

#[tokio::test]
async fn cache_and_coalescing() {
    let r = rig().await;
    let res = futures::future::join_all((0..20).map(|i| async move { client_request(r.port, 64, &read_pdu(3, 0, 10), i).await })).await;
    assert!(res.iter().all(|x| x.2 == res[0].2));
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 1);
    assert_eq!(r.fake.clients.load(Ordering::SeqCst), 1);
    sleep(Duration::from_millis(600)).await;
    client_request(r.port, 64, &read_pdu(3, 0, 10), 1).await;
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn serialised() {
    let r = rig().await;
    futures::future::join_all((0..15).map(|i| async move { client_request(r.port, 64, &read_pdu(3, i, 1), 1).await })).await;
    assert_eq!(r.fake.max_parallel.load(Ordering::SeqCst), 1);
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 15);
}

#[tokio::test]
async fn write_allow_list() {
    let r = rig().await;
    let (_, _, resp) = client_request(r.port, 100, &w6(41, 50), 1).await;
    assert_eq!(resp, w6(41, 50));
    assert_eq!(r.fake.reg(41), 50);
    for (unit, addr, val) in [(100, 42, 1), (64, 41, 1), (100, 41, 101)] {
        let (_, _, resp) = client_request(r.port, unit, &w6(addr, val), 1).await;
        assert_eq!(resp, vec![0x86, EX_ILLEGAL_ADDRESS]);
    }
    assert_eq!(r.fake.reg(42), 42);
    assert_eq!(r.dev.st().stats.writes_ok, 1);
    assert_eq!(r.dev.st().stats.writes_rejected, 3);
}

#[test]
fn signed_ranges_and_multi_write() {
    let rule = |v: serde_json::Value| -> WriteRule { serde_json::from_value(v).unwrap() };
    let rules = vec![
        rule(json!({"unit": 100, "fc": [16], "address": 40049, "min": -5870, "max": 0, "signed": true})),
        rule(json!({"unit": 100, "fc": [16], "address": 40050, "min": 1, "max": 300})),
        rule(json!({"unit": 100, "fc": [16], "address": 40051, "min": 0, "max": 1})),
    ];
    let neg = |v: i32| (v & 0xFFFF) as u16;
    let ok = |u, fc, a, v: &[u16]| write_allowed(&rules, u, fc, a, v);
    assert!(ok(100, 16, 40049, &[neg(-5870)]));
    assert!(ok(100, 16, 40049, &[0]));
    assert!(!ok(100, 16, 40049, &[1])); // positiv = Entladen
    assert!(!ok(100, 16, 40049, &[neg(-5871)]));
    assert!(ok(100, 16, 40049, &[neg(-100), 120, 1]));
    assert!(!ok(100, 16, 40049, &[neg(-100), 120, 2]));
    assert!(!ok(100, 6, 40049, &[0])); // nur FC16
    assert!(!ok(64, 16, 40049, &[0]));
    assert!(!ok(100, 16, 40052, &[0]));
    assert!(!ok(100, 16, 40048, &[0, 0]));
}

#[tokio::test]
async fn priority() {
    let r = rig().await;
    r.dev.st().priority = "Home Assistant".into();
    let (_, _, resp) = client_request(r.port, 100, &w6(41, 5), 1).await;
    assert_eq!(resp, vec![0x86, EX_ILLEGAL_ADDRESS]);
    let last = r.dev.st().last_writes.back().unwrap()["result"].as_str().unwrap().to_string();
    assert!(last.contains("Priorität hat Home Assistant"), "{last}");
    r.dev.st().priority = "Loxone".into();
    let (_, _, resp) = client_request(r.port, 100, &w6(41, 5), 1).await;
    assert_eq!(resp, w6(41, 5));
    r.dev.st().priority = "keiner".into();
    let (_, _, resp) = client_request(r.port, 100, &w6(41, 6), 1).await;
    assert_eq!(resp[0], 0x86);
    assert_eq!(r.fake.reg(41), 5);
}

#[tokio::test]
async fn demo_mode() {
    let r = rig().await;
    let spec: HashMap<String, DemoSpec> =
        serde_json::from_value(json!({"64:46": {"value": 55}, "100:40029": {"min": -3000, "max": 3000, "period": 60}})).unwrap();
    *r.dev.demo.lock().unwrap() = Demo::new(&spec);
    r.dev.st().modes.insert("Loxone".into(), "demo".into());
    let (_, _, resp) = client_request(r.port, 64, &read_pdu(3, 46, 1), 1).await;
    assert_eq!(resp, regs(3, &[55]));
    let (_, _, resp) = client_request(r.port, 100, &read_pdu(3, 40029, 1), 1).await;
    let v = u16_at(&resp, 2) as i16;
    assert!((-3000..=3000).contains(&v));
    let mut p = vec![16];
    p.extend_from_slice(&40049u16.to_be_bytes());
    p.extend_from_slice(&1u16.to_be_bytes());
    p.push(2);
    p.extend_from_slice(&0xE912u16.to_be_bytes());
    let (_, _, resp) = client_request(r.port, 100, &p, 1).await;
    assert_eq!(resp, p[..5].to_vec());
    let (_, _, resp) = client_request(r.port, 100, &read_pdu(3, 40049, 1), 1).await;
    assert_eq!(resp[2..4], 0xE912u16.to_be_bytes());
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 0);
}

async fn read_eof(s: &mut TcpStream) -> bool {
    use tokio::io::AsyncReadExt;
    let mut b = [0u8; 16];
    matches!(timeout(Duration::from_secs(2), s.read(&mut b)).await, Ok(Ok(0)) | Ok(Err(_)))
}

#[tokio::test]
async fn cut_off() {
    let r = rig().await;
    let mut s = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    sleep(Duration::from_millis(50)).await;
    assert_eq!(r.dev.client_count(), 1);
    r.dev.st().modes.insert("Loxone".into(), "getrennt".into());
    assert_eq!(r.dev.cut("Loxone"), 1);
    assert!(read_eof(&mut s).await);
    let mut s2 = TcpStream::connect(("127.0.0.1", r.port)).await.unwrap();
    assert!(read_eof(&mut s2).await);
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn retry_after_reset() {
    let r = rig().await;
    client_request(r.port, 64, &read_pdu(3, 3, 1), 1).await;
    r.fake.kill.notify_waiters(); // fake closes its side
    sleep(Duration::from_millis(50)).await;
    // the proxy sees the reset on the next request, reconnects and sends it again
    let (_, _, resp) = client_request(r.port, 64, &read_pdu(3, 4, 1), 1).await;
    assert_eq!(resp, regs(3, &[4]));
    assert_eq!(r.dev.st().stats.retries_ok, 1);
}

#[tokio::test]
async fn latency_recorded() {
    let r = rig().await;
    client_request(r.port, 64, &read_pdu(3, 1, 1), 1).await;
    client_request(r.port, 64, &read_pdu(3, 1, 1), 1).await;
    let lat = r.dev.st().latency.summary();
    for k in ["geraet", "gesamt_cache", "zusatz_proxy_ms"] {
        assert!(lat.get(k).is_some(), "{k} fehlt: {lat}");
    }
}

#[tokio::test]
async fn writes_switched_off() {
    let r = rig().await;
    r.dev.st().writes_enabled = false;
    let (_, _, resp) = client_request(r.port, 100, &w6(41, 5), 1).await;
    assert_eq!(resp, vec![0x86, EX_ILLEGAL_ADDRESS]);
    assert_eq!(r.fake.reg(41), 41);
}

#[tokio::test]
async fn unknown_fc_rejected() {
    let r = rig().await;
    let (_, _, resp) = client_request(r.port, 64, &[0x2B, 0x0E, 1, 0], 1).await;
    assert_eq!(resp, vec![0xAB, EX_ILLEGAL_FUNCTION]);
    assert_eq!(r.fake.requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn device_down_gives_gateway_error_and_reconnects() {
    let r = rig().await;
    let fport = r.dev.port;
    r.fake_task.abort();
    r.fake.kill.notify_waiters();
    r.dev.reconnect();
    sleep(Duration::from_millis(50)).await;
    let (_, _, resp) = timeout(Duration::from_secs(2), client_request(r.port, 64, &read_pdu(3, 0, 1), 1)).await.unwrap();
    assert_eq!(resp, vec![0x83, EX_GATEWAY_TARGET]);
    let l = TcpListener::bind(("127.0.0.1", fport)).await.unwrap();
    tokio::spawn(fake_on(l, r.fake.clone()));
    assert!(r.dev.wait_connected(Duration::from_secs(5)).await);
    let (_, _, resp) = client_request(r.port, 64, &read_pdu(3, 0, 1), 1).await;
    assert_eq!(resp[0], 3);
    assert!(r.dev.st().stats.connects >= 2);
}

// ---- features: statistics, fallback, main switch ----------------------------------

async fn feature_rig(tmp: &std::path::Path) -> (Arc<Fake>, Arc<Device>) {
    let fake = Arc::new(Fake::default());
    let (fport, _) = start_fake(fake.clone()).await;
    let dev = Device::new(&dev_cfg(fport, json!({"cache_ttl": 0.2})), &defaults(1.5));
    let _ = dev.sink.set(Arc::new(Mutex::new(Stats::new(tmp))));
    tokio::spawn(dev.clone().run());
    assert!(dev.wait_connected(Duration::from_secs(3)).await);
    (fake, dev)
}

fn tmpdir(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("mbp-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[tokio::test]
async fn stats_and_last_value_fallback() {
    let tmp = tmpdir("stats");
    let (_fake, dev) = feature_rig(&tmp).await;
    dev.st().fallback.insert("Loxone".into(), json!({"art": "letzter", "max_alter": 30}));
    let ok = dev.handle(100, &read_pdu(3, 40102, 1), "Loxone", "10.0.1.1:1").await;
    assert_eq!(ok[0], 3);
    dev.set_enabled(false); // device gone
    sleep(Duration::from_millis(300)).await; // cache expired
    dev.st().enabled = true; // requests go to a dead link now
    let again = dev.handle(100, &read_pdu(3, 40102, 1), "Loxone", "10.0.1.1:1").await;
    assert_eq!(again, ok);
    assert_eq!(dev.st().stats.fallback_values, 1);
    let other = dev.handle(100, &read_pdu(3, 40102, 1), "Messung", "10.0.0.101:1").await;
    assert_eq!(other, vec![0x83, EX_GATEWAY_TARGET]);
    let sink = dev.sink.get().unwrap().lock().unwrap();
    let summ = sink.day_summary();
    assert!(summ.as_array().unwrap().iter().any(|s| s["fehler"].as_u64().unwrap() >= 1), "{summ}");
    let today = jiff::Zoned::now().strftime("%Y-%m-%d").to_string();
    assert!(sink.csv_text("ausfaelle", &today).contains("nicht_verbunden"));
    assert!(sink.flush(None).unwrap().exists());
}

#[tokio::test]
async fn main_switch() {
    let tmp = tmpdir("main");
    let fake = Arc::new(Fake::default());
    let (fport, _) = start_fake(fake.clone()).await;
    let cfg = dev_cfg(fport, json!({"hauptschalter": {"unit": 64, "addr": 45, "fc": 6, "ein_wert": 2, "aus_wert": 1, "ein_lesen": [3, 2], "aus_lesen": [1]}}));
    let dev = Device::new(&cfg, &defaults(1.5));
    let _ = dev.sink.set(Arc::new(Mutex::new(Stats::new(&tmp))));
    tokio::spawn(dev.clone().run());
    assert!(dev.wait_connected(Duration::from_secs(3)).await);
    dev.set_main(false).await.unwrap();
    assert_eq!(fake.reg(45), 1);
    assert_eq!(dev.main_state(), Some(false));

    let cfg = dev_cfg(fport, json!({"hauptschalter": {"unit": 1, "addr": 61441, "fc": 16, "ein_wert": 100, "aus_wert": 0}}));
    let dev = Device::new(&cfg, &defaults(1.5));
    tokio::spawn(dev.clone().run());
    assert!(dev.wait_connected(Duration::from_secs(3)).await);
    dev.set_main(true).await.unwrap();
    assert_eq!(fake.reg(61441), 100);
    assert_eq!(dev.main_state(), Some(true));
}

// ---- settings, switch, edition -------------------------------------------------------

fn app_cfg(tmp: &std::path::Path, n_devices: usize) -> Config {
    let mut devices = vec![
        json!({"name": "A", "host": "127.0.0.1", "port": 1, "listen": 0, "write_allow": [{"unit": 1, "fc": [6], "address": 10, "min": 0, "max": 5}]}),
        json!({"name": "B", "host": "127.0.0.1", "port": 1, "listen": 0}),
    ];
    for i in 2..n_devices {
        devices.push(json!({"name": format!("D{i}"), "host": "127.0.0.1", "port": 1, "listen": 0}));
    }
    let v = json!({"data_dir": tmp, "stats_dir": tmp.join("st"), "systems": [{"name": "Loxone", "ips": ["10.0.1.1"]}], "devices": devices});
    let mut c = Config::from_json(&v.to_string()).unwrap();
    c.statistik.basis = None; // tests never reach the real endpoint
    c
}

#[tokio::test]
async fn admin_nets_and_usage_statistics_in_settings() {
    let tmp = tmpdir("admin");
    let cfg = app_cfg(&tmp, 2);
    assert_eq!(cfg.admin_nets, vec!["127.0.0.1".to_string()]); // built-in default
    let app = mbp_core::App::new(cfg.clone()).unwrap();
    assert!(app.admin_erlaubt("127.0.0.1") && !app.admin_erlaubt("192.168.1.5"));
    let st = app.status();
    assert_eq!(st["admin"], json!({"netze": ["127.0.0.1"], "quelle": "datei"}));
    assert_eq!(st["nutzungsstatistik"], json!({"an": true, "art": "docker"}));
    assert_eq!(app.apply_settings(&json!({"admin_nets": ["192.168.1.0/33"]})).0, 400);
    // no switch any more: "statistik" in a request changes nothing
    let (code, _) = app.apply_settings(&json!({"admin_nets": "127.0.0.1, 192.168.1.0/24", "statistik": false}));
    assert_eq!(code, 200);
    assert!(app.admin_erlaubt("192.168.1.5") && !app.admin_erlaubt("192.168.2.5"));
    assert_eq!(app.status()["nutzungsstatistik"]["an"], true);
    assert!(!std::fs::read_to_string(tmp.join("einstellungen.json")).unwrap().contains("\"statistik\""));
    // the former notice is gone, and so is its route
    assert_eq!(app.action("/api/statistik/hinweis", &json!({})).await.0, 404);
    let app2 = mbp_core::App::new(cfg).unwrap(); // persisted
    let st = app2.status();
    assert_eq!(st["admin"], json!({"netze": ["127.0.0.1", "192.168.1.0/24"], "quelle": "einstellung"}));
    assert_eq!(st["nutzungsstatistik"]["an"], true);
}

#[tokio::test]
async fn old_statistics_objection_survives_update() {
    // the former switch was off: stays an objection, no id, kept when settings are saved
    let tmp = tmpdir("altwiderspruch");
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(tmp.join("einstellungen.json"), r#"{"statistik": false}"#).unwrap();
    let cfg = app_cfg(&tmp, 2);
    let app = mbp_core::App::new(cfg.clone()).unwrap();
    assert_eq!(app.status()["nutzungsstatistik"], json!({"an": false, "art": "docker"}));
    assert_eq!(app.apply_settings(&json!({"admin_nets": "127.0.0.1", "statistik": true})).0, 200);
    assert!(std::fs::read_to_string(tmp.join("einstellungen.json")).unwrap().contains("\"statistik\": false"));
    let app2 = mbp_core::App::new(cfg).unwrap();
    assert_eq!(app2.status()["nutzungsstatistik"]["an"], false);
    assert!(!tmp.join("statistik-kennung").exists());
}

#[tokio::test]
async fn settings() {
    let tmp = tmpdir("settings");
    let cfg = app_cfg(&tmp, 2);
    let app = mbp_core::App::new(cfg.clone()).unwrap();
    let (a, b) = (app.device("A").unwrap().clone(), app.device("B").unwrap().clone());
    assert!(a.st().writable);
    assert!(!b.st().writable);
    a.st().priority = "Loxone".into();
    let (code, _) = app.apply_settings(&json!({"systeme": [{"name": "ioBroker", "ips": ["10.0.1.11"]}, {"name": "X", "ips": ["10.0.1.11"]}]}));
    assert_eq!(code, 400);
    let (code, _) = app.apply_settings(&json!({"systeme": [{"name": "ioBroker", "ips": ["10.0.1.11", ""]}],
                                               "geraete": {"A": {"writable": false, "cache_ttl": 2, "min_gap_ms": 150}}}));
    assert_eq!(code, 200);
    assert_eq!(a.st().priority, "keiner"); // Loxone is gone
    assert!(a.write_refusal(1, 6, 10, &[1], "ioBroker").unwrap().contains("nicht beschreibbar"));
    assert_eq!(app.systems.read().unwrap().name("10.0.1.11"), "ioBroker");
    let app2 = mbp_core::App::new(cfg).unwrap(); // persisted
    assert!(!app2.device("A").unwrap().st().writable);
    assert_eq!(app2.device("A").unwrap().st().gap, 0.15);
    assert_eq!(app2.systems.read().unwrap().names(), vec!["ioBroker".to_string()]);
}

#[tokio::test]
async fn pause_expires() {
    let tmp = tmpdir("switch");
    let cfg = app_cfg(&tmp, 2);
    let app = mbp_core::App::new(cfg.clone()).unwrap();
    let a = app.device("A").unwrap().clone();
    let (code, _) = app.action("/schalter", &json!({"stellung": "pause", "bis": mbp_core::util::unix_now() - 1.0})).await;
    assert_eq!(code, 200);
    assert!(!a.st().writes_enabled);
    let st = app.status();
    assert_eq!(st["schalter"]["stellung"], "ein");
    assert!(a.st().writes_enabled);
    app.action("/schalter", &json!({"stellung": "aus"})).await;
    let app2 = mbp_core::App::new(cfg).unwrap();
    assert!(!app2.device("A").unwrap().st().writes_enabled);
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("schalter.json")).unwrap()).unwrap();
    assert_eq!(saved["stellung"], "aus");
}

#[test]
fn device_limit() {
    let tmp = tmpdir("limit");
    assert!(std::panic::catch_unwind(|| app_cfg(&tmp, 5)).is_ok());
    let v = json!({"data_dir": tmp, "devices": (0..6).map(|i| json!({"name": format!("D{i}"), "host": "127.0.0.1", "listen": 0})).collect::<Vec<_>>()});
    let cfg = Config::from_json(&v.to_string()).unwrap();
    assert!(App::new(cfg).err().unwrap().contains("höchstens 3"));
    assert!(mbp_core::edition::can_add(4, Some(5)));
    assert!(!mbp_core::edition::can_add(5, Some(5)));
    assert!(mbp_core::edition::can_add(500, None));
}

#[test]
fn product_name_from_one_line() {
    let line = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../produkt.toml")).unwrap();
    assert!(line.contains(mbp_core::edition::NAME) && line.contains(mbp_core::edition::KUERZEL));
    assert_eq!(line.trim().lines().count(), 1);
}

#[tokio::test]
async fn app_start_connects_and_serves_status() {
    let tmp = tmpdir("start");
    let fake = Arc::new(Fake::default());
    let (fport, _) = start_fake(fake.clone()).await;
    let v = json!({"bind": "127.0.0.1", "data_dir": tmp, "devices": [{"name": "A", "host": "127.0.0.1", "port": fport, "listen": 0,
                   "keepalive": {"unit": 1, "address": 5, "s": 0}}]});
    let mut cfg = Config::from_json(&v.to_string()).unwrap();
    cfg.statistik.basis = None; // tests never reach the real endpoint
    let app = mbp_core::App::new(cfg).unwrap();
    timeout(Duration::from_secs(2), app.start()).await.expect("start blockiert").unwrap();
    assert!(app.device("A").unwrap().wait_connected(Duration::from_secs(3)).await);
    sleep(Duration::from_millis(1500)).await;
    let st = timeout(Duration::from_secs(1), async { app.status() }).await.expect("status blockiert");
    assert_eq!(st["devices"][0]["connected"], true);
    assert!(st["devices"][0]["keepalives"].as_u64().unwrap() >= 1);
}

// ---- grid charge by hand (charge.py of 1.5.0) -----------------------------------------

fn charge_for(r: &Rig, read_only: bool, hb_ms: u64, cal_s: f64) -> (Arc<mbp_core::charge::Charge>, Arc<Mutex<Vec<String>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let c = mbp_core::charge::Charge::timed(r.dev.clone(), vec![r.dev.clone()], read_only,
        Arc::new(move |t: &str| ev.lock().unwrap().push(t.to_string())), Duration::from_millis(hb_ms), cal_s);
    (c, events)
}

#[tokio::test]
async fn grid_charge_by_hand() {
    use mbp_core::charge::{Origin, raw_for};
    let r = rig().await;
    r.fake.set(40051, 0);
    r.fake.set(40102, 50);
    let (c, _ev) = charge_for(&r, false, 60_000, 600.0);
    assert!(c.start(Some(9.0), false, Origin::Page).await.unwrap_err().contains("zwischen"));
    c.start(Some(8.1), false, Origin::Page).await.unwrap();
    assert_eq!(r.fake.writes.lock().unwrap()[..3], [(40051, vec![1]), (40050, vec![120]), (40049, vec![(-5870i16) as u16])]);
    assert_eq!(c.status()["kontrolle"]["art"], "seite");
    // while active, other systems may not write the registers
    assert!(r.dev.write_refusal(100, 16, 40049, &[0], "Loxone").unwrap().contains("Netzladung"));
    assert!(c.start(Some(1.0), false, Origin::Page).await.unwrap_err().contains("läuft bereits"));
    c.stop("von Hand beendet").await.unwrap();
    assert_eq!(r.fake.writes.lock().unwrap()[3..], [(40049, vec![0]), (40051, vec![0]), (40050, vec![300])]);
    assert!(!c.is_active());
    assert!(r.dev.write_refusal(100, 16, 40049, &[0], "Loxone").is_none_or(|t| !t.contains("Netzladung")));
    r.fake.set(40051, 1); // someone else holds the charge
    assert!(c.start(Some(1.0), false, Origin::Page).await.unwrap_err().contains("anderes System"));
    assert_eq!(raw_for(0.5), -362);
    // Vollladung without power uses the maximum
    r.fake.set(40051, 0);
    c.start(None, true, Origin::Page).await.unwrap();
    assert_eq!(c.status()["vollladung"], true);
    c.stop("von Hand beendet").await.unwrap();
}

#[tokio::test]
async fn grid_charge_heartbeat_and_full_stop() {
    use mbp_core::charge::Origin;
    let r = rig().await;
    r.fake.set(40051, 0);
    r.fake.set(40102, 99);
    let (c, ev) = charge_for(&r, false, 150, 600.0);
    c.start(Some(2.0), false, Origin::Page).await.unwrap();
    sleep(Duration::from_millis(500)).await;
    assert!(c.status()["heartbeats"].as_u64().unwrap() >= 1);
    let raw = (-1449i16) as u16;
    assert!(r.fake.writes.lock().unwrap().iter().any(|(a, v)| *a == 40049 && (v[0] == raw || v[0] == raw.wrapping_add(1))));
    r.fake.set(40102, 100);
    sleep(Duration::from_millis(500)).await;
    assert!(!c.is_active());
    assert!(ev.lock().unwrap().iter().any(|t| t.contains("100 % an allen Speichern")));
}

#[tokio::test]
async fn grid_charge_stop_when_writes_off_and_foreign_stop() {
    use mbp_core::charge::Origin;
    let r = rig().await;
    r.fake.set(40051, 0);
    r.fake.set(40102, 50);
    let (c, ev) = charge_for(&r, false, 150, 600.0);
    c.start(Some(2.0), false, Origin::Page).await.unwrap();
    r.dev.st().writes_enabled = false;
    assert!(c.start(Some(2.0), false, Origin::Page).await.is_err());
    sleep(Duration::from_millis(400)).await;
    assert!(!c.is_active());
    assert!(ev.lock().unwrap().iter().any(|t| t.contains("gesperrt")));
    // a smart-home system started it by its own switch: stop works here as well
    r.dev.log_write("Loxone", 100, 16, 40051, &[1], "ok".into(), "127.0.0.1");
    assert_eq!(c.status()["kontrolle"], json!({"art": "system", "system": "Loxone"}));
    let n = r.fake.writes.lock().unwrap().len();
    c.stop("von Hand beendet").await.unwrap();
    assert_eq!(r.fake.writes.lock().unwrap()[n..], [(40049, vec![0]), (40051, vec![0]), (40050, vec![300])]);
    assert!(c.stop("von Hand beendet").await.unwrap_err().contains("läuft nicht"));
}

#[tokio::test]
async fn grid_charge_read_only_instance_writes_nothing() {
    use mbp_core::charge::Origin;
    let r = rig().await;
    r.fake.set(40051, 0);
    r.dev.st().locked = true;
    let (c, _) = charge_for(&r, true, 150, 600.0);
    assert!(c.start(Some(2.0), false, Origin::Page).await.unwrap_err().contains("Testinstanz"));
    r.dev.log_write("Loxone", 100, 16, 40051, &[1], "ok".into(), "127.0.0.1");
    assert!(c.stop("von Hand beendet").await.unwrap_err().contains("Testinstanz"));
    assert!(r.dev.write_refusal(100, 6, 41, &[5], "Loxone").unwrap().contains("Testinstanz"));
    assert!(r.dev.set_main(true).await.is_err());
    assert!(r.fake.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn calibration_watch() {
    let r = rig().await;
    let (c, ev) = charge_for(&r, false, 60_000, 0.0);
    r.fake.set(40029, (-1000i16) as u16);
    c.watch_calibration().await;
    let k = &c.status()["kalibrierung"]["A"];
    assert_eq!((k["richtung"].as_str(), k["laeuft"].as_bool()), (Some("lädt"), Some(false)));
    c.watch_calibration().await;
    assert_eq!(c.status()["kalibrierung"]["A"]["laeuft"], true);
    assert!(ev.lock().unwrap().last().unwrap().contains("Kalibrierung läuft"));
    r.fake.set(40029, 2500);
    sleep(Duration::from_millis(600)).await; // cache_ttl 0.5 s
    c.watch_calibration().await;
    assert_eq!(c.status()["kalibrierung"]["A"]["laeuft"], false);
    assert!(r.fake.writes.lock().unwrap().is_empty()); // read only
}

#[test]
fn write_priority_alle_becomes_keiner() {
    let dev = Device::new(&dev_cfg(1, json!({"write_priority": "alle"})), &defaults(0.5));
    assert_eq!(dev.st().priority, "keiner");
    assert!(dev.st().priority_migrated);
    let dev = Device::new(&dev_cfg(1, json!({})), &defaults(0.5));
    assert_eq!(dev.st().priority, "keiner");
    assert!(!dev.st().priority_migrated);
}

#[test]
fn freie_grenze_zaehlt_speicher_als_eins() {
    use mbp_core::edition::{FREI_GERAETE, FREI_SYSTEME, check_count, check_systems, einheiten};
    let speicher = vec!["Akku".to_string()];
    let n = einheiten(["SolarEdge", "SAX-A", "SAX-B", "SAX-C", "Smartmeter"], &[]);
    assert_eq!(n, 3);
    assert!(check_count(n, Some(FREI_GERAETE)).is_ok());
    assert_eq!(einheiten(["WR", "Akku", "Zaehler", "Zweiter WR"], &speicher), 4);
    assert!(check_count(4, Some(FREI_GERAETE)).is_err());
    assert!(check_systems(3, Some(FREI_SYSTEME)).is_ok());
    assert!(check_systems(4, Some(FREI_SYSTEME)).is_err());
    assert!(check_systems(40, None).is_ok());
}

#[test]
fn verbund_nur_ab_zwei_speichern() {
    use mbp_core::edition::{FREI_GERAETE, can_add, einheiten, verbund};
    let akku = vec!["Akku".to_string()];
    // Speicherverbund zählt als 1, die Klammer in der Anzeige erscheint nur mit Verbund
    assert_eq!(einheiten(["SolarEdge", "SAX-A", "SAX-B"], &[]), 2);
    assert!(verbund(["SolarEdge", "SAX-A", "SAX-B"], &[]));
    assert!(verbund(["WR", "Akku", "SAX-A"], &akku));
    assert_eq!(einheiten(["SolarEdge", "SAX-A"], &[]), 2);
    assert!(!verbund(["SolarEdge", "SAX-A"], &[]));
    assert!(!verbund(["WR", "Akku"], &akku));
    assert!(!verbund(["WR", "Zaehler"], &[]));
    assert!(!verbund([], &[]));
    // Bei 3/3 ist „Gerät hinzufügen“ in der freien Ausgabe gesperrt, ohne Obergrenze nie
    assert!(can_add(2, Some(FREI_GERAETE)));
    assert!(!can_add(einheiten(["SolarEdge", "SAX-A", "SAX-B", "SAX-C", "Smartmeter"], &[]), Some(FREI_GERAETE)));
    assert!(can_add(40, None));
}
