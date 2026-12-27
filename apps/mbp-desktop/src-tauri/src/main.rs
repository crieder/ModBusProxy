//! MBP desktop (Windows): runs the proxy in this process, shows the control page in a window and sits in the
//! tray. Closing the window hides it, the proxy keeps running.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod logfile;
mod seite;
mod server;
mod texte;

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mbp_core::edition;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::Color;
use tauri::{AppHandle, Manager, RunEvent, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_window_state::StateFlags;
use texte::{t, tn};

const MAIN: &str = "main";
/// small window: name, version, license, third-party licenses, privacy
const INFO: &str = "info";
/// third-party licenses, shipped as a resource (tauri.conf.json)
const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";
/// privacy policy on the control page (relative to its root URL)
const PRIVACY_PATH: &str = "info#datenschutz";
/// Autostart argument: start in the tray without showing the window
const ARG_TRAY: &str = "--tray";
const WINDOW_SIZE: (f64, f64) = (1280.0, 860.0);
const WINDOW_MIN: (f64, f64) = (440.0, 420.0);
/// WebView2 start options for every window. Own options replace Tauri's (wry) default completely, so
/// its defaults (`--disable-features` list, autoplay) are carried along, one single `--disable-features` (only the last one
/// counts). No component downloads and no background requests to Microsoft servers; runtime updates
/// still come from the Windows Edge update service. All windows must use the same options, otherwise
/// a second window cannot share the WebView2 environment.
const WEBVIEW_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --disable-component-update --disable-background-networking";
const INFO_SIZE: (f64, f64) = (440.0, 440.0);
/// --bg of base.css, light and dark: window background before the page paints
const BG_LIGHT: Color = Color(0xf4, 0xf6, 0xf9, 0xff);
const BG_DARK: Color = Color(0x08, 0x0d, 0x22, 0xff);
const LOAD_TIMEOUT: Duration = Duration::from_secs(15);
const TOOLTIP_EVERY: Duration = Duration::from_secs(5);
/// desktop.json key: the one-time "runs on in the tray" notice was shown
const FLAG_TRAY_NOTICE: &str = "tray_hinweis_gezeigt";
/// saved by the window-state plugin; visibility stays ours (--tray)
const WINDOW_FLAGS: StateFlags = StateFlags::SIZE.union(StateFlags::POSITION).union(StateFlags::MAXIMIZED);

enum Phase {
    Starting,
    Ready(server::Server),
    Failed(server::StartFehler),
}

struct Shared {
    phase: Mutex<Phase>,
    /// start attempt counter: a timeout only applies to its own attempt
    attempt: AtomicU64,
}

fn shared(app: &AppHandle) -> tauri::State<'_, Shared> {
    app.state::<Shared>()
}

fn eval(app: &AppHandle, script: &str) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.eval(script);
    }
}

/// Start window never larger than the work area (without the taskbar) and fully inside it: otherwise
/// buttons at the bottom sit behind the taskbar on small screens (G241). A maximized window stays as it is.
fn in_arbeitsbereich(w: &tauri::WebviewWindow) {
    if w.is_maximized().unwrap_or(false) {
        return;
    }
    let Some(m) = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten()) else { return };
    let a = m.work_area();
    let (Ok(aussen), Ok(innen), Ok(pos)) = (w.outer_size(), w.inner_size(), w.outer_position()) else { return };
    let (bw, bh) = (aussen.width.min(a.size.width), aussen.height.min(a.size.height));
    if (bw, bh) != (aussen.width, aussen.height) {
        let _ = w.set_size(tauri::PhysicalSize::new(innen.width.saturating_sub(aussen.width - bw), innen.height.saturating_sub(aussen.height - bh)));
    }
    let max_x = a.position.x + (a.size.width - bw) as i32;
    let max_y = a.position.y + (a.size.height - bh) as i32;
    let (x, y) = (pos.x.clamp(a.position.x, max_x), pos.y.clamp(a.position.y, max_y));
    if (x, y) != (pos.x, pos.y) {
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn tooltip_text(app: &AppHandle) -> String {
    match &*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner()) {
        Phase::Starting => t("tooltip_start"),
        Phase::Failed(_) => t("tooltip_fehler"),
        Phase::Ready(s) => match s.counts() {
            (_, bad) if bad > 0 => tn("tooltip_stoerung", bad),
            (ok, _) => tn("tooltip_verbunden", ok),
        },
    }
}

