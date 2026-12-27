//! Turns what the trackpad reports into one weight that stays put.
//!
//! What the trackpad does, measured on a MacBook Pro with a real apple:
//!
//! - It only reports while it senses skin, fruit or something else that conducts.
//! - While a fingertip presses on it, it keeps an object's weight steady for as long as you like.
//! - The moment that finger lifts, it lets the weight leak away to nothing in half a second.
//! - It shares the force out between the things it sees, so when it sees the object as well as
//!   the finger, the finger's share can simply be taken away. Pressing harder or softer with the
//!   finger then makes no difference.
//! - An object it cannot see, like plastic, is added to the finger's share instead. Then the
//!   finger has to hold still, and what is added after that is the object.
//!
//! So a fingertip near the left or right edge always goes first, the weight shows live as soon
//! as the object lands, and once it has held still for a moment it is kept.
use crate::scale::Scale;
use crate::sensor::Contact;
use std::collections::VecDeque;

/// Contacts this close to the left or right edge are taken to be the helping finger.
pub const EDGE: f32 = 0.2;
/// Anything lighter than this is the finger moving, not an object.
const OBJECT: f32 = 8.0;
/// A finger pressing less than this is not holding the pad's zero still.
const PRESS: f32 = 2.0;
/// How long the reading has to hold still before it is kept, for an object the pad sees.
const STILL: f64 = 0.5;
/// The same, when the pad cannot see the object and the finger's own wobble is in the reading.
const STILL_UNSEEN: f64 = 0.75;
/// The shortest calm stretch that still counts when the finger is lifted early.
const QUICK: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing is touching, so the pad reports nothing.
    Asleep,
    /// A finger is on a marked spot. Waiting for the object.
    Ready,
    /// The object is down and its weight is showing live.
    Weighing,
    /// The result, in sensor grams. Stays after everything is lifted.
    Done(f32),
    /// Something is on the pad with no helping finger, so no weight can be trusted.
    Alone,
    /// The object was there before the finger, so the pad has already cancelled it.
    Again,
    /// The finger left before the weight had held still.
    Lost,
}

pub struct Guide {
    pub scale: Scale,
    pub step: Step,
    /// The last result, kept until R.
    result: Option<f32>,
    /// The plate's force while only the finger is on it.
    level: VecDeque<(f64, f32)>,
    /// The finger's own force, for objects the pad cannot see.
    base: Option<f32>,
    /// The object's grams since it landed.
    load: VecDeque<(f64, f32)>,
    live: f32,
    /// What Space took away.
    zero: f32,
    /// The latest reading before `zero`.
    raw: f32,
    /// What the weighed object read when it was kept; 0 once it has been taken away.
    settled: f32,
    /// Since when the reading has been unlike `settled`.
    changed: Option<f64>,
    /// Since when the reading has been too light to be an object.
    light: Option<f64>,
    touched: f64,
    helped: f64,
    pressed: f64,
    seen: f64,
    /// Since when something has been on the pad with no finger on a spot.
    lone: Option<f64>,
    /// Since when the pad has seen something that weighs nothing.
    idle: Option<f64>,
    /// Since when an object the pad cannot see has seemed to be there.
    rising: Option<f64>,
    /// Since when a finger has been on a spot without a break.
    spot: Option<f64>,
    /// When the weighing last failed.
    lost: f64,
    /// The pad has been empty since the result was kept.
    emptied: bool,
    /// The object was already lying there when the finger arrived.
    stale: bool,
    /// A finger has been on a spot since the pad was last empty.
    helper: bool,
    /// The pad saw the object being weighed.
    noticed: bool,
    finger: f32,
}

fn near_edge(c: &Contact) -> bool {
    c.x < EDGE || c.x > 1.0 - EDGE
}

/// How far apart readings of one resting object may be.
fn wobble(grams: f32) -> f32 {
    6.0f32.max(grams * 0.07)
}

