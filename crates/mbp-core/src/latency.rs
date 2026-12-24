//! Rolling latency figures in ms: queue wait, device round trip, total per client request.

use std::collections::VecDeque;

use serde_json::{Map, Value, json};

use crate::util::round_to;

pub const KINDS: [&str; 4] = ["warten", "geraet", "gesamt_geraet", "gesamt_cache"];

pub struct Latency {
    v: [VecDeque<f64>; 4],
    n: usize,
}

impl Default for Latency {
    fn default() -> Self {
        Latency { v: Default::default(), n: 500 }
    }
}

impl Latency {
    pub fn add(&mut self, kind: &str, seconds: f64) {
        if let Some(i) = KINDS.iter().position(|k| *k == kind) {
            let d = &mut self.v[i];
            if d.len() == self.n {
                d.pop_front();
            }
            d.push_back(seconds * 1000.0);
        }
    }

    pub fn summary(&self) -> Value {
        let mut out = Map::new();
        let mut med = [None; 4];
        for (i, k) in KINDS.iter().enumerate() {
            let d = &self.v[i];
            if d.is_empty() {
                continue;
            }
            let mut s: Vec<f64> = d.iter().copied().collect();
            s.sort_by(f64::total_cmp);
            let n = s.len();
            med[i] = Some(s[n / 2]);
            out.insert(
                (*k).into(),
                json!({"n": n, "mittel": round_to(s.iter().sum::<f64>() / n as f64, 2), "median": round_to(s[n / 2], 2),
                       "p95": round_to(s[(n - 1).min((n as f64 * 0.95) as usize)], 2), "max": round_to(s[n - 1], 2)}),
            );
        }
        if let (Some(total), Some(dev)) = (med[2], med[1]) {
            out.insert("zusatz_proxy_ms".into(), json!(round_to(round_to(total, 2) - round_to(dev, 2), 2)));
        }
        Value::Object(out)
    }
}
