// tauri.conf.json must carry the product name statically; this check keeps it equal to produkt.toml (the one
// place for the name) and the crate version equal to the workspace version, so nothing drifts apart.
use std::path::Path;

fn read(p: &Path) -> String {
    println!("cargo:rerun-if-changed={}", p.display());
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn quoted_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let start = text.find(key)? + key.len();
    let rest = &text[start..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')? + a;
    Some(&rest[a..b])
}

fn check_names() {
    let root = Path::new("../../..");
    let produkt = read(&root.join("produkt.toml"));
    let line = produkt.lines().find(|l| l.trim_start().starts_with("produkt")).expect("produkt.toml: Zeile produkt fehlt");
    let name = quoted_after(line, " name =").expect("produkt.toml: name fehlt");
    let kuerzel = quoted_after(line, " kuerzel =").expect("produkt.toml: kuerzel fehlt");
    let hooks = read(Path::new("windows/hooks.nsh"));
    assert!(
        hooks.contains(&format!("!define MBP_DATA \"$APPDATA\\{kuerzel}\"")),
        "windows/hooks.nsh: MBP_DATA muss $APPDATA\\{kuerzel} (produkt.toml) sein"
    );

    let conf: serde_json::Value = serde_json::from_str(&read(Path::new("tauri.conf.json"))).expect("tauri.conf.json");
    assert_eq!(conf["productName"].as_str(), Some(name), "tauri.conf.json productName muss \"{name}\" (produkt.toml) sein");
    assert!(conf.get("version").is_none(), "tauri.conf.json: keine eigene version, sie kommt aus Cargo.toml");

    let ws = read(&root.join("Cargo.toml"));
    let pkg = &ws[ws.find("[workspace.package]").expect("Cargo.toml: [workspace.package] fehlt")..];
    let version = quoted_after(pkg, "\nversion =").expect("Cargo.toml: workspace version fehlt");
    let own = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    assert_eq!(own, version, "apps/mbp-desktop/src-tauri/Cargo.toml version muss {version} (Workspace) sein");
}

fn main() {
    check_names();
    tauri_build::build();
}
