// The Pi 4 has no crypto instructions. With them the program would end in the middle of an update.
#[cfg(all(target_arch = "aarch64", target_os = "linux", any(target_feature = "aes", target_feature = "sha2")))]
compile_error!("built for a processor with crypto instructions, which the Pi 4 is not: see .cargo/config.toml");

mod config;
mod coord;
mod display;
mod heif;
mod info;
mod library;
mod mgmt;
mod net;
mod ota;
mod panel;
mod peers;
mod picture;
mod power;
mod smb;
mod touch;
mod util;

use config::{Config, Store};
use coord::{ClaimStatus, Coord, Pid};
use display::{Display, Watchdog};
use image::RgbImage;
use library::Library;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use touch::Gesture;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

const FADE: Duration = Duration::from_millis(1200);
/// A photo is claimed this long before it is due, leaving time for a few retries.
const LEAD: Duration = Duration::from_millis(3500);
const HEARTBEAT: Duration = Duration::from_secs(3);

/// Somebody who swipes does not want to wait.
const QUICK_FADE: Duration = Duration::from_millis(350);
/// A paused frame carries on by itself, in case it was touched by accident or forgotten.
const PAUSE_AT_MOST: Duration = Duration::from_secs(3600);
/// How many photos swiping back can reach.
const HISTORY: usize = 100;

#[derive(Default, Clone)]
struct SyncState {
    text: String,
    running: bool,
    nas_online: Option<bool>,
    finished: Option<Instant>,
    progress: (u64, u64),
}

struct App {
    id: String,
    data: PathBuf,
    store: Store,
    cfg: RwLock<Config>,
    /// Panel size as (long side, short side).
    panel: (AtomicU32, AtomicU32),
    coord: Mutex<Coord>,
    lib: RwLock<Arc<Library>>,
    sync: Mutex<SyncState>,
    peers: peers::Net,
    now_showing: Mutex<String>,
    last_update: Mutex<Option<String>>,
    sync_now: AtomicBool,
    skip: AtomicBool,
    paused: AtomicBool,
    identify: AtomicBool,
    redraw: AtomicBool,
    healthy: AtomicBool,
    installing: Mutex<()>,
}

impl App {
    fn cfg(&self) -> Config {
        self.cfg.read().unwrap().clone()
    }

    fn name(&self) -> String {
        let c = self.cfg.read().unwrap();
        if c.name.is_empty() { format!("Frame {}", &self.id[self.id.len().saturating_sub(4)..]) } else { c.name.clone() }
    }

    fn reload_library(&self) {
        *self.lib.write().unwrap() = Arc::new(library::load(&self.data));
    }

    /// Tell every frame what we show and want.
    fn announce(&self, hello: bool) {
        let (m, known) = {
            let c = self.coord.lock().unwrap();
            (c.state(hello), c.roster.values().map(|k| k.ip.clone()).collect::<Vec<_>>())
        };
        self.peers.send_all(&self.cfg.read().unwrap().key(), &m, &known);
    }

    fn status(&self) -> Value {
        let c = self.cfg();
        let s = self.sync.lock().unwrap().clone();
        let n = net::STATE.lock().unwrap().clone();
        let lib = self.lib.read().unwrap().clone();
        let temp = util::read_trim("/sys/class/thermal/thermal_zone0/temp").and_then(|t| t.parse::<f64>().ok());
        json!({
            "id": self.id, "name": self.name(), "version": ota::version(), "ip": n.ip,
            "ssid": n.ssid, "signal": n.signal, "orientation": c.orientation,
            "panel_size": format!("{}x{}", self.panel.0.load(SeqCst), self.panel.1.load(SeqCst)),
            "photos": lib.ids.len(), "unreadable": lib.failed.len(), "showing": *self.now_showing.lock().unwrap(),
            "paused": self.paused.load(SeqCst),
            "nas_online": s.nas_online, "sync": s.text, "syncing": s.running,
            "sync_progress": [s.progress.0, s.progress.1],
            "last_sync_secs": s.finished.map(|t| t.elapsed().as_secs()),
            "free_mb": library::free_space_mb(&self.data),
            "peers": self.coord.lock().unwrap().reachable_peers(Instant::now()),
            "slot": ota::slot_name(), "panel_problem": *panel::PROBLEM.lock().unwrap(), "on_trial": ota::on_trial(), "update_blocked": ota::blocked(),
            "last_update": *self.last_update.lock().unwrap(),
            "power_dips": power::dips().0, "power_last_secs": power::dips().1,
            "uptime_secs": util::uptime() as u64, "temperature": temp.map(|t| t / 1000.0),
        })
    }