fn update_tooltip(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(edition::ID) {
        let _ = tray.set_tooltip(Some(tooltip_text(app)));
    }
}

fn control_url(app: &AppHandle) -> Option<String> {
    match &*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner()) {
        Phase::Ready(s) => Some(s.url.clone()),
        _ => None,
    }
}

fn navigate(app: &AppHandle, url: &str) {
    if let (Some(w), Ok(u)) = (app.get_webview_window(MAIN), url.parse()) {
        let _ = w.navigate(u);
    }
}

/// Starts (or restarts after a failure) the in-process server; the loading page shows the progress.
/// On a retry the error page stays (its main button reads "Startet …") until the new result is there.
fn launch(app: &AppHandle, retrying: bool) {
    let n = {
        let sh = shared(app);
        *sh.phase.lock().unwrap_or_else(|e| e.into_inner()) = Phase::Starting;
        sh.attempt.fetch_add(1, Ordering::SeqCst) + 1
    };
    if !retrying {
        eval(app, &seite::show(&t("laden"), false));
    }
    update_tooltip(app);
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = server::start().await;
        let url = {
            let sh = shared(&h);
            let mut phase = sh.phase.lock().unwrap_or_else(|e| e.into_inner());
            match result {
                Ok(s) => {
                    let url = s.url.clone();
                    *phase = Phase::Ready(s);
                    Some(url)
                }
                Err(e) => {
                    *phase = Phase::Failed(e);
                    None
                }
            }
        };
        match url {
            Some(u) => navigate(&h, &u),
            None => {
                let script = match &*shared(&h).phase.lock().unwrap_or_else(|e| e.into_inner()) {
                    Phase::Failed(e) => {
                        log::error!("{}", e.text);
                        seite::show_failed(Some(e))
                    }
                    _ => seite::show_failed(None),
                };
                eval(&h, &script);
                show_main(&h); // an error is always shown, also after a start in the tray
            }
        }
        update_tooltip(&h);
    });
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LOAD_TIMEOUT).await;
        let sh = shared(&h);
        let late = sh.attempt.load(Ordering::SeqCst) == n && matches!(*sh.phase.lock().unwrap_or_else(|e| e.into_inner()), Phase::Starting);
        if late {
            eval(&h, &seite::show(&t("laden_fehler"), true));
        }
    });
}

/// The loading page reports that it is ready: show the error, open the control page or keep waiting.
fn answer(app: &AppHandle) {
    if let Some(u) = control_url(app) {
        navigate(app, &u);
        return;
    }
    let script = match &*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner()) {
        Phase::Failed(e) => Some(seite::show_failed(Some(e))),
        _ => None,
    };
    if let Some(s) = script {
        eval(app, &s);
    }
}

/// [Erneut versuchen] on the loading page: open the control page if it is up, otherwise start again.
fn retry(app: &AppHandle) {
    if let Some(u) = control_url(app) {
        navigate(app, &u);
        return;
    }
    let failed = matches!(*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner()), Phase::Failed(_));
    if failed {
        launch(app, true);
    } else {
        eval(app, &seite::show(&t("laden"), false)); // still starting: keep waiting
    }
}

/// Version as shown, like the client's: "2.0.0-beta.1" → "2.0.0 Beta 1".
pub fn version_anzeige(version: &str) -> String {
    match version.split_once('-') {
        Some((n, stufe)) => {
            let mut c = stufe.chars();
            let s: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
            format!("{n} {}", s.replace('.', " "))
        }
        None => version.to_string(),
    }
}

