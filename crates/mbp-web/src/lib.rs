//! Minimal HTTP/1.1 server for status, export and control actions.
//! Same paths as version 1.x; `/api/v1/...` is accepted as alias of `/api/...`.
//! POST is only allowed from the admin networks and not from pages of other sites.

use std::sync::Arc;
use std::time::Duration;

use mbp_core::App;
use mbp_core::erweiterung::Anfrage;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const MAX_BODY: usize = 65536;
/// Module list import (xlsx/xls/csv, raw body); may take a while over WLAN.
const MD_DATEI: &str = "/api/moduldaten/datei";
const MD_MAX: usize = 64 << 20;

/// Request headers that decide whether a POST is accepted before its body is read.
#[derive(Default)]
pub struct Kopf {
    pub host: Option<String>,
    pub origin: Option<String>,
    pub fetch_site: Option<String>,
}

impl Kopf {
    fn setzen(&mut self, k: &str, v: &str) {
        let v = Some(v.trim().to_string());
        match k.to_ascii_lowercase().as_str() {
            "host" => self.host = v,
            "origin" => self.origin = v,
            "sec-fetch-site" => self.fetch_site = v,
            _ => {}
        }
    }

    /// A browser sent the request from a page of another site (cross-site request forgery) or under a
    /// foreign host name pointed at MBP (DNS rebinding). Loxone, ioBroker and scripts send neither
    /// Origin nor Sec-Fetch-Site and stay allowed under any name.
    ///
    /// Why a browser request is refused: `Some(None)` foreign web page, `Some(Some(name))` the page
    /// was opened under a name that is neither local nor listed in `allowed_hosts`.
    fn ablehnung(&self, erlaubt: &[String]) -> Option<Option<String>> {
        if self.origin.is_none() && self.fetch_site.is_none() {
            return None;
        }
        let gelistet = |n: &str| erlaubt.iter().any(|a| a.eq_ignore_ascii_case(n));
        let Some(host) = self.host.as_deref() else { return Some(None) };
        let name = host_name(host);
        if !(lokaler_name(name) || gelistet(name)) {
            return Some(Some(name.to_string()));
        }
        let fremd = if let Some(s) = &self.fetch_site {
            !(s.eq_ignore_ascii_case("same-origin") || s.eq_ignore_ascii_case("none"))
        } else {
            self.origin_fremd(host, &gelistet)
        };
        fremd.then_some(None)
    }

    fn origin_fremd(&self, host: &str, gelistet: &dyn Fn(&str) -> bool) -> bool {
        // older browser: the Origin must be MBP itself or a listed name (a reverse proxy may replace the Host)
        let o = self.origin.as_deref().unwrap_or_default();
        let eigen = o.strip_prefix("http://").or_else(|| o.strip_prefix("https://")).map(|h| h.trim_end_matches('/'));
        !eigen.is_some_and(|h| h.eq_ignore_ascii_case(host) || gelistet(host_name(h)))
    }
}

/// `host[:port]` without the port and the brackets of an IPv6 address.
fn host_name(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((n, port)) if port.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => host,
    }
    .trim_matches(['[', ']'])
}

/// Names nobody can register on the internet, so no foreign web page can point one of them at MBP.
fn lokaler_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    // fritz.box belongs to the router maker (WIPO D2024-0706): names below it are local, the domain itself is not
    name.parse::<std::net::IpAddr>().is_ok()
        || !name.contains('.')
        || [".local", ".lan", ".internal", ".home.arpa", ".fritz.box"].iter().any(|e| name.ends_with(e))
}

/// Decides a POST from its headers alone: others than the admin networks and foreign web pages get 403
/// before the body is read, so nobody else can send 64 MB or hold the connection for 120 s.
pub fn vorpruefung(app: &App, method: &str, peer: &str, kopf: &Kopf) -> Option<Response> {
    if method != "POST" {
        return None;
    }
    if !app.admin_erlaubt(peer) {
        return Some(Response::json(403, &json!({"error": "Bedienung nur aus dem LAN"})));
    }
    let text = match kopf.ablehnung(&app.cfg.allowed_hosts)? {
        None => "Anfrage einer fremden Webseite abgelehnt".to_string(),
        Some(name) => format!(
            "Der Name {} ist hier nicht eingetragen. Öffne ModBusProxy über die IP-Adresse oder trage den Namen in allowed_hosts ein.",
            bereinigt(&name)
        ),
    };
    Some(Response::json(403, &json!({ "error": text })))
}

/// A host name for display: only the characters of names and addresses, at most 64 of them.
fn bereinigt(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_')).take(64).collect()
}

/// Largest body and time to receive it (module list import and add-on uploads are large and slow).
fn body_limit(app: &App, target: &str) -> (usize, u64) {
    let path = target.split('?').next().unwrap_or("");
    if path == MD_DATEI || path == "/api/v1/moduldaten/datei" {
        return (MD_MAX, 120);
    }
    app.erweiterung().and_then(|e| e.grenze(path)).unwrap_or((MAX_BODY, 5))
}

