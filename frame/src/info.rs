//! When and where a photo was taken: read from the file, put into words for the caption.
use serde::{Deserialize, Serialize};

/// Everything is optional; many photos carry neither.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// Year and month.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<(u16, u8)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// Two-letter code, to leave out the country the frame is in.
    pub cc: String,
    pub country: String,
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August",
    "September", "October", "November", "December"];

impl Info {
    /// `mode` is "both", "date", "place" or "off"; `home` the frame's own country.
    pub fn caption(&self, mode: &str, home: &str) -> String {
        let place = self.place.as_ref().filter(|_| matches!(mode, "both" | "place")).map(|p| {
            // "Singapore, Singapore" helps nobody.
            if p.cc == home || p.country.is_empty() || p.country == p.name { p.name.clone() } else { format!("{}, {}", p.name, p.country) }
        });
        let date = self.date.filter(|_| matches!(mode, "both" | "date"))
            .and_then(|(y, m)| Some(format!("{} {y}", MONTHS.get((m as usize).checked_sub(1)?)?)));
        place.into_iter().chain(date).collect::<Vec<_>>().join("  \u{b7}  ")
    }
}

/// Look at a photo. `head` may be only the first part of the file.
pub fn read(head: &[u8], file_name: &str) -> Info {
    let (date, gps) = find_exif(head).map(parse).unwrap_or_default();
    Info { date: date.or_else(|| date_in_name(file_name)), place: gps.and_then(|(la, lo)| nearest(la, lo)) }
}

/// False when the EXIF block may still follow later in the file.
pub fn head_is_enough(head: &[u8]) -> bool {
    head.starts_with(b"\xff\xd8") || find_exif(head).is_some()
}

fn is_tiff(b: &[u8]) -> bool {
    b.starts_with(b"II*\0") || b.starts_with(b"MM\0*")
}

/// JPEG and HEIC mark the block with "Exif\0\0", PNG with "eXIf", WebP with "EXIF" and a length. TIFF files are one.
fn find_exif(b: &[u8]) -> Option<&[u8]> {
    if is_tiff(b) {
        return Some(b);
    }
    (0..b.len().saturating_sub(16)).filter(|i| matches!(b[*i], b'E' | b'e')).find_map(|i| {
        let r = &b[i..];
        let skip = if r.starts_with(b"Exif\0\0") { 6 } else if r.starts_with(b"eXIf") { 4 }
            else if r.starts_with(b"EXIF") { 8 } else { return None };
        is_tiff(&r[skip..]).then(|| &r[skip..])
    })
}

struct Tiff<'a> { b: &'a [u8], big: bool }

