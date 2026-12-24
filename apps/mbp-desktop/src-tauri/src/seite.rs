//! Loading page shown until the control page is up: icon 64 px, text in --text-muted, after 15 s
//! "antwortet nicht" with [Erneut versuchen]. On a failed start the same card shows the log path and
//! [Protokoll öffnen]. Tokens come from the control page's own base.css (no copy). The buttons navigate to
//! RETRY_HOST / LOG_HOST, which main.rs intercepts (no IPC needed).

use std::path::Path;

use crate::texte::t;

pub const RETRY_HOST: &str = "erneut.invalid";
pub const LOG_HOST: &str = "protokoll.invalid";
pub const NOTICES_HOST: &str = "drittlizenzen.invalid";
/// privacy policy: shown only on the control page (/info#datenschutz), the info window links there
pub const PRIVACY_HOST: &str = "datenschutz.invalid";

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

/// Script for a failed start: title, hint, log path, [Protokoll öffnen] and [Erneut versuchen].
pub fn show_failed(log: &Path) -> String {
    let full = log.display().to_string();
    format!("fehler({},{},{},{})", js(&t("start_fehler")), js(&t("start_ursache")), js(&short_path(&full)), js(&full))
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
        r#"<div id="t">{laden}</div><div id="d" hidden></div><div id="p" hidden></div>
<div class="knoepfe"><button id="o" class="btn" hidden onclick="location.href='https://{LOG_HOST}/'">{protokoll}</button>
<button id="k" class="btn pri" hidden onclick="location.href='https://{RETRY_HOST}/'">{erneut}</button></div>"#,
        laden = esc(&t("laden")),
        protokoll = esc(&t("protokoll_oeffnen")),
        erneut = esc(&t("laden_erneut")),
    );
    let script = r#"function $(i){return document.getElementById(i)}
function zeige(t,k){$("t").textContent=t;$("t").className="";$("d").hidden=$("p").hidden=$("o").hidden=true;$("k").hidden=!k}
function fehler(t,d,p,v){$("t").textContent=t;$("t").className="f";$("d").textContent=d;$("p").textContent=p;$("p").title=v;$("d").hidden=$("p").hidden=$("o").hidden=$("k").hidden=false}"#;
    let css = "#t.f{color:var(--text-strong);font-weight:600}#p{font-family:var(--mono);white-space:nowrap;user-select:text}";
    page(mbp_core::edition::NAME, css, &body, script)
}

/// Info window (tray "Info"): name, version, copyright, license, third-party licenses, privacy placeholder.
pub fn info_url() -> String {
    use mbp_core::edition::{NAME, VERSION};
    let body = format!(
        r#"<h1>{NAME}</h1><div>{version}</div><div>{copyright}</div><div>{lizenz}</div>
<button class="btn" onclick="location.href='https://{NOTICES_HOST}/'">{dritt}</button>
<h2>{ds}</h2><button class="btn" onclick="location.href='https://{PRIVACY_HOST}/'">{ds_oeffnen}</button>"#,
        version = esc(&t("info_version").replace("{version}", VERSION)),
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
