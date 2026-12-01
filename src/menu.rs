//! The shell's own popup menu, used for the main menu and every right-click
//! menu. Drawn like the rest of the chrome: a rounded card, pill-shaped rows,
//! the space colour for emphasis, and a short fade-and-drop on opening.
//!
//! The window is per-pixel transparent: the card, its antialiased corners and
//! its shadow are all drawn, nothing is cut with a mask.
//!
//! `popup` runs its own small message loop and returns the chosen id, so
//! callers use it like a function call.

use std::{
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
    time::Instant,
};

use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

use crate::{
    Pal, app,
    gfx::{Gfx, Rc},
    mix,
};

const PAD: f32 = 6.0;
const ROW: f32 = 34.0;
const RULE: f32 = 11.0;
const RADIUS: f32 = 16.0;
/// Clear space around the card, where its shadow falls.
const MARGIN: f32 = 22.0;
const OPEN_MS: f32 = 170.0;
const DROP: f32 = 8.0;

struct Row {
    id: usize,
    label: String,
    key: String,
    y: f32,
    h: f32,
}

struct State {
    gfx: Gfx,
    rows: Vec<Row>,
    hover: Option<usize>,
    done: bool,
    result: usize,
    pal: Pal,
    accent: u32,
    front: HWND,
    /// Card size in DIPs; the window is larger by the margin on every side.
    w: f32,
    h: f32,
    key_w: f32,
    /// Window position and size in pixels.
    origin: POINT,
    size: SIZE,
    mem: HDC,
    opened: Instant,
    settled: bool,
}

static MENU: AtomicPtr<State> = AtomicPtr::new(null_mut());

pub fn register(hinst: HINSTANCE) {
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("WispMenu"),
            ..Default::default()
        });
    }
}

fn row_at(st: &State, x: f32, y: f32) -> Option<usize> {
    if x < 0.0 || x >= st.w {
        return None;
    }
    st.rows.iter().position(|r| r.id != 0 && y >= r.y && y < r.y + r.h)
}

/// Whether a screen point is on the card itself, not just its shadow.
fn on_card(st: &State, pt: POINT) -> bool {
    let m = (MARGIN * st.gfx.s).round() as i32;
    pt.x >= st.origin.x + m
        && pt.x < st.origin.x + st.size.cx - m
        && pt.y >= st.origin.y + m
        && pt.y < st.origin.y + st.size.cy - m
}

/// Draw the whole menu into its off-screen picture.
fn render(st: &State) {
    let p = st.pal;
    let g = &st.gfx;
    let rc = RECT { left: 0, top: 0, right: st.size.cx, bottom: st.size.cy };
    if !g.begin_clear(st.mem, &rc) {
        return;
    }
    let card = Rc::new(MARGIN, MARGIN, st.w, st.h);
    // A soft shadow: widening, fading outlines, set a little low.
    for k in 1..=12 {
        let t = k as f32 / 12.0;
        let grow = k as f32 * 1.5;
        g.ring(
            Rc::new(card.x - grow, card.y - grow + 4.0, card.w + 2.0 * grow, card.h + 2.0 * grow),
            RADIUS + grow,
            1.8,
            0x000000,
            0.085 * (1.0 - t).powi(2),
        );
    }
    g.fill(card, RADIUS, mix(p.pill, st.accent, 0.05), 1.0);
    // A hairline just inside the edge gives the card a rim.
    g.ring(card.inset(0.5), RADIUS, 1.0, p.text, 0.09);
    for (i, r) in st.rows.iter().enumerate() {
        let y = MARGIN + r.y;
        if r.id == 0 {
            g.fill(Rc::new(MARGIN + PAD + 10.0, y + r.h / 2.0 - 0.5, st.w - 2.0 * PAD - 20.0, 1.0), 0.5, p.text, 0.1);
            continue;
        }
        let pill = Rc::new(MARGIN + PAD, y + 1.0, st.w - 2.0 * PAD, r.h - 2.0);
        let hot = st.hover == Some(i);
        if hot {
            g.fill(pill, pill.h / 2.0, mix(p.active, st.accent, 0.22), 1.0);
        }
        // Text starts a cap's width in, where a circle in the pill's end
        // would end, so the label and the highlight share a centre line.
        let inset = pill.h / 2.0;
        g.text(&r.label, Rc::new(pill.x + inset, y, pill.w - 2.0 * inset - st.key_w, r.h), &g.ui, p.text, if hot { 1.0 } else { 0.9 });
        if !r.key.is_empty() {
            let kw = g.measure(&r.key, &g.ui);
            g.text(&r.key, Rc::new(pill.x + pill.w - inset - kw, y, kw + 2.0, r.h), &g.ui, if hot { p.text } else { p.dim }, if hot { 0.8 } else { 1.0 });
        }
    }
    g.end();
}

