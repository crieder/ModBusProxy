//! Product name and edition limits. Name, short name and id come from produkt.toml
//! (one line, read by build.rs) and appear nowhere else.

pub const NAME: &str = env!("PRODUKT_NAME");
pub const KUERZEL: &str = env!("PRODUKT_KUERZEL");
pub const ID: &str = env!("PRODUKT_ID");
pub const UNTERTITEL: &str = env!("PRODUKT_UNTERTITEL");
pub const PRO_KUERZEL: &str = env!("PRODUKT_PRO_KUERZEL");
pub const PRO_URL: &str = env!("PRODUKT_PRO_URL");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Device type from its name; decides type-bound pages.
pub fn device_type(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if n.starts_with("solaredge") {
        "solaredge"
    } else if n.starts_with("sax") {
        "sax"
    } else if n.contains("smartmeter") || n.contains("smart-meter") {
        "smartmeter"
    } else {
        "modbus"
    }
}

/// Highest number of device units without Freischaltung: one storage (a cluster of
/// storages counts as one), one inverter, one smart meter.
pub const FREI_GERAETE: usize = 3;
/// Highest number of smart-home systems without Freischaltung.
pub const FREI_SYSTEME: usize = 3;

/// Device units for the limit: all storages (type "sax" or named as storage in the
/// config) together count as one unit, every other device as one.
pub fn einheiten<'a>(names: impl IntoIterator<Item = &'a str>, speicher: &[String]) -> usize {
    let (store, other) = zaehlen(names, speicher);
    other + usize::from(store > 0)
}

/// True if two or more storages form a cluster that counts as one unit (the display
/// then explains the count).
pub fn verbund<'a>(names: impl IntoIterator<Item = &'a str>, speicher: &[String]) -> bool {
    zaehlen(names, speicher).0 >= 2
}

/// (storages, other devices)
fn zaehlen<'a>(names: impl IntoIterator<Item = &'a str>, speicher: &[String]) -> (usize, usize) {
    names.into_iter().fold((0, 0), |(store, other), n| {
        if device_type(n) == "sax" || speicher.iter().any(|s| s == n) { (store + 1, other) } else { (store, other + 1) }
    })
}

pub fn check_systems(n: usize, max: Option<usize>) -> Result<(), String> {
    match max {
        Some(max) if n > max => Err(format!(
            "{n} Smarthome-Systeme eingetragen, {KUERZEL} erlaubt ohne Freischaltung höchstens {max}."
        )),
        _ => Ok(()),
    }
}

/// Every configured device counts, also disabled ones, so the limit cannot be
/// bypassed by switching devices off and on. `max` = `None` means unlimited.
pub fn check_count(n: usize, max: Option<usize>) -> Result<(), String> {
    match max {
        Some(max) if n > max => Err(format!(
            "{n} Geräte eingetragen, {KUERZEL} erlaubt höchstens {max} (mehrere Speicher im Verbund zählen als eins). Für mehr Geräte wird eine Freischaltung gebraucht."
        )),
        _ => Ok(()),
    }
}

pub fn can_add(n_now: usize, max: Option<usize>) -> bool {
    max.is_none_or(|max| n_now < max)
}

/// URL-safe id of a device name ("SAX-A" -> "sax-a").
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}