/// Quit, asking first while systems are connected to the proxy.
fn quit(app: &AppHandle) {
    let ask = matches!(&*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner()), Phase::Ready(s) if s.has_clients());
    if !ask {
        app.exit(0);
        return;
    }
    let h = app.clone();
    app.dialog()
        .message(t("beenden_frage"))
        .title(edition::NAME)
        .buttons(MessageDialogButtons::OkCancelCustom(t("beenden_ja"), t("beenden_nein")))
        .show(move |yes| {
            if yes {
                h.exit(0);
            }
        });
}

fn set_background(w: &tauri::WebviewWindow) {
    let dark = matches!(w.theme(), Ok(Theme::Dark));
    let _ = w.set_background_color(Some(if dark { BG_DARK } else { BG_LIGHT }));
}

fn open_file(path: &std::path::Path) {
    if let Err(e) = std::process::Command::new("explorer").arg(path).spawn() {
        log::warn!("{}: {e}", path.display());
    }
}

/// The config file opens in the Windows editor (a .json may have no or an unsuitable default app).
fn edit_file(path: &std::path::Path) {
    if let Err(e) = std::process::Command::new("notepad.exe").arg(path).spawn() {
        log::warn!("{}: {e}", path.display());
    }
}

/// Privacy policy lives only on the control page: open it there in the main window and bring that to the front.
fn show_privacy(app: &AppHandle) {
    if let Some(u) = control_url(app) {
        navigate(app, &format!("{u}{PRIVACY_PATH}"));
    }
    show_main(app);
}

/// Info window from the tray (legal requirement): opens once, a second click brings it to the front.
fn show_info(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(INFO) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let Ok(url) = seite::info_url().parse() else { return };
    let h = app.clone();
    let built = WebviewWindowBuilder::new(app, INFO, WebviewUrl::External(url))
        .additional_browser_args(WEBVIEW_ARGS)
        .title(t("info_titel"))
        .inner_size(INFO_SIZE.0, INFO_SIZE.1)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .center()
        .on_navigation(move |url| {
            match url.host_str() {
                Some(seite::NOTICES_HOST) => match h.path().resource_dir() {
                    Ok(dir) => open_file(&dir.join(NOTICES)),
                    Err(e) => log::warn!("{NOTICES}: {e}"),
                },
                Some(seite::PRIVACY_HOST) => {
                    let h = h.clone();
                    tauri::async_runtime::spawn(async move { show_privacy(&h) });
                }
                _ => return true,
            }
            false
        })
        .build();
    match built {
        Ok(w) => set_background(&w),
        Err(e) => log::warn!("Info: {e}"),
    }
}

fn on_close(w: &tauri::Window) {
    // after a failed start nothing runs: closing the window ends the app instead of a silent tray process
    if matches!(*shared(w.app_handle()).phase.lock().unwrap_or_else(|e| e.into_inner()), Phase::Failed(_)) {
        w.app_handle().exit(0);
        return;
    }
    let _ = w.hide();
    if !server::flag(FLAG_TRAY_NOTICE) {
        server::set_flag(FLAG_TRAY_NOTICE);
        let _ = w.app_handle().notification().builder().title(edition::NAME).body(t("tray_hinweis")).show();
    }
}