    fn info_lines(&self) -> Vec<String> {
        let n = net::STATE.lock().unwrap().clone();
        let s = self.sync.lock().unwrap().clone();
        let c = self.cfg();
        let net = if n.ip.is_empty() {
            if c.wifi.ssid.is_empty() { "No Wi-Fi configured - prepare the SD card with Photo Frame Manager".into() }
            else { format!("Connecting to Wi-Fi \"{}\"", c.wifi.ssid) }
        } else if n.ssid.is_empty() { format!("Address {}", n.ip) }
        else { format!("Address {}   Wi-Fi \"{}\"", n.ip, n.ssid) };
        vec![
            net,
            format!("{} photos on this frame   Source {}", self.lib.read().unwrap().ids.len(), c.nas_path()),
            if s.running && s.progress.1 > 0 { format!("Copying photo {} of {}", s.progress.0 + 1, s.progress.1) }
            else { s.text },
            format!("Version {}   System {}", ota::version(), ota::slot_name()),
        ]
    }
}

fn frame_id() -> String {
    std::env::var("PF_ID").ok()
        .or_else(|| util::read_trim("/proc/device-tree/serial-number"))
        .or_else(|| util::read_trim("/sys/class/net/eth0/address").map(|m| m.replace(':', "")))
        .filter(|s| s.len() >= 4).unwrap_or_else(|| "unknown".into())
}

// --------------------------------------------------------------- background jobs

fn peer_loop(app: &App) {
    loop {
        let key = || app.cfg.read().unwrap().key();
        match app.peers.recv(key) {
            Some(peers::Incoming::Peer(m, from)) => {
                let r = app.coord.lock().unwrap().on_msg(m, &from.ip().to_string(), Instant::now());
                if let Some(r) = r {
                    app.peers.send_to(&key(), &r, from);
                }
            }
            Some(peers::Incoming::Probe(from)) => {
                let check = util::hex(&mgmt::hmac(&key(), &[b"key check", app.id.as_bytes()])[..8]);
                app.peers.answer_probe(&json!({"t": "here", "id": app.id, "name": app.name(), "port": mgmt::PORT,
                    "version": ota::version(), "orientation": app.cfg.read().unwrap().orientation,
                    "check": check}), from);
            }
            None => {}
        }
    }
}

fn save_roster(app: &App) {
    let r = app.coord.lock().unwrap().roster.clone();
    let _ = util::write_atomic(&app.data.join("frames.json"), &serde_json::to_vec(&r).unwrap());
}

fn heartbeat_loop(app: &App) {
    let mut saved: Vec<(String, String)> = vec![];
    let mut aged = Instant::now();
    loop {
        app.announce(false);
        std::thread::sleep(HEARTBEAT);
        let mut dirty = false;
        if aged.elapsed() > Duration::from_secs(600) {
            dirty = app.coord.lock().unwrap().age_roster(aged.elapsed().as_secs(), Instant::now());
            aged = Instant::now();
        }
        let now: Vec<_> = app.coord.lock().unwrap().roster.iter().map(|(i, k)| (i.clone(), k.ip.clone())).collect();
        if dirty || now != saved {
            saved = now;
            save_roster(app);
        }
    }
}

