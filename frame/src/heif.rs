//! HEIC photos (iPhone) through the system's libheif, loaded only when first needed.
use image::RgbImage;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
struct HeifError {
    code: c_int,
    sub: c_int,
    message: *const c_char,
}

type P = *mut c_void;

struct Lib {
    ctx_alloc: unsafe extern "C" fn() -> P,
    ctx_free: unsafe extern "C" fn(P),
    ctx_read: unsafe extern "C" fn(P, *const u8, usize, P) -> HeifError,
    primary: unsafe extern "C" fn(P, *mut P) -> HeifError,
    handle_free: unsafe extern "C" fn(P),
    decode: unsafe extern "C" fn(P, *mut P, c_int, c_int, P) -> HeifError,
    img_free: unsafe extern "C" fn(P),
    width: unsafe extern "C" fn(P, c_int) -> c_int,
    height: unsafe extern "C" fn(P, c_int) -> c_int,
    plane: unsafe extern "C" fn(P, c_int, *mut c_int) -> *const u8,
    icc_size: unsafe extern "C" fn(P) -> usize,
    icc: unsafe extern "C" fn(P, *mut u8) -> HeifError,
}

fn lib() -> Result<&'static Lib, String> {
    static L: std::sync::OnceLock<Option<Lib>> = std::sync::OnceLock::new();
    L.get_or_init(|| unsafe {
        let h = libc::dlopen(c"libheif.so.1".as_ptr(), libc::RTLD_NOW);
        if h.is_null() {
            return None;
        }
        macro_rules! sym {
            ($n:literal) => {{
                let p = libc::dlsym(h, $n.as_ptr());
                if p.is_null() { return None; }
                std::mem::transmute(p)
            }};
        }
        Some(Lib {
            ctx_alloc: sym!(c"heif_context_alloc"),
            ctx_free: sym!(c"heif_context_free"),
            ctx_read: sym!(c"heif_context_read_from_memory_without_copy"),
            primary: sym!(c"heif_context_get_primary_image_handle"),
            handle_free: sym!(c"heif_image_handle_release"),
            decode: sym!(c"heif_decode_image"),
            img_free: sym!(c"heif_image_release"),
            width: sym!(c"heif_image_get_width"),
            height: sym!(c"heif_image_get_height"),
            plane: sym!(c"heif_image_get_plane_readonly"),
            icc_size: sym!(c"heif_image_handle_get_raw_color_profile_size"),
            icc: sym!(c"heif_image_handle_get_raw_color_profile"),
        })
    }).as_ref().ok_or_else(|| "HEIC support is not installed".into())
}

fn check(e: HeifError) -> Result<(), String> {
    if e.code == 0 {
        return Ok(());
    }
    let m = if e.message.is_null() { "unknown error".into() }
            else { unsafe { CStr::from_ptr(e.message) }.to_string_lossy() };
    Err(format!("HEIC: {m}"))
}

struct Guard(P, unsafe extern "C" fn(P));
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { (self.1)(self.0) }
        }
    }
}

const COLORSPACE_RGB: c_int = 1;
const CHROMA_INTERLEAVED_RGB: c_int = 10;
const CHANNEL_INTERLEAVED: c_int = 10;

pub fn decode(data: &[u8]) -> Result<RgbImage, String> {
    let l = lib()?;
    unsafe {
        let ctx = Guard((l.ctx_alloc)(), l.ctx_free);
        check((l.ctx_read)(ctx.0, data.as_ptr(), data.len(), ptr::null_mut()))?;
        let mut h = ptr::null_mut();
        check((l.primary)(ctx.0, &mut h))?;
        let h = Guard(h, l.handle_free);
        let mut i = ptr::null_mut();
        // libheif applies the rotation stored in the file itself.
        check((l.decode)(h.0, &mut i, COLORSPACE_RGB, CHROMA_INTERLEAVED_RGB, ptr::null_mut()))?;
        let i = Guard(i, l.img_free);
        let (w, hh) = ((l.width)(i.0, CHANNEL_INTERLEAVED), (l.height)(i.0, CHANNEL_INTERLEAVED));
        let mut stride = 0;
        let p = (l.plane)(i.0, CHANNEL_INTERLEAVED, &mut stride);
        if p.is_null() || w <= 0 || hh <= 0 || stride < w * 3 {
            return Err("HEIC: no pixels".into());
        }
        let row = w as usize * 3;
        let mut buf = Vec::with_capacity(row * hh as usize);
        for y in 0..hh as usize {
            buf.extend_from_slice(std::slice::from_raw_parts(p.add(y * stride as usize), row));
        }
        let mut img = RgbImage::from_raw(w as u32, hh as u32, buf).ok_or("HEIC: bad size")?;
        let n = (l.icc_size)(h.0);
        if n > 0 && n < 4 << 20 {
            let mut icc = vec![0u8; n];
            if (l.icc)(h.0, icc.as_mut_ptr()).code == 0 {
                crate::picture::to_srgb(&mut img, &icc);
            }
        }
        Ok(img)
    }
}