fn autostart_on(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Tray icon from the small version only, in the size Windows uses at the current scaling
/// (16 px at 100 %, 20 at 125 %, 24 at 150 %, 32 from 200 %), so nothing is scaled.
fn tray_png(app: &AppHandle) -> &'static [u8] {
    let scale = app.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
    match scale {
        s if s >= 2.0 => include_bytes!("../icons/tray-32.png"),
        s if s >= 1.5 => include_bytes!("../icons/tray-24.png"),
        s if s >= 1.25 => include_bytes!("../icons/tray-20.png"),
        _ => include_bytes!("../icons/tray-16.png"),
    }
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", t("menu_oeffnen"), true, None::<&str>)?;
    let browser = MenuItem::with_id(app, "browser", t("menu_browser"), true, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "autostart", t("menu_autostart"), true, autostart_on(app), None::<&str>)?;
    let info = MenuItem::with_id(app, "info", t("menu_info"), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", t("menu_beenden"), true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &browser, &PredefinedMenuItem::separator(app)?, &auto, &PredefinedMenuItem::separator(app)?, &info, &quit_item],
    )?;
    let check = auto.clone();
    let mut b = TrayIconBuilder::with_id(edition::ID)
        .tooltip(tooltip_text(app))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "open" => show_main(app),
            "browser" => {
                if let Some(u) = control_url(app)
                    && let Err(e) = std::process::Command::new("explorer").arg(&u).spawn()
                {
                    log::warn!("Browser: {e}");
                }
            }
            "autostart" => {
                let al = app.autolaunch();
                let r = if autostart_on(app) { al.disable() } else { al.enable() };
                if let Err(e) = r {
                    log::warn!("Autostart nicht änderbar: {e}");
                }
                let _ = check.set_checked(autostart_on(app)); // always show the real state
            }
            "info" => show_info(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Ok(icon) = tauri::image::Image::from_bytes(tray_png(app)) {
        b = b.icon(icon);
    }
    b.build(app)?;
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TOOLTIP_EVERY).await;
            update_tooltip(&h);
        }
    });
    Ok(())
}

fn main() {
    let in_tray = std::env::args().any(|a| a == ARG_TRAY);
    tauri::Builder::default()
        // must be the first plugin: a second start only brings this window to the front
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![ARG_TRAY])))
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(WINDOW_FLAGS).with_denylist(&[INFO]).build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Shared { phase: Mutex::new(Phase::Starting), attempt: AtomicU64::new(0) })
        .setup(move |app| {
            let h = app.handle().clone();
            let w = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::External(seite::data_url().parse()?))
                .additional_browser_args(WEBVIEW_ARGS)
                .title(edition::NAME)
                .inner_size(WINDOW_SIZE.0, WINDOW_SIZE.1)
                .min_inner_size(WINDOW_MIN.0, WINDOW_MIN.1)
                // marks this window as the server app itself: only here does the control page offer
                // [Einstellungsdatei öffnen] (the client also runs WebView2 but cannot open the file)
                .initialization_script("window.__MBP_APP__ = true;")
                .center()
                .visible(false)
                .on_navigation(move |url| {
                    // only the host decides (seite::ziel); the files opened always come from the program
                    match seite::ziel(url) {
                        // the loading page is ready: answer with the current state (a start can be over
                        // before the page has loaded, its result would otherwise be lost)
                        seite::Ziel::Bereit => {
                            let h = h.clone();
                            tauri::async_runtime::spawn(async move { answer(&h) });
                            false
                        }
                        seite::Ziel::Erneut => {
                            let h = h.clone();
                            tauri::async_runtime::spawn(async move { retry(&h) });
                            false
                        }
                        seite::Ziel::Protokoll => {
                            open_file(&server::log_path());
                            false
                        }
                        seite::Ziel::Einstellungen => {
                            edit_file(&server::config_path());
                            false
                        }
                        seite::Ziel::Weiter => true,
                    }
                })
                .build()?;
            set_background(&w);
            in_arbeitsbereich(&w);
            tray(app.handle())?;
            if !in_tray {
                show_main(app.handle());
            }
            launch(app.handle(), false);
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e
                && w.label() == MAIN
            {
                api.prevent_close();
                on_close(w);
            }
        })
        .build(tauri::generate_context!())
        .expect("Tauri-Start")
        .run(|app, ev| {
            if let RunEvent::Exit = ev
                && let Phase::Ready(s) = &*shared(app).phase.lock().unwrap_or_else(|e| e.into_inner())
            {
                s.shutdown();
            }
        });
}