fn sync_loop(app: &App) {
    // Ten frames switched on together should not hit the NAS in the same second.
    let mut wait = Duration::from_secs_f64(util::random_between(1.0, 5.0));
    loop {
        let t = Instant::now();
        while t.elapsed() < wait && !app.sync_now.swap(false, SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
        }
        let c = app.cfg();
        if !c.nas_path().starts_with('/') && net::STATE.lock().unwrap().ip.is_empty() {
            app.sync.lock().unwrap().text = "Waiting for the network".into();
            wait = Duration::from_secs(3);
            continue;
        }
        let job = library::Job {
            path: c.nas_path(), username: c.nas.username.clone(), password: c.nas.password.clone(),
            panel: (app.panel.0.load(SeqCst), app.panel.1.load(SeqCst)), frame: app.id.clone(),
        };
        app.sync.lock().unwrap().running = true;
        let r = library::run_job(&app.data, &job, |e| match e {
            library::Event::Progress(i, n) => {
                let mut s = app.sync.lock().unwrap();
                s.nas_online = Some(true);
                s.progress = (i, n);
            }
            library::Event::Changed => app.reload_library(),
        });
        app.reload_library();
        let mut s = app.sync.lock().unwrap();
        s.running = false;
        s.progress = (0, 0);
        let text = match &r { Ok(m) => m.clone(), Err(e) => e.clone() };
        if text != s.text {
            library::log_result(&r);
        }
        s.text = text;
        s.nas_online = Some(r.is_ok());
        wait = if r.is_ok() {
            s.finished = Some(Instant::now());
            Duration::from_secs(c.sync_minutes as u64 * 60)
        } else {
            // Notice soon when the NAS comes back, but do not pester it.
            Duration::from_secs(60)
        }.mul_f64(util::random_between(0.9, 1.1));
    }
}

/// During the first boot of an update, decide whether to keep it.
fn trial_loop(app: &App) {
    if !ota::on_trial() {
        return;
    }
    log!("first boot of an update; checking that everything works");
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_secs(1));
        // The update arrived over the network, so the new system must get online too.
        let online = !net::STATE.lock().unwrap().ip.is_empty();
        if app.healthy.load(SeqCst) && online && t.elapsed() > Duration::from_secs(40) {
            match ota::commit() {
                Ok(()) => {
                    *app.last_update.lock().unwrap() = ota::update_result(&app.data);
                    return;
                }
                Err(e) => log!("could not confirm the update: {e}"),
            }
        }
    }
    log!("the update is not healthy; going back to the previous system");
    ota::reboot(None);
}

// ------------------------------------------------------------------ management

fn manage(app: &Arc<App>, c: &mut mgmt::Conn) -> io::Result<()> {
    loop {
        let mgmt::Rec::Json(q) = c.recv()? else { continue };
        let ok = |v: Value| json!({"ok": v});
        let r = match q["cmd"].as_str().unwrap_or("") {
            "status" => ok(app.status()),
            "get_config" => ok(app.cfg.read().unwrap().public_json()),
            "log" => ok(panel::report(&app.cfg(), &app.data).replace('\r', "").into()),
            "unreadable" => ok(json!(app.lib.read().unwrap().failed)),
            "identify" => { app.identify.store(true, SeqCst); ok(true.into()) }
            "next" => { app.skip.store(true, SeqCst); ok(true.into()) }
            "sync" => { app.sync_now.store(true, SeqCst); ok(true.into()) }
            "reboot" => {
                c.send(&ok(true.into()))?;
                std::thread::sleep(Duration::from_millis(500));
                ota::reboot(None);
            }
            "set_config" => match set_config(app, &q["set"]) {
                Ok(()) => ok(app.cfg.read().unwrap().public_json()),
                Err(e) => json!({"error": e}),
            },
            "update" => match receive_update(app, c, &q) {
                Ok(v) => {
                    c.send(&ok(v.into()))?;
                    std::thread::sleep(Duration::from_millis(500));
                    ota::reboot_into_trial();
                }
                Err(e) => { log!("update: {e}"); json!({"error": e.to_string()}) }
            },
            x => json!({"error": format!("unknown command '{x}'")}),
        };
        c.send(&r)?;
    }
}