/// The middle value and the spread, ignoring the odd stray reading.
fn spread(values: impl Iterator<Item = f32>) -> Option<(f32, f32)> {
    let mut v: Vec<f32> = values.collect();
    if v.len() < 8 {
        return None;
    }
    v.sort_by(f32::total_cmp);
    let cut = v.len() / 20;
    Some((v[v.len() / 2], v[v.len() - 1 - cut] - v[cut]))
}

impl Guide {
    pub fn new(factor: f32) -> Self {
        Self {
            scale: Scale::new(factor),
            step: Step::Asleep,
            result: None,
            level: VecDeque::new(),
            base: None,
            load: VecDeque::new(),
            live: 0.0,
            zero: 0.0,
            raw: 0.0,
            settled: 0.0,
            changed: None,
            light: None,
            touched: f64::MIN,
            helped: f64::MIN,
            pressed: f64::MIN,
            seen: f64::MIN,
            lone: None,
            idle: None,
            rising: None,
            spot: None,
            lost: f64::MIN,
            emptied: true,
            stale: false,
            helper: false,
            noticed: false,
            finger: 0.0,
        }
    }

    pub fn update(&mut self, t: f64, plate: f32, contacts: &[Contact]) {
        if plate.is_finite() {
            self.advance(t, plate, contacts);
        }
        let shown = self.grams() / self.scale.factor;
        self.scale.show(t, shown);
    }

