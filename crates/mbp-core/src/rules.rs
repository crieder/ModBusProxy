//! Write allow-list and write-request parsing.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

fn default_fcs() -> Vec<u8> {
    vec![6, 16]
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WriteRule {
    #[serde(default)]
    pub unit: Option<u8>,
    #[serde(default = "default_fcs")]
    pub fc: Vec<u8>,
    pub address: u32,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub note: String,
}

impl WriteRule {
    pub fn covers(&self, unit: u8, fc: u8, addr: u32) -> bool {
        self.unit.is_none_or(|u| u == unit) && self.fc.contains(&fc) && self.address <= addr && addr < self.address + self.count
    }

    pub fn value_ok(&self, v: u16) -> bool {
        let mut x = v as i64;
        if self.signed && v >= 0x8000 {
            x -= 0x10000;
        }
        self.min.is_none_or(|m| x >= m) && self.max.is_none_or(|m| x <= m)
    }

    pub fn describe(&self) -> Value {
        let mut fcs = self.fc.clone();
        fcs.sort_unstable();
        json!({"unit": self.unit, "fc": fcs, "address": self.address, "count": self.count,
               "min": self.min, "max": self.max, "note": self.note})
    }
}

/// Every written register must be covered by a rule whose value range it meets.
pub fn write_allowed(rules: &[WriteRule], unit: u8, fc: u8, addr: u16, values: &[u16]) -> bool {
    !values.is_empty()
        && values
            .iter()
            .enumerate()
            .all(|(i, &v)| rules.iter().any(|r| r.covers(unit, fc, addr as u32 + i as u32) && r.value_ok(v)))
}

/// (address, values) of a write request PDU.
pub fn parse_write(fc: u8, pdu: &[u8]) -> Result<(u16, Vec<u16>), &'static str> {
    let u16_at = |i: usize| u16::from_be_bytes([pdu[i], pdu[i + 1]]);
    match fc {
        5 | 6 => {
            if pdu.len() != 5 {
                return Err("bad length");
            }
            let (addr, val) = (u16_at(1), u16_at(3));
            if fc == 5 && val != 0x0000 && val != 0xFF00 {
                return Err("bad coil value");
            }
            Ok((addr, vec![val]))
        }
        16 => {
            if pdu.len() < 6 {
                return Err("bad length");
            }
            let (addr, qty, nbytes) = (u16_at(1), u16_at(3) as usize, pdu[5] as usize);
            if !(1..=123).contains(&qty) || nbytes != 2 * qty || pdu.len() != 6 + nbytes {
                return Err("bad length");
            }
            Ok((addr, (0..qty).map(|i| u16_at(6 + 2 * i)).collect()))
        }
        15 => {
            if pdu.len() < 6 {
                return Err("bad length");
            }
            let (addr, qty, nbytes) = (u16_at(1), u16_at(3) as usize, pdu[5] as usize);
            if !(1..=1968).contains(&qty) || nbytes != qty.div_ceil(8) || pdu.len() != 6 + nbytes {
                return Err("bad length");
            }
            Ok((addr, (0..qty).map(|i| ((pdu[6 + i / 8] >> (i % 8)) & 1) as u16).collect()))
        }
        _ => Err("not a write"),
    }
}

/// Normal response a device would send for an accepted write.
pub fn write_ack(fc: u8, pdu: &[u8]) -> Vec<u8> {
    if fc == 15 || fc == 16 { pdu[..5].to_vec() } else { pdu.to_vec() }
}