fn set_config(app: &Arc<App>, change: &Value) -> Result<(), String> {
    let (old, new) = {
        let mut c = app.cfg.write().unwrap();
        let (old, new) = (c.clone(), c.merged(change)?);
        app.store.save(&new).map_err(|e| format!("could not save: {e}"))?;
        *c = new.clone();
        (old, new)
    };
    log!("settings changed");
    app.coord.lock().unwrap().name = app.name();
    if new.nas != old.nas || new.orientation != old.orientation {
        app.sync_now.store(true, SeqCst);
    }
    if (&new.orientation, new.flip, &new.fit, &new.caption) != (&old.orientation, old.flip, &old.fit, &old.caption) {
        app.redraw.store(true, SeqCst);
    }
    if new.panel != old.panel {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            check_panel(&app.cfg().panel);
        });
    }
    Ok(())
}

fn remember_wifi(app: &App, joined: &config::Wifi) {
    let mut c = app.cfg.write().unwrap();
    if c.wifi != *joined {
        return; // changed again in the meantime
    }
    c.wifi_previous = joined.clone();
    match app.store.save(&c) {
        Ok(()) => log!("Wi-Fi '{}' works; kept as the fallback for later changes", joined.ssid),
        Err(e) => log!("could not save: {e}"),
    }
}

fn receive_update(app: &App, c: &mut mgmt::Conn, q: &Value) -> io::Result<String> {
    let bad = |m: &str| io::Error::other(m.to_string());
    let _one = app.installing.try_lock().map_err(|_| bad("an update is already being installed"))?;
    if let Some(b) = ota::blocked() {
        return Err(bad(&b));
    }
    let size = q["size"].as_u64().ok_or_else(|| bad("size is missing"))?;
    if size > 400 << 20 || library::free_space_mb(&app.data) < (size >> 20) + 50 {
        return Err(bad("not enough free space on the SD card"));
    }
    let tmp = app.data.join("incoming.pfu");
    let mut f = std::fs::File::create(&tmp)?;
    c.send(&json!({"ok": "ready"}))?;
    let mut got = 0;
    while got < size {
        let mgmt::Rec::Data(d) = c.recv()? else { return Err(bad("expected update data")) };
        got += d.len() as u64;
        f.write_all(&d)?;
        // Paces the sender and drives its progress bar.
        c.send(&json!({"received": got}))?;
    }
    f.sync_all()?;
    drop(f);
    let r = ota::install(&tmp, &app.cfg().panel, &app.data);
    let _ = std::fs::remove_file(&tmp);
    r.map(|(_, v)| v)
}

fn check_panel(panel: &str) {
    match ota::apply_panel(panel) {
        Ok(true) => {
            log!("panel type set to {panel}; restarting to use it");
            ota::reboot(None);
        }
        Ok(false) => {}
        Err(e) => log!("panel selection: {e}"),
    }
}

// ------------------------------------------------------------------- slideshow

/// For the ten-frame test: when exactly was which photo visible?
fn trace(kind: &str, pid: &str) {
    use std::sync::OnceLock;
    static F: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    let f = F.get_or_init(|| std::env::var("PF_TRACE").ok()
        .and_then(|p| std::fs::File::create(p).ok()).map(Mutex::new));
    if let Some(f) = f {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        let _ = writeln!(f.lock().unwrap(), "{t:.4} {kind} {pid}");
    }
}

struct Show<'a> {
    app: &'a App,
    disp: Display,
    dog: Watchdog,
    /// The current photo, upright, without any text on it.
    base: RgbImage,
    current: Option<Pid>,
    /// Something on top of the photo, until when.
    overlay: Option<(Instant, Overlay)>,
    touch: mpsc::Receiver<Gesture>,
}

#[derive(Clone, Copy)]
enum Overlay {
    /// Name and details of the frame.
    Info,
    Note(&'static str),
}

impl Show<'_> {
    fn upright_size(&self, c: &Config) -> (u32, u32) {
        let (l, s) = (self.disp.w.max(self.disp.h), self.disp.w.min(self.disp.h));
        if c.orientation == "portrait" { (s, l) } else { (l, s) }
    }

