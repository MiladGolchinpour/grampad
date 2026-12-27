//! A made-up trackpad for screenshots and for checking the interface. The app labels it on screen.
use super::{Contact, Force, Link};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// An object weighed with a helping finger, then everything lifted.
    Finger,
    /// Fruit put down on its own: the pad cancels its weight.
    Alone,
    /// A touchpad that cannot feel force.
    NoForce,
}

/// Contacts, grams and balance point at time `t`.
fn scene(kind: Kind, t: f32) -> (Vec<Contact>, f32, Option<(f32, f32)>) {
    let shake = (t * 37.0).sin() * 0.3;
    if kind != Kind::Finger {
        if t < 1.0 {
            return (vec![], 0.0, None);
        }
        // Put down by hand: a push past its weight, then rest.
        let settle = 1.0 - (-(t - 1.0) * 5.0).exp() * ((t - 1.0) * 14.0).cos();
        let at = (0.62, 0.42);
        let settle = if kind == Kind::Alone { settle * (-(t - 1.4).max(0.0) * 4.0).exp() } else { settle };
        let grams = (152.0 * settle + shake).max(0.0);
        return (vec![Contact { id: 1, x: at.0, y: at.1, grams }], grams, Some(at));
    }
    let finger = (0.11, 0.76);
    if !(1.5..7.0).contains(&t) {
        return (vec![], 0.0, None);
    }
    let press = 34.0 + (t * 5.0).sin() * 1.6 + shake;
    // The finger lifts at 6 s and the pad lets the weight go, as a real one does.
    let press = if t < 6.0 { press } else { 0.0 };
    let landed = 116.0 * (1.0 - (-(t - 3.5) * 6.0).exp() * ((t - 3.5) * 13.0).cos());
    let object = if t < 3.5 { 0.0 } else { landed * (-(t - 6.0).max(0.0) * 5.0).exp() };
    let total = press + object;
    let at = (0.55, 0.45);
    let mix = |f: f32, o: f32| (press * f + object * o) / total.max(0.01);
    let mut contacts = vec![];
    if t < 6.0 {
        contacts.push(Contact { id: 1, x: finger.0, y: finger.1, grams: press });
    }
    if t >= 3.5 {
        contacts.push(Contact { id: 2, x: at.0, y: at.1, grams: object });
    }
    (contacts, total, Some((mix(finger.0, at.0), mix(finger.1, at.1))))
}

pub fn start(link: Link, wake: Arc<dyn Fn() + Send + Sync>, kind: Kind) {
    {
        let mut s = link.lock().unwrap();
        s.aspect = 1.6;
        s.force = if kind == Kind::NoForce { Force::No } else { Force::Yes };
        s.facts = vec!["Simulated trackpad. These numbers are not real.".into()];
    }
    std::thread::spawn(move || {
        let t0 = Instant::now();
        loop {
            let (contacts, grams, centre) = scene(kind, t0.elapsed().as_secs_f32());
            {
                let mut s = link.lock().unwrap();
                s.contacts = contacts;
                s.centre = centre;
                s.grams = if kind == Kind::NoForce { 0.0 } else { grams };
                s.last_frame = Some(Instant::now());
                s.frames += 1;
            }
            wake();
            std::thread::sleep(Duration::from_millis(10));
        }
    });
}
