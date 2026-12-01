//! Thin Direct2D/DirectWrite layer for the browser chrome.
//!
//! Uses a software DC render target bound only to the strip being painted
//! (top bar, sidebar), so no D3D device is created and no window-sized back
//! buffer is kept. All coordinates are in DIPs; the scale is applied here.

use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rc {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rc {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
}

pub struct Gfx {
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    pub s: f32,
    /// Left aligned, vertically centred, trimmed with an ellipsis.
    pub ui: IDWriteTextFormat,
    /// Small centred label.
    pub small: IDWriteTextFormat,
    /// Small left-aligned label.
    pub label: IDWriteTextFormat,
    /// Small bold centred (avatar letters).
    pub bold: IDWriteTextFormat,
    /// Icon font, centred.
    pub icon: IDWriteTextFormat,
    /// Smaller icon font, centred.
    pub icon_s: IDWriteTextFormat,
}

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.0,
        g: ((rgb >> 8) & 255) as f32 / 255.0,
        b: (rgb & 255) as f32 / 255.0,
        a,
    }
}

struct Formats {
    ui: IDWriteTextFormat,
    small: IDWriteTextFormat,
    label: IDWriteTextFormat,
    bold: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    icon_s: IDWriteTextFormat,
}

unsafe fn formats(dw: &IDWriteFactory, s: f32) -> Result<Formats> {
    unsafe {
        let mk = |face, weight, size: f32, center: bool| -> Result<IDWriteTextFormat> {
            let f = dw.CreateTextFormat(
                face,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size * s,
                w!(""),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if center {
                f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            } else {
                let sign = dw.CreateEllipsisTrimmingSign(&f)?;
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                f.SetTrimming(&trim, &sign)?;
            }
            Ok(f)
        };
        let text = w!("Segoe UI Variable Text");
        let icons = w!("Segoe Fluent Icons");
        Ok(Formats {
            ui: mk(text, DWRITE_FONT_WEIGHT_NORMAL, 13.0, false)?,
            small: mk(text, DWRITE_FONT_WEIGHT_NORMAL, 11.5, true)?,
            label: mk(text, DWRITE_FONT_WEIGHT_SEMI_BOLD, 11.0, false)?,
            bold: mk(text, DWRITE_FONT_WEIGHT_SEMI_BOLD, 10.5, true)?,
            icon: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 12.5, true)?,
            icon_s: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 9.5, true)?,
        })
    }
}

impl Gfx {
    pub fn new(s: f32) -> Result<Self> {
        Self::with_alpha(s, false)
    }

    /// A drawing surface that keeps per-pixel transparency, for windows whose
    /// shape and shadow are drawn rather than cut. Text is greyscale
    /// antialiased there, since sub-pixel text needs an opaque ground.
    pub fn layered(s: f32) -> Result<Self> {
        Self::with_alpha(s, true)
    }

    fn with_alpha(s: f32, alpha: bool) -> Result<Self> {
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: if alpha { D2D1_ALPHA_MODE_PREMULTIPLIED } else { D2D1_ALPHA_MODE_IGNORE },
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = d2d.CreateDCRenderTarget(&props)?;
            if alpha {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            }
            let brush = rt.CreateSolidColorBrush(&color(0, 1.0), None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let f = formats(&dw, s)?;
            Ok(Self { rt, brush, dw, s, ui: f.ui, small: f.small, label: f.label, bold: f.bold, icon: f.icon, icon_s: f.icon_s })
        }
    }

    pub fn rescale(&mut self, s: f32) {
        if let Ok(f) = unsafe { formats(&self.dw, s) } {
            self.s = s;
            self.ui = f.ui;
            self.small = f.small;
            self.label = f.label;
            self.bold = f.bold;
            self.icon = f.icon;
            self.icon_s = f.icon_s;
        }
    }

