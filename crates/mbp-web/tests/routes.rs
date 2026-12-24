use serde_json::{Value, json};

fn app(name: &str) -> std::sync::Arc<mbp_core::App> {
    let tmp = std::env::temp_dir().join(format!("mbp-web-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let v = json!({"data_dir": tmp, "systems": [{"name": "Loxone", "ips": ["10.0.1.1"]}], "admin_nets": ["127.0.0.1", "10.0.1.0/24"],
                   "devices": [{"name": "A", "host": "127.0.0.1", "port": 1, "listen": 0}]});
    let mut cfg = mbp_core::config::Config::from_json(&v.to_string()).unwrap();
    cfg.statistik.basis = None; // tests never reach the real endpoint
    mbp_core::App::new(cfg).unwrap()
}

fn body(r: &mbp_web::Response) -> Value {
    serde_json::from_slice(&r.body).unwrap()
}

#[tokio::test]
async fn post_only_from_admin_nets() {
    let a = app("admin");
    let r = mbp_web::route(&a, "POST", "/api/cache", br#"{"geraet":"A"}"#, "203.0.113.5", false).await;
    assert_eq!(r.code, 403);
    let r = mbp_web::route(&a, "POST", "/api/cache", br#"{"geraet":"A"}"#, "10.0.1.1", false).await;
    assert_eq!(r.code, 200);
}

#[tokio::test]
async fn admin_fields_and_no_self_lockout() {
    let a = app("lockout");
    let s = body(&mbp_web::route(&a, "GET", "/api/status", b"", "192.168.1.37", false).await);
    assert_eq!((s["admin_erlaubt"].clone(), s["admin_vorschlag"].clone()), (json!(false), json!("192.168.1.0/24")));
    assert_eq!(s["admin"]["netze"], json!(["127.0.0.1", "10.0.1.0/24"]));
    assert_eq!(s["nutzungsstatistik"]["an"], true);
    assert!(s["statistik"].get("quelle").is_none(), "Tagesstatistik bleibt unter statistik");
    let s = body(&mbp_web::route(&a, "GET", "/api/status", b"", "10.0.1.1", false).await);
    assert_eq!((s["admin_erlaubt"].clone(), s["admin_vorschlag"].clone()), (json!(true), json!("10.0.1.0/24")));
    let r = mbp_web::route(&a, "POST", "/api/einstellungen", br#"{"admin_nets":["192.168.1.0/24"]}"#, "10.0.1.1", false).await;
    assert_eq!(r.code, 400);
    let r = mbp_web::route(&a, "POST", "/api/einstellungen", br#"{"admin_nets":["192.168.1.0/24","10.0.1.1"],"statistik":false}"#, "10.0.1.1", false).await;
    assert_eq!(r.code, 200);
    let s = body(&mbp_web::route(&a, "GET", "/api/status", b"", "192.168.1.37", false).await);
    assert_eq!((s["admin_erlaubt"].clone(), s["nutzungsstatistik"]["an"].clone()), (json!(true), json!(false)));
}

#[tokio::test]
async fn v1_alias_form_body_and_status() {
    let a = app("alias");
    let r = mbp_web::route(&a, "POST", "/api/v1/prioritaet", b"geraet=A&prioritaet=Loxone", "127.0.0.1", false).await;
    assert_eq!((r.code, body(&r)["priority"].clone()), (200, json!("Loxone")));
    let r = mbp_web::route(&a, "GET", "/api/v1/status", b"", "1.2.3.4", false).await;
    let s = body(&r);
    assert_eq!(s["devices"][0]["priority"], "Loxone");
    assert_eq!(s["produkt"]["kuerzel"], mbp_core::edition::KUERZEL);
    // grid charge belongs to the base edition; without configuration it answers 400
    let r = mbp_web::route(&a, "POST", "/api/netzladung", br#"{"aktion":"start"}"#, "127.0.0.1", false).await;
    assert_eq!((r.code, body(&r)["error"].clone()), (400, json!("Netzladung nicht eingerichtet")));
    assert!(s["netzladung"].is_null());
}

#[tokio::test]
async fn export_csv() {
    let a = app("export");
    let r = mbp_web::route(&a, "GET", "/api/export?art=ausfaelle&tag=2026-12-23", b"", "1.2.3.4", false).await;
    assert_eq!(r.code, 200);
    assert!(String::from_utf8_lossy(&r.body).starts_with("zeit;geraet"));
    let r = mbp_web::route(&a, "GET", "/api/export?art=x", b"", "1.2.3.4", false).await;
    assert_eq!(r.code, 400);
}

#[tokio::test]
async fn ui_pages_and_404() {
    let a = app("ui");
    for p in ["/", "/geraete", "/geraete/a", "/geraete/a/register", "/einstellungen", "/info"] {
        let r = mbp_web::route(&a, "GET", p, b"", "1.2.3.4", true).await;
        assert_eq!(r.code, 200, "{p}");
        assert!(r.ctype.starts_with("text/html"));
        assert!(!String::from_utf8_lossy(&r.body).contains("{{"), "Platzhalter offen");
    }
    for p in ["/geraete/x", "/geraete/a/nix", "/gibtsnicht", "/prioritaet"] {
        assert_eq!(mbp_web::route(&a, "GET", p, b"", "1.2.3.4", true).await.code, 404, "{p}");
    }
    assert!(mbp_web::route(&a, "GET", "/ui/app.js", b"", "1.2.3.4", true).await.ctype.contains("javascript"));
    assert_eq!(mbp_web::route(&a, "GET", "/api/status", b"", "1.2.3.4", true).await.code, 200);
    assert_eq!(mbp_web::route(&a, "GET", "/", b"", "1.2.3.4", false).await.ctype, "application/json");
}

/// Add-on for the tests: one page, one route, one action, one status field.
struct Probe;

impl mbp_core::erweiterung::Erweiterung for Probe {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn freigeschaltet(&self) -> bool {
        true
    }
    fn max_geraete(&self) -> Option<usize> {
        None
    }
    fn status(&self, _app: &mbp_core::App, v: &mut Value) {
        v["probe"] = json!(1);
    }
    fn aktion(&self, _app: &mbp_core::App, pfad: &str, _req: &Value) -> Option<mbp_core::app::Reply> {
        (pfad == "/api/probe").then(|| (200, json!({"probe": "aktion"})))
    }
    fn skript(&self) -> &'static str {
        "/*probe-js*/"
    }
    fn stil(&self) -> &'static str {
        "/*probe-css*/"
    }
    fn seite(&self, teile: &[&str], _geraete: &[(String, &str)]) -> bool {
        teile == ["probe"]
    }
    fn grenze(&self, pfad: &str) -> Option<(usize, u64)> {
        (pfad == "/api/probe/datei").then_some((1 << 20, 60))
    }
    fn route<'a>(&'a self, _app: &'a mbp_core::App, a: mbp_core::erweiterung::Anfrage<'a>) -> Option<futures::future::BoxFuture<'a, mbp_core::erweiterung::Antwort>> {
        let r = mbp_core::erweiterung::Antwort::text(200, "text/plain", a.param("q").unwrap_or_default());
        (a.methode == "GET" && a.pfad == "/api/probe").then(|| Box::pin(async move { r }) as futures::future::BoxFuture<'a, _>)
    }
}

fn app_mit(name: &str, e: Option<Box<dyn mbp_core::erweiterung::Erweiterung>>) -> std::sync::Arc<mbp_core::App> {
    let tmp = std::env::temp_dir().join(format!("mbp-web-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let v = json!({"data_dir": tmp, "admin_nets": ["127.0.0.1"], "devices": [{"name": "A", "host": "127.0.0.1", "port": 1, "listen": 0}]});
    let mut cfg = mbp_core::config::Config::from_json(&v.to_string()).unwrap();
    cfg.statistik.basis = None;
    mbp_core::App::mit(cfg, e).unwrap()
}

#[tokio::test]
async fn without_add_on_nothing_extra() {
    let a = app_mit("ohne", None);
    let s = body(&mbp_web::route(&a, "GET", "/api/status", b"", "1.2.3.4", false).await);
    assert_eq!((s["produkt"]["pro"].clone(), s["geraete_max"].clone(), s["systeme_max"].clone()), (json!(false), json!(3), json!(3)));
    assert_eq!((s["geraete_einheiten"].clone(), s["geraete_verbund"].clone()), (json!(1), json!(false)));
    assert!(s["probe"].is_null());
    assert_eq!(mbp_web::route(&a, "POST", "/api/probe", b"{}", "127.0.0.1", false).await.code, 404);
    assert_eq!(mbp_web::route(&a, "GET", "/api/probe", b"", "127.0.0.1", false).await.code, 404);
    assert_eq!(mbp_web::route(&a, "GET", "/probe", b"", "1.2.3.4", true).await.code, 404);
    let css = String::from_utf8_lossy(&mbp_web::route(&a, "GET", "/ui/app.css", b"", "1.2.3.4", true).await.body).into_owned();
    assert!(!css.contains("probe"));
}

#[tokio::test]
async fn add_on_hooks_in() {
    let a = app_mit("probe", Some(Box::new(Probe)));
    let s = body(&mbp_web::route(&a, "GET", "/api/status", b"", "1.2.3.4", false).await);
    assert_eq!((s["produkt"]["pro"].clone(), s["probe"].clone(), s["geraete_max"].clone()), (json!(true), json!(1), Value::Null));
    let r = mbp_web::route(&a, "POST", "/api/probe", b"{}", "127.0.0.1", false).await;
    assert_eq!((r.code, body(&r)["probe"].clone()), (200, json!("aktion")));
    assert_eq!(mbp_web::route(&a, "POST", "/api/probe", b"{}", "203.0.113.5", false).await.code, 403);
    let r = mbp_web::route(&a, "GET", "/api/v1/probe?q=a%20b", b"", "127.0.0.1", false).await;
    assert_eq!((r.code, String::from_utf8_lossy(&r.body).into_owned()), (200, "a b".to_string()));
    assert_eq!(mbp_web::route(&a, "GET", "/probe", b"", "1.2.3.4", true).await.code, 200);
    let js = String::from_utf8_lossy(&mbp_web::route(&a, "GET", "/ui/app.js", b"", "1.2.3.4", true).await.body).into_owned();
    assert!(js.contains("/*probe-js*/") && js.trim_end().ends_with("})();"));
    let css = String::from_utf8_lossy(&mbp_web::route(&a, "GET", "/ui/app.css", b"", "1.2.3.4", true).await.body).into_owned();
    assert!(css.ends_with("/*probe-css*/"));
}
