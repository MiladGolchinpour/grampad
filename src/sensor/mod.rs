//! What the app needs from a trackpad, whatever the operating system.
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod windows;
pub mod demo;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub id: i32,
    /// 0..1 from the left edge.
    pub x: f32,
    /// 0..1 from the edge nearest the screen.
    pub y: f32,
    /// This contact's share of the force, where the trackpad gives one.
    pub grams: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Force {
    #[default]
    Looking,
    /// The trackpad measures force in grams.
    Yes,
    #[cfg_attr(not(windows), allow(dead_code))]
    /// The trackpad reports pressure but without a unit, so it cannot be a weight.
    Unitless,
    /// The trackpad has no force sensor to read.
    No,
    /// No trackpad this app can talk to.
    NoPad,
}

#[derive(Clone, Debug, Default)]
pub struct Shared {
    pub force: Force,
    /// Plain-language findings, shown in the "what this trackpad reports" panel.
    pub facts: Vec<String>,
    /// Width divided by height.
    pub aspect: f32,
    pub contacts: Vec<Contact>,
    /// Total grams on the pad, straight from the sensor.
    pub grams: f32,
    /// Where the load sits, 0..1.
    pub centre: Option<(f32, f32)>,
    pub last_frame: Option<Instant>,
    pub frames: u64,
    /// The driver's own words about this frame, for the session log.
    pub detail: String,
}

pub type Link = Arc<Mutex<Shared>>;

/// Start reading the trackpad. `wake` is called whenever there is something new to draw.
pub fn start(link: Link, wake: Arc<dyn Fn() + Send + Sync>) {
    link.lock().unwrap().aspect = 1.6;
    #[cfg(target_os = "macos")]
    mac::start(link, wake);
    #[cfg(windows)]
    windows::start(link, wake);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = wake;
        let mut s = link.lock().unwrap();
        s.force = Force::NoPad;
        s.facts = vec!["This system is not supported yet. grampad reads trackpads on macOS and Windows.".into()];
    }
}
