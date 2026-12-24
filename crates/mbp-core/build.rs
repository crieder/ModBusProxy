// Liest Name, Kürzel und id aus der einzeiligen produkt.toml (Workspace-Wurzel).
fn feld(zeile: &str, key: &str) -> String {
    let start = zeile.find(&format!(" {key} = \"")).unwrap_or_else(|| panic!("produkt.toml: {key} fehlt")) + key.len() + 5;
    let ende = zeile[start..].find('"').expect("produkt.toml: Anführungszeichen") + start;
    zeile[start..ende].to_string()
}

fn main() {
    let pfad = std::env::var("PRODUKT_TOML").unwrap_or_else(|_| "../../produkt.toml".into());
    println!("cargo:rerun-if-changed={pfad}");
    println!("cargo:rerun-if-env-changed=PRODUKT_TOML");
    let text = std::fs::read_to_string(&pfad).expect("produkt.toml nicht lesbar");
    let zeile = text.lines().find(|l| l.trim_start().starts_with("produkt")).expect("produkt.toml: Zeile produkt fehlt");
    for (key, env) in [
        ("name", "PRODUKT_NAME"),
        ("kuerzel", "PRODUKT_KUERZEL"),
        ("id", "PRODUKT_ID"),
        ("untertitel", "PRODUKT_UNTERTITEL"),
        ("pro_kuerzel", "PRODUKT_PRO_KUERZEL"),
        ("pro_url", "PRODUKT_PRO_URL"),
    ] {
        println!("cargo:rustc-env={env}={}", feld(zeile, key));
    }
}
