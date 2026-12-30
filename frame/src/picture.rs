//! Decoding, colour, scaling and layout of photos, plus on-screen text.
use fast_image_resize as fr;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage};
use std::io::Cursor;

pub const EXTENSIONS: &[&str] =
    &["jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif"];

/// Decode a file to upright sRGB pixels.
pub fn decode(data: &[u8]) -> Result<RgbImage, String> {
    if data.len() > 12 && &data[4..8] == b"ftyp" {
        return crate::heif::decode(data);
    }
    let r = ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut d = r.into_decoder().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(700 << 20);
    limits.max_image_width = Some(30000);
    limits.max_image_height = Some(30000);
    d.set_limits(limits).map_err(|e| e.to_string())?;
    let turn = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let icc = d.icc_profile().ok().flatten();
    let is_grey = !d.color_type().has_color();
    let mut img = DynamicImage::from_decoder(d).map_err(|e| e.to_string())?;
    img.apply_orientation(turn);
    let mut rgb = if img.color().has_alpha() {
        // Transparent areas become black, like the frame border.
        let a = img.to_rgba8();
        RgbImage::from_fn(a.width(), a.height(), |x, y| {
            let p = a.get_pixel(x, y).0;
            image::Rgb([0, 1, 2].map(|i| (p[i] as u16 * p[3] as u16 / 255) as u8))
        })
    } else {
        img.into_rgb8()
    };
    if let Some(icc) = icc.filter(|_| !is_grey) {
        to_srgb(&mut rgb, &icc);
    }
    Ok(rgb)
}

/// iPhones store Display P3; without conversion those photos look washed out.
pub fn to_srgb(img: &mut RgbImage, icc: &[u8]) {
    use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
    let Ok(src) = ColorProfile::new_from_slice(icc) else { return };
    if src.color_space != DataColorSpace::Rgb {
        return;
    }
    let Ok(t) = src.create_transform_8bit(Layout::Rgb, &ColorProfile::new_srgb(), Layout::Rgb,
                                          TransformOptions::default()) else { return };
    let row = img.width() as usize * 3;
    let mut out = vec![0u8; row];
    for line in img.as_mut().chunks_exact_mut(row) {
        if t.transform(line, &mut out).is_err() {
            return;
        }
        line.copy_from_slice(&out);
    }
}

pub fn resize(img: &RgbImage, w: u32, h: u32) -> RgbImage {
    if img.dimensions() == (w, h) {
        return img.clone();
    }
    resize_part(img, (0.0, 0.0, img.width() as f64, img.height() as f64), w, h)
}

/// Scale the source rectangle (left, top, width, height) to w x h.
fn resize_part(img: &RgbImage, part: (f64, f64, f64, f64), w: u32, h: u32) -> RgbImage {
    let (w, h) = (w.max(1), h.max(1));
    let src = fr::images::ImageRef::new(img.width(), img.height(), img.as_raw(), fr::PixelType::U8x3)
        .expect("buffer matches size");
    let mut dst = fr::images::Image::new(w, h, fr::PixelType::U8x3);
    let o = fr::ResizeOptions::new().crop(part.0, part.1, part.2, part.3)
        .resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::CatmullRom));
    fr::Resizer::new().resize(&src, &mut dst, &o).expect("same pixel type");
    RgbImage::from_raw(w, h, dst.into_vec()).unwrap()
}

/// Shrink so the photo still covers a `long` x `short` panel either way round.
pub fn shrink_for_cache(img: RgbImage, long: u32, short: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let (l, s) = (w.max(h) as f64, w.min(h) as f64);
    let k = (long as f64 / l).max(short as f64 / s).min(1.0);
    if k >= 1.0 { img } else { resize(&img, (w as f64 * k).ceil() as u32, (h as f64 * k).ceil() as u32) }
}

pub fn encode_jpeg(img: &RgbImage) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 92)
        .encode_image(img).map_err(|e| e.to_string())?;
    Ok(v)
}

