//! Loading page shown until the control page is up: icon 64 px, text in --text-muted, after 15 s
//! "antwortet nicht" with [Erneut versuchen]. On a failed start the same page shows reason, solution and
//! path (config file or log) with [Protokoll öffnen] [Einstellungsdatei öffnen] [Erneut versuchen];
//! the version is always shown at the bottom. Tokens come from the control page's own base.css (no
//! copy). The buttons navigate to RETRY_HOST / LOG_HOST / CONFIG_HOST, which main.rs intercepts (no IPC).
//! Once its script is ready the page navigates to READY_HOST and main.rs answers with the current state, so
//! an error from a start that was over before the page had loaded is never lost. Without an answer within
//! 15 s the page itself offers [Erneut versuchen] and [Protokoll öffnen].

use std::path::Path;

use crate::server::{StartFehler, Ursache};
use crate::texte::t;

pub const RETRY_HOST: &str = "erneut.invalid";
pub const READY_HOST: &str = "bereit.invalid";
/// without an answer to READY_HOST the page offers a way out on its own after this time
const PAGE_TIMEOUT_MS: u32 = 15_000;
pub const LOG_HOST: &str = "protokoll.invalid";
pub const CONFIG_HOST: &str = "einstellungen.invalid";
pub const NOTICES_HOST: &str = "drittlizenzen.invalid";
/// privacy policy: shown only on the control page (/info#datenschutz), the info window links there
pub const PRIVACY_HOST: &str = "datenschutz.invalid";

/// What a navigation in the main window means. Only the host counts: path, query and fragment are
/// ignored, so a page can never pass a file name. [Einstellungsdatei öffnen] always opens
/// `server::config_path()`, the one file the program itself uses (G240).
#[derive(Debug, PartialEq, Eq)]
pub enum Ziel {
    Bereit,
    Erneut,
    Protokoll,
    Einstellungen,
    Weiter,
}

pub fn ziel(url: &tauri::Url) -> Ziel {
    if !matches!(url.scheme(), "http" | "https") {
        return Ziel::Weiter;
    }
    match url.host_str() {
        Some(READY_HOST) => Ziel::Bereit,
        Some(RETRY_HOST) => Ziel::Erneut,
        Some(LOG_HOST) => Ziel::Protokoll,
        Some(CONFIG_HOST) => Ziel::Einstellungen,
        _ => Ziel::Weiter,
    }
}

const BASE_CSS: &str = include_str!("../../../../crates/mbp-web/ui/base.css");
const ICON: &[u8] = include_bytes!("../icons/128x128.png");
/// Longer paths are shortened in the middle ("C:\Users\…\logs\mbp.log")
const PATH_MAX: usize = 48;

