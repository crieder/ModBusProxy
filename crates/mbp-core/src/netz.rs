//! Admin networks: who may operate (POST). An entry is a CIDR net ("192.168.1.0/24",
//! "fd00::/8") or, as in version 1.x, a text prefix of the address ("192.168.", "127.0.0.1").

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Environment variable that replaces the admin networks of file and settings.
pub const ENV: &str = "MBP_ADMIN_NETS";
const MAX_EINTRAEGE: usize = 32;

/// Address without the IPv4-mapped prefix ("::ffff:192.168.1.5" -> "192.168.1.5").
fn rein(peer: &str) -> &str {
    let p = peer.trim();
    p.strip_prefix("::ffff:").filter(|r| r.parse::<Ipv4Addr>().is_ok()).unwrap_or(p)
}

/// Net and prefix length from "a.b.c.d/n" or "x::/n".
fn cidr(s: &str) -> Option<(IpAddr, u32)> {
    let (ip, n) = s.trim().split_once('/')?;
    let ip: IpAddr = ip.trim().parse().ok()?;
    let n: u32 = n.trim().parse().ok()?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    (n <= max).then_some((ip, n))
}

fn in_netz(ip: IpAddr, net: IpAddr, n: u32) -> bool {
    match (ip, net) {
        (IpAddr::V4(a), IpAddr::V4(b)) => {
            let m = if n == 0 { 0 } else { u32::MAX << (32 - n) };
            u32::from(a) & m == u32::from(b) & m
        }
        (IpAddr::V6(a), IpAddr::V6(b)) => {
            let m = if n == 0 { 0 } else { u128::MAX << (128 - n) };
            u128::from(a) & m == u128::from(b) & m
        }
        _ => false,
    }
}

/// `peer` lies in one of the admin networks.
pub fn erlaubt(netze: &[String], peer: &str) -> bool {
    let p = rein(peer);
    let ip: Option<IpAddr> = p.parse().ok();
    netze.iter().any(|n| match cidr(n) {
        Some((net, len)) => ip.is_some_and(|ip| in_netz(ip, net, len)),
        None => !n.trim().is_empty() && p.starts_with(n.trim()),
    })
}

/// Checks and normalises a list of entries (settings page, environment).
pub fn pruefen<'a>(eintraege: impl IntoIterator<Item = &'a str>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for e in eintraege {
        let e = e.trim();
        if e.is_empty() {
            continue;
        }
        let ok = if e.contains('/') {
            cidr(e).is_some()
        } else {
            e.len() <= 45 && e.chars().all(|c| c.is_ascii_hexdigit() || c == '.' || c == ':')
        };
        if !ok {
            return Err(format!("Admin-Netz ungültig: {e}"));
        }
        if !out.iter().any(|x| x == e) {
            out.push(e.to_string());
        }
    }
    if out.is_empty() {
        return Err("mindestens ein Admin-Netz nötig".into());
    }
    if out.len() > MAX_EINTRAEGE {
        return Err(format!("höchstens {MAX_EINTRAEGE} Admin-Netze"));
    }
    Ok(out)
}

/// Entries from a request: JSON list of texts or one comma-separated text.
pub fn aus_wert(v: &serde_json::Value) -> Result<Vec<String>, String> {
    match v {
        serde_json::Value::String(s) => pruefen(s.split(',')),
        serde_json::Value::Array(a) if a.iter().all(|x| x.is_string()) => pruefen(a.iter().filter_map(|x| x.as_str())),
        _ => Err("admin_nets: Liste von Netzen".into()),
    }
}

/// Value of MBP_ADMIN_NETS (comma separated); `None` when unset or empty.
pub fn aus_umgebung(wert: Option<&str>) -> Option<Result<Vec<String>, String>> {
    let w = wert?.trim();
    (!w.is_empty()).then(|| pruefen(w.split(',')))
}

/// /24 net of an IPv4 address ("192.168.1.37" -> "192.168.1.0/24").
fn netz24(ip: Ipv4Addr) -> String {
    let [a, b, c, _] = ip.octets();
    format!("{a}.{b}.{c}.0/24")
}

/// IPv4 address of the interface with the default route (no packet is sent).
fn lokale_adresse() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

/// Suggested admin net for the first start: the /24 of the asking client, for a local
/// client (loopback) the /24 of the own interface; `None` if neither is IPv4.
pub fn vorschlag(peer: &str) -> Option<String> {
    match rein(peer).parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) if !ip.is_loopback() && !ip.is_unspecified() => Some(netz24(ip)),
        _ => lokale_adresse().map(netz24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn cidr_und_praefix() {
        let n = v(&["127.0.0.1", "192.168.1.0/24", "10."]);
        assert!(erlaubt(&n, "127.0.0.1"));
        assert!(erlaubt(&n, "192.168.1.200"));
        assert!(!erlaubt(&n, "192.168.2.1"));
        assert!(erlaubt(&n, "10.1.2.3"));
        assert!(erlaubt(&n, "::ffff:192.168.1.5"));
        assert!(!erlaubt(&n, "203.0.113.5"));
        assert!(erlaubt(&v(&["172.16.0.0/12"]), "172.31.255.1"));
        assert!(!erlaubt(&v(&["172.16.0.0/12"]), "172.32.0.1"));
        assert!(erlaubt(&v(&["0.0.0.0/0"]), "8.8.8.8"));
        assert!(erlaubt(&v(&["fd00::/8"]), "fd12::1"));
        assert!(!erlaubt(&v(&["fd00::/8"]), "127.0.0.1"));
        assert!(!erlaubt(&v(&[""]), "127.0.0.1"));
    }

    #[test]
    fn eintraege_pruefen() {
        assert_eq!(pruefen([" 127.0.0.1", "192.168.1.0/24", "127.0.0.1", ""]).unwrap(), v(&["127.0.0.1", "192.168.1.0/24"]));
        assert!(pruefen(["192.168.1.0/33"]).is_err());
        assert!(pruefen(["host.lan"]).is_err());
        assert!(pruefen([""]).is_err());
        assert_eq!(aus_umgebung(Some("127.0.0.1,192.168.1.")).unwrap().unwrap(), v(&["127.0.0.1", "192.168.1."]));
        assert!(aus_umgebung(Some("  ")).is_none());
        assert!(aus_umgebung(None).is_none());
        assert!(aus_umgebung(Some("x/y")).unwrap().is_err());
        assert_eq!(aus_wert(&serde_json::json!("127.0.0.1, 10.0.0.0/8")).unwrap(), v(&["127.0.0.1", "10.0.0.0/8"]));
        assert_eq!(aus_wert(&serde_json::json!(["192.168.1.0/24"])).unwrap(), v(&["192.168.1.0/24"]));
        assert!(aus_wert(&serde_json::json!([1])).is_err());
    }

    #[test]
    fn vorschlag_vom_client() {
        assert_eq!(vorschlag("192.168.1.37").as_deref(), Some("192.168.1.0/24"));
        assert_eq!(vorschlag("::ffff:172.20.3.9").as_deref(), Some("172.20.3.0/24"));
        // local client: own interface or nothing, never loopback
        assert!(vorschlag("127.0.0.1").is_none_or(|s| s.ends_with(".0/24") && !s.starts_with("127.")));
    }
}
