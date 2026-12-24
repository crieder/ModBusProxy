//! Simple log file `<id>.log`; at 5 MB it becomes `<id>.1.log` (one old file kept) and a new one starts.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};

const MAX_BYTES: u64 = 5 * 1024 * 1024;

struct FileLog {
    path: PathBuf,
    file: Mutex<Option<(File, u64)>>,
}

fn open(path: &Path) -> Option<(File, u64)> {
    let f = OpenOptions::new().create(true).append(true).open(path).ok()?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    Some((f, len))
}

impl Log for FileLog {
    fn enabled(&self, _: &Metadata) -> bool {
        true // filtered by log::max_level
    }

    fn log(&self, r: &Record) {
        let line = format!("{} {} {}\n", mbp_core::util::now_text(), r.level(), r.args());
        let mut g = self.file.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|(_, n)| *n >= MAX_BYTES) {
            *g = None; // close before renaming
            let _ = std::fs::rename(&self.path, self.path.with_extension("1.log"));
        }
        if g.is_none() {
            *g = open(&self.path);
        }
        if let Some((f, n)) = g.as_mut()
            && f.write_all(line.as_bytes()).is_ok()
        {
            *n += line.len() as u64;
        }
    }

    fn flush(&self) {
        if let Some((f, _)) = self.file.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = f.flush();
        }
    }
}

/// Installs the file logger for `path` (`<id>.log`) at level Info (the config level is set later with `log::set_max_level`).
pub fn init(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let path = path.to_path_buf();
    let file = Mutex::new(open(&path));
    if log::set_boxed_logger(Box::new(FileLog { path, file })).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}
