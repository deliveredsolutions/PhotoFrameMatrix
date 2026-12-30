//! Notices when the Pi's supply voltage drops too low. The firmware measures it, and the kernel passes the result on.
use crate::{log, util};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy)]
struct Power {
    low: bool,
    dips: u32,
    last: Option<Instant>,
}

static STATE: Mutex<Power> = Mutex::new(Power { low: false, dips: 0, last: None });

/// The alarm of the Pi's own voltage sensor: "1" while the voltage is too low.
fn sensor() -> Option<String> {
    if let Ok(p) = std::env::var("PF_POWER") {
        return Some(p); // the tests use a file of their own
    }
    std::fs::read_dir("/sys/class/hwmon").ok()?.flatten().map(|e| e.path().to_string_lossy().into_owned())
        .find(|p| util::read_trim(&format!("{p}/name")).as_deref() == Some("rpi_volt")).map(|p| p + "/in0_lcrit_alarm")
}

impl Power {
    /// True when a new dip has begun.
    fn see(&mut self, low: bool, now: Instant) -> bool {
        let new = low && !self.low;
        self.dips += new as u32;
        if low {
            self.last = Some(now);
        }
        self.low = low;
        new
    }
}

pub fn run() {
    let mut file = None;
    loop {
        // The kernel looks every two seconds, so nothing it notices is missed here.
        std::thread::sleep(Duration::from_secs(1));
        if file.is_none() {
            file = sensor();
        }
        let Some(v) = file.as_deref().and_then(util::read_trim) else { file = None; continue };
        let mut s = STATE.lock().unwrap();
        if s.see(v == "1", Instant::now()) {
            log!("the supply voltage is too low (dip {} since the start)", s.dips);
        }
    }
}

/// Dips since the start, and seconds since the last one.
pub fn dips() -> (u32, Option<u64>) {
    let s = *STATE.lock().unwrap();
    (s.dips, s.last.map(|t| t.elapsed().as_secs()))
}

#[test]
fn dips_are_counted_not_seconds() {
    let (mut p, t) = (Power::default(), Instant::now());
    for (i, v) in [false, true, true, true, false, false, true, false].into_iter().enumerate() {
        p.see(v, t + Duration::from_secs(i as u64));
    }
    assert_eq!((p.dips, p.last, p.low), (2, Some(t + Duration::from_secs(6)), false));
}
