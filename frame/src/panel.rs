//! Finds out whether the panel is really there.
//!
//! The kernel driver for these panels does not: it logs an error when the panel's controller
//! stays silent and carries on, so the system believes in a picture nobody can see. The
//! controller (address 0x45) is reached through the DSI ribbon (bus 10) or, depending on a
//! small switch on the panel board, through the Pi's header pins (bus 1).
use crate::{config::Config, log, net, ota, util};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

const RIBBON: u32 = 10;
const HEADER: u32 = 1;
const I2C_SLAVE_FORCE: libc::c_ulong = 0x0706;

/// Shown in the manager and in the report; empty when all is well.
pub static PROBLEM: Mutex<String> = Mutex::new(String::new());

fn on_pi() -> bool {
    util::read_trim("/proc/device-tree/model").unwrap_or_default().contains("Raspberry Pi")
}

/// Does a chip answer? Err holds the reason why not.
fn answers(bus: u32, addr: u16) -> Result<(), String> {
    let mut f = OpenOptions::new().read(true).write(true).open(format!("/dev/i2c-{bus}")).map_err(|e| e.to_string())?;
    if unsafe { libc::ioctl(f.as_raw_fd(), I2C_SLAVE_FORCE as _, addr as libc::c_ulong) } < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    f.read_exact(&mut [0u8; 1]).map_err(|e| e.to_string())
}

fn any_answer(bus: u32) -> bool {
    // 0x45 panel controller, 0x14 and 0x5d touch controller
    [0x45, 0x14, 0x5d].iter().any(|a| answers(bus, *a).is_ok())
}

const PIN_SETTING: &str = "10_1_inch_i2c1";
const RIBBON_SETTING: &str = "10_1_inch";

#[derive(Debug, PartialEq)]
enum Verdict {
    Fine,
    /// The panel is, or can only be, on the other connection.
    Use(&'static str),
    Silent,
}

/// `ribbon` is None when that bus does not exist: the kernel only sets it up for the ribbon
/// setting, so from the header-pin setting nobody can look there without switching over.
fn decide(setting: &str, ribbon: Option<bool>, header: bool) -> Verdict {
    match (setting, ribbon, header) {
        (RIBBON_SETTING, Some(true), _) | (PIN_SETTING, _, true) => Verdict::Fine,
        (RIBBON_SETTING, _, true) => Verdict::Use(PIN_SETTING),
        (PIN_SETTING, Some(true) | None, false) => Verdict::Use(RIBBON_SETTING),
        (RIBBON_SETTING | PIN_SETTING, _, false) => Verdict::Silent,
        _ => Verdict::Fine,
    }
}

/// A loose contact could send the frame back and forth for ever; after this many changes
/// without a panel that answers it stays where it is and reports the problem.
const MAX_CHANGES: u32 = 3;

/// Look for the panel for a few seconds. Returns a better panel setting if there is one.
pub fn check(setting: &str, data: &Path) -> Option<&'static str> {
    if !on_pi() || !matches!(setting, RIBBON_SETTING | PIN_SETTING) {
        return None;
    }
    let count = data.join("panel-changes.txt");
    let mut verdict = Verdict::Silent;
    for i in 0..5 {
        let r = Path::new(&format!("/dev/i2c-{RIBBON}")).exists().then(|| any_answer(RIBBON));
        let h = any_answer(HEADER);
        verdict = decide(setting, r, h);
        if verdict == Verdict::Fine || i == 4 {
            log!("panel controller: ribbon {}, header pins {}", r.map_or("not checked", yes), yes(h));
            break;
        }
        // Give the connection in use every chance before believing it is the wrong one.
        std::thread::sleep(Duration::from_secs(1));
    }
    match verdict {
        Verdict::Fine => {
            let _ = fs::remove_file(&count);
            return None;
        }
        Verdict::Use(better) => {
            let n: u32 = util::read_trim(&count.to_string_lossy()).and_then(|s| s.parse().ok()).unwrap_or(0);
            if n < MAX_CHANGES && util::write_atomic(&count, (n + 1).to_string().as_bytes()).is_ok() {
                return Some(better);
            }
        }
        Verdict::Silent => {}
    }
    let p = "The panel does not answer. Check its power and the DSI ribbon cable";
    log!("{p}");
    *PROBLEM.lock().unwrap() = p.into();
    None
}

/// Detach and attach the panel driver. It hides errors from the graphics driver, so after a
/// failed start nothing in the kernel would try again by itself.
pub fn reconnect() {
    for e in fs::read_dir("/sys/bus/i2c/devices").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with("-0045") {
            if let Ok(drv) = fs::canonicalize(e.path().join("driver")) {
                log!("no display yet; restarting the panel driver");
                let _ = fs::write(drv.join("unbind"), &name);
                let _ = fs::write(drv.join("bind"), &name);
            }
        }
    }
}

fn yes(b: bool) -> &'static str {
    if b { "answers" } else { "silent" }
}

