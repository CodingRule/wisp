//! The shell's own popup menu, used for the main menu and every right-click
//! menu. Drawn like the rest of the chrome: a rounded card, pill-shaped rows,
//! the space colour for emphasis, and a short fade-and-drop on opening.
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
    w: f32,
    h: f32,
    key_w: f32,
    origin: POINT,
    opened: Instant,
    settled: bool,
}

static MENU: AtomicPtr<State> = AtomicPtr::new(null_mut());

pub fn register(hinst: HINSTANCE) {
    unsafe {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("WispMenu"),
            ..Default::default()
        });
    }
}

fn row_at(st: &State, y: f32) -> Option<usize> {
    st.rows.iter().position(|r| r.id != 0 && y >= r.y && y < r.y + r.h)
}

fn inside(hwnd: HWND, pt: POINT) -> bool {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
    }
    pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let ptr = MENU.load(Ordering::Relaxed);
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let st = &mut *ptr;
        let s = st.gfx.s;
        let y_of = |lp: LPARAM| ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / s;
        let x_of = |lp: LPARAM| (lp.0 & 0xFFFF) as i16 as f32 / s;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let p = st.pal;
                let ground = mix(p.pill, st.accent, 0.05);
                let g = &st.gfx;
                if g.begin(hdc, &rc, ground) {
                    // A hairline just inside the edge gives the card a rim.
                    g.ring(Rc::new(0.5, 0.5, st.w - 1.0, st.h - 1.0), RADIUS, 1.0, p.text, 0.09);
                    for (i, r) in st.rows.iter().enumerate() {
                        if r.id == 0 {
                            g.fill(Rc::new(PAD + 10.0, r.y + r.h / 2.0 - 0.5, st.w - 2.0 * PAD - 20.0, 1.0), 0.5, p.text, 0.1);
                            continue;
                        }
                        let pill = Rc::new(PAD, r.y + 1.0, st.w - 2.0 * PAD, r.h - 2.0);
                        let hot = st.hover == Some(i);
                        if hot {
                            g.fill(pill, pill.h / 2.0, mix(p.active, st.accent, 0.22), 1.0);
                        }
                        // Text starts a cap's width in, so it sits where a
                        // circle in the pill's end would end.
                        let inset = pill.h / 2.0;
                        g.text(&r.label, Rc::new(pill.x + inset, r.y, pill.w - 2.0 * inset - st.key_w, r.h), &g.ui, p.text, if hot { 1.0 } else { 0.9 });
                        if !r.key.is_empty() {
                            let kw = g.measure(&r.key, &g.ui);
                            g.text(&r.key, Rc::new(pill.x + pill.w - inset - kw, r.y, kw + 2.0, r.h), &g.ui, if hot { p.text } else { p.dim }, if hot { 0.8 } else { 1.0 });
                        }
                    }
                    g.end();
                }
                let _ = EndPaint(hwnd, &ps);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = (x_of(lp), y_of(lp));
                let h = if x >= 0.0 && x < st.w { row_at(st, y) } else { None };
                if h != st.hover {
                    st.hover = h;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let (x, y) = (x_of(lp), y_of(lp));
                if x >= 0.0 && x < st.w && y >= 0.0 && y < st.h {
                    if let Some(i) = row_at(st, y) {
                        st.result = st.rows[i].id;
                        st.done = true;
                    }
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
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), (e * 255.0) as u8, LWA_ALPHA);
                    let lift = ((1.0 - e) * DROP * s).round() as i32;
                    let _ = SetWindowPos(hwnd, None, st.origin.x, st.origin.y - lift, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    st.settled = t >= 1.0;
                }
                // A press anywhere else closes it, including over a page,
                // whose clicks never reach this window.
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let pressed = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0;
                if pressed && !inside(hwnd, pt) && st.opened.elapsed().as_millis() > 120 {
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
                if st.hover.is_some() && !inside(hwnd, pt) {
                    st.hover = None;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

/// Show a menu and wait for a choice. Items are `(id, "Label\tShortcut")`;
/// id 0 is a divider. `anchor` is a screen point for the menu's top-right
/// corner; without it the menu opens at the pointer. Returns the chosen id,
/// or 0 if it was dismissed.
pub fn popup(owner: HWND, scale: f32, pal: Pal, accent: u32, items: &[(usize, String)], anchor: Option<POINT>) -> usize {
    unsafe {
        let Ok(gfx) = Gfx::new(scale) else { return 0 };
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
        let (pw, ph) = ((w * scale).round() as i32, (h * scale).round() as i32);

        // Place it, then keep it on the monitor it opened on.
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let (mut x, mut top) = match anchor {
            Some(a) => (a.x - pw, a.y),
            None => (pt.x, pt.y),
        };
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let edge = (8.0 * scale) as i32;
        if x + pw > work.right - edge {
            x = if anchor.is_some() { work.right - edge - pw } else { x - pw };
        }
        if top + ph > work.bottom - edge {
            top = if anchor.is_some() { work.bottom - edge - ph } else { top - ph };
        }
        x = x.max(work.left + edge);
        top = top.max(work.top + edge);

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
            origin: POINT { x, y: top },
            opened: Instant::now(),
            settled: false,
        });
        MENU.store(&mut *st, Ordering::Relaxed);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            w!("WispMenu"),
            w!(""),
            WS_POPUP,
            x,
            top - (DROP * scale).round() as i32,
            pw,
            ph,
            Some(owner),
            None,
            Some(app().hinst),
            None,
        )
        .unwrap_or_default();
        if hwnd.is_invalid() {
            MENU.store(null_mut(), Ordering::Relaxed);
            return 0;
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
        let d = (RADIUS * scale).round() as i32 * 2;
        SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, pw + 1, ph + 1, d, d)), false);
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
                let _ = InvalidateRect(Some(hwnd), None, false);
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let result = st.result;
        MENU.store(null_mut(), Ordering::Relaxed);
        let _ = KillTimer(Some(hwnd), 1);
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
        result
    }
}
