//! Two settings worth keeping between runs: the calibration factor and the unit.
use crate::scale::Unit;
use std::path::PathBuf;

pub fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(windows))]
    let base = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support");
    Some(base.join("grampad"))
}

fn path() -> Option<PathBuf> {
    Some(folder()?.join("settings.txt"))
}

fn parse(text: &str) -> (f32, Unit) {
    let (mut factor, mut unit) = (1.0, Unit::Gram);
    for line in text.lines() {
        match line.split_once('=') {
            Some(("factor", v)) => factor = v.trim().parse().unwrap_or(1.0),
            Some(("unit", v)) => {
                unit = match v.trim() {
                    "oz" => Unit::Ounce,
                    "tola" => Unit::Tola,
                    _ => Unit::Gram,
                }
            }
            _ => {}
        }
    }
    (factor, unit)
}

pub fn load() -> (f32, Unit) {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or((1.0, Unit::Gram))
}

pub fn save(factor: f32, unit: Unit) -> std::io::Result<()> {
    let p = path().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(p, format!("factor={factor}\nunit={}\n", unit.label()))
}

#[test]
fn settings_survive_damage() {
    assert_eq!(parse("factor=1.25\nunit=oz\n"), (1.25, Unit::Ounce));
    assert_eq!(parse("factor=abc\nunit=stone\njunk"), (1.0, Unit::Gram));
    assert_eq!(parse(""), (1.0, Unit::Gram));
}