fn b64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            out.push(if i <= c.len() { A[(n >> shift) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// JS string literal (JSON quoting is valid JS).
fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Middle-shortened path: first two and last two parts, "…" between.
fn short_path(full: &str) -> String {
    let parts: Vec<&str> = full.split('\\').collect();
    if full.chars().count() <= PATH_MAX || parts.len() <= 4 {
        return full.to_string();
    }
    format!("{}\\{}\\…\\{}\\{}", parts[0], parts[1], parts[parts.len() - 2], parts[parts.len() - 1])
}

/// Script for the loading page: show `text`, with or without [Erneut versuchen].
pub fn show(text: &str, retry: bool) -> String {
    format!("zeige({},{retry})", js(text))
}

/// Script for a failed start: title, German reason, solution, path, details and whether
/// [Einstellungsdatei öffnen] shows. Details hold the original text (if it differs from the reason)
/// and the full path when it is shortened; without either the details switch is left out.
pub fn show_failed(e: Option<&StartFehler>) -> String {
    let (grund, original, loesung, konfig) = match e {
        Some(StartFehler { ursache: Ursache::Geraete, grund, .. }) => (grund.clone(), String::new(), t("start_loesung_geraete"), true),
        Some(StartFehler { ursache: Ursache::Datei(z, s), text, .. }) => (
            t("start_datei_fehlerhaft").replace("{zeile}", &z.to_string()).replace("{spalte}", &s.to_string()),
            text.clone(),
            t("start_loesung_datei"),
            true,
        ),
        Some(StartFehler { ursache: Ursache::Einstellung, grund, text }) => (grund.clone(), anders(grund, text), t("start_loesung_datei"), true),
        Some(StartFehler { ursache: Ursache::Sonst, grund, text }) => (grund.clone(), anders(grund, text), t("start_loesung_sonst"), false),
        None => (String::new(), String::new(), t("start_ursache"), false),
    };
    let pfad: &Path = &if konfig { crate::server::config_path() } else { crate::server::log_path() };
    let full = pfad.display().to_string();
    let kurz = short_path(&full);
    let details = [original, if kurz == full { String::new() } else { full.clone() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    format!(
        "fehler({},{},{},{},{},{},{konfig})",
        js(&t("start_fehler")),
        js(&grund),
        js(&loesung),
        js(&kurz),
        js(&full),
        js(&details)
    )
}

/// The original text for the details, only if it says more than the reason.
fn anders(grund: &str, text: &str) -> String {
    if grund == text { String::new() } else { text.to_string() }
}

/// Minimal HTML escaping for texts from texte.json.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// One card page on --bg with base.css, light/dark from Windows; returned as data URL.
fn page(title: &str, css: &str, body: &str, script: &str) -> String {
    let html = format!(
        r#"<!DOCTYPE html><html lang="de"><head><meta charset="utf-8"><title>{title}</title><style>{BASE_CSS}
html,body{{height:100%;margin:0}}body{{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:12px;background:var(--bg);color:var(--text-muted);font:15px var(--font);text-align:center}}
img{{width:64px;height:64px}}.knoepfe{{display:flex;gap:8px}}[hidden]{{display:none!important}}{css}</style>
<script>if(matchMedia("(prefers-color-scheme: dark)").matches)document.documentElement.dataset.theme="dark";{script}</script></head>
<body><img alt="" src="data:image/png;base64,{icon}">{body}</body></html>"#,
        title = esc(title),
        icon = b64(ICON),
    );
    format!("data:text/html;base64,{}", b64(html.as_bytes()))
}

pub fn data_url() -> String {
    let body = format!(
        r#"<div id="t">{laden}</div><div id="n" hidden></div><div id="g" role="alert" hidden></div>
<button id="x" class="link" hidden aria-expanded="false" aria-controls="dt" data-an="{d_an}" data-aus="{d_aus}" onclick="details()">{d_an}</button>
<div id="dt" hidden></div><div id="d" hidden></div><div id="p" hidden></div>
<div class="knoepfe" id="kn"><button id="o" class="btn" hidden onclick="location.href='https://{LOG_HOST}/'">{protokoll}</button>
<button id="e" class="btn" hidden onclick="location.href='https://{CONFIG_HOST}/'">{einstellungen}</button>
<button id="k" class="btn pri" hidden data-erneut="{erneut}" data-startet="{startet}" onclick="nochmal()">{erneut}</button></div>
<div id="v">{version}</div>"#,
        laden = esc(&t("laden")),
        d_an = esc(&t("details_an")),
        d_aus = esc(&t("details_aus")),
        protokoll = esc(&t("protokoll_oeffnen")),
        einstellungen = esc(&t("einstellungen_oeffnen")),
        erneut = esc(&t("laden_erneut")),
        startet = esc(&t("start_laeuft")),
        version = esc(&t("info_version").replace("{version}", &crate::version_anzeige(mbp_core::edition::VERSION))),
    );
    // Buttons: in one row main button right, stacked (narrow) main button on top; the DOM order follows
    // the visible order so the tab order matches. A failed retry is named with its time above the reason.
    let script = r#"function $(i){return document.getElementById(i)}var versuch=false,antwort=false,NEU=NEU_TEXT;
function knopf(an){var k=$("k");k.disabled=!an;k.textContent=an?k.dataset.erneut:k.dataset.startet}
function nochmal(){versuch=true;knopf(false);location.href="https://"+"RETRY/"}
function ordnen(){var s=matchMedia("(max-width:560px)").matches,kn=$("kn"),f=s?["k","e","o"]:["o","e","k"];f.forEach(function(i){kn.appendChild($(i))})}
function details(){var x=$("x"),auf=x.getAttribute("aria-expanded")!="true";x.setAttribute("aria-expanded",auf);x.textContent=auf?x.dataset.aus:x.dataset.an;$("dt").hidden=!auf}
function zeige(t,k){if(k){antwort=true}$("t").textContent=t;$("t").className="";["n","g","x","dt","d","p","o","e"].forEach(function(i){$(i).hidden=true});$("k").hidden=!k;knopf(true)}
function fehler(t,g,d,p,v,dt,e){antwort=true;$("t").textContent=t;$("t").className="f";
var u=new Date().toTimeString().slice(0,8);$("n").textContent=NEU.replace("{zeit}",u);$("n").hidden=!versuch;
$("g").textContent=g;$("g").hidden=!g;$("d").textContent=d;$("p").textContent=p;$("p").title=v;
$("dt").textContent=dt;$("x").hidden=!dt;if(!dt){$("dt").hidden=true}
$("d").hidden=$("p").hidden=$("o").hidden=$("k").hidden=false;$("e").hidden=!e;knopf(true);ordnen();$("k").focus()}
matchMedia("(max-width:560px)").addEventListener("change",ordnen);
addEventListener("DOMContentLoaded",function(){location.href="https://"+"READY/";
setTimeout(function(){if(!antwort){zeige(STUMM,true);$("o").hidden=false;ordnen()}},WARTE)});"#
        .replace("RETRY", RETRY_HOST)
        .replace("READY", READY_HOST)
        .replace("STUMM", &js(&t("laden_fehler")))
        .replace("WARTE", &PAGE_TIMEOUT_MS.to_string())
        .replace("NEU_TEXT", &js(&t("start_erneut_fehlgeschlagen")));
    let css = "body>div{max-width:560px;padding:0 16px;box-sizing:border-box}#t.f{color:var(--text-strong);font-weight:600}\
#g{color:var(--text);user-select:text}#n{color:var(--text-strong)}#d{user-select:text}#k:focus{outline:2px solid var(--accent);outline-offset:2px}\
#p{font-family:var(--mono);white-space:nowrap;user-select:text}\
.link{border:0;background:none;color:var(--accent);font:inherit;cursor:pointer;padding:2px 4px;border-radius:4px}\
#dt{font-family:var(--mono);font-size:12px;line-height:16px;white-space:pre-wrap;overflow-wrap:anywhere;text-align:left;user-select:text}\
.knoepfe{flex-wrap:wrap;justify-content:center}.knoepfe .btn{white-space:nowrap}#v{font-size:12px;line-height:16px;margin-top:8px}\
@media(max-width:560px){.knoepfe{flex-direction:column;align-items:stretch;width:100%}.knoepfe .btn{justify-content:center}}";
    page(mbp_core::edition::NAME, css, &body, &script)
}

/// Info window (tray "Info"): name, version, copyright, license, third-party licenses, privacy placeholder.
pub fn info_url() -> String {
    use mbp_core::edition::{NAME, VERSION};
    let body = format!(
        r#"<h1>{NAME}</h1><div>{version}</div><div>{copyright}</div><div>{lizenz}</div>
<button class="btn" onclick="location.href='https://{NOTICES_HOST}/'">{dritt}</button>
<h2>{ds}</h2><button class="btn" onclick="location.href='https://{PRIVACY_HOST}/'">{ds_oeffnen}</button>"#,
        version = esc(&t("info_version").replace("{version}", &crate::version_anzeige(VERSION))),
        copyright = esc(&t("info_copyright")),
        lizenz = esc(&mbp_core::zusatz::LIZENZ.map_or_else(|| t("info_lizenz"), |l| format!("Lizenz: {l}"))),
        dritt = esc(&t("info_drittlizenzen")),
        ds = esc(&t("info_datenschutz")),
        ds_oeffnen = esc(&t("info_datenschutz_oeffnen")),
    );
    let css = "body{gap:6px;padding:0 24px}h1{margin:8px 0 0;font-size:20px;color:var(--text-strong)}\
               h2{margin:14px 0 0;font-size:15px;color:var(--text-strong)}.btn{margin-top:6px}";
    page(&t("info_titel"), css, &body, "")
}

#[cfg(test)]
mod tests {
    #[test]
    fn einstellungen_oeffnen_nimmt_keinen_pfad_von_der_seite() {
        use super::{Ziel, ziel};
        for u in [
            "http://einstellungen.invalid/",
            "http://einstellungen.invalid/C:/Windows/win.ini",
            "http://einstellungen.invalid/?datei=..%5C..%5Cgeheim.txt",
            "https://einstellungen.invalid/x#C:%5Cboot.ini",
        ] {
            assert_eq!(ziel(&u.parse().unwrap()), Ziel::Einstellungen, "{u}");
        }
        for u in ["http://127.0.0.1:1500/einstellungen", "http://einstellungen.invalid.example.org/", "file:///C:/Windows/win.ini"] {
            assert_eq!(ziel(&u.parse().unwrap()), Ziel::Weiter, "{u}");
        }
        assert_eq!(ziel(&"http://protokoll.invalid/C:/x".parse().unwrap()), Ziel::Protokoll);
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(super::b64(b"Man"), "TWFu");
        assert_eq!(super::b64(b"Ma"), "TWE=");
        assert_eq!(super::b64(b"M"), "TQ==");
        assert!(super::data_url().starts_with("data:text/html;base64,"));
        assert!(super::info_url().starts_with("data:text/html;base64,"));
    }

    #[test]
    fn long_path_is_shortened_in_the_middle() {
        let long = r"C:\Users\ein-sehr-langer-benutzername\AppData\Roaming\MBP\logs\mbp.log";
        assert_eq!(super::short_path(long), r"C:\Users\…\logs\mbp.log");
        assert_eq!(super::short_path(r"C:\MBP\logs\mbp.log"), r"C:\MBP\logs\mbp.log");
    }
}
