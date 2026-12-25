//! Minimal HTTP/1.1 server for status, export and control actions.
//! Same paths as version 1.x; `/api/v1/...` is accepted as alias of `/api/...`.
//! POST is only allowed from the admin networks.

use std::sync::Arc;
use std::time::Duration;

use mbp_core::App;
use mbp_core::erweiterung::Anfrage;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

const MAX_BODY: usize = 65536;

/// Largest body and time to receive it (an add-on may allow large, slow uploads).
fn body_limit(app: &App, target: &str) -> (usize, u64) {
    let path = target.split('?').next().unwrap_or("");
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

    const CSS: &str = concat!(include_str!("../ui/base.css"), include_str!("../ui/layout.css"));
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
        s.push_str(include_str!("../ui/app.js"));
        s.push_str(app.erweiterung().map_or("", |e| e.skript()));
        s.push_str("\n})();\n");
        s
    }

    pub fn html() -> String {
        HTML.replace("{{titel}}", edition::KUERZEL).replace("{{kurz}}", edition::KUERZEL).replace("{{untertitel}}", edition::UNTERTITEL)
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
        loop {
            let mut h = String::new();
            if rd.read_line(&mut h).await.ok()? == 0 || h == "\r\n" || h == "\n" {
                break;
            }
            if let Some((k, v)) = h.split_once(':')
                && k.eq_ignore_ascii_case("content-length")
            {
                length = v.trim().parse::<usize>().ok()?.min(body_limit(&app, &target).0);
            }
        }
        Some((method, target, length))
    })
    .await;
    let Ok(Some((method, target, length))) = req else { return };
    let secs = body_limit(&app, &target).1;
    let mut body = vec![0u8; length];
    if !matches!(timeout(Duration::from_secs(secs), rd.read_exact(&mut body)).await, Ok(Ok(_))) {
        return;
    }
    let r = route(&app, &method, &target, &body, &peer, with_ui).await;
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
