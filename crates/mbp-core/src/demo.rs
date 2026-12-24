//! Plausible fake register values. Spec per "unit:address": value | min/max(/period).

use std::collections::HashMap;
use std::time::Instant;

use serde::Deserialize;

use crate::frame::{EX_ILLEGAL_VALUE, exception_pdu, u16_at};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct DemoSpec {
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub period: Option<f64>,
}

pub struct Demo {
    spec: HashMap<(u8, u16), DemoSpec>,
    written: HashMap<(u8, u16), u16>,
    t0: Instant,
}

impl Demo {
    pub fn new(spec: &HashMap<String, DemoSpec>) -> Self {
        let mut s = HashMap::new();
        for (k, v) in spec {
            if let Some((u, a)) = k.split_once(':')
                && let (Ok(u), Ok(a)) = (u.trim().parse(), a.trim().parse())
            {
                s.insert((u, a), v.clone());
            }
        }
        Demo { spec: s, written: HashMap::new(), t0: Instant::now() }
    }

    pub fn value(&self, unit: u8, addr: u16) -> u16 {
        if let Some(v) = self.written.get(&(unit, addr)) {
            return *v;
        }
        let Some(s) = self.spec.get(&(unit, addr)) else { return 0 };
        let v = match s.value {
            Some(v) => v,
            None => {
                let (lo, hi) = (s.min.unwrap_or(0.0), s.max.unwrap_or(100.0));
                let period = s.period.unwrap_or(900.0);
                let phase = ((unit as u32 * 7 + addr as u32) % 97) as f64;
                let t = self.t0.elapsed().as_secs_f64() + phase * 9.0;
                lo + (hi - lo) * (0.5 + 0.5 * (2.0 * std::f64::consts::PI * t / period).sin())
            }
        };
        (v.round() as i64 & 0xFFFF) as u16
    }

    pub fn read(&self, unit: u8, pdu: &[u8]) -> Vec<u8> {
        let fc = pdu[0];
        let (addr, qty) = (u16_at(pdu, 1), u16_at(pdu, 3));
        if fc == 1 || fc == 2 {
            if !(1..=2000).contains(&qty) {
                return exception_pdu(fc, EX_ILLEGAL_VALUE);
            }
            let mut out = vec![0u8; (qty as usize).div_ceil(8)];
            for i in 0..qty as usize {
                if self.value(unit, addr.wrapping_add(i as u16)) != 0 {
                    out[i / 8] |= 1 << (i % 8);
                }
            }
            let mut r = vec![fc, out.len() as u8];
            r.extend(out);
            return r;
        }
        if !(1..=125).contains(&qty) {
            return exception_pdu(fc, EX_ILLEGAL_VALUE);
        }
        let mut r = vec![fc, (2 * qty) as u8];
        for i in 0..qty {
            r.extend_from_slice(&self.value(unit, addr.wrapping_add(i)).to_be_bytes());
        }
        r
    }

    pub fn write(&mut self, unit: u8, addr: u16, values: &[u16]) {
        for (i, v) in values.iter().enumerate() {
            self.written.insert((unit, addr.wrapping_add(i as u16)), *v);
        }
    }
}