pub struct Response {
    pub code: u16,
    pub ctype: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    pub(crate) fn json(code: u16, v: &Value) -> Response {
        Response { code, ctype: "application/json", body: serde_json::to_vec_pretty(v).unwrap_or_default() }
    }
    pub(crate) fn text(code: u16, ctype: &'static str, s: String) -> Response {
        Response { code, ctype, body: s.into_bytes() }
    }
}

use mbp_core::util::{pct_decode, query};

fn form_to_json(body: &str) -> Value {
    let mut m = serde_json::Map::new();
    for kv in body.split('&') {
        if let Some((k, v)) = kv.split_once('=') {
            m.entry(pct_decode(k)).or_insert(Value::String(pct_decode(v)));
        }
    }
    Value::Object(m)
}

mod ui {
    use mbp_core::{App, edition};

    const CSS: &str = concat!(include_str!("../ui/base.css"), include_str!("../ui/layout.css"), include_str!("../ui/moduldaten.css"));
    const HTML: &str = include_str!("../ui/index.html");

    /// Style sheet with that of the add-on, if any.
    pub fn css(app: &App) -> String {
        let mut s = String::from(CSS);
        s.push_str(app.erweiterung().map_or("", |e| e.stil()));
        s
    }

    /// app.js and the script of the add-on in one closure, so both share their helpers.
    pub fn js(app: &App) -> String {
        let mut s = String::from("\"use strict\";\n(function () {\n");
        // rechtliche Hinweise (NOTICE) für den Knopf „Hinweise“ unter Info
        s.push_str(&format!("const NOTICE_TXT = {};\n", serde_json::to_string(include_str!("../../../NOTICE")).unwrap_or_default()));
        s.push_str(include_str!("../ui/app.js"));
        s.push_str(include_str!("../ui/moduldaten.js"));
        s.push_str(app.erweiterung().map_or("", |e| e.skript()));
        s.push_str("\n})();\n");
        s
    }

    pub fn html() -> String {
        HTML.replace("{{titel}}", edition::NAME).replace("{{kurz}}", edition::NAME)
    }

    /// Known page paths; anything else gets the page with HTTP 404 (the script shows the not-found state).
    pub fn page_exists(app: &App, path: &str, devs: &[(String, &str)]) -> bool {
        let p = path.trim_end_matches('/');
        let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        match parts.as_slice() {
            [] => true,
            ["geraete"] | ["systeme"] | ["statistik"] | ["latenz"] | ["automatik"] | ["einstellungen"] | ["info"] => true,
            ["geraete", id] | ["geraete", id, "register"] => devs.iter().any(|(x, _)| x == id),
            p => app.erweiterung().is_some_and(|e| e.seite(p, devs)),
        }
    }
}

