//! On-demand screen capture. The GPU-composited desktop is scaled and copied in one
//! blit, so nothing runs between captures.
//!
//! SkyShot's own window is painted out of the *model's copy* only. It is never hidden
//! from the real screen, so it still shows up in the user's screenshots and recordings.

use anyhow::{bail, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use windows::Win32::Graphics::Gdi::*;

use crate::win::{own_rects, Rect};

pub struct Shot {
    pub jpeg_b64: String,
    pub w: u32,
    pub h: u32,
}

/// Screen area scaled to `w`×`h` as BGRX.
fn blit(area: Rect, w: i32, h: i32, mode: STRETCH_BLT_MODE) -> Result<Vec<u8>> {
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        let result = match dib {
            Ok(bmp) => {
                let old = SelectObject(mem, bmp.into());
                SetStretchBltMode(mem, mode);
                let _ = SetBrushOrgEx(mem, 0, 0, None);
                let ok = StretchBlt(mem, 0, 0, w, h, Some(screen), area.x, area.y, area.w, area.h, SRCCOPY).as_bool();
                let _ = GdiFlush();
                let data = ok.then(|| std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec());
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                data
            }
            Err(_) => None,
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        match result {
            Some(d) => Ok(d),
            None => bail!("the screen can't be captured right now (is it locked?)"),
        }
    }
}

fn mask(px: &mut [u8], w: i32, h: i32, area: Rect, bpp: usize) {
    for r in own_rects().iter().filter_map(|r| r.intersect(&area)) {
        let x0 = (r.x - area.x) * w / area.w;
        let x1 = ((r.x + r.w - area.x) * w / area.w).min(w - 1);
        let y0 = (r.y - area.y) * h / area.h;
        let y1 = ((r.y + r.h - area.y) * h / area.h).min(h - 1);
        for y in y0..=y1 {
            let a = (y * w + x0) as usize * bpp;
            let b = (y * w + x1 + 1) as usize * bpp;
            px[a..b].fill(128);
        }
    }
}

pub fn shot(area: Rect, max_w: i32) -> Result<Shot> {
    let w = area.w.min(max_w).max(1);
    let h = (area.h * w / area.w.max(1)).max(1);
    let mut px = blit(area, w, h, HALFTONE)?;
    mask(&mut px, w, h, area, 4);
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in px.chunks_exact(4) {
        rgb.extend_from_slice(&[p[2], p[1], p[0]]);
    }
    let mut jpeg = Vec::with_capacity(200_000);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 72).encode(
        &rgb,
        w as u32,
        h as u32,
        image::ExtendedColorType::Rgb8,
    )?;
    Ok(Shot { jpeg_b64: STANDARD.encode(jpeg), w: w as u32, h: h as u32 })
}

/// A tiny fingerprint of the screen, for noticing when it changes and when it settles.
#[derive(Clone, PartialEq)]
pub struct Thumb(Vec<u8>);

pub fn thumb(area: Rect) -> Option<Thumb> {
    const W: i32 = 160;
    const H: i32 = 100;
    let mut px = blit(area, W, H, COLORONCOLOR).ok()?;
    mask(&mut px, W, H, area, 4);
    Some(Thumb(px.chunks_exact(4).map(|p| ((p[0] as u16 + p[1] as u16 * 2 + p[2] as u16) / 4) as u8).collect()))
}

impl Thumb {
    /// Share of cells that differ, 0.0 to 1.0.
    pub fn diff(&self, o: &Thumb) -> f32 {
        let n = self.0.iter().zip(&o.0).filter(|(a, b)| a.abs_diff(**b) > 10).count();
        n as f32 / self.0.len().max(1) as f32
    }
}
