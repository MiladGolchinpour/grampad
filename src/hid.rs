//! The parts of reading a Windows Precision Touchpad that are plain arithmetic.
//! Kept apart from the Windows calls so the tests run on any system.
#![cfg_attr(not(windows), allow(dead_code))]

pub const PAGE_GENERIC: u16 = 0x01;
pub const PAGE_DIGITIZER: u16 = 0x0D;
pub const PAGE_SENSOR: u16 = 0x20;
pub const USAGE_TOUCHPAD: u16 = 0x05;
pub const USAGE_X: u16 = 0x30;
pub const USAGE_Y: u16 = 0x31;
pub const USAGE_PRESSURE: u16 = 0x30;
pub const USAGE_TIP: u16 = 0x42;
pub const USAGE_CONTACT_ID: u16 = 0x51;
pub const USAGE_BUTTON_TYPE: u16 = 0x59;
pub const USAGE_MECHANICAL_FORCE: u16 = 0x0494;

/// How a HID value maps to a physical quantity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    pub logical: (i32, i32),
    pub physical: (i32, i32),
    pub unit: u32,
    pub unit_exp: u32,
}

impl Range {
    /// HID stores the exponent as a 4-bit two's complement nibble.
    fn exponent(&self) -> i32 {
        let e = (self.unit_exp & 0xF) as i32;
        if e > 7 { e - 16 } else { e }
    }

    fn physical_value(&self, raw: i32) -> f32 {
        let (l0, l1) = self.logical;
        // Per the HID spec, an all-zero physical range means "same as logical".
        let (p0, p1) = if self.physical == (0, 0) { self.logical } else { self.physical };
        if l1 == l0 {
            return 0.0;
        }
        let f = (raw as f32 - l0 as f32) / (l1 as f32 - l0 as f32);
        (p0 as f32 + f * (p1 as f32 - p0 as f32)) * 10f32.powi(self.exponent())
    }

    /// Grams, if the touchpad declares a unit that can be turned into grams.
    pub fn grams(&self, raw: i32) -> Option<f32> {
        match self.unit {
            0x0101 => Some(self.physical_value(raw)),              // gram
            0xE111 => Some(self.physical_value(raw) / 980.665),    // dyne
            _ => None,
        }
    }

    pub fn fraction(&self, raw: i32) -> f32 {
        let (l0, l1) = self.logical;
        if l1 == l0 { 0.0 } else { ((raw - l0) as f32 / (l1 - l0) as f32).clamp(0.0, 1.0) }
    }
}

/// What the touchpad says about its own click, from its feature report.
pub fn button_type(v: u32) -> &'static str {
    match v {
        0 => "click-pad (it moves on a physical switch)",
        1 => "pressure-pad (it does not move)",
        2 => "pad with separate buttons",
        _ => "unknown type",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grams_direct() {
        let r = Range { logical: (0, 1000), physical: (0, 1000), unit: 0x0101, unit_exp: 0 };
        assert_eq!(r.grams(150), Some(150.0));
    }

    #[test]
    fn exponent_is_signed() {
        let r = Range { logical: (0, 5000), physical: (0, 5000), unit: 0x0101, unit_exp: 0xF };
        assert!((r.grams(1500).unwrap() - 150.0).abs() < 0.01);
    }

    #[test]
    fn dynes() {
        let r = Range { logical: (0, 1000), physical: (0, 980_665), unit: 0xE111, unit_exp: 0 };
        assert!((r.grams(150).unwrap() - 150.0).abs() < 0.01);
    }

    #[test]
    fn no_unit_means_no_grams() {
        let r = Range { logical: (0, 255), physical: (0, 0), unit: 0, unit_exp: 0 };
        assert_eq!(r.grams(200), None);
    }

    #[test]
    fn broken_ranges_do_not_divide_by_zero() {
        let r = Range { unit: 0x0101, ..Default::default() };
        assert_eq!(r.grams(5), Some(0.0));
        assert_eq!(r.fraction(5), 0.0);
    }
}