/// Route one request. Pure function of app state, usable without a socket (tests, Tauri).
pub async fn route(app: &App, method: &str, target: &str, body: &[u8], peer: &str, with_ui: bool) -> Response {
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let path = path.strip_prefix("/api/v1").map(|p| format!("/api{p}")).unwrap_or_else(|| path.to_string());
    if let Some(f) = app.erweiterung().and_then(|e| e.route(app, Anfrage { methode: method, pfad: &path, query: q, body, peer })) {
        let a = f.await;
        return Response { code: a.code, ctype: a.art, body: a.inhalt };
    }
    match (method, path.as_str()) {
        ("GET", "/status" | "/api/status") => {
            let mut s = app.status();
            // for the settings page: may this client operate, and which net to suggest
            s["admin_erlaubt"] = json!(app.admin_erlaubt(peer));
            s["admin_vorschlag"] = json!(mbp_core::netz::vorschlag(peer));
            Response::json(200, &s)
        }
        ("GET", "/health") => {
            let ok = app.health();
            Response::json(if ok { 200 } else { 503 }, &json!({"ok": ok}))
        }
        ("GET", "/ui/app.css") if with_ui => Response::text(200, "text/css; charset=utf-8", ui::css(app)),
        ("GET", "/favicon.ico") if with_ui => {
            Response { code: 200, ctype: "image/x-icon", body: include_bytes!("../ui/favicon.ico").to_vec() }
        }
        ("GET", "/ui/app.js") if with_ui => Response::text(200, "text/javascript; charset=utf-8", ui::js(app)),
        ("GET", p) if with_ui && !p.starts_with("/api/") => {
            let devs: Vec<(String, &str)> =
                app.devices.iter().map(|d| (mbp_core::edition::slug(&d.name), mbp_core::edition::device_type(&d.name))).collect();
            let found = ui::page_exists(app, p, &devs);
            Response::text(if found { 200 } else { 404 }, "text/html; charset=utf-8", ui::html())
        }
        ("GET", "/") => Response::json(200, &app.status()),
        ("GET", "/api/produkt") => {
            let mut p = app.produkt();
            p["geraete_max"] = json!(app.max_geraete());
            Response::json(200, &p)
        }
        ("GET", "/api/export") => {
            let kind = query(q, "art").unwrap_or_else(|| "stunden".into());
            let date = query(q, "tag").unwrap_or_else(|| jiff::Zoned::now().strftime("%Y-%m-%d").to_string());
            match app.export(&kind, &date) {
                Ok(csv) => Response::text(200, "text/csv; charset=utf-8", csv),
                Err(e) => Response::json(400, &json!({"error": e})),
            }
        }
        ("GET", "/api/moduldaten/suche") => Response::json(200, &app.moduldaten.suche(&query(q, "q").unwrap_or_default())),
        ("POST", MD_DATEI) if app.admin_erlaubt(peer) => {
            let (md, b) = (app.moduldaten.clone(), body.to_vec());
            match tokio::task::spawn_blocking(move || md.datei(&b)).await.unwrap_or_else(|e| Err(e.to_string())) {
                Ok(n) => {
                    app.event(&format!("Moduldaten aus Datei: {} Module", mbp_core::util::thousands(n as f64)));
                    Response::json(200, &app.moduldaten.status())
                }
                Err(e) => Response::json(400, &json!({"error": e})),
            }
        }
        ("POST", p) if !app.admin_erlaubt(peer) && (p == "/schalter" || p.starts_with("/api/")) => {
            Response::json(403, &json!({"error": "Bedienung nur aus dem LAN"}))
        }
        ("POST", p) if p == "/schalter" || p.starts_with("/api/") => {
            let req: Value = if body.is_empty() {
                json!({})
            } else {
                serde_json::from_slice(body).unwrap_or_else(|_| form_to_json(&String::from_utf8_lossy(body)))
            };
            // new admin networks must still contain the client, or it would lock itself out
            if p == "/api/einstellungen"
                && let Some(Ok(n)) = req.get("admin_nets").map(mbp_core::netz::aus_wert)
                && !mbp_core::netz::erlaubt(&n, peer)
            {
                return Response::json(400, &json!({"error": format!("Admin-Netze ohne die eigene Adresse {peer}")}));
            }
            let (code, out) = app.action(p, &req).await;
            Response::json(code, &out)
        }
        _ => Response::json(404, &json!({"error": "not found"})),
    }
}

async fn handle(app: Arc<App>, stream: TcpStream, with_ui: bool) {
    let peer = stream.peer_addr().map(|p| p.ip().to_string()).unwrap_or_else(|_| "?".into());
    let mut rd = BufReader::new(stream);
    let req = timeout(Duration::from_secs(5), async {
        let mut line = String::new();
        rd.read_line(&mut line).await.ok()?;
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next()?.to_string(), parts.next()?.to_string());
        let mut length = 0usize;
        let mut kopf = Kopf::default();
        loop {
            let mut h = String::new();
            if rd.read_line(&mut h).await.ok()? == 0 || h == "\r\n" || h == "\n" {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse::<usize>().ok()?;
                }
                kopf.setzen(k, v);
            }
        }
        Some((method, target, length, kopf))
    })
    .await;
    let Ok(Some((method, target, length, kopf))) = req else { return };
    let r = match vorpruefung(&app, &method, &peer, &kopf) {
        Some(r) => r,
        // only a POST (from an admin net, own site) carries a body; for every other method it is
        // never read, so no announced size makes the server allocate memory or wait for it
        None if method != "POST" => route(&app, &method, &target, &[], &peer, with_ui).await,
        None => {
            let (max, secs) = body_limit(&app, &target);
            let mut body = vec![0u8; length.min(max)];
            if !matches!(timeout(Duration::from_secs(secs), rd.read_exact(&mut body)).await, Ok(Ok(_))) {
                return;
            }
            route(&app, &method, &target, &body, &peer, with_ui).await
        }
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        r.code,
        if r.code < 400 { "OK" } else { "ERR" },
        r.ctype,
        r.body.len()
    );
    let mut s = rd.into_inner();
    let _ = s.write_all(head.as_bytes()).await;
    let _ = s.write_all(&r.body).await;
    let _ = s.shutdown().await;
}

pub async fn serve(app: Arc<App>, addr: String, with_ui: bool) -> Result<(), String> {
    let listener = TcpListener::bind(&addr).await.map_err(|e| format!("http {addr}: {e}"))?;
    log::info!("http on {addr}{}", if with_ui { " (Steuerseite)" } else { "" });
    tokio::spawn(async move {
        loop {
            if let Ok((s, _)) = listener.accept().await {
                tokio::spawn(handle(app.clone(), s, with_ui));
            }
        }
    });
    Ok(())
}