    fn pixels(&self) -> Vec<u8> {
        let c = self.app.cfg();
        let caption = self.current.as_ref()
            .and_then(|p| self.app.lib.read().unwrap().info.get(p).map(|i| i.caption(&c.caption, &c.country))).unwrap_or_default();
        let mut i = std::borrow::Cow::Borrowed(&self.base);
        if !caption.is_empty() {
            picture::caption(i.to_mut(), &caption);
        }
        match self.overlay {
            Some((_, Overlay::Info)) => picture::panel_text(i.to_mut(), &self.app.name(), &self.app.info_lines()),
            Some((_, Overlay::Note(s))) => picture::note(i.to_mut(), s),
            None => {}
        }
        picture::to_panel(&i, self.turn())
    }

    fn turn(&self) -> u32 {
        let c = self.app.cfg();
        let quarter = if self.upright_size(&c).0 == self.disp.w { 0 } else { 90 };
        quarter + if c.flip { 180 } else { 0 }
    }

    fn note(&mut self, s: &'static str) {
        self.overlay = Some((Instant::now() + Duration::from_millis(1800), Overlay::Note(s)));
        self.present(false);
    }

    fn present(&mut self, fade: bool) {
        self.present_in(fade.then_some(FADE));
    }

    fn present_in(&mut self, fade: Option<Duration>) {
        let p = self.pixels();
        let r = if let Some(t) = fade { self.disp.fade_to(p, t, || touch::WAITING.load(SeqCst)) } else { self.disp.show(p) };
        match r {
            Ok(()) => self.app.healthy.store(true, SeqCst),
            Err(e) => {
                // The supervisor restarts us, which re-opens the display from scratch.
                log!("display error: {e}");
                std::process::exit(1);
            }
        }
    }

    fn splash(&mut self) {
        let (w, h) = self.upright_size(&self.app.cfg());
        self.base = RgbImage::from_fn(w, h, |_, y| {
            let k = (y * 26 / h) as u8;
            image::Rgb([20 + k / 2, 24 + k / 2, 34 + k])
        });
        let old = self.overlay.replace((Instant::now(), Overlay::Info));
        self.present(false);
        self.overlay = old;
    }

    fn info(&mut self) {
        self.overlay = Some((Instant::now() + Duration::from_secs(20), Overlay::Info));
        self.present(false);
    }

    /// Everything that is not about choosing photos.
    fn housekeeping(&mut self) {
        self.dog.beat();
        if self.app.identify.swap(false, SeqCst) {
            self.info();
        } else if self.overlay.is_some_and(|(t, _)| Instant::now() > t) {
            self.overlay = None;
            if self.current.is_some() {
                self.present(false);
            }
        }
        if self.app.redraw.swap(false, SeqCst) {
            if let Some(p) = self.current.clone() {
                if let Ok(i) = prepare(self.app, &p, self.upright_size(&self.app.cfg())) {
                    self.base = i;
                    self.present(false);
                }
            }
        }
    }
}

fn prepare(app: &App, pid: &str, size: (u32, u32)) -> Result<RgbImage, String> {
    let raw = std::fs::read(library::photo_path(&app.data, pid)).map_err(|e| e.to_string())?;
    Ok(picture::compose(&picture::decode(&raw)?, size.0, size.1, &app.cfg.read().unwrap().fit))
}

