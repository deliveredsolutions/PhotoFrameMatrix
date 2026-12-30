//! Fail-safe updates with two system partitions.
//!
//!   p1  autoboot.txt (which slot to boot), settings backup, and a rescue copy of the system
//!   p2  system A        p3  system B        p4  photo cache and settings
//!
//! An update is written to the slot that is not running, then booted once in "tryboot"
//! mode. Only when the new system proves healthy does it write itself into autoboot.txt.
//! A crash, a hang or a power cut before that point brings the old system back.
use crate::{log, util};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The version of the whole system image, not only of this program.
pub fn version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| util::read_trim("/etc/version").filter(|_| disk().is_some())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into()))
}

const MAGIC: &[u8; 8] = b"PFUPDATE";
/// First Pi 4 bootloader release with tryboot_a_b: 2022-11-25.
const MIN_BOOTLOADER: u32 = 1_669_334_400;

static BOOT_LOCK: Mutex<()> = Mutex::new(());

fn disk() -> Option<String> {
    std::env::var("PF_DISK").ok().filter(|s| !s.is_empty())
}

fn part_dev(n: u32) -> Option<String> {
    let d = disk()?;
    let p = if d.ends_with(|c: char| c.is_ascii_digit()) { "p" } else { "" };
    Some(format!("{d}{p}{n}"))
}

fn sys_mount(src: &str, at: &Path, fs_type: &str, flags: libc::c_ulong) -> io::Result<()> {
    let c = |s: &str| std::ffi::CString::new(s).unwrap();
    fs::create_dir_all(at)?;
    let (s, a, t) = (c(src), c(&at.to_string_lossy()), c(fs_type));
    match unsafe { libc::mount(s.as_ptr(), a.as_ptr(), t.as_ptr(), flags, std::ptr::null()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn with_part<T>(n: u32, f: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    let _l = BOOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(dev) = part_dev(n) else {
        // Not on a real frame: a plain folder stands in for the partition.
        let d = PathBuf::from(std::env::var("PF_DATA").unwrap_or("/tmp/pf".into())).join(format!("part{n}"));
        fs::create_dir_all(&d)?;
        return f(&d);
    };
    let at = PathBuf::from(format!("/run/part{n}"));
    sys_mount(&dev, &at, "vfat", libc::MS_NOATIME)?;
    let r = f(&at);
    unsafe { libc::sync() };
    crate::smb::unmount(&at);
    r
}

/// Mount the boot partition only for the moment it is needed.
pub fn with_boot<T>(f: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    with_part(1, f)
}

fn dt_u32(name: &str) -> Option<u32> {
    let b = fs::read(format!("/proc/device-tree/chosen/bootloader/{name}")).ok()?;
    Some(u32::from_be_bytes(b.try_into().ok()?))
}

pub fn running_part() -> u32 {
    util::cmdline_value("pf.part").and_then(|v| v.parse().ok()).or_else(|| dt_u32("partition")).unwrap_or(1)
}

/// What the firmware says. Only for the log: see on_trial.
fn tryboot_flag() -> Option<bool> {
    util::cmdline_value("pf.tryboot").map(|v| v == "1").or_else(|| dt_u32("tryboot").map(|v| v != 0))
}

pub fn bootloader_stamp() -> Option<u32> {
    util::cmdline_value("pf.eeprom").and_then(|v| v.parse().ok()).or_else(|| dt_u32("build-timestamp"))
}

fn autoboot(default: u32) -> String {
    format!("[all]\ntryboot_a_b=1\nboot_partition={default}\n[tryboot]\nboot_partition={}\n", 5 - default)
}

fn committed_part() -> io::Result<u32> {
    let t = with_boot(|b| fs::read_to_string(b.join("autoboot.txt")))?;
    t.lines().find_map(|l| l.strip_prefix("boot_partition=")?.trim().parse().ok())
        .filter(|p| *p == 2 || *p == 3)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "autoboot.txt is damaged"))
}

/// Is this the first, not yet confirmed boot of an update? The bootloader starts the slot that is not the default one
/// only for a trial, so the running slot tells; the firmware's own flag is not needed for that.
pub fn on_trial() -> bool {
    static TRIAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let trial = *TRIAL.get_or_init(|| {
        let p = running_part();
        (p == 2 || p == 3) && committed_part().map(|c| c != p).unwrap_or(false)
    });
    trial && !Path::new("/run/committed").exists()
}

pub fn commit() -> io::Result<()> {
    let p = running_part();
    with_boot(|b| {
        // Same length, one sector, written in place: the file is either old or new.
        let mut f = OpenOptions::new().write(true).open(b.join("autoboot.txt"))?;
        f.write_all(autoboot(p).as_bytes())?;
        f.sync_all()
    })?;
    let _ = File::create("/run/committed");
    log!("update confirmed: partition {p} is now the default");
    Ok(())
}

pub fn slot_name() -> &'static str {
    match running_part() {
        2 => "A",
        3 => "B",
        _ => "rescue",
    }
}

