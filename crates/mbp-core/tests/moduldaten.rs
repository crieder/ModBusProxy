use mbp_core::moduldaten::{Cec, Modul, Moduldaten, parse};
use serde_json::json;

const CSV: &str = "PV Module List, updated 12/16/2026\n\
Notes: text in curly brackets is not part of the model number\n\
\n\
Manufacturer,Model Number,Description,Nameplate Pmax,Nameplate Isc,Nameplate Voc,Nameplate Ipmax,Nameplate Vpmax,N_s,Technology\n\
Acme Solar,AS-410M {black},Mono 410,410,13.9,37.5,13.1,31.3,108,Mono-c-Si\n\
Acme Solar,AS-400M,Mono 400,400,13.7,37.2,12.9,31.0,108,Mono-c-Si\n\
\"Beta, Inc.\",B 375,,375,,,,,,\n\
Broken,X1,,n/a,,,,,,\n";

fn csv(n: usize) -> String {
    let mut s = String::from("Manufacturer;Model Number;Nameplate Pmax\n");
    for i in 0..n {
        s.push_str(&format!("Gamma;G-{i};{}\n", 300 + i % 100));
    }
    s
}

#[test]
fn parses_cec_like_csv() {
    let (m, stand) = parse(CSV.as_bytes()).unwrap();
    assert_eq!(stand.as_deref(), Some("16.12.2026"));
    assert_eq!(m.len(), 3);
    assert_eq!(m[0], Modul { hersteller: "Acme Solar".into(), typ: "AS-410M".into(), wp: 410.0, voc: Some(37.5), isc: Some(13.9), vmp: Some(31.3), imp: Some(13.1), zellen: Some(108), technik: Some("Mono-c-Si".into()) });
    assert_eq!(m[2].hersteller, "Beta, Inc.");
    assert!(parse(b"just,some,text\n1,2,3\n").is_err());
    assert_eq!(parse(b"").unwrap_err(), "Die Datei hat nicht das erwartete Format.");
}

// Made-up rows in the layout of the CEC list: a title, a date line and notes that mention
// manufacturer and model number before the real header. No row is taken from the CEC list.
const CEC_KOPF: &str = "Test Module List (Full Data)\n\
List unchanged since December 21, 2026\n\
Notes on this list\n\
\"**Text in curly brackets after the Model Number (e.g. \"\"{Blk}\"\") only marks a color variant and is not part of the Manufacturer's Model Number.\"\n\
A Model Number may appear twice under a different Manufacturer name.\n\
(empty row)\n\
Manufacturer,Model Number,Description,Safety Certification,Nameplate Pmax,PTC,Notes,Family,Technology,A_c,N_s,N_p,BIPV,Nameplate Isc,Nameplate Voc,Nameplate Ipmax,Nameplate Vpmax,\u{3b3}Pmax,\"IPmax, low\"\n\
Testwerk,TW-275M,275 W Testmodul,IEC 61215,275,250.0,,Monocrystalline,Mono-c-Si,1.60,60,1,N,9.50,39.10,8.90,30.90,-0.40,2.30\n";

#[test]
fn skips_cec_notes_before_the_header() {
    let (m, stand) = parse(CEC_KOPF.as_bytes()).unwrap();
    assert_eq!(stand.as_deref(), Some("21.12.2026"));
    assert_eq!(m, vec![Modul { hersteller: "Testwerk".into(), typ: "TW-275M".into(), wp: 275.0, voc: Some(39.1), isc: Some(9.5), vmp: Some(30.9), imp: Some(8.9), zellen: Some(60), technik: Some("Mono-c-Si".into()) }]);
    // one cell naming all three is not a header
    assert!(parse(b"Manufacturer model pmax note\nAcme,A1,400\n").is_err());
}

// Made-up half-cell module: the CEC list gives 18 cells in series and 6 parallel strings, 108 cells in all (G282)
#[test]
fn cells_are_series_times_parallel() {
    let csv = "Manufacturer,Model Number,Description,Nameplate Pmax,Nameplate Voc,N_s,N_p\n\
Testwerk,TW-380H,380 W 108 Zellen,380,36.6,18,6\n\
Testwerk,TW-275M,275 W 60 Zellen,275,39.1,60,\n";
    let (m, _) = parse(csv.as_bytes()).unwrap();
    assert_eq!((m[0].zellen, m[1].zellen), (Some(108), Some(60)));
}