    fn advance(&mut self, t: f64, plate: f32, contacts: &[Contact]) {
        let on_spot = contacts.iter().any(near_edge);
        let press: f32 = contacts.iter().filter(|c| near_edge(c)).map(|c| c.grams.max(0.0)).sum();
        let sees = contacts.iter().any(|c| !near_edge(c));
        if !contacts.is_empty() {
            self.touched = t;
        }
        if on_spot {
            self.helped = t;
        }
        if on_spot && press >= PRESS {
            self.pressed = t;
        }
        if sees {
            self.seen = t;
        }

        // Contacts flicker for a frame or two; that is not something being lifted.
        if t - self.touched >= 0.35 {
            self.finish(t);
            self.forget_finger();
            self.helper = false;
            self.emptied = true;
            self.stale = false;
            self.lone = None;
            if matches!(self.step, Step::Ready | Step::Alone | Step::Again) {
                self.step = self.rest();
            }
            return;
        }
        if t - self.helped >= 0.12 {
            // No finger on a spot: the pad is already letting go of whatever it felt.
            self.finish(t);
            self.forget_finger();
            if self.step == Step::Ready {
                self.step = self.rest();
            }
            if sees && !self.helper {
                let since = *self.lone.get_or_insert(t);
                // A hand reaching for the last object also touches the pad for a moment.
                let wait = if self.result.is_some() { 1.2 } else { 0.4 };
                if t - since > wait {
                    self.step = Step::Alone;
                }
            }
            return;
        }
        if !on_spot {
            return;
        }
        self.helper = true;
        self.lone = None;
        let rested = t - *self.spot.get_or_insert(t);
        // An object that was lying there before the finger has already been cancelled by the
        // pad. All it shows now is a share of the finger's own push, which is not a weight.
        if sees && rested < 0.25 {
            self.stale = true;
        } else if t - self.seen > 0.3 {
            self.stale = false;
        }
        if self.stale {
            if !matches!(self.step, Step::Done(_)) {
                self.result = None;
                self.step = Step::Again;
            }
            return;
        }
        if !sees && t - self.seen < 0.15 {
            // The object dropped out of one frame. Its weight is in the finger's share just now.
            return;
        }

        if sees {
            self.level.clear();
            self.finger = press;
        } else {
            self.level.push_back((t, plate));
            while self.level.front().is_some_and(|p| t - p.0 > 0.35) {
                self.level.pop_front();
            }
            // Learn the finger's own force only while nothing else is on the pad.
            if self.step != Step::Weighing && self.settled == 0.0 && t - self.level[0].0 > 0.28 {
                if let Some((middle, wide)) = spread(self.level.iter().map(|p| p.1)) {
                    if wide <= 4.0 {
                        self.base = Some(middle);
                    }
                }
            }
            self.finger = self.base.unwrap_or(press);
        }
        self.raw = if sees { plate - press } else { self.base.map_or(0.0, |b| plate - b) };
        if self.raw < OBJECT * 0.5 {
            self.zero = 0.0;
        } else if self.raw < self.zero - 6.0 {
            self.zero = self.raw;
        }
        let grams = self.raw - self.zero;
        let pressing = t - self.pressed < 0.2;

        match self.step {
            Step::Weighing => {
                if grams < OBJECT {
                    // Taken away again before it settled.
                    if t - *self.light.get_or_insert(t) > 0.2 {
                        self.finish(t);
                    }
                    return;
                }
                self.light = None;
                if press < PRESS {
                    if !pressing {
                        self.finish(t);
                    }
                    return;
                }
                self.noticed |= sees;
                let dt = self.load.back().map_or(0.011, |p| t - p.0) as f32;
                self.live += (grams - self.live) * (1.0 - (-dt / 0.07).exp());
                self.load.push_back((t, grams));
                while self.load.front().is_some_and(|p| t - p.0 > 3.0) {
                    self.load.pop_front();
                }
                let need = if self.noticed { STILL } else { STILL_UNSEEN };
                if t - self.load[0].0 >= need {
                    if let Some((g, wide)) = spread(self.load.iter().filter(|p| p.0 >= t - need).map(|p| p.1)) {
                        if wide <= wobble(g) {
                            self.keep(g);
                        }
                    }
                }
            }
            Step::Done(_) => {
                if grams < OBJECT {
                    // The object has been taken away. The next thing to land is a new one.
                    if t - *self.light.get_or_insert(t) > 0.2 {
                        self.settled = 0.0;
                    }
                    self.changed = None;
                    // A finger put down on purpose, on an empty pad, starts the next object.
                    // One that brushes a spot while the last object is taken away does not.
                    if self.emptied && !sees && rested > 0.3 {
                        self.step = Step::Ready;
                    }
                } else if pressing && (grams - self.settled).abs() > 8.0f32.max(self.settled * 0.25) {
                    self.light = None;
                    if t - *self.changed.get_or_insert(t) > 0.25 {
                        self.begin(t, grams, sees);
                    }
                } else {
                    self.light = None;
                    self.changed = None;
                }
            }
            _ if grams >= OBJECT && press >= PRESS => {
                // An object the pad cannot see looks like the finger pressing harder, and a
                // finger is never quite still, so that one has to last a moment first.
                if sees || t - *self.rising.get_or_insert(t) > 0.3 {
                    self.begin(t, grams, sees);
                }
            }
            // Leave the reason on screen long enough to be read.
            Step::Lost if t - self.lost < 1.0 || press < PRESS => self.rising = None,
            Step::Alone | Step::Lost | Step::Again if sees => {
                self.rising = None;
                self.result = None;
                self.step = Step::Again;
            }
            _ if sees && self.zero == 0.0 => {
                self.rising = None;
                // Something the pad sees is lying there and weighs nothing.
                if t - *self.idle.get_or_insert(t) > 1.5 {
                    self.result = None;
                    self.step = Step::Again;
                }
            }
            _ => {
                self.idle = None;
                self.rising = None;
                self.step = Step::Ready;
            }
        }
    }

    fn begin(&mut self, t: f64, grams: f32, sees: bool) {
        self.step = Step::Weighing;
        self.load.clear();
        self.load.push_back((t, grams));
        self.live = grams;
        self.light = None;
        self.changed = None;
        self.idle = None;
        self.rising = None;
        self.noticed = sees;
    }

    fn keep(&mut self, grams: f32) {
        self.scale.record(grams);
        self.result = Some(grams);
        self.step = Step::Done(grams);
        self.settled = grams;
        self.emptied = false;
        self.changed = None;
        self.light = None;
        self.load.clear();
    }

