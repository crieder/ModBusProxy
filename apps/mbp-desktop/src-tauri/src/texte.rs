//! UI texts from texte.json (each text exactly once); `{name}` becomes the product name from produkt.toml.

use std::sync::OnceLock;

use serde_json::{Map, Value};

fn all() -> &'static Map<String, Value> {
    static T: OnceLock<Map<String, Value>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../texte.json")).unwrap_or_default())
}

pub fn t(key: &str) -> String {
    all().get(key).and_then(Value::as_str).unwrap_or(key).replace("{name}", mbp_core::edition::NAME)
}

/// Counted text: `<key>_1` for one, `<key>_n` with `{n}` otherwise.
pub fn tn(key: &str, n: usize) -> String {
    if n == 1 { t(&format!("{key}_1")) } else { t(&format!("{key}_n")).replace("{n}", &n.to_string()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_used_key_exists() {
        let src = [include_str!("main.rs"), include_str!("seite.rs")].concat();
        for key in super::all().keys().filter(|k| !k.starts_with('_')) {
            let base = key.trim_end_matches("_1").trim_end_matches("_n");
            assert!(src.contains(&format!("\"{key}\"")) || src.contains(&format!("\"{base}\"")), "unbenutzt: {key}");
        }
        for k in ["laden", "laden_fehler", "laden_erneut", "start_fehler", "tray_hinweis", "beenden_frage"] {
            assert_ne!(super::t(k), k, "fehlt: {k}");
        }
        assert_eq!(super::tn("tooltip_verbunden", 4), format!("{} – 4 Geräte verbunden", mbp_core::edition::NAME));
    }
}