impl<'a> Tiff<'a> {
    fn get(&self, at: usize, n: usize) -> Option<&'a [u8]> {
        self.b.get(at..at.checked_add(n)?)
    }
    fn u16(&self, at: usize) -> Option<u16> {
        let b = self.get(at, 2)?.try_into().ok()?;
        Some(if self.big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    }
    fn u32(&self, at: usize) -> Option<u32> {
        let b = self.get(at, 4)?.try_into().ok()?;
        Some(if self.big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    }
    /// Position of an entry's value (at most four bytes are stored in place).
    fn entry(&self, ifd: usize, tag: u16) -> Option<(usize, usize)> {
        let n = self.u16(ifd)? as usize;
        let e = (0..n).map(|i| ifd + 2 + i * 12).find(|e| self.u16(*e) == Some(tag))?;
        let size = match self.u16(e + 2)? { 1 | 2 | 7 => 1, 3 => 2, 4 => 4, 5 | 10 => 8, _ => return None };
        let len = (self.u32(e + 4)? as usize).checked_mul(size)?;
        Some((if len <= 4 { e + 8 } else { self.u32(e + 8)? as usize }, len))
    }
    fn sub(&self, ifd: usize, tag: u16) -> Option<usize> {
        self.u32(self.entry(ifd, tag)?.0).map(|v| v as usize)
    }
    fn angle(&self, ifd: usize, tag: u16, letter: u16, minus: u8) -> Option<f64> {
        let (at, len) = self.entry(ifd, tag)?;
        if len < 24 {
            return None;
        }
        let part = |i: usize| -> Option<f64> {
            let (n, d) = (self.u32(at + i * 8)? as f64, self.u32(at + i * 8 + 4)? as f64);
            Some(if n == 0.0 { 0.0 } else { n / d }) // unused seconds are often 0/0
        };
        let v = part(0)? + part(1)? / 60.0 + part(2)? / 3600.0;
        let sign = if self.get(self.entry(ifd, letter)?.0, 1)?[0].eq_ignore_ascii_case(&minus) { -1.0 } else { 1.0 };
        v.is_finite().then_some(v * sign)
    }
}

type Found = (Option<(u16, u8)>, Option<(f64, f64)>);

fn parse(b: &[u8]) -> Found {
    let t = Tiff { b, big: b[0] == b'M' };
    let Some(ifd) = t.u32(4).map(|v| v as usize) else { return (None, None) };
    // Only "taken on": the other dates change when a photo is edited or scanned.
    let date = t.sub(ifd, 0x8769).and_then(|e| t.entry(e, 0x9003)).and_then(|(at, len)| t.get(at, len))
        .and_then(|s| std::str::from_utf8(s.get(..10)?).ok()).and_then(|s| {
            let mut p = s.split(|c: char| !c.is_ascii_digit());
            ymd(p.next()?, p.next()?, p.next()?)
        });
    let gps = t.sub(ifd, 0x8825).and_then(|g| Some((t.angle(g, 2, 1, b'S')?, t.angle(g, 4, 3, b'W')?)))
        // 0,0 is what a receiver without a fix writes.
        .filter(|(la, lo)| la.abs() <= 90.0 && lo.abs() <= 180.0 && (la.abs() > 0.01 || lo.abs() > 0.01));
    (date, gps)
}

fn ymd(y: &str, m: &str, d: &str) -> Option<(u16, u8)> {
    let (y, m, d): (u16, u8, u8) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    ((1840..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m))
}

/// Messengers strip the EXIF block but keep names such as IMG-20190812-WA0003.jpg.
fn date_in_name(path: &str) -> Option<(u16, u8)> {
    let n = path.rsplit('/').next().unwrap_or(path);
    n.split(|c: char| !c.is_ascii_digit())
        .find(|p| p.len() == 8 && (p.starts_with("19") || p.starts_with("20")))
        .and_then(|p| ymd(&p[..4], &p[4..6], &p[6..]))
}

/// Towns from GeoNames, see os/make-places.py. Unpacked only in the copying process, when first needed.
fn towns() -> &'static str {
    static T: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        use std::io::Read;
        let mut s = String::new();
        let _ = flate2::read::GzDecoder::new(include_bytes!("../assets/places.gz") as &[u8]).read_to_string(&mut s);
        s
    })
}

