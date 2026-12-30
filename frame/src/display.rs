//! Puts finished pixels on the panel through the kernel's display driver (KMS).
//! No X server, no Wayland, no GPU stack.
use crate::{log, util};
use drm::buffer::Buffer;
use drm::control::{connector, crtc, dumbbuffer::DumbBuffer, framebuffer, Device as Ctl, Event, Mode, PageFlipFlags};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, BorrowedFd};
use std::time::{Duration, Instant};

struct Card(File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl Ctl for Card {}

struct Kms {
    card: Card,
    crtc: crtc::Handle,
    bufs: [(DumbBuffer, framebuffer::Handle); 2],
    front: usize,
}

pub struct Display {
    pub w: u32,
    pub h: u32,
    /// What is on the panel now, in panel order.
    current: Vec<u8>,
    kms: Option<Kms>,
}

/// a + (b - a) * t / 256 for every byte.
fn blend(dst: &mut [u8], a: &[u8], b: &[u8], t: u16) {
    for ((d, a), b) in dst.iter_mut().zip(a).zip(b) {
        *d = ((*a as u16 * (256 - t) + *b as u16 * t) >> 8) as u8;
    }
}

impl Kms {
    fn open_card(path: &str) -> Result<(Self, Mode), String> {
        let f = OpenOptions::new().read(true).write(true).open(path).map_err(|e| e.to_string())?;
        let card = Card(f);
        let e = |x: std::io::Error| x.to_string();
        let res = card.resource_handles().map_err(e)?;
        let mut conns: Vec<connector::Info> = res.connectors().iter()
            .filter_map(|c| card.get_connector(*c, true).ok())
            .filter(|c| c.state() == connector::State::Connected && !c.modes().is_empty()).collect();
        // The built-in panel wins over a monitor someone plugged in for debugging.
        conns.sort_by_key(|c| c.interface() != connector::Interface::DSI);
        let c = conns.first().ok_or("no display connected")?;
        let mode = *c.modes().iter()
            .find(|m| m.mode_type().contains(drm::control::ModeTypeFlags::PREFERRED))
            .unwrap_or(&c.modes()[0]);
        let crtc = c.encoders().iter().filter_map(|x| card.get_encoder(*x).ok())
            .flat_map(|x| res.filter_crtcs(x.possible_crtcs())).next().ok_or("no free display pipe")?;
        let (w, h) = mode.size();
        let mk = || -> Result<_, String> {
            let mut b = card.create_dumb_buffer((w as u32, h as u32), drm::buffer::DrmFourcc::Xrgb8888, 32).map_err(e)?;
            let fb = card.add_framebuffer(&b, 24, 32).map_err(e)?;
            card.map_dumb_buffer(&mut b).map_err(e)?.as_mut().fill(0);
            Ok((b, fb))
        };
        let bufs = [mk()?, mk()?];
        card.set_crtc(crtc, Some(bufs[0].1), (0, 0), &[c.handle()], Some(mode)).map_err(e)?;
        log!("display: {path} {:?} {w}x{h}@{}", c.interface(), mode.vrefresh());
        Ok((Kms { card, crtc, bufs, front: 0 }, mode))
    }

    fn flip(&mut self, w: usize, h: usize, fill: impl Fn(&mut [u8], std::ops::Range<usize>)) -> std::io::Result<()> {
        let back = 1 - self.front;
        let pitch = self.bufs[back].0.pitch() as usize;
        {
            let mut m = self.card.map_dumb_buffer(&mut self.bufs[back].0)?;
            for y in 0..h {
                fill(&mut m.as_mut()[y * pitch..y * pitch + w * 4], y * w * 4..(y + 1) * w * 4);
            }
        }
        self.card.page_flip(self.crtc, self.bufs[back].1, PageFlipFlags::EVENT, None)?;
        'wait: loop {
            for ev in self.card.receive_events()? {
                if matches!(ev, Event::PageFlip(_)) {
                    break 'wait;
                }
            }
        }
        self.front = back;
        Ok(())
    }
}

