//! The photo cache and the job that keeps it in step with the NAS.
//!
//! The job runs as a separate process ("photoframe sync"). A dead NAS, a corrupt photo
//! or running out of memory can then only end the job, never the slideshow.
use crate::{coord::Pid, info, info::Info, log, picture, smb, util};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    size: u64,
    mtime: u64,
    /// Content hash; also the cache file name. The same photo has the same id on every frame.
    #[serde(default)]
    id: Option<Pid>,
    #[serde(default)]
    error: Option<String>,
    /// Date and place. None: not looked at yet (copied by a version before 1.1).
    #[serde(default)]
    info: Option<Info>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Index {
    #[serde(default)]
    panel: (u32, u32),
    #[serde(default)]
    files: BTreeMap<String, Entry>,
}

#[derive(Default)]
pub struct Library {
    pub ids: Vec<Pid>,
    pub names: HashMap<Pid, String>,
    pub info: HashMap<Pid, Info>,
    pub failed: Vec<String>,
}

pub fn photo_path(data: &Path, id: &str) -> PathBuf {
    data.join("photos").join(id.get(..2).unwrap_or("xx")).join(format!("{id}.jpg"))
}

fn index_path(data: &Path) -> PathBuf {
    data.join("index.json")
}

fn load_index(data: &Path) -> Index {
    fs::read(index_path(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn load(data: &Path) -> Library {
    let mut l = Library::default();
    for (name, e) in load_index(data).files {
        if let Some(id) = e.id {
            if !l.names.contains_key(&id) && photo_path(data, &id).exists() {
                l.ids.push(id.clone());
                if let Some(i) = e.info {
                    l.info.insert(id.clone(), i);
                }
                l.names.insert(id, name);
            }
        } else if let Some(err) = e.error {
            l.failed.push(format!("{name}: {err}"));
        }
    }
    l
}

// ---------------------------------------------------------------- parent side

pub struct Job {
    pub path: String,
    pub username: String,
    pub password: String,
    pub panel: (u32, u32),
    pub frame: String,
}

pub enum Event {
    Progress(u64, u64),
    Changed,
}

/// Run one synchronisation. Ok holds a one-line summary.
pub fn run_job(data: &Path, job: &Job, mut on: impl FnMut(Event)) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe).arg("sync").arg(data)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let j = json!({"path": job.path, "username": job.username, "password": job.password,
                   "panel": job.panel, "frame": job.frame});
    let _ = child.stdin.take().unwrap().write_all(j.to_string().as_bytes());
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    let mut result = Err("sync stopped unexpectedly".to_string());
    loop {
        match rx.recv_timeout(Duration::from_secs(240)) {
            Ok(l) => {
                let v: Value = serde_json::from_str(&l).unwrap_or_default();
                if let Some(p) = v["progress"].as_array() {
                    on(Event::Progress(p[0].as_u64().unwrap_or(0), p[1].as_u64().unwrap_or(0)));
                }
                if v["changed"] == true {
                    on(Event::Changed);
                }
                if let Some(s) = v["ok"].as_str() {
                    result = Ok(s.into());
                }
                if let Some(s) = v["error"].as_str() {
                    result = Err(s.into());
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                result = Err("the NAS stopped responding".into());
                break;
            }
        }
    }
    let _ = child.kill();
    // Do not wait for a child stuck in the kernel; reap it in the background.
    std::thread::spawn(move || child.wait());
    result
}

// ----------------------------------------------------------------- child side

fn say(v: Value) {
    println!("{v}");
}

pub fn child_main(data: &Path) -> i32 {
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::nice(15);
    }
    // The slideshow must survive if memory runs out: offer this process first.
    let _ = fs::write("/proc/self/oom_score_adj", "900");
    let mut s = String::new();
    let _ = std::io::stdin().read_to_string(&mut s);
    let j: Value = serde_json::from_str(&s).unwrap_or_default();
    match child_run(data, &j) {
        Ok(m) => { say(json!({"ok": m})); 0 }
        Err(e) => { say(json!({"error": e})); 1 }
    }
}

fn child_run(data: &Path, j: &Value) -> Result<String, String> {
    let g = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let path = g("path");
    let root = if path.starts_with('/') {
        PathBuf::from(&path) // local folder; used by the tests
    } else {
        let u = smb::parse_unc(&path).ok_or("the NAS path is not valid")?;
        let ip = smb::probe(&u.host)?;
        // In a mount namespace of its own the share disappears together with this process.
        unsafe {
            if libc::unshare(libc::CLONE_NEWNS) == 0 {
                libc::mount(std::ptr::null(), c"/".as_ptr(), std::ptr::null(),
                            libc::MS_REC | libc::MS_PRIVATE, std::ptr::null());
            }
        }
        let at = PathBuf::from("/run/nas");
        smb::mount(&u, ip, &g("username"), &g("password"), &at)?;
        at
    };
    let panel = (j["panel"][0].as_u64().unwrap_or(1280) as u32, j["panel"][1].as_u64().unwrap_or(800) as u32);
    let r = mirror(data, &root, panel, &g("frame"));
    if !path.starts_with('/') {
        smb::unmount(&root);
    }
    r
}

/// QNAP keeps thumbnails, snapshots and the recycle bin inside the share.
fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || name.starts_with('@') || name.starts_with('#') || name == "$RECYCLE.BIN"
}

