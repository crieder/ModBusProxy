//! Default build: no add-on.

use crate::config::Config;
use crate::erweiterung::Erweiterung;

/// Licence line of the build; `None` = the one of the free edition.
pub const LIZENZ: Option<&str> = None;

pub fn eingebaut(_cfg: &Config) -> Option<Box<dyn Erweiterung>> {
    None
}
