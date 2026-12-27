//! Draws the trackpad as a plate that sinks and tilts under the load.
use eframe::egui::{self, epaint::Vertex, Color32, Mesh, Pos2, Rect, Shape, Stroke, Vec2};

pub struct Look {
    pub aspect: f32,
    /// 0 = empty, 1 = as deep as it is drawn.
    pub depth: f32,
    /// Tilt towards the load, -1..1 on each axis.
    pub tilt: Vec2,
    pub accent: Color32,
    pub feels: bool,
    /// Show where the helping finger goes.
    pub finger_spots: bool,
    /// Show where the object goes.
    pub object_spot: bool,
}

struct Camera {
    centre: Pos2,
    scale: f32,
}

impl Camera {
    /// x to the right, y towards the viewer, z up.
    fn project(&self, x: f32, y: f32, z: f32) -> Pos2 {
        let (sin, cos) = 0.98f32.sin_cos();
        let up = z * cos - y * sin;
        let away = -y * cos - z * sin;
        let k = 5.2 / (5.2 + away);
        self.centre + Vec2::new(x * k, -up * k) * self.scale
    }
}

fn outline(hw: f32, hh: f32, r: f32) -> Vec<(f32, f32)> {
    let mut v = Vec::with_capacity(40);
    for (cx, cy, start) in [(hw - r, hh - r, 0.0f32), (-hw + r, hh - r, 90.0), (-hw + r, -hh + r, 180.0), (hw - r, -hh + r, 270.0)] {
        for i in 0..=9 {
            let a = (start + i as f32 * 10.0).to_radians();
            v.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    v
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

fn fan(centre: Pos2, mid: Color32, rim: &[(Pos2, Color32)]) -> Shape {
    let mut m = Mesh::default();
    m.vertices.push(Vertex { pos: centre, uv: egui::epaint::WHITE_UV, color: mid });
    for (p, c) in rim {
        m.vertices.push(Vertex { pos: *p, uv: egui::epaint::WHITE_UV, color: *c });
    }
    let n = rim.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    Shape::mesh(m)
}

pub fn draw(p: &egui::Painter, area: Rect, look: &Look, contacts: &[(f32, f32)], load: Option<(f32, f32)>, time: f64) {
    let hh = 1.0;
    let hw = look.aspect * hh;
    let scale = (area.width() / (hw * 2.72)).min(area.height() / 2.2);
    let cam = Camera { centre: area.center() - Vec2::new(0.0, area.height() * 0.05), scale };

    // The case around the plate.
    let well = outline(hw + 0.075, hh + 0.075, 0.2);
    let rim_well: Vec<_> = well.iter().map(|&(x, y)| cam.project(x, y, 0.02)).collect();
    p.add(Shape::convex_polygon(rim_well.clone(), Color32::from_rgb(5, 17, 15), Stroke::NONE));

    let sink = look.depth * 0.30;
    let height = |x: f32, y: f32| -sink + (-look.tilt.x * x / hw - look.tilt.y * y / hh) * 0.13;
    let edge = outline(hw, hh, 0.15);
    let top: Vec<Pos2> = edge.iter().map(|&(x, y)| cam.project(x, y, height(x, y))).collect();
    let bottom: Vec<Pos2> = edge.iter().map(|&(x, y)| cam.project(x, y, height(x, y) - 0.10)).collect();

    // Thickness: a quad per edge segment, near ones catch light.
    let n = edge.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let near = (edge[i].1 + edge[j].1) / (2.0 * hh);
        if near < 0.0 {
            continue;
        }
        let c = mix(Color32::from_rgb(24, 58, 50), Color32::from_rgb(120, 146, 130), near * 0.8);
        p.add(Shape::convex_polygon(vec![top[i], top[j], bottom[j], bottom[i]], c, Stroke::NONE));
    }

    // Top face, darker as it drops into the case.
    let light = 1.0 - look.depth * 0.35;
    let shade = |x: f32, y: f32| {
        let t = 0.5 + 0.25 * (-x / hw) + 0.35 * (-y / hh);
        let c = mix(Color32::from_rgb(150, 172, 154), Color32::from_rgb(222, 228, 208), t);
        mix(Color32::from_rgb(30, 62, 54), c, light)
    };
    let rim: Vec<_> = edge.iter().zip(&top).map(|(&(x, y), &q)| (q, shade(x, y))).collect();
    p.add(fan(cam.project(0.0, 0.0, height(0.0, 0.0)), shade(0.0, 0.0), &rim));
    p.add(Shape::closed_line(top, Stroke::new(1.5, Color32::from_rgb(240, 240, 222).gamma_multiply(0.75))));

    let ring = |cx: f32, cy: f32, r: f32| -> Vec<Pos2> {
        (0..56)
            .map(|i| {
                let a = i as f32 / 56.0 * std::f32::consts::TAU;
                let (x, y) = ((cx + r * a.cos()).clamp(-hw, hw), (cy + r * a.sin()).clamp(-hh, hh));
                cam.project(x, y, height(x, y) + 0.004)
            })
            .collect()
    };
    let to_plate = |(x, y): (f32, f32)| ((x * 2.0 - 1.0) * hw, (y * 2.0 - 1.0) * hh);
    let ink = Color32::from_rgb(16, 44, 38);

    if let (true, Some(l)) = (look.feels, load) {
        // Contour lines spread with the weight, like a dent on a map.
        let (cx, cy) = to_plate(l);
        let reach = 0.22 + look.depth * 1.05;
        for i in (1..=7).rev() {
            let t = i as f32 / 7.0;
            let r = reach * t;
            p.add(Shape::convex_polygon(ring(cx, cy, r), look.accent.gamma_multiply(0.10 + 0.05 * look.depth), Stroke::NONE));
            p.add(Shape::closed_line(ring(cx, cy, r), Stroke::new(1.4, ink.gamma_multiply(0.62 * (1.15 - t)))));
        }
        p.add(Shape::convex_polygon(ring(cx, cy, 0.05), ink, Stroke::NONE));
    } else {
        for &c in contacts {
            let (cx, cy) = to_plate(c);
            // A touch without force: a flat marker that never spreads.
            let pulse = 0.5 + 0.5 * (time as f32 * 3.0).sin();
            p.add(Shape::convex_polygon(ring(cx, cy, 0.13), look.accent.gamma_multiply(0.85), Stroke::NONE));
            p.add(Shape::closed_line(ring(cx, cy, 0.19 + 0.02 * pulse), Stroke::new(2.0, look.accent)));
        }
    }

    let dashed = |shape: Vec<Pos2>, strength: f32| {
        for i in (0..shape.len()).step_by(2) {
            p.line_segment([shape[i], shape[(i + 1) % shape.len()]], Stroke::new(2.5, ink.gamma_multiply(strength)));
        }
    };
    let pulse = 0.55 + 0.35 * (time as f32 * 3.0).sin();
    if look.finger_spots {
        for x in [0.11, 0.89] {
            let (cx, cy) = to_plate((x, 0.76));
            p.add(Shape::convex_polygon(ring(cx, cy, 0.15), look.accent.gamma_multiply(pulse), Stroke::NONE));
            dashed(ring(cx, cy, 0.2), 0.9);
        }
    }
    if look.object_spot {
        dashed(ring(0.0, 0.0, 0.62), pulse);
    }

    // The laptop deck, drawn last so the plate disappears behind it as it sinks.
    let outer: Vec<Pos2> = outline(hw + 0.27, hh + 0.21, 0.3).iter().map(|&(x, y)| cam.project(x, y, 0.02)).collect();
    let mut deck = Mesh::default();
    for i in 0..rim_well.len() {
        let near = (well[i].1 / hh * 0.5 + 0.5).clamp(0.0, 1.0);
        let c = mix(Color32::from_rgb(26, 62, 53), Color32::from_rgb(40, 84, 72), near);
        deck.colored_vertex(rim_well[i], c);
        deck.colored_vertex(outer[i], c);
    }
    let n = rim_well.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        deck.add_triangle(2 * i, 2 * i + 1, 2 * j);
        deck.add_triangle(2 * j, 2 * i + 1, 2 * j + 1);
    }
    p.add(Shape::mesh(deck));
    p.add(Shape::closed_line(rim_well, Stroke::new(1.5, Color32::from_rgb(74, 122, 106))));
    p.add(Shape::closed_line(outer, Stroke::new(1.0, Color32::from_rgb(52, 98, 85))));
}