fn scan(dir: &Path, rel: &str, out: &mut Vec<(String, u64, u64)>, depth: u32) -> std::io::Result<()> {
    if depth > 16 {
        return Ok(());
    }
    for e in fs::read_dir(dir)? {
        let e = e?;
        let Ok(name) = e.file_name().into_string() else { continue };
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let t = e.file_type()?;
        if t.is_dir() {
            if !skip_dir(&name) {
                scan(&e.path(), &r, out, depth + 1)?;
            }
        } else if t.is_file() && !name.starts_with('.') {
            let ext = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
            if picture::EXTENSIONS.contains(&ext.as_str()) {
                let m = e.metadata()?;
                let mt = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                out.push((r, m.len(), mt));
            }
        }
    }
    Ok(())
}

fn free_mb(p: &Path) -> u64 {
    let Ok(c) = std::ffi::CString::new(p.to_string_lossy().as_bytes()) else { return 0 };
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return 0;
    }
    s.f_bavail as u64 * s.f_frsize as u64 / (1 << 20)
}

pub fn free_space_mb(p: &Path) -> u64 {
    free_mb(p)
}

fn save(data: &Path, ix: &Index) -> Result<(), String> {
    util::write_atomic(&index_path(data), &serde_json::to_vec(ix).unwrap())
        .map_err(|e| format!("cannot save the photo index: {e}"))
}

