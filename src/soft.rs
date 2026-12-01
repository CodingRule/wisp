//! Smooth edges for shapes that Windows can only cut with hard masks.
//!
//! A window region is one bit per pixel, so a rounded window or a rounded page
//! pane has stair-stepped corners. Two kinds of per-pixel-alpha layer fix
//! that:
//!
//! * the **halo**, a click-through window that sits directly behind a browser
//!   window, a little larger than it. It paints the window's true antialiased
//!   outline and a soft shadow; the browser window itself is cut one pixel
//!   inside that outline, so the visible edge is always the halo's.
//! * **corner caps**, four tiny click-through child windows per page, laid
//!   over the page's square corners. Each paints the chrome colour outside
//!   the arc and nothing inside it, with the edge antialiased.
//!
//! Coverage is computed directly; nothing here needs a drawing library.

use std::ptr::null_mut;

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

unsafe extern "system" fn plain(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn register(hinst: HINSTANCE) {
    unsafe {
        for class in [w!("WispHalo"), w!("WispCap")] {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(plain),
                hInstance: hinst,
                lpszClassName: class,
                ..Default::default()
            });
        }
    }
}

pub fn new_halo(hinst: HINSTANCE) -> HWND {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("WispHalo"),
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    }
}

pub fn new_cap(parent: HWND, hinst: HINSTANCE) -> HWND {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            w!("WispCap"),
            w!(""),
            WS_CHILD,
            0,
            0,
            1,
            1,
            Some(parent),
            None,
            Some(hinst),
            None,
        )
        .unwrap_or_default()
    }
}

/// Give a layered window its picture: `px` is premultiplied BGRA, top row first.
pub unsafe fn present(hwnd: HWND, w: i32, h: i32, px: &[u8]) {
    unsafe {
        if w <= 0 || h <= 0 || px.len() != (w * h * 4) as usize {
            return;
        }
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        if let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            && !bits.is_null()
        {
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
            let old = SelectObject(mem, dib.into());
            let size = SIZE { cx: w, cy: h };
            let src = POINT::default();
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, None, None, Some(&size), Some(mem), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(mem, old);
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
    }
}

fn split(rgb: u32) -> [f32; 3] {
    [(rgb & 255) as f32, ((rgb >> 8) & 255) as f32, ((rgb >> 16) & 255) as f32]
}

/// One corner cap, `n` pixels square, for a page whose corner radius is `r`
/// with a ring `ring` pixels wide around it (`n == r + ring`). Inside the arc
/// is clear, the ring band is `ring_rgb`, and everything beyond is `bg`.
/// `which` is 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right.
pub fn cap(n: usize, r: f32, ring: f32, bg: u32, ring_rgb: u32, which: usize) -> Vec<u8> {
    const S: usize = 4;
    let (bg, rc) = (split(bg), split(ring_rgb));
    let c = n as f32;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (mut in_bg, mut in_ring) = (0u32, 0u32);
            for sy in 0..S {
                for sx in 0..S {
                    let mut fx = x as f32 + (sx as f32 + 0.5) / S as f32;
                    let mut fy = y as f32 + (sy as f32 + 0.5) / S as f32;
                    // Mirror so the arc's centre is always at (n, n).
                    if which & 1 == 1 {
                        fx = c - fx;
                    }
                    if which & 2 == 2 {
                        fy = c - fy;
                    }
                    let d = ((c - fx).powi(2) + (c - fy).powi(2)).sqrt();
                    if d > r + ring {
                        in_bg += 1;
                    } else if d > r {
                        in_ring += 1;
                    }
                }
            }
            let total = (S * S) as f32;
            let (a, b) = (in_bg as f32 / total, in_ring as f32 / total);
            let o = (y * n + x) * 4;
            for k in 0..3 {
                px[o + k] = (bg[k] * a + rc[k] * b).round() as u8;
            }
            px[o + 3] = ((a + b) * 255.0).round() as u8;
        }
    }
    px
}