/// Put the picture on screen at an opacity, lifted `lift` pixels above its
/// resting place.
fn show(st: &State, hwnd: HWND, opacity: f32, lift: i32) {
    unsafe {
        let at = POINT { x: st.origin.x, y: st.origin.y - lift };
        let src = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&st.size), Some(st.mem), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let ptr = MENU.load(Ordering::Relaxed);
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let st = &mut *ptr;
        let s = st.gfx.s;
        // Pointer position on the card, in DIPs.
        let x_of = |lp: LPARAM| (lp.0 & 0xFFFF) as i16 as f32 / s - MARGIN;
        let y_of = |lp: LPARAM| ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / s - MARGIN;
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_MOUSEMOVE => {
                let h = row_at(st, x_of(lp), y_of(lp));
                if h != st.hover {
                    st.hover = h;
                    render(st);
                    if st.settled {
                        show(st, hwnd, 1.0, 0);
                    }
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(i) = row_at(st, x_of(lp), y_of(lp)) {
                    st.result = st.rows[i].id;
                    st.done = true;
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let (x, y) = (x_of(lp), y_of(lp));
                if !(x >= 0.0 && x < st.w && y >= 0.0 && y < st.h) {
                    st.done = true;
                }
                return LRESULT(0);
            }
            // Losing the mouse capture is not a reason to close: Windows takes
            // it away whenever another app is in front. The timer below closes
            // the menu on a press elsewhere or an app switch instead.
            WM_TIMER => {
                // Opening: fade in and settle downwards onto its place.
                if !st.settled {
                    let t = (st.opened.elapsed().as_secs_f32() * 1000.0 / OPEN_MS).min(1.0);
                    let e = 1.0 - (1.0 - t).powi(4);
                    show(st, hwnd, e, ((1.0 - e) * DROP * s).round() as i32);
                    st.settled = t >= 1.0;
                }
                // A press anywhere else closes it, including over a page,
                // whose clicks never reach this window.
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let pressed = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0;
                if pressed && !on_card(st, pt) && st.opened.elapsed().as_millis() > 120 {
                    st.done = true;
                }
                // Switching to another app closes it. Compared with whatever
                // was in front when it opened, not with the owner, so a menu
                // opened while another window has focus still stays up.
                let front = GetForegroundWindow();
                if front != st.front && front != hwnd {
                    st.done = true;
                }
                // The pointer can leave over a page without a move message.
                if st.hover.is_some() && st.settled && !on_card(st, pt) {
                    st.hover = None;
                    render(st);
                    show(st, hwnd, 1.0, 0);
                }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Show a menu and wait for a choice. Items are `(id, "Label\tShortcut")`;
/// id 0 is a divider. `anchor` is a screen point for the card's top-right
/// corner; without it the menu opens at the pointer. Returns the chosen id,
/// or 0 if it was dismissed.
pub fn popup(scale: f32, pal: Pal, accent: u32, items: &[(usize, String)], anchor: Option<POINT>) -> usize {
    unsafe {
        let Ok(gfx) = Gfx::layered(scale) else { return 0 };
        let mut rows = Vec::new();
        let (mut label_w, mut key_w) = (0f32, 0f32);
        let mut y = PAD;
        for (id, text) in items {
            let (label, key) = text.split_once('\t').unwrap_or((text.as_str(), ""));
            let h = if *id == 0 { RULE } else { ROW };
            if *id != 0 {
                label_w = label_w.max(gfx.measure(label, &gfx.ui));
                key_w = key_w.max(gfx.measure(key, &gfx.ui));
            }
            rows.push(Row { id: *id, label: label.to_string(), key: key.to_string(), y, h });
            y += h;
        }
        if key_w > 0.0 {
            key_w += 28.0;
        }
        let w = (label_w + key_w + 2.0 * PAD + ROW + 6.0).clamp(190.0, 460.0).ceil();
        let h = (y + PAD).ceil();
        let m = (MARGIN * scale).round() as i32;
        let (cw, ch) = ((w * scale).round() as i32, (h * scale).round() as i32);

        // Place the card, then keep it on the monitor it opened on.
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let (mut x, mut top) = match anchor {
            Some(a) => (a.x - cw, a.y),
            None => (pt.x, pt.y),
        };
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let edge = (8.0 * scale) as i32;
        if x + cw > work.right - edge {
            x = if anchor.is_some() { work.right - edge - cw } else { x - cw };
        }
        if top + ch > work.bottom - edge {
            top = if anchor.is_some() { work.bottom - edge - ch } else { top - ch };
        }
        x = x.max(work.left + edge);
        top = top.max(work.top + edge);

        // The off-screen picture the window shows: 32-bit, with transparency.
        let size = SIZE { cx: cw + 2 * m, cy: ch + 2 * m };
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            return 0;
        };
        let old = SelectObject(mem, dib.into());

        let mut st = Box::new(State {
            gfx,
            rows,
            hover: None,
            done: false,
            result: 0,
            pal,
            accent,
            front: GetForegroundWindow(),
            w,
            h,
            key_w,
            origin: POINT { x: x - m, y: top - m },
            size,
            mem,
            opened: Instant::now(),
            settled: false,
        });
        MENU.store(&mut *st, Ordering::Relaxed);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            w!("WispMenu"),
            w!(""),
            WS_POPUP,
            st.origin.x,
            st.origin.y,
            size.cx,
            size.cy,
            None,
            None,
            Some(app().hinst),
            None,
        )
        .unwrap_or_default();
        let mut result = 0;
        if !hwnd.is_invalid() {
            render(&st);
            show(&st, hwnd, 0.0, (DROP * scale).round() as i32);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetCapture(hwnd);
            SetTimer(Some(hwnd), 1, 10, None);

            let mut msg = MSG::default();
            while !st.done {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    // The app is quitting; hand the quit on to the main loop.
                    PostQuitMessage(msg.wParam.0 as i32);
                    break;
                }
                if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                    let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
                    let live: Vec<usize> = (0..st.rows.len()).filter(|i| st.rows[*i].id != 0).collect();
                    let at = st.hover.and_then(|h| live.iter().position(|i| *i == h));
                    match vk {
                        VK_ESCAPE => st.done = true,
                        VK_DOWN if !live.is_empty() => st.hover = Some(live[at.map(|a| (a + 1) % live.len()).unwrap_or(0)]),
                        VK_UP if !live.is_empty() => {
                            st.hover = Some(live[at.map(|a| (a + live.len() - 1) % live.len()).unwrap_or(live.len() - 1)])
                        }
                        VK_RETURN => {
                            if let Some(h) = st.hover {
                                st.result = st.rows[h].id;
                            }
                            st.done = true;
                        }
                        _ => {}
                    }
                    render(&st);
                    show(&st, hwnd, 1.0, 0);
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            result = st.result;
            let _ = KillTimer(Some(hwnd), 1);
            let _ = ReleaseCapture();
        }
        MENU.store(null_mut(), Ordering::Relaxed);
        if !hwnd.is_invalid() {
            let _ = DestroyWindow(hwnd);
        }
        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        result
    }
}