fn mirror(data: &Path, root: &Path, panel: (u32, u32), frame: &str) -> Result<String, String> {
    let mut ix = load_index(data);
    let mut list = Vec::new();
    scan(root, "", &mut list, 0).map_err(|e| format!("cannot list the NAS folder: {e}"))?;
    if list.is_empty() {
        // Could be a share whose disk is not mounted yet. Never wipe the cache for that.
        return Err("the NAS folder contains no photos; keeping the cached ones".into());
    }
    if ix.panel != panel {
        for e in ix.files.values_mut() {
            e.mtime = 0; // fetch again in the size this panel needs
        }
        ix.panel = panel;
    }
    // A photo that kills this process three times in a row is skipped from then on.
    let attempt = data.join("attempt.json");
    let mut tries: (String, u32) = fs::read(&attempt).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();

    let mut todo: Vec<&(String, u64, u64)> = list.iter().filter(|(n, size, mt)| {
        !ix.files.get(n).is_some_and(|e| e.size == *size && e.mtime == *mt
            && (e.error.is_some() || e.id.as_ref().is_some_and(|i| photo_path(data, i).exists())))
    }).collect();
    // Each frame starts with different photos, so ten empty frames fill up without waiting
    // for each other and can show ten different pictures early on.
    todo.sort_by_cached_key(|(n, ..)| Sha256::digest(format!("{frame}\0{n}").as_bytes()));

    let total = todo.len() as u64;
    let mut added = 0;
    for (i, (name, size, mt)) in todo.into_iter().enumerate() {
        say(json!({"progress": [i, total]}));
        if free_mb(data) < 300 {
            save(data, &ix)?;
            say(json!({"changed": true}));
            return Err("the SD card is full".into());
        }
        let mut entry = Entry { size: *size, mtime: *mt, id: None, error: None, info: None };
        let n = if tries.0 == *name { tries.1 + 1 } else { 1 };
        if n > 3 {
            entry.error = Some("could not be processed".into());
        } else if *size > 300 << 20 {
            entry.error = Some("file is larger than 300 MB".into());
        } else {
            let _ = util::write_atomic(&attempt, &serde_json::to_vec(&(name, n)).unwrap());
            let raw = match fs::read(root.join(name)) {
                Ok(r) => r,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    let _ = fs::remove_file(&attempt);
                    save(data, &ix)?;
                    say(json!({"changed": true}));
                    return Err(format!("connection to the NAS lost: {e}"));
                }
            };
            if raw.len() as u64 != *size {
                continue; // still being copied onto the NAS; next round picks it up
            }
            entry.info = Some(info::read(&raw, name));
            let id = util::hex(&Sha256::digest(&raw)[..16]);
            match picture::decode(&raw) {
                Ok(img) => {
                    drop(raw);
                    let img = picture::shrink_for_cache(img, panel.0.max(panel.1), panel.0.min(panel.1));
                    let p = photo_path(data, &id);
                    fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
                    util::write_atomic(&p, &picture::encode_jpeg(&img)?)
                        .map_err(|e| format!("cannot write to the SD card: {e}"))?;
                    entry.id = Some(id);
                    added += 1;
                }
                Err(e) => entry.error = Some(e),
            }
        }
        tries = Default::default();
        ix.files.insert(name.clone(), entry);
        // Early photos should reach the screen at once; later the index is saved less often.
        if added < 10 || i % 25 == 0 {
            save(data, &ix)?;
            say(json!({"changed": true}));
        }
    }
    let _ = fs::remove_file(&attempt);

    // The listing was complete, so whatever is missing from it was deleted on the NAS.
    let present: HashSet<&String> = list.iter().map(|l| &l.0).collect();
    let before = ix.files.len();
    ix.files.retain(|n, _| present.contains(n));
    let removed = before - ix.files.len();
    save(data, &ix)?;
    say(json!({"changed": true}));
    let used: HashSet<Pid> = ix.files.values().filter_map(|e| e.id.clone()).collect();
    for d in fs::read_dir(data.join("photos")).into_iter().flatten().flatten() {
        for f in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if !n.strip_suffix(".jpg").is_some_and(|id| used.contains(id)) {
                let _ = fs::remove_file(f.path());
            }
        }
    }
    captions(data, root, &mut ix)?;
    let failed = ix.files.values().filter(|e| e.error.is_some()).count();
    Ok(format!("{} photos, {added} new, {removed} removed, {failed} unreadable", used.len()))
}