fn kernel_log() -> String {
    let o = std::process::Command::new("dmesg").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    const WORDS: &[&str] = &["i2c", "ws_", "panel", "dsi", "vc4", "drm", "goodix", "brcmfmac", "cfg80211", "voltage", "error", "fail", "mmc", "watchdog"];
    let l: Vec<&str> = o.lines().filter(|l| { let l = l.to_lowercase(); WORDS.iter().any(|w| l.contains(w)) }).collect();
    l[..l.len().min(250)].join("\r\n")
}

pub fn report(c: &Config, data: &Path) -> String {
    let mut s = format!("Photo frame report\r\n\r\nVersion: {} (system {})\r\nBoard: {}\r\nBootloader build: {:?}\r\n",
        ota::version(), ota::slot_name(), util::read_trim("/proc/device-tree/model").unwrap_or_default(), ota::bootloader_stamp());
    let n = net::STATE.lock().unwrap().clone();
    s += &format!("Panel setting: {}\r\nWi-Fi name: \"{}\" ({})\r\nAddress: {}\r\n", c.panel, c.wifi.ssid,
        if c.wifi.password.is_empty() { "no password" } else { "password set" }, if n.ip.is_empty() { "none" } else { &n.ip });
    let p = PROBLEM.lock().unwrap().clone();
    s += &format!("Panel problem: {}\r\n\r\n--- Chips\r\n", if p.is_empty() { "none found" } else { &p });
    for (bus, what) in [(RIBBON, "DSI ribbon"), (HEADER, "header pins")] {
        for (a, chip) in [(0x45, "panel"), (0x14, "touch"), (0x5d, "touch (other address)")] {
            s += &format!("{what}: {chip}: {}\r\n", match answers(bus, a) { Ok(()) => "answers".into(), Err(e) => e });
        }
    }
    s += "\r\n--- Displays\r\n";
    for e in fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
        let q = |f: &str| util::read_trim(&e.path().join(f).to_string_lossy());
        if let Some(st) = q("status") {
            s += &format!("{}: {st}, {}\r\n", e.file_name().to_string_lossy(), q("enabled").unwrap_or_default());
        }
    }
    let _ = std::process::Command::new("mount").args(["-t", "debugfs", "debugfs", "/sys/kernel/debug"]).stderr(std::process::Stdio::null()).status();
    s += &format!("\r\n--- Waiting devices\r\n{}\r\n", fs::read_to_string("/sys/kernel/debug/devices_deferred").unwrap_or_default());
    let (dips, last) = crate::power::dips();
    s += &format!("\r\n--- Power\r\n{}\r\n", match last {
        Some(t) => format!("too low {dips} times since the start, last {t} seconds ago"),
        None => "no low voltage since the start".into(),
    });
    if let Some(t) = ota::trial_log(data) {
        s += &format!("\r\n--- The update that did not last\r\n{}\r\n", t.replace('\n', "\r\n"));
    }
    s += &format!("\r\n--- App log\r\n{}\r\n\r\n--- Kernel log\r\n{}\r\n", util::log_text().replace('\n', "\r\n"), kernel_log());
    s
}

/// Leaves a readable report on the card's FRAMESETUP drive on the first start, and whenever the
/// frame has no working panel or no network. Not otherwise: a healthy frame does not write there.
pub fn report_if_needed(cfg: impl Fn() -> Config, data: &Path) {
    const FILE: &str = "frame-report.txt";
    std::thread::sleep(Duration::from_secs(45));
    let trouble = || !PROBLEM.lock().unwrap().is_empty() || net::STATE.lock().unwrap().ip.is_empty();
    let r = ota::with_boot(|b: &Path| {
        if trouble() || !b.join(FILE).exists() {
            util::write_atomic(&b.join(FILE), report(&cfg(), data).as_bytes())?;
            log!("wrote {FILE} to the SD card");
        }
        Ok(())
    });
    if let Err(e) = r {
        log!("report: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_switch_on_the_panel_is_followed() {
        use Verdict::*;
        let (yes, no) = (Some(true), Some(false));
        assert_eq!(decide(RIBBON_SETTING, no, true), Use(PIN_SETTING));
        assert_eq!(decide(RIBBON_SETTING, no, false), Silent);
        assert_eq!(decide(PIN_SETTING, None, true), Fine);
        // Frame 6: set to the header pins, panel on the ribbon, ribbon bus not even there.
        assert_eq!(decide(PIN_SETTING, None, false), Use(RIBBON_SETTING));
        assert_eq!(decide(PIN_SETTING, no, false), Silent);
        for (s, r, h) in [(RIBBON_SETTING, yes, true), (RIBBON_SETTING, yes, false), (PIN_SETTING, yes, true), ("hdmi", None, false)] {
            assert_eq!(decide(s, r, h), Fine);
        }
    }

    #[test]
    fn a_panel_that_never_answers_ends_on_the_ribbon_setting() {
        let mut s = PIN_SETTING;
        for _ in 0..5 {
            if let Verdict::Use(b) = decide(s, (s == RIBBON_SETTING).then_some(false), false) { s = b; }
        }
        assert_eq!((s, decide(s, Some(false), false)), (RIBBON_SETTING, Verdict::Silent));
    }
}
