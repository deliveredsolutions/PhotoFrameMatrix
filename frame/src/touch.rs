//! Fingers on the panel: swipe left or right, tap, or hold for five seconds.
use crate::log;
use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const BTN_TOUCH: u16 = 0x14a;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const HOLD: Duration = Duration::from_secs(5);

/// A gesture is waiting to be answered.
pub static WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Gesture {
    /// Movement in the panel's own directions, as fractions of its width and height.
    Swipe(f32, f32),
    Tap,
    Hold,
}

/// Which way a swipe went for somebody looking at the upright picture. `turn` is how far the picture
/// is turned (clockwise) to fit the panel, `size` the panel's own size. True: to the left.
pub fn swipe_left(dx: f32, dy: f32, turn: u32, size: (u32, u32)) -> Option<bool> {
    let (x, y) = (dx * size.0 as f32, dy * size.1 as f32);
    let (rx, ry) = match turn { 90 => (y, -x), 180 => (-x, -y), 270 => (-y, x), _ => (x, y) };
    (rx.abs() > 1.7 * ry.abs()).then_some(rx < 0.0)
}

/// Turns input events into gestures. One finger only; a second one (or a palm) cancels.
#[derive(Default)]
struct Fingers {
    down: Option<Instant>,
    start: Option<(f32, f32)>,
    x: Option<f32>,
    y: Option<f32>,
    /// The finger the driver is talking about; it is only mentioned when it changes.
    slot: i32,
    /// Fingers on the glass, by slot. The first in here is the one that counts.
    on: Vec<i32>,
    /// This panel numbers its fingers. The simpler events it sends as well are then ignored.
    multi: bool,
    /// Nothing more until all fingers are gone.
    spent: bool,
}

const MOVED: f32 = 0.04;

impl Fingers {
    /// How far from where it started.
    fn way(&self) -> (f32, f32) {
        match (self.start, self.x, self.y) { (Some((a, b)), Some(x), Some(y)) => (x - a, y - b), _ => (0.0, 0.0) }
    }

    fn event(&mut self, kind: u16, code: u16, v: i32, max: (f32, f32), now: Instant) -> Option<Gesture> {
        let counts = self.on.first().is_none_or(|s| *s == self.slot);
        match (kind, code) {
            (EV_ABS, ABS_MT_SLOT) => self.slot = v,
            (EV_ABS, ABS_MT_POSITION_X) if counts => self.x = Some(v as f32 / max.0),
            (EV_ABS, ABS_MT_POSITION_Y) if counts => self.y = Some(v as f32 / max.1),
            (EV_ABS, ABS_X) if !self.multi => self.x = Some(v as f32 / max.0),
            (EV_ABS, ABS_Y) if !self.multi => self.y = Some(v as f32 / max.1),
            (EV_ABS, ABS_MT_TRACKING_ID) => { self.multi = true; return self.finger(self.slot, v >= 0, now) }
            (EV_KEY, BTN_TOUCH) if !self.multi => return self.finger(0, v != 0, now),
            // End of one report: the position is complete.
            (0, 0) if self.down.is_some() && self.start.is_none() => self.start = self.x.zip(self.y),
            _ => {}
        }
        None
    }

    fn finger(&mut self, slot: i32, on: bool, now: Instant) -> Option<Gesture> {
        if on {
            if !self.on.contains(&slot) { self.on.push(slot); }
            if self.on.len() > 1 { self.spent = true; }
            // The position from last time stays: the kernel leaves out values that did not change.
            if self.down.is_none() && !self.spent { self.down = Some(now); self.start = None; }
            return None;
        }
        self.on.retain(|s| *s != slot);
        if !self.on.is_empty() {
            return None;
        }
        let took = now - self.down.take().unwrap_or(now);
        if std::mem::take(&mut self.spent) || self.start.is_none() {
            return None;
        }
        let (dx, dy) = self.way();
        let far = dx.abs().max(dy.abs());
        if far >= 0.12 && took < Duration::from_millis(1500) { Some(Gesture::Swipe(dx, dy)) }
        else if far < MOVED && took < Duration::from_millis(700) { Some(Gesture::Tap) }
        else { None }
    }

    fn held(&mut self, now: Instant) -> bool {
        let (dx, dy) = self.way();
        let yes = !self.spent && self.down.is_some_and(|t| now - t >= HOLD) && dx.abs().max(dy.abs()) < MOVED;
        if yes { self.spent = true; }
        yes
    }
}

/// Current and largest value of an axis, from the driver.
fn axis(f: &File, axis: u16) -> Option<(i32, f32)> {
    let mut a = [0i32; 6]; // struct input_absinfo: value, minimum, maximum, ...
    // EVIOCGABS(axis)
    let r = unsafe { libc::ioctl(f.as_raw_fd(), (0x8018_4540u32 + axis as u32) as _, a.as_mut_ptr()) };
    (r >= 0 && a[2] > 0).then_some((a[0], a[2] as f32))
}