#[test]
fn load_checks_shrink_and_falls_back() {
    let d = tempdir();
    let (md, ev) = Moduldaten::new(&d, Box::new(Cec));
    assert!(ev.is_none());
    assert_eq!(md.status()["zustand"], "leer");
    assert_eq!(md.datei(csv(100).as_bytes()).unwrap(), 100);
    assert_eq!(md.status()["zustand"], "aktiv");
    assert_eq!(md.status()["aktiv"]["herkunft"], "datei");
    // shrinking by more than 10 % is refused, the list stays
    assert_eq!(md.datei(csv(80).as_bytes()).unwrap_err(), "Die neue Liste hat 20 % weniger Module als die bisherige. Das wirkt unvollständig.");
    assert_eq!(md.status()["zustand"], "fehler");
    assert_eq!(md.status()["aktiv"]["anzahl"], 100);
    // a good list replaces it; the old one becomes the previous
    md.datei(csv(95).as_bytes()).unwrap();
    assert_eq!(md.status()["vorher"]["anzahl"], 100);
    md.vorher().unwrap();
    assert_eq!(md.status()["aktiv"]["anzahl"], 100);
    assert!(md.status()["vorher"].is_null());
    // an unreadable active list falls back on start
    md.datei(csv(100).as_bytes()).unwrap();
    std::fs::write(d.join("module-aktuell.json"), b"{kaputt").unwrap();
    let (md2, ev) = Moduldaten::new(&d, Box::new(Cec));
    assert!(ev.unwrap().contains("zurück"));
    assert_eq!(md2.status()["zustand"], "zurueckgefallen");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn search_puts_own_modules_first() {
    let d = tempdir();
    let (md, _) = Moduldaten::new(&d, Box::new(Cec));
    md.datei(CSV.as_bytes()).unwrap();
    md.eigene_merken(&[Modul { hersteller: "Acme Solar".into(), typ: "AS-999".into(), wp: 450.0, ..Modul::default() }, Modul { hersteller: "acme solar".into(), typ: "as-400m".into(), wp: 400.0, ..Modul::default() }]);
    let r = md.suche("acme as");
    assert_eq!(r["treffer"], 3);
    assert_eq!(r["module"][0]["typ"], "AS-999");
    assert_eq!(r["module"][0]["eigen"], true);
    assert_eq!(md.status()["eigene"], 1); // AS-400M is in the list already
    assert_eq!(md.suche("a")["treffer"], 0);
    assert!(md.bekannt("ACME SOLAR", "AS-410M"));
    assert!(!md.bekannt("Acme Solar", "AS-1"));
    let _ = std::fs::remove_dir_all(&d);
}

fn tempdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mbp-md-{}-{}", std::process::id(), mbp_core::util::unix_now().to_bits()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Source on a small local HTTP server: 200 with ETag, 304 when the client sends the same ETag back.
struct Lokal(String);

impl mbp_core::moduldaten::Quelle for Lokal {
    fn name(&self) -> &str {
        "Testquelle"
    }
    fn url(&self) -> &str {
        &self.0
    }
}

fn server(body: String) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Option<String>>>>) {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/liste.csv", l.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut rd = BufReader::new(s.try_clone().unwrap());
            let mut inm = None;
            loop {
                let mut h = String::new();
                if rd.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                    break;
                }
                if let Some((k, v)) = h.split_once(':')
                    && k.eq_ignore_ascii_case("if-none-match")
                {
                    inm = Some(v.trim().to_string());
                }
            }
            let same = inm.as_deref() == Some("\"a\"");
            log.lock().unwrap().push(inm);
            let mut s = s;
            let r = if same {
                "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_string()
            } else {
                format!("HTTP/1.1 200 OK\r\nETag: \"a\"\r\nLast-Modified: Tue, 22 Dec 2026 10:00:00 GMT\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            };
            let _ = s.write_all(r.as_bytes());
        }
    });
    (url, seen)
}