    /// The weighing has ended, because the finger or the object left.
    fn finish(&mut self, t: f64) {
        if self.step != Step::Weighing {
            return;
        }
        let lasted = self.load.back().map_or(0.0, |b| b.0 - self.load[0].0);
        // The calmest short stretch, if there was one. Not for an object the pad cannot see:
        // there a finger pressing a little harder for a moment looks just the same.
        let mut best: Option<(f32, f32)> = None;
        if self.noticed {
            for (i, start) in self.load.iter().enumerate() {
                if self.load.back().is_some_and(|b| b.0 - start.0 < QUICK) {
                    break;
                }
                let stretch = self.load.iter().skip(i).take_while(|p| p.0 <= start.0 + QUICK).map(|p| p.1);
                if let Some((g, wide)) = spread(stretch) {
                    if wide <= wobble(g) && best.is_none_or(|b| wide / g < b.1) {
                        best = Some((g, wide / g));
                    }
                }
            }
        }
        self.load.clear();
        match best {
            Some((g, _)) => self.keep(g),
            None if self.noticed && lasted >= 0.15 => {
                self.result = None;
                self.lost = t;
                self.step = Step::Lost;
            }
            None => self.step = self.rest(),
        }
    }

    fn forget_finger(&mut self) {
        self.level.clear();
        self.base = None;
        self.zero = 0.0;
        self.raw = 0.0;
        self.settled = 0.0;
        self.changed = None;
        self.light = None;
        self.idle = None;
        self.rising = None;
        self.spot = None;
    }

    /// What to show when nothing is going on.
    fn rest(&self) -> Step {
        self.result.map_or(Step::Asleep, Step::Done)
    }

    /// Where the object itself sits, worked out by taking the finger away from the balance point.
    pub fn object_at(&self, centre: (f32, f32), finger: (f32, f32)) -> Option<(f32, f32)> {
        let object = match self.step {
            Step::Weighing => self.live,
            Step::Done(_) => self.settled,
            _ => 0.0,
        };
        if object < OBJECT {
            return None;
        }
        let k = (self.finger / object).max(0.0);
        let at = |c: f32, f: f32| (c + k * (c - f)).clamp(0.05, 0.95);
        Some((at(centre.0, finger.0), at(centre.1, finger.1)))
    }

    pub fn grams(&self) -> f32 {
        let sensed = match self.step {
            Step::Weighing => self.live,
            Step::Done(g) => g,
            _ => 0.0,
        };
        sensed * self.scale.factor
    }

    pub fn steady(&self) -> bool {
        matches!(self.step, Step::Done(_))
    }

    /// Space: call whatever is on the pad now zero, like a bowl before it is filled.
    pub fn tare(&mut self) {
        self.zero = self.raw.max(0.0);
        self.result = None;
        self.load.clear();
        self.settled = 0.0;
        self.changed = None;
        self.light = None;
        self.step = Step::Asleep;
    }

    /// R: forget the last object and get ready for the next one.
    pub fn next(&mut self) {
        self.scale.history.clear();
        self.tare();
    }

