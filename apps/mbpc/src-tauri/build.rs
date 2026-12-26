// SPDX-License-Identifier: GPL-3.0-only
fn main() {
    // Der Name steht zentral in ../produkt.json. tauri.conf.json braucht productName, identifier und version als feste
    // Werte; damit beide Stellen nicht auseinanderlaufen, bricht der Build ab, wenn sie sich unterscheiden.
    println!("cargo:rerun-if-changed=../produkt.json");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    let lies = |p: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{p}: {e}")))
            .unwrap_or_else(|e| panic!("{p}: {e}"))
    };
    let produkt = lies("../produkt.json");
    let conf = lies("tauri.conf.json");
    for (p, c) in [("name", "productName"), ("id", "identifier"), ("version", "version")] {
        assert_eq!(
            produkt[p], conf[c],
            "produkt.json \"{p}\" und tauri.conf.json \"{c}\" müssen gleich sein"
        );
    }

    // Jeder Befehl braucht einen Eintrag hier und in capabilities/default.json
    let cmds = &["produkt", "pruefen", "lizenztext", "statistik_status", "statistik_setzen", "update_status", "update_setzen"];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(cmds)))
        .expect("tauri-build");
}
