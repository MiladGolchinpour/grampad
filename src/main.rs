//! grampad: a scale made out of a trackpad, and an honest answer when it cannot be one.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod config;
mod guide;
mod hid;
mod plate;
mod scale;
mod sensor;

use eframe::egui;
use std::sync::{Arc, Mutex, OnceLock};

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("grampad\n\n  --demo force     simulate a trackpad that can weigh (labelled on screen)\n  --demo alone     the same, with fruit put down without a helping finger\n  --demo none      simulate one that cannot\n  --shot FILE.png  save a picture of the window and quit\n  --at SECONDS     when to take it (default 3)\n  --size WxH       window size\n  --keys T:KEY,..  press keys at set times (simulator only)\n\nSet GRAMPAD_LOG=1 to print every reading.");
        return Ok(());
    }
    let demo = after("--demo");
    let shot = after("--shot").map(|p| app::Shot { path: p.into(), at: after("--at").and_then(|s| s.parse().ok()).unwrap_or(3.0) });
    let size = after("--size")
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])))
        .unwrap_or([1120.0, 780.0]);

    // For example --keys 2:U,3:Space
    let script = after("--keys")
        .map(|s| s.split(',').filter_map(|k| k.split_once(':')).filter_map(|(t, k)| Some((t.parse().ok()?, k.to_string()))).collect())
        .unwrap_or_default();

    let link: sensor::Link = Arc::new(Mutex::new(sensor::Shared::default()));
    let ctx: Arc<OnceLock<egui::Context>> = Arc::default();
    let wake: Arc<dyn Fn() + Send + Sync> = {
        let ctx = ctx.clone();
        Arc::new(move || {
            if let Some(c) = ctx.get() {
                c.request_repaint();
            }
        })
    };
    match demo.as_deref() {
        Some(kind) => {
            use sensor::demo::Kind;
            let kind = match kind {
                "none" => Kind::NoForce,
                "alone" => Kind::Alone,
                _ => Kind::Finger,
            };
            sensor::demo::start(link.clone(), wake, kind)
        }
        None => sensor::start(link.clone(), wake),
    }

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("grampad")
            .with_inner_size(size)
            .with_min_inner_size([720.0, 520.0])
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "grampad",
        options,
        Box::new(move |cc| {
            let _ = ctx.set(cc.egui_ctx.clone());
            Ok(Box::new(app::App::new(cc, link, demo.is_some(), shot, script)))
        }),
    )
}
