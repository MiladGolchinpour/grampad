use crate::plate::{self, Look};
use crate::guide::{Guide, Step, EDGE};
use crate::scale::{Unit, TRACE_SECS};
use crate::sensor::{Force, Link, Shared};
use crate::config;
use eframe::egui::{
    self, Align2, Color32, CursorGrab, FontData, FontDefinitions, FontFamily, FontId, Key, Pos2, Rect, Sense, Shape,
    Stroke, Vec2, ViewportCommand,
};
use std::path::PathBuf;
use std::sync::Arc;

// Bottle green and brass, like the case of an old balance.
const CASE: Color32 = Color32::from_rgb(15, 42, 36);
const CASE_LOW: Color32 = Color32::from_rgb(9, 29, 25);
const LINE: Color32 = Color32::from_rgb(38, 76, 66);
const PAPER: Color32 = Color32::from_rgb(244, 238, 220);
const MOSS: Color32 = Color32::from_rgb(150, 178, 160);
const BRASS: Color32 = Color32::from_rgb(240, 178, 62);
const RUST: Color32 = Color32::from_rgb(242, 110, 80);

pub struct Shot {
    pub path: PathBuf,
    pub at: f64,
}

pub struct App {
    link: Link,
    guide: Guide,
    load: Option<(f32, f32)>,
    log: Option<SessionLog>,
    unit: Unit,
    demo: bool,
    shot: Option<Shot>,
    shot_sent: bool,
    depth: f32,
    tilt: Vec2,
    touched_at: f64,
    locked: bool,
    calibrating: Option<String>,
    notice: Option<(String, f64)>,
    /// Simulator only: (seconds, key name) presses still to come, for checking the interface.
    script: Vec<(f64, String)>,
    on_disk_image: bool,
}

fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
fn digits(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, link: Link, demo: bool, shot: Option<Shot>, script: Vec<(f64, String)>) -> Self {
        let mut f = FontDefinitions::default();
        for (name, bytes) in [
            ("semi", &include_bytes!("../assets/Bricolage-SemiBold.ttf")[..]),
            ("extra", &include_bytes!("../assets/Bricolage-ExtraBold.ttf")[..]),
            ("mono", &include_bytes!("../assets/JetBrainsMono-ExtraBold.ttf")[..]),
        ] {
            f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
        }
        f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "semi".into());
        f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into());
        f.families.insert(FontFamily::Name("bold".into()), vec!["extra".into(), "semi".into()]);
        cc.egui_ctx.set_fonts(f);
        let (factor, unit) = if demo { (1.0, Unit::Gram) } else { config::load() };
        Self {
            link,
            guide: Guide::new(factor),
            load: None,
            log: if demo { None } else { SessionLog::open() },
            unit,
            demo,
            shot,
            shot_sent: false,
            depth: 0.0,
            tilt: Vec2::ZERO,
            touched_at: f64::MIN,
            locked: false,
            calibrating: None,
            notice: None,
            script,
            on_disk_image: cfg!(target_os = "macos") && std::env::current_exe().is_ok_and(|p| p.starts_with("/Volumes")),
        }
    }

    fn save(&mut self, now: f64) {
        if !self.demo && config::save(self.guide.scale.factor, self.unit).is_err() {
            self.notice = Some(("Settings could not be saved. They will last until you quit.".into(), now));
        }
    }

    fn set_lock(&mut self, ctx: &egui::Context, on: bool) {
        self.locked = on;
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(if on { CursorGrab::Locked } else { CursorGrab::None }));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(!on));
    }

    fn act(&mut self, ctx: &egui::Context, key: Key, now: f64, feels: bool) {
        match key {
            Key::Space if feels => self.guide.tare(),
            Key::U => {
                self.unit = self.unit.next();
                self.save(now);
            }
            Key::C if feels => {
                self.set_lock(ctx, false);
                self.calibrating = Some(String::new());
            }
            Key::L => {
                let on = !self.locked;
                self.set_lock(ctx, on);
            }
            Key::F => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Key::R => {
                self.guide.next();
                self.load = None;
            }
            Key::Escape => self.set_lock(ctx, false),
            _ => {}
        }
    }

    fn calibration_keys(&mut self, ctx: &egui::Context, now: f64) {
        let Some(mut text) = self.calibrating.take() else { return };
        let mut done = false;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Text(t) => {
                        for c in t.chars() {
                            let c = if c == ',' { '.' } else { c };
                            if text.len() < 7 && (c.is_ascii_digit() || (c == '.' && !text.contains('.'))) {
                                text.push(c);
                            }
                        }
                    }
                    egui::Event::Key { key: Key::Backspace, pressed: true, .. } => {
                        text.pop();
                    }
                    _ => {}
                }
            }
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            done = true;
        } else if ctx.input(|i| i.key_pressed(Key::Enter)) {
            match self.guide.calibrate(text.parse().unwrap_or(0.0)) {
                Ok(()) => {
                    self.save(now);
                    self.notice = Some(("Calibrated. This is remembered for next time.".into(), now));
                    done = true;
                }
                Err(why) => self.notice = Some((why.into(), now)),
            }
        }
        if !done {
            self.calibrating = Some(text);
        }
    }

    fn message(&self, s: &Shared, now: f64) -> (String, Color32) {
        if let Some((m, _)) = &self.notice {
            return (m.clone(), PAPER);
        }
        match s.force {
            Force::Looking => ("Looking for the trackpad".into(), MOSS),
            Force::NoPad => ("No trackpad to read".into(), RUST),
            Force::No | Force::Unitless if now - self.touched_at < 0.6 => {
                ("It sees the touch. It can't feel the weight.".into(), RUST)
            }
            Force::No => ("No force sensor in this trackpad. Put something on it and see.".into(), MOSS),
            Force::Unitless => ("This trackpad reports pressure without a unit, so it can't give a weight.".into(), MOSS),
            Force::Yes => match self.guide.step {
                Step::Asleep => ("Rest a fingertip on a marked spot".into(), PAPER),
                Step::Ready => ("Now put the object down".into(), BRASS),
                Step::Weighing => ("Weighing. Keep your finger down.".into(), PAPER),
                Step::Done(_) => ("Got it".into(), BRASS),
                Step::Alone => ("Take it off. Start with a fingertip on a marked spot.".into(), RUST),
                Step::Again => ("Lift the object and put it down again".into(), RUST),
                Step::Lost => ("Too quick. Keep your finger down until it says Got it.".into(), RUST),
            },
        }
    }

    fn hint(&self, s: &Shared) -> &'static str {
        if s.force != Force::Yes {
            return "";
        }
        match self.guide.step {
            Step::Asleep => "Finger first, then the object. Keep the finger down until it says Got it.",
            Step::Ready => "Keep your finger down until it says Got it.",
            Step::Weighing => "Let go of the object, not the trackpad.",
            Step::Done(_) => "You can lift everything now. It stays until the next object or R.",
            Step::Alone => "On its own, the trackpad cancels an object's weight. A resting fingertip stops that.",
            Step::Again => "The trackpad only feels a weight that lands while your finger is down.",
            Step::Lost => "About one second after you let go of the object is enough.",
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let s = self.link.lock().unwrap().clone();
        let feels = s.force == Force::Yes;

        if feels {
            let awake = s.last_frame.is_some_and(|f| f.elapsed().as_secs_f32() < 0.5);
            let touching: &[_] = if awake { &s.contacts } else { &[] };
            self.guide.update(now, s.grams, touching);
            if let Some(log) = self.log.as_mut() {
                log.line(now, &s, self.guide.step, self.guide.grams());
            }
        } else {
            self.guide.scale.show(now, 0.0);
        }
        if !s.contacts.is_empty() {
            self.touched_at = now;
        }
        if self.notice.as_ref().is_some_and(|n| now - n.1 > 4.0) {
            self.notice = None;
        }

        // Never leave the pointer stuck after switching to another window.
        if self.locked && !ctx.input(|i| i.focused) {
            self.set_lock(&ctx, false);
        }
        if self.calibrating.is_some() {
            self.calibration_keys(&ctx, now);
        } else {
            for key in [Key::Space, Key::U, Key::C, Key::L, Key::F, Key::R, Key::Escape] {
                if ctx.input(|i| i.key_pressed(key)) {
                    self.act(&ctx, key, now, feels);
                }
            }
        }

        let grams = if feels { self.guide.grams() } else { 0.0 };
        let want = if feels { 1.0 - (-(grams.max(0.0)) / 260.0).exp() } else { 0.0 };
        let ease = 1.0 - (-dt * 14.0).exp();
        self.depth += (want - self.depth) * ease;
        let finger = s.contacts.iter().find(|c| c.x < EDGE || c.x > 1.0 - EDGE).map(|c| (c.x, c.y));
        self.load = match (self.guide.step, s.centre, finger) {
            (Step::Weighing | Step::Done(_), Some(c), Some(f)) => self.guide.object_at(c, f).or(self.load),
            (Step::Weighing | Step::Done(_), _, _) => self.load,
            _ => None,
        };
        let lean = match (feels, self.load) {
            (true, Some((x, y))) => Vec2::new(x * 2.0 - 1.0, y * 2.0 - 1.0) * want,
            _ => Vec2::ZERO,
        };
        self.tilt += (lean - self.tilt) * ease;

        // Layout.
        let full = ui.max_rect();
        let p = ui.painter().clone();
        let mut bg = egui::Mesh::default();
        bg.colored_vertex(full.left_top(), CASE);
        bg.colored_vertex(full.right_top(), CASE);
        bg.colored_vertex(full.right_bottom(), CASE_LOW);
        bg.colored_vertex(full.left_bottom(), CASE_LOW);
        bg.add_triangle(0, 1, 2);
        bg.add_triangle(0, 2, 3);
        p.add(Shape::mesh(bg));

        let k = (full.height() / 780.0).min(full.width() / 1120.0).clamp(0.6, 2.2);
        let m = 30.0 * k;
        let inner = full.shrink(m);

        let name = p.text(inner.left_top(), Align2::LEFT_TOP, "grampad", bold(27.0 * k), PAPER);
        // Shown so that an older copy left open is easy to spot.
        p.text(name.right_bottom() + Vec2::new(9.0 * k, -5.0 * k), Align2::LEFT_BOTTOM, env!("CARGO_PKG_VERSION"), sans(15.0 * k), MOSS);
        if self.on_disk_image {
            p.text(name.left_bottom() + Vec2::new(0.0, 4.0 * k), Align2::LEFT_TOP, "Running from the disk image.\nDrag it to Applications.", sans(14.5 * k), RUST);
        }
        let (status, colour) = match s.force {
            Force::Yes => ("Force sensor found", BRASS),
            Force::Looking => ("Checking", MOSS),
            Force::Unitless => ("Pressure only, no weight", RUST),
            Force::No => ("No force sensor", RUST),
            Force::NoPad => ("No trackpad", RUST),
        };
        let r = p.text(inner.right_top(), Align2::RIGHT_TOP, status, bold(21.0 * k), colour);
        p.circle_filled(r.left_center() - Vec2::new(15.0 * k, 0.0), 5.5 * k, colour);
        if self.demo {
            p.text(Pos2::new(full.center().x, inner.top()), Align2::CENTER_TOP, "SIMULATED, NOT A REAL READING", bold(18.0 * k), RUST);
        }

        // The number is what people look at, so it gets most of the room.
        let text = self.unit.format(grams);
        let size = (full.height() * 0.335).min((full.width() - 2.0 * m) / (text.len().max(5) as f32 * 0.6 + 0.62));
        let mid = Pos2::new(full.center().x, inner.top() + 34.0 * k + size * 0.52);
        let colour = if !feels { PAPER.gamma_multiply(0.42) } else if self.guide.steady() { BRASS } else { PAPER };
        let num = p.layout_no_wrap(text, digits(size), colour);
        let unit = p.layout_no_wrap(self.unit.label().into(), bold(size * 0.27), if feels { MOSS } else { MOSS.gamma_multiply(0.55) });
        let gap = size * 0.07;
        let left = mid.x - (num.size().x + gap + unit.size().x) / 2.0;
        let num_h = num.size().y;
        let num_w = num.size().x;
        p.galley(Pos2::new(left, mid.y - num_h / 2.0), num, colour);
        let unit_y = mid.y + size * 0.36 - unit.size().y * 0.80;
        p.galley(Pos2::new(left + num_w + gap, unit_y), unit, MOSS);

        let line = Pos2::new(full.center().x, mid.y + size * 0.60);
        if let Some(text) = &self.calibrating {
            let caret = if (now * 2.0) as i64 % 2 == 0 { "|" } else { " " };
            p.text(line, Align2::CENTER_CENTER, format!("The object just weighed is really  {text}{caret}  grams"), bold(26.0 * k), BRASS);
            let hint = self.notice.as_ref().map(|n| n.0.as_str()).unwrap_or("Enter to save, Esc to cancel");
            p.text(line + Vec2::new(0.0, 28.0 * k), Align2::CENTER_CENTER, hint, sans(16.0 * k), MOSS);
        } else {
            let (msg, c) = self.message(&s, now);
            p.text(line, Align2::CENTER_CENTER, msg, bold(27.0 * k), c);
            p.text(line + Vec2::new(0.0, 28.0 * k), Align2::CENTER_CENTER, self.hint(&s), sans(16.0 * k), MOSS);
        }

        // Controls along the bottom, trace above them.
        let bar = Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 40.0 * k), inner.right_bottom());
        let buttons: [(Key, &str, &str, bool); 6] = [
            (Key::Space, "Space", "Zero", feels),
            (Key::U, "U", "Unit", true),
            (Key::C, "C", "Calibrate", feels),
            (Key::L, "L", if self.locked { "Free pointer" } else { "Lock pointer" }, true),
            (Key::R, "R", "Next object", true),
            (Key::F, "F", "Full screen", true),
        ];
        let mut x = bar.left();
        for (key, cap, label, on) in buttons {
            let fade = if on { 1.0 } else { 0.35 };
            let cap = p.layout_no_wrap(cap.into(), digits(14.0 * k), PAPER.gamma_multiply(fade));
            let label = p.layout_no_wrap(label.into(), sans(17.0 * k), PAPER.gamma_multiply(fade));
            let cap_box = Rect::from_min_size(Pos2::new(x, bar.center().y - 14.0 * k), Vec2::new(cap.size().x + 16.0 * k, 28.0 * k));
            let hit = Rect::from_min_max(cap_box.min, Pos2::new(cap_box.right() + 9.0 * k + label.size().x, cap_box.bottom()));
            let resp = ui.interact(hit.expand(4.0 * k), ui.id().with(key), if on && !self.locked { Sense::click() } else { Sense::hover() });
            let hot = on && !self.locked && resp.hovered();
            p.rect(cap_box, 6.0 * k, if hot { LINE } else { CASE_LOW }, Stroke::new(1.0, if hot { BRASS } else { LINE }), egui::StrokeKind::Inside);
            p.galley(cap_box.center() - cap.size() / 2.0, cap, PAPER);
            p.galley(Pos2::new(cap_box.right() + 9.0 * k, cap_box.center().y - label.size().y / 2.0), label, PAPER);
            if resp.clicked() && self.calibrating.is_none() {
                self.act(&ctx, key, now, feels);
            }
            x = hit.right() + 26.0 * k;
        }

        let trace = Rect::from_min_max(Pos2::new(inner.left(), bar.top() - 62.0 * k), Pos2::new(inner.right(), bar.top() - 14.0 * k));
        p.hline(trace.x_range(), trace.bottom(), Stroke::new(1.0, LINE));
        let top = self.guide.scale.trace.iter().map(|t| t.1).fold(50.0f32, f32::max) * 1.1;
        let pts: Vec<Pos2> = self
            .guide
            .scale
            .trace
            .iter()
            .map(|(t, g)| {
                let x = trace.right() - ((now - t) / TRACE_SECS) as f32 * trace.width();
                Pos2::new(x, trace.bottom() - (g / top).clamp(0.0, 1.0) * trace.height())
            })
            .collect();
        let ink = if feels { BRASS } else { RUST };
        if pts.len() > 1 {
            p.add(Shape::line(pts, Stroke::new(2.5 * k, ink)));
        }

        // The plate, with what is known about it on the left and past weights on the right.
        let stage = Rect::from_min_max(Pos2::new(inner.left(), line.y + 44.0 * k), Pos2::new(inner.right(), trace.top() - 8.0 * k));
        let side = 232.0 * k;
        let middle = stage.shrink2(Vec2::new(side, 0.0));
        let contacts: Vec<_> = s.contacts.iter().map(|c| (c.x, c.y)).collect();
        let load = self.load;
        let step = self.guide.step;
        plate::draw(&p, middle, &Look { aspect: s.aspect, depth: self.depth, tilt: self.tilt, accent: ink, feels, finger_spots: feels && matches!(step, Step::Asleep | Step::Alone), object_spot: feels && step == Step::Ready }, &contacts, load, now);

        let head = 17.0 * k;
        let mut y = stage.top() + 14.0 * k;
        p.text(Pos2::new(stage.left(), y), Align2::LEFT_TOP, "What this trackpad reports", bold(head), PAPER);
        y += 27.0 * k;
        for fact in &s.facts {
            let g = p.layout(fact.clone(), sans(14.5 * k), MOSS, side - 14.0 * k);
            let h = g.size().y;
            if y + h > stage.bottom() {
                break;
            }
            p.galley(Pos2::new(stage.left(), y), g, MOSS);
            y += h + 7.0 * k;
        }

        let right = stage.right();
        let mut y = stage.top() + 14.0 * k;
        p.text(Pos2::new(right, y), Align2::RIGHT_TOP, "Weighed", bold(head), PAPER);
        y += 27.0 * k;
        if self.guide.scale.history.is_empty() {
            p.text(Pos2::new(right, y), Align2::RIGHT_TOP, if feels { "Nothing yet" } else { "Nothing, it can't" }, sans(14.5 * k), MOSS);
        }
        for (i, g) in self.guide.scale.history.iter().enumerate() {
            let c = if i == 0 { PAPER } else { MOSS };
            p.text(Pos2::new(right, y), Align2::RIGHT_TOP, format!("{} {}", self.unit.format(*g), self.unit.label()), digits(if i == 0 { 22.0 } else { 16.0 } * k), c);
            y += if i == 0 { 31.0 } else { 23.0 } * k;
        }

        self.take_shot(&ctx, now);
        // Smooth while something is happening, nearly idle otherwise.
        let busy = grams.abs() > 0.0 || !s.contacts.is_empty() || self.depth > 0.004 || now - self.touched_at < TRACE_SECS || self.shot.is_some();
        ctx.request_repaint_after(std::time::Duration::from_millis(if busy { 8 } else { 100 }));
    }

    fn take_shot(&mut self, ctx: &egui::Context, now: f64) {
        let Some(shot) = &self.shot else { return };
        if !self.shot_sent && now >= shot.at {
            self.shot_sent = true;
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = image {
            let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let result = std::fs::File::create(&shot.path).map_err(|e| e.to_string()).and_then(|f| {
                let mut enc = png::Encoder::new(f, img.size[0] as u32, img.size[1] as u32);
                enc.set_color(png::ColorType::Rgba);
                enc.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())
            });
            if let Err(e) = result {
                eprintln!("Could not write {}: {e}", shot.path.display());
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

/// The last session's readings, kept on this computer so an odd result can be looked into.
struct SessionLog {
    file: std::io::BufWriter<std::fs::File>,
    lines: u32,
    frame: u64,
    step: Step,
}

impl SessionLog {
    fn open() -> Option<Self> {
        let folder = config::folder()?;
        std::fs::create_dir_all(&folder).ok()?;
        let path = folder.join("last-session.csv");
        // Opening the app again must not wipe the session someone wants looked at. A session with
        // only its two heading lines is not worth keeping.
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 400) {
            let _ = std::fs::rename(&path, folder.join("previous-session.csv"));
        }
        let mut file = std::io::BufWriter::new(std::fs::File::create(path).ok()?);
        let head = concat!("grampad ", env!("CARGO_PKG_VERSION"), "\nseconds,sensor_grams,shown_grams,step,plate,contacts_sum,plate_trusted,touches\n");
        std::io::Write::write_all(&mut file, head.as_bytes()).ok()?;
        Some(Self { file, lines: 0, frame: 0, step: Step::Asleep })
    }

    /// Every frame the trackpad sends, and every change of step.
    fn line(&mut self, now: f64, s: &Shared, step: Step, shown: f32) {
        use std::io::Write;
        // About ten minutes of touching.
        if (s.frames == self.frame && step == self.step) || self.lines >= 80_000 {
            return;
        }
        let _ = writeln!(self.file, "{now:.3},{:.1},{shown:.1},{step:?},{}", s.grams, s.detail);
        self.lines += 1;
        if self.lines % 30 == 0 || step != self.step || s.contacts.is_empty() {
            let _ = self.file.flush();
        }
        self.frame = s.frames;
        self.step = step;
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let now = ctx.input(|i| i.time);
        while self.demo && self.script.first().is_some_and(|k| now >= k.0) {
            let (_, name) = self.script.remove(0);
            if let Some(key) = Key::from_name(&name) {
                raw.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
            }
            if name.len() == 1 {
                raw.events.push(egui::Event::Text(name));
            }
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        CASE.to_normalized_gamma_f32()
    }
}
