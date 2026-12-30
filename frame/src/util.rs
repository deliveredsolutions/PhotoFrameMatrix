//! Small helpers: logging, atomic files, randomness, hex.
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

static LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub fn uptime() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

pub fn log_line(msg: String) {
    let line = format!("[{:9.1}] {}", uptime(), msg);
    eprintln!("{line}");
    let mut l = LOG.lock().unwrap();
    if l.len() >= 500 {
        l.pop_front();
    }
    l.push_back(line);
}

pub fn log_text() -> String {
    LOG.lock().unwrap().iter().cloned().collect::<Vec<_>>().join("\n")
}

#[macro_export]
macro_rules! log {
    ($($a:tt)*) => { $crate::util::log_line(format!($($a)*)) };
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("kernel random source");
    b
}

/// Uniform enough for picking photos and delays; `n` is always far below 2^64.
pub fn random_below(n: usize) -> usize {
    (u64::from_le_bytes(random_bytes()) % n.max(1) as u64) as usize
}

/// Random duration in seconds in [min, max].
pub fn random_between(min: f64, max: f64) -> f64 {
    let f = (u64::from_le_bytes(random_bytes()) >> 11) as f64 / (1u64 << 53) as f64;
    min + (max - min).max(0.0) * f
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Replace `path` so that a power cut leaves either the old or the new content.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        // Persist the rename itself. FAT refuses fsync on directories; that is fine.
        let _ = File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

pub fn read_trim(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim_matches(['\0', '\n', ' ']).to_string())
}

pub fn cmdline_value(key: &str) -> Option<String> {
    let c = fs::read_to_string("/proc/cmdline").ok()?;
    c.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('=').map(str::to_string))
}