/// Why updates cannot be installed right now, if so.
pub fn blocked() -> Option<String> {
    if disk().is_none() {
        return Some("not running on a frame".into());
    }
    if bootloader_stamp().unwrap_or(0) < MIN_BOOTLOADER {
        return Some("the Pi's bootloader is older than November 2022 and could not be upgraded".into());
    }
    if on_trial() {
        return Some("the last update is still being verified; try again in a few minutes".into());
    }
    None
}

#[derive(Deserialize)]
struct Header {
    version: String,
    board: String,
    raw_size: u64,
    raw_sha256: String,
}

fn bad(m: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.into())
}

fn hash_reader(mut r: impl Read) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match r.read(&mut buf)? {
            0 => return Ok(util::hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

/// Unpack an update file into the idle slot and check every byte that landed there.
/// Nothing the running system depends on is touched.
pub fn install(bundle: &Path, panel: &str, data: &Path) -> io::Result<(u32, String)> {
    if let Some(b) = blocked() {
        return Err(bad(b));
    }
    let mut f = File::open(bundle)?;
    let mut m = [0u8; 12];
    f.read_exact(&mut m)?;
    if &m[..8] != MAGIC {
        return Err(bad("this is not a photo frame update file"));
    }
    let n = u32::from_be_bytes(m[8..].try_into().unwrap()) as usize;
    if n > 65536 {
        return Err(bad("damaged update header"));
    }
    let mut h = vec![0; n];
    f.read_exact(&mut h)?;
    let h: Header = serde_json::from_slice(&h)?;
    if h.board != "pi4" {
        return Err(bad(format!("this update is for '{}', not for a Pi 4", h.board)));
    }
    let target = if running_part() == 2 { 3 } else if running_part() == 3 { 2 } else {
        5 - committed_part().unwrap_or(2)
    };
    let dev = part_dev(target).ok_or_else(|| bad("no target partition"))?;
    log!("installing {} to {dev}", h.version);
    let mut out = OpenOptions::new().read(true).write(true).open(&dev)?;
    if out.seek(SeekFrom::End(0))? < h.raw_size {
        return Err(bad("the update does not fit into the system partition"));
    }
    out.seek(SeekFrom::Start(0))?;
    let copied = io::copy(&mut flate2::read::GzDecoder::new(io::BufReader::new(f)).take(h.raw_size + 1), &mut out)?;
    out.sync_all()?;
    // Drop cached pages so the check reads what is really on the card.
    unsafe {
        use std::os::fd::AsRawFd;
        libc::posix_fadvise(out.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
    }
    out.seek(SeekFrom::Start(0))?;
    if copied != h.raw_size || hash_reader((&mut out).take(h.raw_size))? != h.raw_sha256 {
        return Err(bad("the update did not verify after writing; the old system stays in use"));
    }
    drop(out);
    write_panel(target, panel)?;
    let _ = fs::remove_file(data.join(TRIAL_LOG));
    fs::write(data.join("update.json"),
        serde_json::json!({"version": h.version, "from": version(), "part": target}).to_string())?;
    Ok((target, h.version))
}

fn write_panel(part: u32, panel: &str) -> io::Result<()> {
    let line = crate::config::panel_overlay(panel).ok_or_else(|| bad("unknown panel"))?;
    let want = format!("{line}\n");
    with_part(part, |d| {
        let p = d.join("panel.txt");
        if fs::read_to_string(&p).unwrap_or_default() != want {
            util::write_atomic(&p, want.as_bytes())?;
        }
        Ok(())
    })
}

/// The panel is selected by a line in the boot partitions. Returns true if the running
/// system was started with a different one and has to reboot.
pub fn apply_panel(panel: &str) -> io::Result<bool> {
    if disk().is_none() {
        return Ok(false);
    }
    let line = crate::config::panel_overlay(panel).ok_or_else(|| bad("unknown panel"))?;
    let mut changed = false;
    for p in [1, 2, 3] {
        let old = with_part(p, |d| Ok(fs::read_to_string(d.join("panel.txt")).unwrap_or_default()))?;
        if old.trim() != line {
            write_panel(p, panel)?;
            changed |= p == running_part();
        }
    }
    Ok(changed)
}

/// Report how the last update went, once, on the first boot after it.
pub fn update_result(data: &Path) -> Option<String> {
    let p = data.join("update.json");
    if let Ok(b) = fs::read(&p) {
        let v: serde_json::Value = serde_json::from_slice(&b).unwrap_or_default();
        if on_trial() {
            return Some(format!("verifying {}", version()));
        }
        let msg = if v["part"].as_u64() == Some(running_part() as u64) {
            format!("updated to {}", v["version"].as_str().unwrap_or("?"))
        } else {
            format!("update to {} failed; went back to {}. {}", v["version"].as_str().unwrap_or("?"), version(),
                if data.join(TRIAL_LOG).exists() { "The new version did start; Log shows what happened" } else { "The new version never started" })
        };
        log!("{msg}");
        let _ = util::write_atomic(&data.join("update-result.txt"), msg.as_bytes());
        let _ = fs::remove_file(&p);
    }
    util::read_trim(&data.join("update-result.txt").to_string_lossy())
}

/// What the new version logged during its trial. The old one shows it if the trial fails.
const TRIAL_LOG: &str = "update-trial.txt";
/// The file, and what earlier attempts to start left in it.
static TRIAL_FILE: std::sync::OnceLock<(PathBuf, String)> = std::sync::OnceLock::new();

fn save_trial_log() {
    if let Some((p, before)) = TRIAL_FILE.get() {
        let _ = util::write_atomic(p, format!("{before}--- photo frame {}\n{}\n", version(), util::log_text()).as_bytes());
    }
}

/// Keeps the log on the card until the update is confirmed, so that it survives a crash or a power cut.
pub fn keep_trial_log(data: &Path) {
    log!("system partition {}, default {}, started as a trial: {}", running_part(),
        committed_part().map_or_else(|e| e.to_string(), |p| p.to_string()), tryboot_flag().map_or("unknown", |t| if t { "yes" } else { "no" }));
    if !on_trial() {
        return;
    }
    let p = data.join(TRIAL_LOG);
    let _ = TRIAL_FILE.set((p.clone(), fs::read_to_string(&p).unwrap_or_default()));
    save_trial_log();
    std::thread::spawn(move || {
        while on_trial() {
            save_trial_log();
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        let _ = fs::remove_file(p); // confirmed
    });
}

pub fn trial_log(data: &Path) -> Option<String> {
    fs::read_to_string(data.join(TRIAL_LOG)).ok().filter(|_| !on_trial())
}

/// Pi 4 boards that left the factory before late 2022 cannot do A/B booting until their
/// on-board bootloader is upgraded. This uses Raspberry Pi's own recovery.bin procedure.
pub fn upgrade_bootloader_if_needed() {
    let model = util::read_trim("/proc/device-tree/model").unwrap_or_default();
    let src = Path::new("/usr/share/bootloader");
    if !model.contains("Raspberry Pi 4") || !src.exists() || bootloader_stamp().unwrap_or(0) >= MIN_BOOTLOADER {
        return;
    }
    let r = with_boot(|b| {
        let mark = b.join("bootloader-upgrade-tried.txt");
        if mark.exists() {
            return Ok(false);
        }
        fs::write(&mark, "The bootloader upgrade was started once.\n")?;
        for f in ["pieeprom.sig", "pieeprom.upd", "recovery.bin"] {
            fs::write(b.join(f), fs::read(src.join(f))?)?;
        }
        Ok(true)
    });
    match r {
        Ok(true) => {
            log!("bootloader is too old for safe updates; upgrading it now");
            reboot(None);
        }
        Ok(false) => log!("the bootloader upgrade did not take effect; over-the-air updates are off"),
        Err(e) => log!("bootloader upgrade: {e}"),
    }
}

pub fn reboot(arg: Option<&str>) -> ! {
    // Seen by the test harness on the serial console.
    log!("REBOOT {}", arg.unwrap_or("normal"));
    if on_trial() {
        save_trial_log();
    }
    unsafe {
        libc::sync();
        let d = c"/data";
        libc::mount(std::ptr::null(), d.as_ptr(), std::ptr::null(), libc::MS_REMOUNT | libc::MS_RDONLY, std::ptr::null());
        libc::sync();
        if disk().is_none() {
            std::process::exit(0);
        }
        let a = std::ffi::CString::new(arg.unwrap_or("0")).unwrap();
        libc::syscall(libc::SYS_reboot, libc::LINUX_REBOOT_MAGIC1, libc::LINUX_REBOOT_MAGIC2,
                      libc::LINUX_REBOOT_CMD_RESTART2, a.as_ptr());
        libc::reboot(libc::RB_AUTOBOOT);
    }
    std::process::exit(1)
}

pub fn reboot_into_trial() -> ! {
    reboot(Some("0 tryboot"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn autoboot_swap_keeps_the_length_and_fits_one_sector() {
        assert_eq!(autoboot(2).len(), autoboot(3).len());
        assert!(autoboot(2).len() < 512);
        assert!(autoboot(3).starts_with("[all]\ntryboot_a_b=1\nboot_partition=3\n[tryboot]\nboot_partition=2"));
    }
}