/// Lay a photo out on a w x h screen.
pub fn compose(img: &RgbImage, w: u32, h: u32, mode: &str) -> RgbImage {
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let (kx, ky) = (w as f64 / iw, h as f64 / ih);
    let (cover, contain) = (kx.max(ky), kx.min(ky));
    let cropped = 1.0 - contain / cover;
    if mode == "fill" || (mode == "auto" && cropped <= 0.20) {
        // Crop first, then scale: an extreme panorama must not be blown up in full.
        // Portrait subjects sit above the middle, so crop less from the top.
        let (cw, ch) = ((w as f64 / cover).min(iw), (h as f64 / cover).min(ih));
        return resize_part(img, ((iw - cw) / 2.0, (ih - ch) * 0.4, cw, ch), w, h);
    }
    // Backdrop: a dark, heavily blurred copy of the photo instead of black bars.
    let tiny_w = 24;
    let tiny_h = (24 * h / w).max(4);
    let (cw, ch) = ((w as f64 / cover).min(iw), (h as f64 / cover).min(ih));
    let t = resize_part(img, ((iw - cw) / 2.0, (ih - ch) / 2.0, cw, ch), tiny_w, tiny_h);
    let mut t = image::imageops::blur(&t, 1.5);
    for v in t.as_mut().iter_mut() {
        *v = (*v as u16 * 90 / 255) as u8;
    }
    let mut out = resize(&t, w, h);
    let (fw, fh) = (((iw * contain).round() as u32).clamp(1, w), ((ih * contain).round() as u32).clamp(1, h));
    let f = resize(img, fw, fh);
    image::imageops::replace(&mut out, &f, ((w - fw) / 2) as i64, ((h - fh) / 2) as i64);
    out
}

/// Turn an upright picture into the panel's own scan order. `turn` is clockwise degrees.
pub fn to_panel(img: &RgbImage, turn: u32) -> Vec<u8> {
    let turned;
    let img = match turn {
        90 => { turned = image::imageops::rotate90(img); &turned }
        180 => { turned = image::imageops::rotate180(img); &turned }
        270 => { turned = image::imageops::rotate270(img); &turned }
        _ => img,
    };
    let mut v = vec![0u8; img.as_raw().len() / 3 * 4];
    for (d, s) in v.chunks_exact_mut(4).zip(img.as_raw().chunks_exact(3)) {
        d.copy_from_slice(&[s[2], s[1], s[0], 0]);
    }
    v
}

fn font() -> &'static fontdue::Font {
    static F: std::sync::OnceLock<fontdue::Font> = std::sync::OnceLock::new();
    F.get_or_init(|| fontdue::Font::from_bytes(
        include_bytes!("../assets/DejaVuSans.ttf") as &[u8], Default::default()).expect("built-in font"))
}

fn text_width(s: &str, px: f32) -> f32 {
    s.chars().map(|c| font().metrics(c, px).advance_width).sum()
}

fn draw_text(img: &mut RgbImage, s: &str, px: f32, x: f32, baseline: f32, c: [u8; 3]) {
    let mut x = x;
    for ch in s.chars() {
        let (m, cov) = font().rasterize(ch, px);
        for (i, a) in cov.iter().enumerate().filter(|(_, a)| **a > 0) {
            let ix = x as i32 + m.xmin + (i % m.width) as i32;
            let iy = baseline as i32 - m.ymin - m.height as i32 + (i / m.width) as i32;
            if ix >= 0 && iy >= 0 && (ix as u32) < img.width() && (iy as u32) < img.height() {
                let p = &mut img.get_pixel_mut(ix as u32, iy as u32).0;
                for k in 0..3 {
                    p[k] = ((p[k] as u16 * (255 - *a as u16) + c[k] as u16 * *a as u16) / 255) as u8;
                }
            }
        }
        x += m.advance_width;
    }
}

/// White text on a soft shadow, readable on any photo. `x` and `baseline` as for draw_text.
fn shadow_text(img: &mut RgbImage, s: &str, px: f32, x: f32, baseline: f32) {
    let pad = px;
    let (x0, y0) = ((x - pad).max(0.0) as u32, (baseline - px - pad).max(0.0) as u32);
    let x1 = ((x + text_width(s, px) + pad) as u32).min(img.width());
    let y1 = ((baseline + px * 0.3 + pad) as u32).min(img.height());
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mut mask = RgbImage::new(x1 - x0, y1 - y0);
    draw_text(&mut mask, s, px, x - x0 as f32, baseline - y0 as f32, [255; 3]);
    let mask = image::imageops::blur(&mask, px * 0.22);
    for (mx, my, m) in mask.enumerate_pixels() {
        // The blur thins the shadow out; make up for it.
        let k = 255 - (m.0[0] as u32 * 2).min(190);
        for v in img.get_pixel_mut(x0 + mx, y0 + my).0.iter_mut() {
            *v = (*v as u32 * k / 255) as u8;
        }
    }
    draw_text(img, s, px, x, baseline, [255; 3]);
}

