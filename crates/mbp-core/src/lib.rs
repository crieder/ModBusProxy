//! Core of the Modbus-TCP proxy: one persistent connection per device, many clients.
//!
//! Reads (FC 1-4) are cached briefly and coalesced, device requests run strictly one
//! at a time, writes (FC 5/6/15/16) pass only through an allow-list, the write switch
//! and the per-device write priority, and are logged. Clients are identified by their
//! source IP as smart-home systems; per system and device a client can be served
//! normally, cut off, or fed with plausible demo data.
//!
//! Builds may add one add-on through [`erweiterung::Erweiterung`]; the module `zusatz`
//! names it (the default build has none).

pub mod app;
pub mod charge;
pub mod config;
pub mod demo;
pub mod device;
pub mod edition;
pub mod erweiterung;
pub mod frame;
pub mod http;
pub mod latency;
pub mod moduldaten;
pub mod netz;
pub mod neue_version;
pub mod persist;
pub mod rules;
pub mod statistik;
pub mod stats;
pub mod systems;
pub mod util;

/// The one place that decides the add-on of a build.
#[cfg_attr(feature = "pro", path = "pro/mod.rs")]
#[cfg_attr(not(feature = "pro"), path = "ohne.rs")]
pub mod zusatz;

pub use app::App;
pub use device::{DevErr, Device};