/// Photos copied by an older version have no date and place yet. Reading the beginning of the file is enough for most.
fn captions(data: &Path, root: &Path, ix: &mut Index) -> Result<(), String> {
    let todo: Vec<String> = ix.files.iter().filter(|(_, e)| e.id.is_some() && e.info.is_none()).map(|(n, _)| n.clone()).collect();
    for (i, name) in todo.iter().enumerate() {
        let p = root.join(name);
        let mut head = Vec::new();
        let r = fs::File::open(&p).and_then(|f| f.take(256 << 10).read_to_end(&mut head)).and_then(|n| {
            if n == 256 << 10 && !info::head_is_enough(&head) { head = fs::read(&p)?; }
            Ok(())
        });
        match r {
            Ok(()) => ix.files.get_mut(name).unwrap().info = Some(info::read(&head, name)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => { save(data, ix)?; return Err(format!("connection to the NAS lost: {e}")); }
        }
        if i % 200 == 199 || i + 1 == todo.len() {
            save(data, ix)?;
            say(json!({"changed": true}));
        }
    }
    Ok(())
}

pub fn log_result(r: &Result<String, String>) {
    match r {
        Ok(s) => log!("sync finished: {s}"),
        Err(e) => log!("sync: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(n: &str) -> (PathBuf, PathBuf) {
        let b = std::env::temp_dir().join(format!("pf-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&b);
        let (d, s) = (b.join("data"), b.join("nas"));
        fs::create_dir_all(&d).unwrap();
        fs::create_dir_all(s.join("trip/@Recycle")).unwrap();
        (d, s)
    }
    fn photo(p: &Path, c: u8) {
        let i = image::RgbImage::from_pixel(64, 48, image::Rgb([c, 0, 255 - c]));
        fs::write(p, picture::encode_jpeg(&i).unwrap()).unwrap();
    }

    #[test]
    fn mirror_adds_removes_dedupes_and_survives_an_empty_share() {
        let (d, s) = dirs("mirror");
        photo(&s.join("a.jpg"), 10);
        photo(&s.join("trip/b.JPG"), 90);
        fs::copy(s.join("a.jpg"), s.join("trip/copy of a.jpg")).unwrap();
        photo(&s.join("trip/@Recycle/old.jpg"), 200);
        fs::write(s.join("bad.jpg"), b"not a photo").unwrap();
        mirror(&d, &s, (1280, 800), "f").unwrap();
        let l = load(&d);
        assert_eq!((l.ids.len(), l.failed.len()), (2, 1));

        // As left behind by version 1.0: no date and place yet. A second look adds them without copying again.
        let x = info::tests::exif(true, "2019:08:14 12:00:00", 50.54, -4.94);
        let mut j = fs::read(s.join("trip/b.JPG")).unwrap();
        j.splice(2..2, [&[0xff, 0xe1, 0, x.len() as u8 + 8][..], b"Exif\0\0", &x].concat());
        fs::write(s.join("trip/b.JPG"), j).unwrap();
        mirror(&d, &s, (1280, 800), "f").unwrap();
        let caption = || { let l = load(&d); l.info.values().map(|i| i.caption("both", "GB")).filter(|c| !c.is_empty()).collect::<Vec<_>>() };
        assert_eq!(caption(), ["Padstow  \u{b7}  August 2019"]);
        let mut old: Value = serde_json::from_slice(&fs::read(index_path(&d)).unwrap()).unwrap();
        for e in old["files"].as_object_mut().unwrap().values_mut() { e.as_object_mut().unwrap().remove("info"); }
        fs::write(index_path(&d), old.to_string()).unwrap();
        assert!(caption().is_empty());
        assert!(mirror(&d, &s, (1280, 800), "f").unwrap().contains(" 0 new"));
        assert_eq!(caption(), ["Padstow  \u{b7}  August 2019"]);

        fs::remove_file(s.join("trip/b.JPG")).unwrap();
        fs::remove_file(s.join("a.jpg")).unwrap(); // its copy is still there
        mirror(&d, &s, (1280, 800), "f").unwrap();
        assert_eq!(load(&d).ids.len(), 1);

        fs::remove_dir_all(&s).unwrap();
        assert!(mirror(&d, &s, (1280, 800), "f").is_err());
        fs::create_dir_all(&s).unwrap();
        assert!(mirror(&d, &s, (1280, 800), "f").is_err());
        assert_eq!(load(&d).ids.len(), 1);
    }
}