fn slideshow(app: &Arc<App>, disp: Display, dog: Watchdog, touch: mpsc::Receiver<Gesture>) -> ! {
    let mut s = Show { app, disp, dog, base: RgbImage::new(1, 1), current: None, overlay: None, touch };
    s.splash();

    // Ask who is there before showing anything.
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(3) {
        app.announce(true);
        std::thread::sleep(Duration::from_millis(500));
        s.dog.beat();
    }

    let (tx, rx) = mpsc::channel::<(Pid, (u32, u32))>();
    let (done_tx, done_rx) = mpsc::channel();
    {
        let app = app.clone();
        std::thread::spawn(move || {
            for (pid, size) in rx {
                let r = prepare(&app, &pid, size);
                if done_tx.send((pid, r)).is_err() {
                    break;
                }
            }
        });
    }

    let mut recent: VecDeque<Pid> = VecDeque::new();
    let mut avoid: HashMap<Pid, Instant> = HashMap::new();
    let mut ready: Option<(Pid, RgbImage)> = None;
    let mut claimed: Option<Pid> = None;
    // What was shown, for swiping back and forth, and where in it we are.
    let mut history: Vec<Pid> = vec![];
    let mut at = 0;
    // While looking for a photo in the history: the direction and the last place tried.
    let mut walk: Option<(isize, usize)> = None;
    let mut paused: Option<Instant> = None;
    let mut by_hand = false;
    let mut due = Instant::now();
    let (mut last_send, mut last_splash) = (Instant::now(), Instant::now());
    let mut retry_at = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(20));
        s.housekeeping();
        let c = app.cfg();
        let now = Instant::now();
        // A lower maximum set in the manager applies to the photo already on screen, too.
        due = due.min(now + Duration::from_secs(c.refresh_max as u64));
        if app.skip.swap(false, SeqCst) || app.coord.lock().unwrap().must_move() {
            due = due.min(now);
            paused = None;
        }
        touch::WAITING.store(false, SeqCst);
        if let Ok(g) = s.touch.try_recv() {
            let left = match g {
                Gesture::Swipe(x, y) => touch::swipe_left(x, y, s.turn(), (s.disp.w, s.disp.h)),
                _ => None,
            };
            let info = matches!(s.overlay, Some((_, Overlay::Info)));
            match g {
                Gesture::Hold => s.info(),
                // Any touch closes the info screen, and does nothing else.
                _ if info => { s.overlay = None; if s.current.is_some() { s.present(false); } }
                _ if s.current.is_none() => {}
                Gesture::Tap => {
                    paused = if paused.is_some() { None } else { Some(now) };
                    due = now + Duration::from_secs_f64(util::random_between(c.refresh_min as f64, c.refresh_max as f64));
                    s.note(if paused.is_some() { "Paused" } else { "Carrying on" });
                }
                Gesture::Swipe(..) => {
                    log!("swipe {}", match left { Some(true) => "to the left: next photo", Some(false) => "to the right: previous photo", None => "up or down: ignored" });
                    if let Some(left) = left {
                        paused = None;
                        by_hand = true;
                        retry_at = now;
                        walk = (!left || at + 1 < history.len()).then_some((if left { 1 } else { -1 }, at));
                        // Something else may already be on its way; "next" is content with that.
                        if walk.is_some() && claimed.take().is_some() {
                            ready = None;
                            app.coord.lock().unwrap().drop_claim();
                            app.announce(false);
                        }
                        if left { due = now; }
                    }
                }
            }
        }
        if paused.is_some_and(|t| now - t > PAUSE_AT_MOST) {
            paused = None;
        }
        app.paused.store(paused.is_some(), SeqCst);
        if paused.is_some() {
            if claimed.take().is_some() {
                // Do not keep it from the others.
                ready = None;
                app.coord.lock().unwrap().drop_claim();
                app.announce(false);
            }
            continue;
        }
        while let Ok((pid, r)) = done_rx.try_recv() {
            if claimed.as_ref() == Some(&pid) {
                match r {
                    Ok(i) => ready = Some((pid, i)),
                    Err(e) => {
                        log!("cannot show {pid}: {e}");
                        avoid.insert(pid, now + Duration::from_secs(3600));
                        app.coord.lock().unwrap().drop_claim();
                        claimed = None;
                    }
                }
            }
        }

        if claimed.is_none() {
            if s.current.is_none() && s.overlay.is_none() && last_splash.elapsed() > Duration::from_secs(1) {
                last_splash = now;
                s.splash();
            }
            avoid.retain(|_, t| *t > now);
            let lib = app.lib.read().unwrap().clone();
            if let Some((step, from)) = walk {
                // The nearest one that still exists and is not on another frame right now.
                let mut co = app.coord.lock().unwrap();
                let mut i = from as isize + step;
                while let Some(p) = usize::try_from(i).ok().and_then(|i| history.get(i)) {
                    if s.current.as_ref() != Some(p) && lib.names.contains_key(p) && !avoid.contains_key(p) && co.allowed(p, now) {
                        break;
                    }
                    i += step;
                }
                let Some(p) = usize::try_from(i).ok().and_then(|i| history.get(i)).cloned() else {
                    drop(co);
                    walk = None;
                    if step < 0 {
                        by_hand = false;
                        s.note("No earlier photo");
                    }
                    continue;
                };
                co.claim(p.clone(), now);
                drop(co);
                walk = Some((step, i as usize));
                due = now;
                app.announce(false);
                last_send = now;
                let _ = tx.send((p.clone(), s.upright_size(&c)));
                ready = None;
                claimed = Some(p);
                continue;
            }
            if now + LEAD < due || now < retry_at {
                continue;
            }
            let mut skip: HashSet<Pid> = recent.iter().cloned().collect();
            skip.extend(avoid.keys().cloned());
            let mut co = app.coord.lock().unwrap();
            match co.pick(&lib.ids, &skip, now, util::random_below).filter(|p| !avoid.contains_key(p)) {
                Some(p) => {
                    co.claim(p.clone(), now);
                    drop(co);
                    app.announce(false);
                    last_send = now;
                    let _ = tx.send((p.clone(), s.upright_size(&c)));
                    ready = None;
                    claimed = Some(p);
                }
                None => {
                    // Fewer photos than frames: stay on the current one rather than repeat.
                    retry_at = now + Duration::from_millis(if s.current.is_some() { 1000 } else { 300 });
                }
            }
            continue;
        }

        let st = app.coord.lock().unwrap().claim_status(now);
        match st {
            ClaimStatus::Pending => {
                if last_send.elapsed() > Duration::from_millis(250) {
                    last_send = now;
                    app.announce(false);
                }
            }
            ClaimStatus::Lost | ClaimStatus::None => {
                avoid.insert(claimed.take().unwrap(), now + Duration::from_secs(5));
                app.coord.lock().unwrap().drop_claim();
                app.announce(false);
            }
            ClaimStatus::Granted if now >= due && ready.is_some() => {
                let (pid, img) = ready.take().unwrap();
                {
                    let mut co = app.coord.lock().unwrap();
                    // Last look under the same lock that handles incoming claims.
                    if co.claim_status(Instant::now()) != ClaimStatus::Granted {
                        continue;
                    }
                    co.start_showing();
                }
                app.announce(false);
                trace("on", &pid);
                let old = s.current.replace(pid.clone());
                s.base = img;
                if matches!(s.overlay, Some((_, Overlay::Note(_)))) {
                    s.overlay = None;
                }
                s.present_in(old.is_some().then_some(if by_hand { QUICK_FADE } else { FADE }));
                by_hand = false;
                match walk.take() {
                    Some((_, i)) => at = i,
                    None => {
                        // Like a browser: a new photo replaces what "forward" would have led to.
                        history.truncate(at + 1);
                        if history.len() >= HISTORY { history.remove(0); }
                        history.push(pid.clone());
                        at = history.len() - 1;
                    }
                }
                if let Some(o) = old {
                    trace("off", &o);
                }
                app.coord.lock().unwrap().settled();
                app.announce(false);
                let lib = app.lib.read().unwrap().clone();
                *app.now_showing.lock().unwrap() = lib.names.get(&pid).cloned().unwrap_or_default();
                recent.push_back(pid);
                while recent.len() > (lib.ids.len() / 2).min(500) {
                    recent.pop_front();
                }
                claimed = None;
                due = Instant::now() + Duration::from_secs_f64(
                    util::random_between(c.refresh_min as f64, c.refresh_max as f64));
            }
            ClaimStatus::Granted => {}
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("sync") => std::process::exit(library::child_main(Path::new(&args[2]))),
        Some("version") => return println!("{}", ota::version()),
        // Test helper: show how a photo would look. preview IN OUT.png WxH mode
        Some("preview") => {
            let i = picture::decode(&std::fs::read(&args[2]).expect("read")).expect("decode");
            let (w, h) = args[4].split_once('x').expect("WxH");
            let mut o = picture::compose(&i, w.parse().unwrap(), h.parse().unwrap(), &args[5]);
            if let Some(t) = args.get(6) {
                picture::panel_text(&mut o, t, &args[7..]);
            }
            if let Ok(t) = std::env::var("PF_CAPTION") {
                picture::caption(&mut o, &t);
            }
            if let Ok(t) = std::env::var("PF_NOTE") {
                picture::note(&mut o, &t);
            }
            return o.save(&args[3]).expect("save");
        }
        _ => {}
    }

    log!("photo frame {} starting on {}", ota::version(), frame_id());
    let data = PathBuf::from(std::env::var("PF_DATA").unwrap_or("/data".into()));
    let _ = std::fs::create_dir_all(data.join("photos"));
    let _ = std::fs::remove_file(data.join("incoming.pfu"));
    ota::keep_trial_log(&data);
    std::thread::spawn(power::run);
    let dog = Watchdog::open();
    ota::upgrade_bootloader_if_needed();
    let store = Store::new(&data);
    let mut cfg = store.load();
    if let Some(better) = panel::check(&cfg.panel, &data) {
        log!("the panel is connected differently; changing the panel type to {better}");
        cfg.panel = better.into();
        if let Err(e) = store.save(&cfg) {
            log!("could not save: {e}");
        }
    }
    check_panel(&cfg.panel);
    let roster = std::fs::read(data.join("frames.json")).ok()
        .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let id = frame_id();
    let peers = loop {
        match peers::Net::open() {
            Ok(p) => break p,
            Err(e) => { log!("frame network port: {e}"); std::thread::sleep(Duration::from_secs(2)); }
        }
    };
    let app = Arc::new(App {
        coord: Mutex::new(Coord::new(id.clone(), cfg.name.clone(), roster)),
        id, store, peers,
        cfg: RwLock::new(cfg),
        panel: (AtomicU32::new(1280), AtomicU32::new(800)),
        lib: RwLock::new(Arc::new(library::load(&data))),
        sync: Mutex::new(SyncState::default()),
        now_showing: Mutex::new(String::new()),
        last_update: Mutex::new(ota::update_result(&data)),
        sync_now: false.into(), skip: false.into(), paused: false.into(), identify: false.into(), redraw: false.into(),
        healthy: false.into(), installing: Mutex::new(()),
        data,
    });
    log!("{}: {} photos cached", app.name(), app.lib.read().unwrap().ids.len());

    macro_rules! spawn {
        ($f:expr) => {{ let a = app.clone(); std::thread::spawn(move || $f(&a)); }};
    }
    // Networking and management come first: even with a wrong panel setting the frame
    // can then be reached and corrected from the PC.
    spawn!(|a: &Arc<App>| net::run(|| a.cfg(), |w| remember_wifi(a, w)));
    spawn!(|a: &Arc<App>| peer_loop(a));
    spawn!(|a: &Arc<App>| heartbeat_loop(a));
    spawn!(|a: &Arc<App>| trial_loop(a));
    {
        let (k, h) = (app.clone(), app.clone());
        std::thread::spawn(move || mgmt::serve(move || k.cfg.read().unwrap().key(), move |c| manage(&h, c)));
    }
    let (gestures, touch) = mpsc::channel();
    std::thread::spawn(move || touch::run(gestures));
    spawn!(|a: &Arc<App>| panel::report_if_needed(|| a.cfg(), &a.data));

    let disp = loop {
        match Display::open(|| dog.beat()) {
            Ok(d) => {
                let mut p = panel::PROBLEM.lock().unwrap();
                if p.starts_with("No picture") {
                    p.clear();
                }
                break d;
            }
            Err(e) => {
                log!("no picture possible: {e}");
                app.sync.lock().unwrap().text = format!("Display problem: {e}. Check the panel type");
                {
                    let mut p = panel::PROBLEM.lock().unwrap();
                    if p.is_empty() {
                        *p = format!("No picture: {e}. Check the panel type");
                    }
                }
                for _ in 0..20 {
                    dog.beat();
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    };
    app.panel.0.store(disp.w.max(disp.h), SeqCst);
    app.panel.1.store(disp.w.min(disp.h), SeqCst);
    spawn!(|a: &Arc<App>| sync_loop(a));
    slideshow(&app, disp, dog, touch)
}
