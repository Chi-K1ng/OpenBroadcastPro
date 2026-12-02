//! Open Broadcast Pro: radio automation, live mixing and streaming.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod aac;
mod app;
mod config;
mod core;
mod decks;
mod demo;
mod dialogs;
mod dlg_edit;
mod dlg_more;
mod dsp;
mod encoder;
mod engine;
mod library;
mod mech_check;
mod net;
mod ogg;
mod pal;
mod sql;
mod panels;
mod playlist;
mod streams;
mod studio;
mod theme;
mod track;
mod tray;
mod widgets;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let shot = opt("--screenshot").map(PathBuf::from);
    let desktop = opt("--desktop").and_then(|s| s.parse::<usize>().ok());
    let size = opt("--size").and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))));
    let open = opt("--open");
    let checking = shot.is_some();
    // A check picture uses its own data folder and stays silent, so it never touches the studio.
    let dir = match opt("--data") {
        Some(d) => PathBuf::from(d),
        None if checking => std::env::temp_dir().join("open-broadcast-pro-check"),
        None => std::env::var("APPDATA").map(PathBuf::from).unwrap_or(std::env::temp_dir()).join("Open Broadcast Pro"),
    };
    // Settings and library from before the program was renamed move to the new folder.
    if !checking && opt("--data").is_none() && !dir.exists() {
        if let Some(old) = dir.parent().map(|p| p.join("Jorge Studio Broadcaster")).filter(|o| o.join("studio.json").exists()) {
            let _ = std::fs::rename(&old, &dir);
        }
    }
    if checking && opt("--data").is_none() {
        let _ = std::fs::remove_file(dir.join("studio.json"));
        let _ = std::fs::remove_file(dir.join("library.json"));
        let _ = std::fs::remove_file(dir.join("studio.bak"));
        let _ = std::fs::remove_file(dir.join("library.bak"));
    }
    let core = core::Core::start(dir, checking);
    if let Some(t) = opt("--theme").and_then(|t| t.parse::<usize>().ok()) {
        core.cfg.lock().theme = t.min(theme::THEMES.len() - 1);
    }
    let saved = core.cfg.lock().win;
    let (w, h) = size.or(if checking { None } else { saved }).unwrap_or((1272.0, 912.0));
    let mut vp = egui::ViewportBuilder::default()
        .with_title("Open Broadcast Pro")
        .with_app_id("open-broadcast-pro")
        .with_icon(tray::icon_data())
        .with_drag_and_drop(true)
        .with_min_inner_size([800.0, 560.0])
        .with_inner_size([w, h]);
    if checking {
        vp = vp.with_active(false);
        #[cfg(windows)]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else {
        vp = vp.with_clamp_size_to_monitor_size(true);
    }
    let options = eframe::NativeOptions { viewport: vp, centered: !checking, persist_window: false, ..Default::default() };
    eframe::run_native("Open Broadcast Pro", options, Box::new(move |cc| Ok(Box::new(app::Studio::new(cc, core, shot, desktop, open)))))
}