    /// Start drawing into `rc` (device pixels) of `hdc`. Drawing coordinates
    /// stay in window space.
    pub fn begin(&self, hdc: HDC, rc: &RECT, clear: u32) -> bool {
        unsafe {
            if rc.right <= rc.left || rc.bottom <= rc.top || self.rt.BindDC(hdc, rc).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2::translation(-rc.left as f32, -rc.top as f32));
            self.rt.Clear(Some(&color(clear, 1.0)));
            true
        }
    }

    /// Like `begin`, but starts from fully transparent.
    pub fn begin_clear(&self, hdc: HDC, rc: &RECT) -> bool {
        unsafe {
            if rc.right <= rc.left || rc.bottom <= rc.top || self.rt.BindDC(hdc, rc).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.SetTransform(&Matrix3x2::translation(-rc.left as f32, -rc.top as f32));
            self.rt.Clear(Some(&color(0, 0.0)));
            true
        }
    }

    pub fn end(&self) {
        unsafe {
            let _ = self.rt.EndDraw(None, None);
        }
    }

    fn set(&self, rgb: u32, a: f32) {
        unsafe { self.brush.SetColor(&color(rgb, a)) }
    }

    fn rect(&self, r: Rc) -> D2D_RECT_F {
        let s = self.s;
        D2D_RECT_F { left: r.x * s, top: r.y * s, right: (r.x + r.w) * s, bottom: (r.y + r.h) * s }
    }

    pub fn clip(&self, r: Rc) {
        unsafe { self.rt.PushAxisAlignedClip(&self.rect(r), D2D1_ANTIALIAS_MODE_ALIASED) }
    }

    pub fn unclip(&self) {
        unsafe { self.rt.PopAxisAlignedClip() }
    }

    /// Filled rounded rectangle.
    pub fn fill(&self, r: Rc, radius: f32, rgb: u32, a: f32) {
        self.set(rgb, a);
        let rr = D2D1_ROUNDED_RECT { rect: self.rect(r), radiusX: radius * self.s, radiusY: radius * self.s };
        unsafe { self.rt.FillRoundedRectangle(&rr, &self.brush) }
    }

    /// Stroked rounded rectangle.
    pub fn ring(&self, r: Rc, radius: f32, width: f32, rgb: u32, a: f32) {
        self.set(rgb, a);
        let rr = D2D1_ROUNDED_RECT { rect: self.rect(r), radiusX: radius * self.s, radiusY: radius * self.s };
        unsafe { self.rt.DrawRoundedRectangle(&rr, &self.brush, width * self.s, None) }
    }

    pub fn dot(&self, cx: f32, cy: f32, radius: f32, rgb: u32, a: f32) {
        self.set(rgb, a);
        let s = self.s;
        let e = D2D1_ELLIPSE { point: Vector2 { X: cx * s, Y: cy * s }, radiusX: radius * s, radiusY: radius * s };
        unsafe { self.rt.FillEllipse(&e, &self.brush) }
    }

    pub fn circle(&self, cx: f32, cy: f32, radius: f32, width: f32, rgb: u32, a: f32) {
        self.set(rgb, a);
        let s = self.s;
        let e = D2D1_ELLIPSE { point: Vector2 { X: cx * s, Y: cy * s }, radiusX: radius * s, radiusY: radius * s };
        unsafe { self.rt.DrawEllipse(&e, &self.brush, width * s, None) }
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, rgb: u32, a: f32) {
        self.set(rgb, a);
        let s = self.s;
        unsafe {
            self.rt.DrawLine(
                Vector2 { X: x0 * s, Y: y0 * s },
                Vector2 { X: x1 * s, Y: y1 * s },
                &self.brush,
                width * s,
                None,
            )
        }
    }

    /// Width of a run of text in DIPs.
    pub fn measure(&self, text: &str, f: &IDWriteTextFormat) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let w: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let Ok(layout) = self.dw.CreateTextLayout(&w, f, 4000.0, 200.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_err() {
                return 0.0;
            }
            m.widthIncludingTrailingWhitespace / self.s
        }
    }

    /// A square bitmap from premultiplied BGRA pixels, such as a site icon.
    pub fn bitmap(&self, bgra: &[u8], n: u32) -> Option<ID2D1Bitmap> {
        if bgra.len() != (n * n * 4) as usize {
            return None;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            self.rt
                .CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(bgra.as_ptr() as *const _), n * 4, &props)
                .ok()
        }
    }

    /// Draw a bitmap into `r` with rounded corners.
    pub fn image(&self, bmp: &ID2D1Bitmap, r: Rc, radius: f32, a: f32) {
        unsafe {
            let Ok(brush) = self.rt.CreateBitmapBrush(bmp, None, None) else { return };
            let size = bmp.GetSize();
            let d = self.rect(r);
            brush.SetTransform(&Matrix3x2 {
                M11: (d.right - d.left) / size.width,
                M12: 0.0,
                M21: 0.0,
                M22: (d.bottom - d.top) / size.height,
                M31: d.left,
                M32: d.top,
            });
            brush.SetOpacity(a);
            let rr = D2D1_ROUNDED_RECT { rect: d, radiusX: radius * self.s, radiusY: radius * self.s };
            self.rt.FillRoundedRectangle(&rr, &brush);
        }
    }

    pub fn text(&self, text: &str, r: Rc, f: &IDWriteTextFormat, rgb: u32, a: f32) {
        if text.is_empty() || r.w <= 0.0 {
            return;
        }
        self.set(rgb, a);
        let w: Vec<u16> = text.encode_utf16().take(300).collect();
        unsafe {
            self.rt.DrawText(&w, f, &self.rect(r), &self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL)
        }
    }
}
