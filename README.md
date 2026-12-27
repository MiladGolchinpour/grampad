# grampad

Turns a force-sensing trackpad into a scale, and shows you when a trackpad can't be one.

Rest a fingertip on the edge of a recent MacBook's trackpad, put something beside it, and grampad shows the object's weight in large digits, with a plate on screen that sinks and tilts where the object sits. Run it on a laptop with an ordinary touchpad and it shows the touch, stays at zero, and tells you why.

| Force sensor | No force sensor |
|---|---|
| ![A steady reading](docs/can-weigh.png) | ![A touch with no weight](docs/cannot-weigh.png) |

These two pictures use the built-in simulator, which is why they say so.

## What's in it

- **Whole-plate force.** Reads the total force on the plate, not only the share given to one finger, so less of the weight goes missing.
- **Live, then locked.** The weight shows the moment the object lands. Once it has held still for half a second the number turns brass and stops moving, and it stays on screen after you lift everything.
- **Finger taken away.** A trackpad only keeps a weight while a finger presses on it. With fruit, grampad takes away the finger's own share as the trackpad reports it, so pressing harder or softer changes nothing.
- **No made-up numbers.** A force that is fading away, or an object that was already lying there, is never taken for a weight. It tells you what to do instead.
- **Zero.** Put a cup down, press Space, and weigh only what you add.
- **Calibration.** Weigh something you know, type its real weight, and grampad corrects itself from then on.
- **Pointer lock.** Stops the pointer wandering while an object sits on the trackpad.
- **An honest no.** On Windows it reads the touchpad's own description of itself and lists what it can and cannot report. The zero is not hard-coded: a touchpad that reports force in grams would show a weight.

## Install

You need [Rust](https://rustup.rs) 1.92 or later. Then:

```bash
git clone https://github.com/Ravi-paribrajak/grampad.git
```

```bash
cd grampad
```

```bash
cargo run --release
```

This works on a Mac (Apple silicon, macOS 13 or later) and on Windows 10 or 11 (64-bit).

To make an app you can share, run `tools/package-mac.sh` for `dist/grampad-mac.dmg` or `tools/package-windows.sh` for `dist/grampad-windows.exe`. Both run on a Mac; the second also needs `cargo-zigbuild`. The apps are not signed with a paid certificate. On another Mac, allow the first start in System Settings, Privacy & Security, Open Anyway. On Windows, choose More info, then Run anyway.

## Use it

| Key | What it does |
|---|---|
| Space | Zero with whatever is on the pad |
| U | Grams, ounces, tola |
| C | Calibrate with a known weight |
| L | Lock or free the pointer |
| R | Get ready for the next object: back to zero, list cleared |
| F | Full screen |
| Esc | Free the pointer, or leave calibration |

The finger always goes first, whatever you weigh:

1. Rest one fingertip on a marked spot, near the left or right edge.
2. Put the object in the middle and let go of it. Keep the finger down. The weight shows straight away.
3. Wait for "Got it", about a second, then lift everything. The weight stays on screen.

For the next object, do the same again. With plastic, glass or wood, which the trackpad cannot see, also hold the finger still.

Objects need to weigh more than about 10 grams, since a finger is never perfectly still. Keep it light: this is a trackpad, so nothing heavier than a firm press, nothing wet and nothing sharp.

## If something is off

- **The object is there but it reads 0.0.** The finger has to go first. A trackpad can't notice plastic, glass or wood by itself. It does notice fruit, but keeps the weight only while a finger presses on it: once the finger lifts, the force leaks away in half a second. No app can change that.
- **"Too quick."** The finger left before the weight had held still. Keep it down for about a second after you let go of the object.
- **"Lift the object and put it down again."** The object was on the trackpad before the finger, so the trackpad had already cancelled its weight.
- **The weight of plastic changes each time.** The finger pressed harder or softer after the object landed. Rest it lightly and hold it still.
- **The weight is always out by the same share.** Calibrate with something you have weighed on a kitchen scale.
- **The pointer has disappeared.** Press Esc.
- **Windows says there is no trackpad.** grampad needs a Precision Touchpad. Most laptops since Windows 10 have one.

It is a fun instrument, not a certified one. Don't use it for medicine, trade or anything that matters.

## How it's built

Rust with [egui](https://github.com/emilk/egui), one interface for both systems so the comparison is fair. On the Mac it uses Apple's private MultitouchSupport driver, which a macOS update could change. On Windows it uses Raw Input and the touchpad's HID descriptor.

| File | What it does |
|---|---|
| `src/guide.rs` | The weighing: finger, live weight, lock, hold |
| `src/scale.rs` | Units, calibration, the list of weights |
| `src/sensor/mac.rs` | Reads force and touches on macOS |
| `src/sensor/windows.rs` | Reads touches, and force if there is any, on Windows |
| `src/sensor/demo.rs` | The simulator |
| `src/hid.rs` | HID units to grams |
| `src/plate.rs` | The sinking plate |
| `src/app.rs` | The window |

## Work on it

```bash
cargo test
```

```bash
cargo run -- --demo force
```

`--demo alone` simulates fruit put down without a finger, and `--demo none` a touchpad with no force sensor. The readings of the last session are kept on your own computer in `last-session.csv`, next to the settings, and the one before it in `previous-session.csv`. `tests/apple-session.csv` is such a recording of a real apple on a MacBook Pro, and the tests replay it. `tools/package-mac.sh` and `tools/package-windows.sh` make the two downloads.

## Credits

The idea of weighing things on a MacBook trackpad comes from [TrackWeight](https://github.com/KrishKrosh/TrackWeight) by KrishKrosh, and the driver's touch layout was worked out by [OpenMultitouchSupport](https://github.com/Kyome22/OpenMultitouchSupport). The code, drawing and icon here are my own. Fonts: Bricolage Grotesque and JetBrains Mono, both under the SIL Open Font License, included in `assets`.

## Licence

MIT.

Built by Ravi Paribrajak. More builds on [YouTube](https://www.youtube.com/@Ravi_Paribrajak), [Instagram](https://www.instagram.com/ravi_paribrajakk/) and [GitHub](https://github.com/Ravi-paribrajak).
