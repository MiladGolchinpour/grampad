//! Units, calibration, the list of finished weights and the trace along the bottom.
use std::collections::VecDeque;

pub const TRACE_SECS: f64 = 12.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    Gram,
    Ounce,
    Tola,
}

impl Unit {
    pub fn next(self) -> Self {
        match self {
            Unit::Gram => Unit::Ounce,
            Unit::Ounce => Unit::Tola,
            Unit::Tola => Unit::Gram,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Unit::Gram => "g",
            Unit::Ounce => "oz",
            Unit::Tola => "tola",
        }
    }
    pub fn format(self, grams: f32) -> String {
        let (v, places) = match self {
            Unit::Gram => (grams, 1),
            Unit::Ounce => (grams / 28.349_523, 2),
            Unit::Tola => (grams / 11.663_804, 2),
        };
        let s = format!("{v:.places$}");
        // Never show "-0.0".
        if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
            s.trim_start_matches('-').to_string()
        } else {
            s
        }
    }
}

pub struct Scale {
    /// Multiplies the sensor's own grams. 1.0 until the user calibrates.
    pub factor: f32,
    /// (time, displayed grams), for the trace.
    pub trace: VecDeque<(f64, f32)>,
    /// The last few weights, newest first.
    pub history: Vec<f32>,
}

impl Scale {
    pub fn new(factor: f32) -> Self {
        let factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
        Self { factor, trace: VecDeque::new(), history: Vec::new() }
    }

    /// Add a finished weight, in sensor grams, to the list.
    pub fn record(&mut self, sensed: f32) {
        self.history.insert(0, sensed * self.factor);
        self.history.truncate(5);
    }

    /// Put a value on the trace.
    pub fn show(&mut self, t: f64, sensed: f32) {
        self.trace.push_back((t, sensed * self.factor));
        while self.trace.front().is_some_and(|p| t - p.0 > TRACE_SECS) {
            self.trace.pop_front();
        }
    }

    /// Set the factor so that `sensed` sensor grams read as `known` grams.
    pub fn calibrate(&mut self, sensed: f32, known: f32) -> Result<(), &'static str> {
        if !(known.is_finite() && known > 0.0) {
            return Err("Type the real weight in grams first.");
        }
        if sensed < 5.0 {
            return Err("Nothing has been weighed yet. Press Esc, weigh it first, then calibrate.");
        }
        let f = known / sensed;
        if !(0.1..=20.0).contains(&f) {
            return Err("That is too far from what the trackpad feels. Check the weight you typed.");
        }
        self.factor = f;
        self.history.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_scales_and_rejects_nonsense() {
        let mut s = Scale::new(1.0);
        assert!(s.calibrate(0.0, 100.0).is_err(), "nothing weighed");
        assert!(s.calibrate(80.0, 0.0).is_err());
        assert!(s.calibrate(80.0, f32::NAN).is_err());
        assert!(s.calibrate(80.0, 90_000.0).is_err());
        s.calibrate(80.0, 100.0).unwrap();
        s.record(80.0);
        assert!((s.history[0] - 100.0).abs() < 0.01);
    }

    #[test]
    fn a_bad_saved_factor_is_ignored() {
        for f in [f32::NAN, 0.0, -2.0, f32::INFINITY] {
            assert_eq!(Scale::new(f).factor, 1.0);
        }
    }

    #[test]
    fn the_list_and_the_trace_stay_short() {
        let mut s = Scale::new(1.0);
        for i in 0..2000 {
            s.show(i as f64 / 100.0, 1.0);
            s.record(i as f32);
        }
        assert_eq!((s.history.len(), s.history[0]), (5, 1999.0));
        assert!(s.trace.len() <= 1202);
    }

    #[test]
    fn units_are_written_plainly() {
        assert_eq!(Unit::Gram.format(-0.01), "0.0");
        assert_eq!(Unit::Ounce.format(28.35), "1.00");
        assert_eq!(Unit::Tola.format(11.663_804), "1.00");
    }
}