    pub fn calibrate(&mut self, known: f32) -> Result<(), &'static str> {
        let sensed = if let Step::Done(g) = self.step { g } else { 0.0 };
        self.scale.calibrate(sensed, known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOT: (f32, f32) = (0.1, 0.75);
    const MIDDLE: (f32, f32) = (0.52, 0.45);

    /// The trackpad as the recording in `tests/apple-session.csv` shows it. While a finger
    /// presses, forces are reported as they are. Without one, what the pad reports leaks away
    /// in a fraction of a second. An empty pad sends nothing and starts from zero next time.
    struct Pad {
        g: Guide,
        t: f64,
        out: f32,
        was: f32,
    }
    impl Pad {
        fn new() -> Self {
            Pad { g: Guide::new(1.0), t: 0.0, out: 0.0, was: 0.0 }
        }
        /// `finger` and `object` are the real grams on the pad at each moment. `seen` is whether
        /// the pad notices the object itself, as it does with fruit and never with plastic.
        fn run(&mut self, secs: f64, finger: impl Fn(f32) -> Option<f32>, object: impl Fn(f32) -> f32, seen: bool) -> &mut Self {
            for i in 0..(secs * 100.0) as usize {
                let s = i as f32 / 100.0;
                let shake = (i as f32 * 0.31).sin() * 1.5;
                let (f, o) = (finger(s), object(s).max(0.0));
                let o = if o > 0.0 { o + (i as f32 * 0.83).sin() * 1.5 } else { 0.0 };
                let load = f.map_or(0.0, |f| f + shake) + o;
                if f.is_none() && o == 0.0 {
                    self.out = 0.0;
                } else {
                    self.out += load - self.was;
                    if f.is_none() {
                        self.out *= (-0.01f32 / 0.2).exp();
                    }
                }
                self.was = load;
                let share = if o > 0.0 && seen { self.out * o / load.max(0.01) } else { 0.0 };
                let mut contacts = vec![];
                if f.is_some() {
                    contacts.push(Contact { id: 1, x: SPOT.0, y: SPOT.1, grams: self.out - share });
                }
                if o > 0.0 && seen {
                    contacts.push(Contact { id: 2, x: MIDDLE.0, y: MIDDLE.1, grams: share });
                }
                self.g.update(self.t, self.out, &contacts);
                self.t += 0.01;
            }
            self
        }
        fn empty(&mut self, secs: f64) -> &mut Self {
            self.run(secs, |_| None, |_| 0.0, false)
        }
        fn near(&self, grams: f32) -> bool {
            (self.g.grams() - grams).abs() < 4.0
        }
    }

    /// A hand sets the object down, leaning on it for a moment.
    fn put(grams: f32) -> impl Fn(f32) -> f32 {
        move |s| grams * (s * 6.0).min(1.0) + if s < 0.35 { 60.0 * (s * 9.0).sin().abs() } else { 0.0 }
    }

    /// Feed a recording made by the app back through the weighing, as the app saw it.
    fn replay(csv: &str) -> (Guide, Vec<(f64, f32)>, Vec<(f64, Step)>) {
        let mut g = Guide::new(1.0);
        let (mut kept, mut steps, mut last) = (vec![], vec![], f64::MIN);
        let note = |g: &Guide, t: f64, kept: &mut Vec<(f64, f32)>, steps: &mut Vec<(f64, Step)>| {
            if steps.last().is_none_or(|s: &(f64, Step)| s.1 != g.step) {
                if let Step::Done(grams) = g.step {
                    if kept.last().is_none_or(|k: &(f64, f32)| k.1 != grams) {
                        kept.push((t, grams));
                    }
                }
                steps.push((t, g.step));
            }
        };
        for line in csv.lines().skip(2) {
            let f: Vec<&str> = line.splitn(8, ',').collect();
            let (t, plate): (f64, f32) = (f[0].parse().unwrap(), f[4].parse().unwrap());
            // The app counts the pad as asleep once it has sent nothing for half a second.
            if last > f64::MIN && t - last > 0.5 {
                for quiet in [last + 0.5, last + 0.9] {
                    g.update(quiet.min(t - 0.001), 0.0, &[]);
                    note(&g, quiet, &mut kept, &mut steps);
                }
            }
            last = t;
            let contacts: Vec<Contact> = f
                .get(7)
                .unwrap_or(&"")
                .split_whitespace()
                .filter_map(|c| {
                    let p: Vec<&str> = c.split(':').collect();
                    let (x, y) = p[2].split_once('/')?;
                    let state: i32 = p[1].parse().ok()?;
                    (1..=6).contains(&state).then_some(Contact { id: p[0].parse().ok()?, x: x.parse().ok()?, y: y.parse().ok()?, grams: p[3].parse().ok()? })
                })
                .collect();
            g.update(t, plate, &contacts);
            note(&g, t, &mut kept, &mut steps);
        }
        (g, kept, steps)
    }

    #[test]
    fn the_recorded_apple_session() {
        // A real apple on a real MacBook Pro, recorded by the app. In one try the finger
        // stayed down for seven seconds. In six others it left within a second of the apple.
        let (g, kept, steps) = replay(include_str!("../tests/apple-session.csv"));
        assert_eq!(kept.len(), 1, "{kept:?}");
        let (at, grams) = kept[0];
        assert!((49.5..50.5).contains(&at), "kept within a second and a half of landing, at {at}");
        assert!((112.0..=124.0).contains(&grams), "{grams}");
        // It stayed on screen, unchanged, until the finger came down for the next try.
        let next = steps.iter().find(|s| s.0 > at).unwrap();
        assert!(next.0 > 61.0 && next.1 == Step::Ready, "{next:?}");
        // Seven seconds under the finger with the apple still there did not weigh it again.
        assert_eq!(g.scale.history, vec![grams]);
        // The apple that was already lying there when the fingers arrived was not weighed.
        assert!(steps.iter().any(|s| (38.0..39.0).contains(&s.0) && s.1 == Step::Again), "{steps:?}");
        // The tries that ended too soon said so and showed no number.
        assert_eq!(steps.iter().filter(|s| s.1 == Step::Lost).count(), 6, "{steps:?}");
    }

    #[test]
    fn fruit_alone_never_gives_a_number() {
        let mut p = Pad::new();
        p.run(3.0, |_| None, put(116.0), true);
        assert_eq!(p.g.step, Step::Alone);
        assert_eq!(p.g.grams(), 0.0);
        p.empty(1.0);
        assert_eq!(p.g.step, Step::Asleep);
        assert!(p.g.scale.history.is_empty());
    }

    #[test]
    fn finger_then_apple_straight_away_three_times() {
        let mut p = Pad::new();
        for round in 1..=3 {
            // No waiting for the app: the apple follows the finger by a third of a second.
            p.run(0.3, |_| Some(40.0), |_| 0.0, true);
            assert_eq!(p.g.step, if round == 1 { Step::Ready } else { p.g.step });
            p.run(1.3, |_| Some(40.0), put(116.0), true);
            assert!(p.g.steady() && p.near(116.0), "round {round}: {:?}", p.g.step);
            // The finger lifts and the pad lets the weight go. The number does not move.
            p.run(1.0, |_| None, |_| 116.0, true);
            assert!(p.g.steady() && p.near(116.0), "round {round}: {:?}", p.g.step);
            // A hand takes the apple, leaning on it, and the pad is left empty.
            p.run(0.6, |_| None, |_| 170.0, true).empty(2.0);
            assert!(p.g.steady() && p.near(116.0), "round {round}: {:?}", p.g.step);
            assert_eq!(p.g.scale.history.len(), round);
        }
        assert!(p.g.scale.history.iter().all(|g| (g - 116.0).abs() < 4.0), "{:?}", p.g.scale.history);
    }

    #[test]
    fn how_hard_the_finger_presses_does_not_matter_for_fruit() {
        let mut p = Pad::new();
        // Pressing hard, then easing off as the apple lands, as in the recording.
        p.run(1.0, |s| Some(70.0 + (s * 9.0).sin() * 12.0), |_| 0.0, true);
        p.run(1.5, |s| Some(100.0 - 70.0 * (s * 2.0).min(1.0)), put(116.0), true);
        assert!(p.g.steady() && p.near(116.0), "{:?}", p.g.step);
        // Leaning on the finger afterwards does not start a new weighing.
        p.run(1.5, |s| Some(30.0 + 50.0 * (s * 3.0).sin().abs()), |_| 116.0, true);
        assert!(p.near(116.0));
        assert_eq!(p.g.scale.history.len(), 1);
    }

    #[test]
    fn plastic_is_weighed_under_a_still_finger() {
        let mut p = Pad::new();
        p.run(1.0, |_| Some(35.0), |_| 0.0, false);
        assert_eq!(p.g.step, Step::Ready);
        p.run(2.0, |_| Some(35.0), put(90.0), false);
        assert!(p.g.steady() && p.near(90.0), "{:?}", p.g.step);
        // With the finger gone the pad sees nothing at all and goes quiet.
        p.empty(3.0);
        assert!(p.g.steady() && p.near(90.0));
    }

    #[test]
    fn a_finger_alone_is_never_a_weight() {
        let mut p = Pad::new();
        // Resting, drifting and trembling, but never set down like an object.
        p.run(8.0, |s| Some(45.0 + (s * 0.7).sin() * 14.0 + (s * 5.0).sin() * 2.0), |_| 0.0, false);
        assert!(p.g.scale.history.is_empty(), "{:?}", p.g.scale.history);
        assert_eq!(p.g.grams(), 0.0);
        p.empty(1.0);
        assert_eq!(p.g.step, Step::Asleep);
    }

    #[test]
    fn lifting_the_finger_too_soon_says_so_and_shows_no_number() {
        let mut p = Pad::new();
        p.run(0.5, |_| Some(30.0), |_| 0.0, true);
        p.run(0.4, |_| Some(30.0), put(116.0), true);
        assert_eq!(p.g.step, Step::Weighing);
        assert!(p.g.grams() > 60.0, "the weight shows live at once: {}", p.g.grams());
        p.run(1.5, |_| None, |_| 116.0, true);
        assert_eq!(p.g.step, Step::Lost);
        assert_eq!(p.g.grams(), 0.0);
        assert!(p.g.scale.history.is_empty());
        // Next time the finger stays, and it works.
        p.empty(1.0).run(0.4, |_| Some(30.0), |_| 0.0, true).run(1.3, |_| Some(30.0), put(116.0), true);
        assert!(p.g.steady() && p.near(116.0), "{:?}", p.g.step);
    }

    #[test]
    fn an_apple_that_was_there_before_the_finger_is_not_weighed() {
        let mut p = Pad::new();
        p.run(2.0, |_| None, put(116.0), true);
        assert_eq!(p.g.step, Step::Alone);
        // The pad has cancelled the apple. A finger now shows up as finger and "apple" both.
        let frame = |push: f32| [Contact { id: 1, x: SPOT.0, y: SPOT.1, grams: push * 0.65 }, Contact { id: 2, x: MIDDLE.0, y: MIDDLE.1, grams: push * 0.35 }];
        for i in 0..250 {
            let push = 80.0 + (i as f32 * 0.31).sin() * 1.5;
            p.g.update(p.t, push, &frame(push));
            p.t += 0.01;
        }
        assert_eq!(p.g.step, Step::Again);
        assert!(p.g.scale.history.is_empty());
        // Lifted and put down again under the same finger, it is weighed.
        p.was = 80.0;
        p.out = 80.0;
        p.run(0.6, |_| Some(80.0), |_| 0.0, true);
        assert_eq!(p.g.step, Step::Ready);
        p.run(1.3, |_| Some(80.0), put(116.0), true);
        assert!(p.g.steady() && p.near(116.0), "{:?}", p.g.step);
    }

    #[test]
    fn a_result_stays_until_the_next_object() {
        let mut p = Pad::new();
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(116.0), true);
        p.run(0.5, |_| None, |_| 116.0, true).empty(5.0);
        assert!(p.g.steady() && p.near(116.0));
        // A hand brushing the middle of the pad.
        p.run(0.6, |_| None, |_| 30.0, true).empty(1.0);
        assert!(p.g.steady() && p.near(116.0));
        // Something put down with no finger: told what to do, and the old result comes back.
        p.run(2.0, |_| None, put(80.0), true);
        assert_eq!(p.g.step, Step::Alone);
        p.empty(1.0);
        assert!(p.g.steady() && p.near(116.0));
        // A finger that comes down and goes away again changes nothing in the end.
        p.run(1.0, |_| Some(40.0), |_| 0.0, true);
        assert_eq!(p.g.step, Step::Ready);
        p.empty(1.0);
        assert!(p.g.steady() && p.near(116.0));
        // The next object replaces it.
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(80.0), true).empty(2.0);
        assert!(p.g.steady() && p.near(80.0), "{:?}", p.g.step);
        assert_eq!(p.g.scale.history.len(), 2);
    }

    #[test]
    fn swapping_objects_under_the_same_finger() {
        let mut p = Pad::new();
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(116.0), true);
        assert!(p.near(116.0));
        // The apple goes and the finger stays: the number stays too.
        p.run(1.0, |_| Some(40.0), |_| 0.0, true);
        assert!(p.g.steady() && p.near(116.0));
        p.run(1.3, |_| Some(40.0), put(60.0), true);
        assert!(p.g.steady() && p.near(60.0), "{:?}", p.g.step);
        assert_eq!(p.g.scale.history.len(), 2);
    }

    #[test]
    fn a_finger_coming_back_to_an_object_that_stayed_changes_nothing() {
        let mut p = Pad::new();
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(116.0), true);
        p.run(1.5, |_| None, |_| 116.0, true);
        // By now the pad reports nothing for the apple. The finger returns next to it.
        let frame = |push: f32| [Contact { id: 1, x: SPOT.0, y: SPOT.1, grams: push * 0.65 }, Contact { id: 2, x: MIDDLE.0, y: MIDDLE.1, grams: push * 0.35 }];
        for _ in 0..200 {
            p.g.update(p.t, 60.0, &frame(60.0));
            p.t += 0.01;
        }
        assert!(p.g.steady() && p.near(116.0), "{:?}", p.g.step);
        assert_eq!(p.g.scale.history.len(), 1);
    }

    #[test]
    fn r_is_ready_for_the_next_object_and_space_zeroes_a_bowl() {
        let mut p = Pad::new();
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(116.0), true);
        assert!(p.near(116.0));
        // R with the apple and finger still there: cleared, and the same apple is not weighed again.
        p.g.next();
        p.run(1.2, |_| Some(40.0), |_| 116.0, true);
        assert_eq!((p.g.step, p.g.grams()), (Step::Ready, 0.0));
        assert!(p.g.scale.history.is_empty());
        p.run(0.6, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(70.0), true);
        assert!(p.g.steady() && p.near(70.0), "{:?}", p.g.step);
        // R with nothing on the pad.
        p.empty(1.0);
        p.g.next();
        p.empty(0.5);
        assert_eq!((p.g.step, p.g.grams()), (Step::Asleep, 0.0));
        // Space: a bowl is weighed, zeroed, then filled.
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(200.0), true);
        assert!(p.near(200.0));
        p.g.tare();
        p.run(0.8, |_| Some(40.0), |_| 200.0, true);
        assert_eq!((p.g.step, p.g.grams()), (Step::Ready, 0.0));
        p.run(1.5, |_| Some(40.0), |s| 200.0 + 50.0 * (s * 4.0).min(1.0), true);
        assert!(p.g.steady() && p.near(50.0), "{:?}", p.g.step);
    }

    #[test]
    fn a_result_can_be_calibrated_and_the_object_is_located() {
        let mut p = Pad::new();
        assert!(p.g.calibrate(120.0).is_err(), "nothing weighed yet");
        p.run(0.4, |_| Some(40.0), |_| 0.0, true).run(1.3, |_| Some(40.0), put(116.0), true);
        // The balance point of finger and object together lies between them.
        let centre = ((40.0 * SPOT.0 + 116.0 * MIDDLE.0) / 156.0, (40.0 * SPOT.1 + 116.0 * MIDDLE.1) / 156.0);
        let at = p.g.object_at(centre, SPOT).unwrap();
        assert!((at.0 - MIDDLE.0).abs() < 0.04 && (at.1 - MIDDLE.1).abs() < 0.04, "{at:?}");
        p.g.calibrate(120.0).unwrap();
        assert!(p.g.steady() && p.near(120.0), "{}", p.g.grams());
    }
}