/// Signed distance from a point to a rounded rectangle; negative inside.
fn distance(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// The halo for a window `w` by `h` pixels with corner radius `r`: the
/// window's outline in `bg`, antialiased, over a soft shadow. The picture is
/// larger than the window by `m` on every side.
pub fn halo(w: usize, h: usize, m: usize, r: f32, bg: u32, shadow: f32) -> Vec<u8> {
    let (tw, th) = (w + 2 * m, h + 2 * m);
    let bg = split(bg);
    let solid = [bg[0] as u8, bg[1] as u8, bg[2] as u8, 255];
    let mut px = vec![0u8; tw * th * 4];
    let (x0, y0, x1, y1) = (m as f32, m as f32, (m + w) as f32, (m + h) as f32);
    let ri = r.ceil() as usize + 2;
    let spread = m as f32 * 0.92;
    let drop = m as f32 * 0.16;
    for y in 0..th {
        // Well inside the window everything is plain colour; skip the maths.
        let deep_y = y >= m + ri && y + ri < m + h;
        let row = &mut px[y * tw * 4..(y + 1) * tw * 4];
        for x in 0..tw {
            let o = x * 4;
            let deep_x = x >= m + ri && x + ri < m + w;
            if (deep_y && x >= m + 2 && x + 2 < m + w) || (deep_x && y >= m + 2 && y + 2 < m + h) {
                row[o..o + 4].copy_from_slice(&solid);
                continue;
            }
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cover = (0.5 - distance(fx, fy, x0, y0, x1, y1, r)).clamp(0.0, 1.0);
            // The shadow falls a little below the window and fades with distance.
            let far = distance(fx, fy - drop, x0, y0, x1, y1, r);
            let shade = if far <= 0.0 { shadow } else { shadow * (1.0 - far / spread).max(0.0).powi(3) };
            let alpha = cover + (1.0 - cover) * shade;
            for k in 0..3 {
                row[o + k] = (bg[k] * cover).round() as u8;
            }
            row[o + 3] = (alpha * 255.0).round() as u8;
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_is_clear_inside_and_solid_outside() {
        let px = cap(20, 18.0, 2.0, 0x102030, 0x4080C0, 0);
        let at = |x: usize, y: usize| &px[(y * 20 + x) * 4..(y * 20 + x) * 4 + 4];
        // The outer corner is chrome, fully opaque, in BGRA order.
        assert_eq!(at(0, 0), &[0x30, 0x20, 0x10, 255]);
        // Next to the arc's centre is page: fully clear.
        assert_eq!(at(19, 19), &[0, 0, 0, 0]);
        // On the diagonal, 19 px from the centre is inside the ring band.
        let ring = at(6, 6);
        assert_eq!(ring[3], 255);
        assert!(ring[0] > 0xA0 && ring[2] < 0x60, "ring colour, got {ring:?}");
        // Somewhere along the edge there are partly covered pixels.
        assert!(px.chunks(4).any(|p| p[3] > 20 && p[3] < 235));
        // Mirrored corners are mirror images.
        let tr = cap(20, 18.0, 2.0, 0x102030, 0x4080C0, 1);
        assert_eq!(&tr[(0 * 20 + 19) * 4..(0 * 20 + 19) * 4 + 4], at(0, 0));
    }

    #[test]
    fn halo_outline_and_shadow() {
        let (w, h, m) = (200usize, 120usize, 40usize);
        let px = halo(w, h, m, 26.0, 0x1B1C20, 0.3);
        let tw = w + 2 * m;
        let at = |x: usize, y: usize| &px[(y * tw + x) * 4..(y * tw + x) * 4 + 4];
        // Centre of the window: solid chrome.
        assert_eq!(at(m + w / 2, m + h / 2), &[0x20, 0x1C, 0x1B, 255]);
        // The very corner of the window's box is outside the rounded shape.
        assert!(at(m, m)[3] < 120);
        assert_eq!(at(m, m)[0], 0);
        // Far corner of the picture: no shadow left.
        assert_eq!(at(0, 0)[3], 0);
        // Just below the window: shadow, darker than just above it.
        assert!(at(m + w / 2, m + h + 6)[3] > at(m + w / 2, m - 6)[3]);
        // Straight edges are fully solid one pixel in.
        assert_eq!(at(m + w / 2, m)[3], 255);
    }
}