fn fertig(md: &Moduldaten) {
    for _ in 0..250 {
        if md.status()["zustand"] != "laedt" {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("Laden endet nicht");
}

#[test]
fn automatic_check_loads_only_a_changed_list_and_forgets_the_etag_of_an_inactive_list() {
    let dir = tempdir();
    let (url, seen) = server(csv(50));
    let md = std::sync::Arc::new(Moduldaten::new(&dir, Box::new(Lokal(url.clone()))).0);
    let anzahl = |md: &Moduldaten| md.status()["aktiv"]["anzahl"].clone();
    // 1. first check: full list (200)
    md.laden(true, |_| {}).unwrap();
    fertig(&md);
    assert_eq!(anzahl(&md), 50);
    // 2. unchanged at the source: 304, the list stays, no error
    md.laden(true, |_| {}).unwrap();
    fertig(&md);
    assert_eq!((anzahl(&md), md.status()["zustand"].clone()), (json!(50), json!("aktiv")));
    // 3. a file import replaces the list: the next check asks without ETag and gets the list again (200)
    md.datei(csv(55).as_bytes()).unwrap();
    md.laden(true, |_| {}).unwrap();
    fertig(&md);
    // 4. active list damaged at start: back to the previous one, ETag forgotten, next check loads in full
    std::fs::write(dir.join("module-aktuell.json"), b"kaputt").unwrap();
    let (md2, ev) = Moduldaten::new(&dir, Box::new(Lokal(url)));
    assert!(ev.is_some());
    let md2 = std::sync::Arc::new(md2);
    md2.laden(true, |_| {}).unwrap();
    fertig(&md2);
    let s = seen.lock().unwrap().clone();
    assert_eq!(s, vec![None, Some("\"a\"".to_string()), None, None]);
    // a manual load ("Jetzt laden") always asks for the full list
    md2.laden(false, |_| {}).unwrap();
    fertig(&md2);
    assert_eq!(seen.lock().unwrap().last().cloned(), Some(None));
}

fn server_status(code: u16) -> String {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/liste.csv", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut rd = BufReader::new(s.try_clone().unwrap());
            let mut h = String::new();
            while rd.read_line(&mut h).unwrap_or(0) > 2 {
                h.clear();
            }
            let mut s = s;
            let _ = s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
        }
    });
    url
}

#[test]
fn refused_download_turns_auto_off_and_delete_removes_the_list() {
    let dir = tempdir();
    let md = std::sync::Arc::new(Moduldaten::new(&dir, Box::new(Lokal(server_status(403)))).0);
    md.datei(csv(20).as_bytes()).unwrap();
    md.set_auto(true);
    assert_eq!(md.status()["bestaetigt"], true);
    md.laden(true, |_| {}).unwrap();
    fertig(&md);
    let s = md.status();
    assert_eq!((s["gesperrt"].clone(), s["auto"].clone(), s["zustand"].clone()), (json!(true), json!(false), json!("aktiv")));
    // turned on again: checks at once
    md.set_auto(true);
    assert!(md.auto_faellig(mbp_core::util::unix_now()));
    assert_eq!(md.status()["gesperrt"], false);
    // delete: no list, no previous one, automatic update off
    md.datei(csv(21).as_bytes()).unwrap();
    md.loeschen().unwrap();
    let s = md.status();
    assert_eq!((s["zustand"].clone(), s["vorher"].clone(), s["auto"].clone()), (json!("leer"), json!(null), json!(false)));
    assert!(!dir.join("module-aktuell.json").exists() && !dir.join("module-vorher.json").exists());
}

/// Answers the requests in order with the given status codes; 200 carries `body` with ETag "a".
fn server_folge(codes: Vec<u16>, body: String) -> String {
    use std::io::{BufRead, BufReader, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/liste.csv", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for (s, code) in l.incoming().flatten().zip(codes) {
            let mut rd = BufReader::new(s.try_clone().unwrap());
            let mut h = String::new();
            while rd.read_line(&mut h).unwrap_or(0) > 2 {
                h.clear();
            }
            let inhalt = if code == 200 { body.as_str() } else { "" };
            let mut s = s;
            let _ = s.write_all(
                format!("HTTP/1.1 {code} X\r\nETag: \"a\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{inhalt}", inhalt.len()).as_bytes(),
            );
        }
    });
    url
}

#[test]
fn a_successful_direct_download_clears_the_refusal_notice() {
    let dir = tempdir();
    let md = std::sync::Arc::new(Moduldaten::new(&dir, Box::new(Lokal(server_folge(vec![403, 200, 403, 304], csv(30))))).0);
    let gesperrt = |md: &Moduldaten| md.status()["gesperrt"].clone();
    md.laden(false, |_| {}).unwrap();
    fertig(&md);
    assert_eq!(gesperrt(&md), true);
    // "load now" works again (200): the notice goes away at once
    md.laden(false, |_| {}).unwrap();
    fertig(&md);
    assert_eq!((gesperrt(&md), md.status()["aktiv"]["anzahl"].clone()), (json!(false), json!(30)));
    md.laden(false, |_| {}).unwrap();
    fertig(&md);
    assert_eq!(gesperrt(&md), true);
    // unchanged list (304) also proves the source answers again
    md.laden(true, |_| {}).unwrap();
    fertig(&md);
    assert_eq!((gesperrt(&md), md.status()["fehler"].clone()), (json!(false), json!(null)));
}