/// Some panel drivers start with the backlight off or dimmed.
fn backlight_on() {
    for e in std::fs::read_dir("/sys/class/backlight").into_iter().flatten().flatten() {
        let p = e.path();
        if let Ok(max) = std::fs::read_to_string(p.join("max_brightness")) {
            let _ = std::fs::write(p.join("bl_power"), "0");
            let _ = std::fs::write(p.join("brightness"), max.trim());
            log!("backlight {} on", e.file_name().to_string_lossy());
        }
    }
}

impl Display {
    /// Wait for the panel driver to come up; it loads a few seconds into the boot.
    pub fn open(beat: impl Fn()) -> Result<Self, String> {
        if let Ok(s) = std::env::var("PF_HEADLESS") {
            let (w, h) = s.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                .ok_or("PF_HEADLESS must look like 1280x800")?;
            return Ok(Display { w, h, current: vec![0; (w * h * 4) as usize], kms: None });
        }
        let start = Instant::now();
        let mut last = String::new();
        let mut kicked = Instant::now();
        loop {
            for i in 0..4 {
                let p = format!("/dev/dri/card{i}");
                if !std::path::Path::new(&p).exists() {
                    continue;
                }
                match Kms::open_card(&p) {
                    Ok((k, m)) => {
                        backlight_on();
                        let (w, h) = (m.size().0 as u32, m.size().1 as u32);
                        return Ok(Display { w, h, current: vec![0; (w * h * 4) as usize], kms: Some(k) });
                    }
                    Err(e) if e.contains("os error 95") => {} // the 3D half of the chip, never a display
                    Err(e) => last = format!("{p}: {e}"),
                }
            }
            if start.elapsed() > Duration::from_secs(40) {
                return Err(if last.is_empty() { "the graphics driver did not start".into() } else { last });
            }
            if kicked.elapsed() > Duration::from_secs(12) {
                kicked = Instant::now();
                crate::panel::reconnect();
            }
            beat();
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn show(&mut self, next: Vec<u8>) -> std::io::Result<()> {
        if let Some(k) = &mut self.kms {
            k.flip(self.w as usize, self.h as usize, |d, r| d.copy_from_slice(&next[r]))?;
        }
        self.current = next;
        Ok(())
    }

    /// `hurry` turning true ends the fade at once.
    pub fn fade_to(&mut self, next: Vec<u8>, time: Duration, hurry: impl Fn() -> bool) -> std::io::Result<()> {
        let t0 = Instant::now();
        if let Some(k) = &mut self.kms {
            let mut frames = 0;
            loop {
                let x = t0.elapsed().as_secs_f32() / time.as_secs_f32();
                if x >= 1.0 || hurry() {
                    break;
                }
                let t = (x * x * (3.0 - 2.0 * x) * 256.0) as u16;
                let cur = &self.current;
                k.flip(self.w as usize, self.h as usize, |d, r| blend(d, &cur[r.clone()], &next[r], t))?;
                frames += 1;
            }
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| log!("first cross-fade: {frames} frames in {:.1} s", t0.elapsed().as_secs_f32()));
        } else {
            while t0.elapsed() < time && !hurry() { std::thread::sleep(Duration::from_millis(10)); }
        }
        self.show(next)
    }
}

/// The Pi's hardware watchdog: if we stop calling beat(), the board resets itself.
pub struct Watchdog(Option<File>, std::sync::Mutex<f64>);

impl Watchdog {
    pub fn open() -> Self {
        let f = if std::env::var_os("PF_DISK").is_some() {
            OpenOptions::new().write(true).open("/dev/watchdog").ok()
        } else {
            None
        };
        log!("hardware watchdog: {}", if f.is_some() { "on" } else { "not available" });
        Watchdog(f, std::sync::Mutex::new(0.0))
    }

    pub fn beat(&self) {
        use std::io::Write;
        let mut last = self.1.lock().unwrap();
        if util::uptime() - *last > 3.0 {
            *last = util::uptime();
            if let Some(mut f) = self.0.as_ref() {
                let _ = f.write_all(b"1");
            }
        }
    }
}