struct Dev { path: String, file: File, max: (f32, f32), fingers: Fingers }

pub fn run(out: Sender<Gesture>) {
    let dir = std::env::var("PF_INPUT").unwrap_or("/dev/input".into()); // the tests use a folder of their own
    let mut devs: Vec<Dev> = vec![];
    let mut rescan = Instant::now().checked_sub(Duration::from_secs(60));
    loop {
        // Keep looking: other input devices (HDMI, buttons) may show up before the panel.
        if rescan.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            rescan = Some(Instant::now());
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = e.path().to_string_lossy().to_string();
                if p.contains("/event") && !devs.iter().any(|d| d.path == p) {
                    if let Ok(f) = File::open(&p) {
                        let m = |mt, st| axis(&f, mt).or_else(|| axis(&f, st)).map(|a| a.1);
                        let fingers = Fingers { slot: axis(&f, ABS_MT_SLOT).map_or(0, |a| a.0), ..Default::default() };
                        let max = (m(ABS_MT_POSITION_X, ABS_X), m(ABS_MT_POSITION_Y, ABS_Y));
                        if let (Some(x), Some(y)) = max { log!("touch screen {p}: {x} x {y}"); }
                        devs.push(Dev { path: p, file: f, max: (max.0.unwrap_or(1279.0), max.1.unwrap_or(799.0)), fingers });
                    }
                }
            }
        }
        let mut fds: Vec<libc::pollfd> = devs.iter()
            .map(|d| libc::pollfd { fd: d.file.as_raw_fd(), events: libc::POLLIN, revents: 0 }).collect();
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, 250) };
        let mut gone = vec![];
        for (i, f) in fds.iter().enumerate() {
            let d = &mut devs[i];
            if f.revents & libc::POLLIN != 0 {
                // struct input_event on 64-bit: 16 bytes time, u16 type, u16 code, i32 value
                let mut b = [0u8; 24 * 64];
                match d.file.read(&mut b) {
                    Ok(n) if n > 0 => {
                        for e in b[..n].chunks_exact(24) {
                            let (t, c) = (u16::from_ne_bytes([e[16], e[17]]), u16::from_ne_bytes([e[18], e[19]]));
                            let v = i32::from_ne_bytes([e[20], e[21], e[22], e[23]]);
                            if let Some(g) = d.fingers.event(t, c, v, d.max, Instant::now()) {
                                WAITING.store(true, SeqCst);
                                let _ = out.send(g);
                            }
                        }
                    }
                    _ => gone.push(i),
                }
            } else if f.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
                gone.push(i);
            }
            if d.fingers.held(Instant::now()) {
                WAITING.store(true, SeqCst);
                let _ = out.send(Gesture::Hold);
            }
        }
        for i in gone.into_iter().rev() {
            devs.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: (f32, f32) = (1279.0, 799.0);

    /// What the Goodix driver sends for one finger: multi-touch events plus the simple ones.
    fn stroke(f: &mut Fingers, from: (i32, i32), to: (i32, i32), ms: u64, id: i32) -> Vec<Gesture> {
        let t = Instant::now();
        let mut g = vec![];
        let mut put = |f: &mut Fingers, k, c, v, at| if let Some(x) = f.event(k, c, v, M, t + Duration::from_millis(at)) { g.push(x) };
        put(f, 3, 0x39, id, 0);
        for i in 0..=10 {
            let at = |a: i32, b: i32| a + (b - a) * i / 10;
            put(f, 3, 0x35, at(from.0, to.0), 0); put(f, 3, 0x36, at(from.1, to.1), 0);
            if i == 0 { put(f, 1, 0x14a, 1, 0); }
            put(f, 3, 0, at(from.0, to.0), 0); put(f, 3, 1, at(from.1, to.1), 0); put(f, 0, 0, 0, 0);
        }
        put(f, 3, 0x39, -1, ms); put(f, 1, 0x14a, 0, ms); put(f, 0, 0, 0, ms);
        g
    }

    #[test]
    fn gestures_are_told_apart() {
        let mut f = Fingers::default();
        assert!(matches!(stroke(&mut f, (900, 400), (300, 420), 250, 1)[..], [Gesture::Swipe(x, _)] if x < -0.4));
        assert!(matches!(stroke(&mut f, (300, 400), (900, 380), 250, 2)[..], [Gesture::Swipe(x, _)] if x > 0.4));
        assert_eq!(stroke(&mut f, (500, 400), (505, 398), 90, 3), [Gesture::Tap]);
        assert_eq!(stroke(&mut f, (500, 400), (505, 398), 90, 4), [Gesture::Tap]);
        assert_eq!(stroke(&mut f, (500, 400), (560, 400), 200, 5), []); // smudge
        assert_eq!(stroke(&mut f, (100, 400), (900, 400), 4000, 6), []); // wiping the glass slowly
        assert_eq!(stroke(&mut f, (500, 400), (500, 400), 2000, 7), []); // neither tap nor hold
    }

    #[test]
    fn hold_counts_once_and_two_fingers_cancel() {
        let (mut f, t) = (Fingers::default(), Instant::now());
        for (k, c, v) in [(3, 0x39, 1), (3, 0x35, 600), (3, 0x36, 300), (1, 0x14a, 1), (0, 0, 0)] { f.event(k, c, v, M, t); }
        assert!(!f.held(t + Duration::from_secs(4)));
        assert!(f.held(t + Duration::from_secs(5)) && !f.held(t + Duration::from_secs(6)));
        for (k, c, v) in [(3, 0x39, -1), (1, 0x14a, 0), (0, 0, 0)] { assert_eq!(f.event(k, c, v, M, t + Duration::from_secs(7)), None); }
        assert_eq!(stroke(&mut f, (5, 5), (5, 5), 80, 2), [Gesture::Tap]);

        for (k, c, v) in [(3, 0x39, 3), (3, 0x35, 600), (3, 0x36, 300), (1, 0x14a, 1), (0, 0, 0),
            (3, 0x2f, 1), (3, 0x39, 4), (3, 0x35, 900), (0, 0, 0), (3, 0x39, -1), (3, 0x2f, 0), (3, 0x39, -1), (1, 0x14a, 0), (0, 0, 0)] {
            assert_eq!(f.event(k, c, v, M, t), None);
        }
        assert_eq!(stroke(&mut f, (5, 5), (5, 5), 80, 5), [Gesture::Tap]);
    }

    #[test]
    fn panels_without_the_simple_events_or_without_numbered_fingers() {
        let (mut f, t) = (Fingers::default(), Instant::now());
        let run = |f: &mut Fingers, ev: &[(u16, u16, i32)]| ev.iter().filter_map(|e| f.event(e.0, e.1, e.2, M, t)).collect::<Vec<_>>();
        for _ in 0..3 { // no BTN_TOUCH; finger in the second slot, which is mentioned only once
            assert_eq!(run(&mut f, &[(3, 0x2f, 1), (3, 0x39, 7), (3, 0x35, 640), (3, 0x36, 400), (0, 0, 0), (3, 0x39, -1), (0, 0, 0)]), [Gesture::Tap]);
            assert_eq!(run(&mut f, &[(3, 0x39, 8), (0, 0, 0), (3, 0x39, -1), (0, 0, 0)]), [Gesture::Tap]);
        }
        let mut f = Fingers::default();
        for _ in 0..2 {
            assert!(matches!(run(&mut f, &[(1, 0x14a, 1), (3, 0, 100), (3, 1, 400), (0, 0, 0), (3, 0, 900), (0, 0, 0), (1, 0x14a, 0), (0, 0, 0)])[..], [Gesture::Swipe(x, _)] if x > 0.5));
        }
    }

    /// The finger follows the picture: turn a small picture the way to_panel does and see where "left" went.
    #[test]
    fn left_is_left_however_the_frame_hangs() {
        for (turn, w, h) in [(0, 1280, 800), (90, 1280, 800), (180, 1280, 800), (270, 1280, 800), (0, 800, 1280), (90, 800, 1280), (270, 800, 1280)] {
            let (pw, ph) = if turn % 180 == 0 { (40usize, 20usize) } else { (20, 40) };
            let up = image::RgbImage::from_fn(pw as u32, ph as u32, |x, _| image::Rgb([x as u8 * 5, 0, 0]));
            let out = crate::picture::to_panel(&up, turn);
            let row = if turn % 180 == 0 { pw } else { ph };
            // Red grows to the right in the upright picture; how does it change along the panel's axes?
            let at = |x: usize, y: usize| out[(y * row + x) * 4 + 2] as f32;
            let (rx, ry) = (at(row - 1, 0) - at(0, 0), at(0, out.len() / 4 / row - 1) - at(0, 0));
            let (dx, dy) = (-rx.signum() * (rx != 0.0) as u8 as f32 * 0.4, -ry.signum() * (ry != 0.0) as u8 as f32 * 0.4);
            assert_eq!(swipe_left(dx, dy, turn, (w, h)), Some(true), "{turn}");
            assert_eq!(swipe_left(-dx, -dy, turn, (w, h)), Some(false), "{turn}");
            assert_eq!(swipe_left(dy, dx, turn, (w, h)), None, "{turn}");
        }
    }
}
