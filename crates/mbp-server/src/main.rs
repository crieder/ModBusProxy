//! Headless server for Docker on the NAS: config from MBP_CONFIG (default /config/mbp.json).

use log::{LevelFilter, Log, Metadata, Record};

struct Logger(LevelFilter);

impl Log for Logger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= self.0
    }
    fn log(&self, r: &Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{} {} {}", mbp_core::util::now_text(), r.level(), r.args());
        }
    }
    fn flush(&self) {}
}

#[tokio::main]
async fn main() {
    let path = std::env::var("MBP_CONFIG").unwrap_or_else(|_| "/config/mbp.json".into());
    let cfg = match mbp_core::config::Config::load(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{} ERROR {e}", mbp_core::util::now_text());
            std::process::exit(2);
        }
    };
    let level = cfg.log_level.parse().unwrap_or(LevelFilter::Info);
    let _ = log::set_boxed_logger(Box::new(Logger(level)));
    log::set_max_level(level);
    log::info!("{} {} startet ({path})", mbp_core::edition::NAME, mbp_core::edition::VERSION);
    let app = match mbp_core::App::new(cfg) {
        Ok(a) => a,
        Err(e) => {
            log::error!("{e}");
            std::process::exit(2);
        }
    };
    let bind = app.cfg.bind.clone();
    let mut jobs = vec![app.start().await, mbp_web::serve(app.clone(), format!("{bind}:{}", app.cfg.status_port), false).await];
    if let Some(p) = app.cfg.ui_port {
        jobs.push(mbp_web::serve(app.clone(), format!("{bind}:{p}"), true).await);
    }
    if let Some(Err(e)) = jobs.into_iter().find(Result::is_err) {
        log::error!("{e}");
        std::process::exit(1);
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM");
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
    app.sichern();
    log::info!("beendet");
}