/// Date and place in the lower left corner.
pub fn caption(img: &mut RgbImage, s: &str) {
    if s.is_empty() {
        return;
    }
    let (w, h) = (img.width() as f32, img.height() as f32);
    let unit = w.min(h) / 800.0;
    let px = (27.0 * unit).min(27.0 * unit * (w - 72.0 * unit) / text_width(s, 27.0 * unit).max(1.0));
    shadow_text(img, s, px, 36.0 * unit, h - 34.0 * unit);
}

/// A short answer to a touch, on a dark strip in the middle.
pub fn note(img: &mut RgbImage, s: &str) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let px = 40.0 * w.min(h) / 800.0;
    let tw = text_width(s, px);
    let (hw, hh) = (tw / 2.0 + px, px);
    for y in (h / 2.0 - hh).max(0.0) as u32..(h / 2.0 + hh).min(h) as u32 {
        for x in (w / 2.0 - hw).max(0.0) as u32..(w / 2.0 + hw).min(w) as u32 {
            // Round ends.
            let dx = ((x as f32 - w / 2.0).abs() - (hw - hh)).max(0.0);
            if dx.hypot(y as f32 - h / 2.0) < hh {
                for v in img.get_pixel_mut(x, y).0.iter_mut() { *v /= 4; }
            }
        }
    }
    draw_text(img, s, px, (w - tw) / 2.0, h / 2.0 + px * 0.36, [255; 3]);
}

/// Darken the middle of the screen and write a heading plus details on it.
pub fn panel_text(img: &mut RgbImage, title: &str, lines: &[String]) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let unit = w.min(h) / 800.0;
    let fit = |s: &str, px: f32| px.min(px * (w * 0.84) / text_width(s, px).max(1.0));
    let tp = fit(title, 64.0 * unit);
    let lp: Vec<f32> = lines.iter().map(|l| fit(l, 26.0 * unit)).collect();
    let gap = 40.0 * unit;
    let total = tp + 24.0 * unit + gap * lines.len() as f32;
    let top = (h - total) / 2.0;
    let (y0, y1) = ((top - 50.0 * unit).max(0.0) as u32, (top + total + 40.0 * unit).min(h) as u32);
    for y in y0..y1 {
        for x in 0..img.width() {
            for v in img.get_pixel_mut(x, y).0.iter_mut() {
                *v /= 5;
            }
        }
    }
    draw_text(img, title, tp, (w - text_width(title, tp)) / 2.0, top + tp * 0.8, [255; 3]);
    let mut y = top + tp + 24.0 * unit;
    for (l, px) in lines.iter().zip(lp) {
        y += gap;
        draw_text(img, l, px, (w - text_width(l, px)) / 2.0, y - gap * 0.3, [205; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_always_fills_the_screen_exactly() {
        for (iw, ih) in [(4000, 3000), (3000, 4000), (1280, 800), (10, 3000), (5000, 7), (1, 1)] {
            let i = RgbImage::from_pixel(iw, ih, image::Rgb([200, 10, 10]));
            for m in ["auto", "fill", "fit"] {
                assert_eq!(compose(&i, 1280, 800, m).dimensions(), (1280, 800));
                assert_eq!(compose(&i, 800, 1280, m).dimensions(), (800, 1280));
            }
        }
    }

    #[test]
    fn cache_size_still_covers_the_panel() {
        let s = shrink_for_cache(RgbImage::new(4032, 3024), 1280, 800);
        assert_eq!(s.dimensions(), (1280, 960));
        let s = shrink_for_cache(RgbImage::new(640, 480), 1280, 800);
        assert_eq!(s.dimensions(), (640, 480));
    }

    #[test]
    fn exif_rotation_is_applied() {
        // 2x1 JPEG tagged "rotate 90 degrees clockwise" must come out as 1x2.
        let j = encode_jpeg(&RgbImage::new(32, 16)).unwrap();
        let mut exif = vec![0xff, 0xe1, 0, 34];
        exif.extend(b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
        let mut f = j[..2].to_vec();
        f.extend(&exif);
        f.extend(&j[2..]);
        assert_eq!(decode(&f).unwrap().dimensions(), (16, 32));
    }

    #[test]
    fn broken_files_are_errors_not_crashes() {
        for b in [&b""[..], b"\xff\xd8\xff", b"0000ftypheic", b"hello world, not a picture"] {
            assert!(decode(b).is_err());
        }
    }
}