fn nearest(la: f64, lo: f64) -> Option<Place> {
    type Town = (&'static str, &'static str, f64, f64, f64);
    static L: std::sync::OnceLock<Vec<Town>> = std::sync::OnceLock::new();
    let list = L.get_or_init(|| towns().lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut f = l.split('\t');
        Some((f.next()?, f.next()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?, f.next()?.parse().ok()?))
    }).collect());
    let shrink = la.to_radians().cos();
    // A city reaches further than a village: in the middle of London the answer should be London.
    let (rest, t) = list.iter().filter_map(|t| {
        let dy = (t.2 - la) * 111.2;
        if dy.abs() > 30.0 {
            return None;
        }
        let mut dx = (t.3 - lo).abs();
        if dx > 180.0 { dx = 360.0 - dx; }
        let km = (dx * 111.2 * shrink).hypot(dy);
        (km <= 30.0).then(|| (km - (t.4.sqrt() / 120.0).min(8.0), t))
    }).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let country = towns().lines().take_while(|l| l.starts_with('#'))
        .find_map(|l| l[1..].strip_prefix(t.1)?.strip_prefix('\t')).unwrap_or("");
    Some(Place { name: if rest > 4.0 { format!("near {}", t.0) } else { t.0.into() }, cc: t.1.into(), country: country.into() })
        .map(|mut p| { if p.name.starts_with("near ") { p.name.replace_range(..1, "N") } p })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small EXIF block with date and position, as cameras write it.
    pub fn exif(big: bool, date: &str, la: f64, lo: f64) -> Vec<u8> {
        let w = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let h = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let mut b = if big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        let e = |b: &mut Vec<u8>, tag: u16, ty: u16, n: u32, v: [u8; 4]| { b.extend(h(tag)); b.extend(h(ty)); b.extend(w(n)); b.extend(v); };
        b.extend(w(8));
        b.extend(h(2)); e(&mut b, 0x8769, 4, 1, w(38)); e(&mut b, 0x8825, 4, 1, w(56)); b.extend(w(0)); // 38
        b.extend(h(1)); e(&mut b, 0x9003, 2, 20, w(110)); b.extend(w(0)); // 56
        b.extend(h(4));
        e(&mut b, 1, 2, 2, [if la < 0.0 { b'S' } else { b'N' }, 0, 0, 0]); e(&mut b, 2, 5, 3, w(130));
        e(&mut b, 3, 2, 2, [if lo < 0.0 { b'W' } else { b'E' }, 0, 0, 0]); e(&mut b, 4, 5, 3, w(154));
        b.extend(w(0)); // 110
        b.extend(format!("{date:\0<20}").as_bytes());
        for v in [la.abs(), lo.abs()] {
            for x in [v.floor() as u32, 1, 0, 1, (v.fract() * 3600.0 * 100.0).round() as u32, 100] { b.extend(w(x)); }
        }
        b
    }

    fn cap(la: f64, lo: f64) -> String {
        read(&exif(true, "2019:08:14 12:00:00", la, lo), "x.jpg").caption("both", "GB")
    }

    #[test]
    fn known_places() {
        assert_eq!(cap(50.54, -4.94), "Padstow  \u{b7}  August 2019");
        assert_eq!(cap(51.5007, -0.1246), "London  \u{b7}  August 2019");
        assert_eq!(cap(41.14, -8.615), "Porto, Portugal  \u{b7}  August 2019");
        assert_eq!(cap(48.8584, 2.2945), "Paris, France  \u{b7}  August 2019");
        assert_eq!(cap(53.068, -4.076), "Near Llanberis  \u{b7}  August 2019");
        assert_eq!(cap(-33.857, 151.215), "Sydney, Australia  \u{b7}  August 2019");
        assert_eq!(cap(45.0, -35.0), "August 2019"); // mid-Atlantic
        assert_eq!(cap(0.0, 0.0), "August 2019");
    }

    #[test]
    fn modes_containers_and_dates() {
        let x = exif(false, "2021:03:02 09:00:00", 41.14, -8.615);
        let mut j = b"\xff\xd8\xff\xe1\x01\x00Exif\0\0".to_vec(); j.extend(&x);
        let i = read(&j, "a.jpg");
        assert_eq!(["both", "date", "place", "off"].map(|m| i.caption(m, "PT")), ["Porto  \u{b7}  March 2021", "March 2021", "Porto", ""]);
        for mark in [&b"....ftypheic....Exif\0\0"[..], b"\x89PNG....eXIf", b"RIFF....WEBPEXIF\x01\x02\0\0"] {
            let mut f = mark.to_vec(); f.extend(&x);
            assert_eq!(read(&f, ""), i);
        }
        assert_eq!(read(b"", "trip/IMG-20190812-WA0003.jpg").date, Some((2019, 8)));
        assert_eq!(read(b"", "PXL_20220105_101112345.jpg").date, Some((2022, 1)));
        for n in ["20191399.jpg", "IMG_1234.jpg", "20190812/photo.jpg", "120190812.jpg"] { assert_eq!(read(b"", n).date, None, "{n}"); }
        assert_eq!(read(&exif(true, "0000:00:00 00:00:00", 50.0, 8.0), "").date, None);
    }

    #[test]
    fn damaged_blocks_do_no_harm() {
        let good = exif(true, "2019:08:14 12:00:00", 50.54, -4.94);
        for n in 0..good.len() { read(&good[..n], ""); }
        for i in 0..good.len() { for v in [0u8, 1, 0x7f, 0xff] { let mut b = good.clone(); b[i] = v; parse(&b); } }
    }
}
