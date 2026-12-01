#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]

//! Wisp: a small browser shell. Native Rust chrome, an assembly ad-block
//! matcher, and the WebView2 engine that already ships with Windows.

mod asm;
mod gfx;
mod menu;
mod soft;
mod store;
mod web;

use std::{
    ffi::c_void,
    fmt::Write as _,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering},
    time::Instant,
};

use gfx::{Gfx, Rc};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Registry::*, SystemInformation::GetTickCount64},
        UI::{
            Controls::{EM_GETSEL, EM_SETCUEBANNER, EM_SETSEL, WM_MOUSELEAVE},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, Interface, PCWSTR, w},
};

// ---- layout (DIPs). Every shape is a pill or a circle, and anything nested
// ---- inside a pill sits on the centre of that pill's end cap. -------------
const TOP: f32 = 52.0;
const SIDE_OPEN: f32 = 240.0;
const SIDE_FOLD: f32 = 52.0;
const ROW: f32 = 36.0;
const ROW_H: f32 = 32.0;
const CAP: f32 = ROW_H / 2.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const BOTTOM: f32 = 52.0;
const PANE_R: f32 = 18.0;
/// The window's own corner radius. It is the page's radius plus the gap
/// around the page, so the two arcs share a centre; the round buttons in the
/// corners (sidebar toggle, close, the first space dot) sit on that centre too.
const OUTER_R: f32 = PANE_R + GAP;
const BTN: f32 = 30.0;
const MAX_SPACES: usize = 6;
/// Below this width the sidebar folds itself and the top bar drops extras.
const NARROW: f32 = 720.0;
const TINY: f32 = 560.0;

/// Hidden tabs are suspended after the first, unloaded after the second.
const SUSPEND_MS: u64 = 3 * 60 * 1000;
const DISCARD_MS: u64 = 20 * 60 * 1000;

const ACCENTS: [u32; MAX_SPACES] = [0x5B8DEF, 0xA678F0, 0xEC6FA8, 0xF0935A, 0x55B984, 0x44B5C4];
pub const HELP_URL: &str = "wisp:shortcuts";
pub const HISTORY_URL: &str = "wisp:history";
pub const BOOKMARKS_URL: &str = "wisp:bookmarks";
/// Where the big block list comes from unless config.txt says otherwise.
/// It is fetched in the background, cached, and refreshed weekly, so it adds
/// nothing to the size of the program.
const BLOCKLIST_URL: &str = "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts";
const BLOCKLIST_MAX_AGE: u64 = 7 * 24 * 3600;

const TIMER_ANIM: usize = 1;
const TIMER_HOUSE: usize = 2;
const TIMER_HIDE: usize = 3;
const SC_DRAGMOVE: usize = 0xF012;

pub const WM_CMD: u32 = WM_APP + 1;
pub const CMD_NEW_TAB: usize = 1;
pub const CMD_CLOSE_ACTIVE: usize = 2;
pub const CMD_CLOSE_TAB: usize = 3;
pub const CMD_REOPEN: usize = 4;
pub const CMD_FOCUS_BAR: usize = 5;
pub const CMD_NEXT_TAB: usize = 6;
pub const CMD_PREV_TAB: usize = 7;
pub const CMD_SELECT: usize = 8;
pub const CMD_FOLD: usize = 9;
pub const CMD_SPLIT: usize = 10;
pub const CMD_BACK: usize = 11;
pub const CMD_FWD: usize = 12;
pub const CMD_RELOAD: usize = 13;
pub const CMD_NEXT_SPACE: usize = 14;
pub const CMD_PREV_SPACE: usize = 15;
pub const CMD_FULLSCREEN: usize = 16;
pub const CMD_DISCARD: usize = 17;
pub const CMD_ACTIVATE: usize = 18;
pub const CMD_NEW_WINDOW: usize = 19;
pub const CMD_TEAR: usize = 20;
pub const CMD_HELP: usize = 21;
pub const CMD_GROUP: usize = 22;
pub const CMD_BOOKMARK: usize = 23;
pub const CMD_HISTORY: usize = 24;
pub const CMD_BOOKMARKS: usize = 25;
pub const CMD_READER: usize = 26;
pub const CMD_BLOCKLIST: usize = 27;
pub const CMD_REFRESH: usize = 28;
pub const CMD_SYNC: usize = 29;
pub const CMD_DOWNLOADS: usize = 30;

/// Site icons are kept as 32 by 32 premultiplied BGRA.
pub const ICON: u32 = 32;

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: u32,
    pub hover: u32,
    pub active: u32,
    pub pill: u32,
    pub text: u32,
    pub dim: u32,
    pub card: u32,
}

const DARK: Pal =
    Pal { bg: 0x1B1C20, hover: 0x26282D, active: 0x32353B, pill: 0x25272C, text: 0xE8E9EC, dim: 0x8B9099, card: 0x222428 };
const LIGHT: Pal =
    Pal { bg: 0xEDEFF2, hover: 0xE0E3E8, active: 0xFFFFFF, pill: 0xE0E3E8, text: 0x1E2024, dim: 0x6C727C, card: 0xF7F8FA };

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    None,
    Fold,
    Back,
    Fwd,
    Reload,
    Pill,
    Star,
    Split,
    Shield,
    Downloads,
    Menu,
    Min,
    Max,
    Close,
    Tab(u32),
    TabClose(u32),
    NewTab,
    Group(u32),
    Account(u32),
    AddAccount,
    Space(usize),
    AddSpace,
}

#[derive(Clone, Copy, PartialEq)]
enum Prompt {
    None,
    AddAccount,
    RenameGroup(u32),
}

pub struct Tab {
    pub id: u32,
    pub space: usize,
    pub group: u32,
    /// Account whose sign-in profile this tab uses; 0 is the default profile.
    pub profile: u32,
    pub url: String,
    pub title: String,
    /// Our own child window that hosts the page. It carries the rounded
    /// corners, and moving it is how a tab changes windows without reloading.
    pub pane: HWND,
    pane_shape: (i32, i32, i32),
    pub ctrl: Option<ICoreWebView2Controller>,
    pub wv: Option<ICoreWebView2>,
    pub creating: bool,
    pub shown: bool,
    pub loading: bool,
    pub back: bool,
    pub fwd: bool,
    pub asleep: bool,
    pub used: u64,
    pub blocked: u32,
    /// URL of the navigation the user asked for; never blocked.
    pub nav: Vec<u16>,
    pub adopt: Option<(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral)>,
}

impl Tab {
    /// Make the next layout re-apply this tab's size and rounded corners.
    pub fn pane_shape_reset(&mut self) {
        self.pane_shape = (0, 0, 0);
    }
}

struct Space {
    color: usize,
    active: Option<u32>,
}

struct Group {
    id: u32,
    space: usize,
    name: String,
    color: usize,
    collapsed: bool,
}

pub struct Account {
    pub id: u32,
    pub email: String,
    pub url: String,
    /// When it was added, in milliseconds; sync uses it to order changes.
    pub added: i64,
}

/// A download the engine is carrying out, watched for the progress button.
pub struct Download {
    pub op: ICoreWebView2DownloadOperation,
    pub got: i64,
    pub total: i64,
    pub live: bool,
}

/// What identifies a site for its icon: the host, without "www.".
pub fn site_key(url: &str) -> String {
    let host = asm::host_of(url);
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

/// An unpacked Chrome extension kept in the data folder.
pub struct Extension {
    pub name: String,
    /// Id the engine gave it once loaded; empty until then.
    pub id: String,
}

struct Drag {
    id: u32,
    x: f32,
    y: f32,
    /// Where the cursor is now; the lifted row is drawn here.
    cy: f32,
    moved: bool,
}

/// Animated position of one sidebar row. Rows ease towards their slot, so
/// opening, closing and reordering tabs slide instead of jumping.
struct RowAnim {
    key: Hit,
    y: f32,
    to: f32,
    alpha: f32,
    seen: bool,
}

/// Time constant of every easing in the shell, in seconds.
const EASE: f32 = 0.1;

/// State shared by every window.
pub struct App {
    pub env: Option<ICoreWebView2Environment>,
    pub pal: Pal,
    pub adblock: bool,
    pub table: Vec<u64>,
    pub dirty: bool,
    pub wins: Vec<*mut Win>,
    pub accounts: Vec<Account>,
    next_id: u32,
    data_dir: PathBuf,
    search: String,
    blocklist_url: String,
    pub store: Option<store::Store>,
    /// Shared folder (OneDrive, Dropbox, a network drive) used for sync.
    sync_dir: Option<PathBuf>,
    ticks: u32,
    pub extensions: Vec<Extension>,
    /// Profiles that already had this session's extensions loaded into them.
    pub ext_profiles: Vec<u32>,
    /// Site icons by host, loaded from disk the first time each is needed.
    icons: Vec<(String, Vec<u8>)>,
    icon_miss: Vec<String>,
    pub downloads: Vec<Download>,
    /// When the last download finished, for a moment of acknowledgement.
    pub download_done: u64,
    pub hinst: HINSTANCE,
}

/// One browser window.
pub struct Win {
    pub hwnd: HWND,
    edit: HWND,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    pub scale: f32,
    gfx: Option<Gfx>,
    pub tabs: Vec<Tab>,
    spaces: Vec<Space>,
    groups: Vec<Group>,
    pub cur: usize,
    pub split: Option<(u32, u32)>,
    closed: Vec<(usize, String, String)>,
    folded: bool,
    side_w: f32,
    scroll: f32,
    scroll_to: f32,
    max_scroll: f32,
    hover: Hit,
    pressed: Hit,
    hits: Vec<(Rc, Hit)>,
    tracking: bool,
    pub edit_focused: bool,
    prompt: Prompt,
    drag: Option<Drag>,
    /// Set while this window is being carried by a torn-off tab.
    torn: bool,
    fullscreen: Option<(WINDOWPLACEMENT, isize)>,
    pub anim: bool,
    row_anim: Vec<RowAnim>,
    /// Resting position of each row, used to decide where a dragged tab lands.
    slots: Vec<(Hit, f32)>,
    seeded: bool,
    last_tick: Instant,
    /// Whether the page in the address bar is bookmarked, cached per URL.
    star: (String, bool),
    /// Length of what the user had typed at the last edit, so completion
    /// only fires when they add a character, never when they delete one.
    typed_len: usize,
    completing: bool,
    /// Tabs switched away from, kept on screen for a moment so the page
    /// taking over never shows a blank frame.
    pending_hide: Vec<u32>,
    /// Hover highlights fade in and out instead of switching.
    fades: Vec<(Hit, f32)>,
    /// The selection pill glides between rows: where it is, and where to.
    sel: Option<f32>,
    sel_to: Option<f32>,
    /// The space colour the chrome is tinted with, eased when spaces change.
    tint: [f32; 3],
    /// How far the split view has slid open, 0 to 1.
    split_t: f32,
    /// A split on its way shut; its panes stay up until the slide ends.
    closing: Option<(u32, u32)>,
    /// Site icons as bitmaps for this window's own drawing surface.
    icon_bmps: Vec<(String, windows::Win32::Graphics::Direct2D::ID2D1Bitmap)>,
    /// The soft outline and shadow behind the window, and what it last drew.
    halo: HWND,
    halo_key: (i32, i32, u32),
    /// Smooth corner caps over the pages: four for each of two panes.
    caps: [HWND; 8],
    cap_keys: [(i32, i32, u32, u32); 8],
    tint_moving: bool,
}

static APP: AtomicPtr<App> = AtomicPtr::new(null_mut());

pub fn app() -> &'static mut App {
    unsafe { &mut *APP.load(Ordering::Relaxed) }
}

pub fn wins() -> impl Iterator<Item = &'static mut Win> {
    app().wins.iter().map(|p| unsafe { &mut **p })
}

/// The window that currently holds a tab.
pub fn win_of(id: u32) -> Option<&'static mut Win> {
    wins().find(|w| w.tabs.iter().any(|t| t.id == id))
}

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

fn cref(rgb: u32) -> COLORREF {
    COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
}

fn system_dark() -> bool {
    let mut v: u32 = 1;
    let mut sz = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut c_void),
            Some(&mut sz),
        );
    }
    v == 0
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
}

/// Map a key press to a browser command. Shared by the shell's own windows
/// and by the web view's accelerator hook.
pub fn key_cmd(vk: u32) -> Option<(usize, isize)> {
    let ctrl = key_down(VK_CONTROL);
    let shift = key_down(VK_SHIFT);
    let alt = key_down(VK_MENU);
    let vk = VIRTUAL_KEY(vk as u16);
    Some(match (ctrl, shift, alt, vk) {
        (true, false, false, VK_T) => (CMD_NEW_TAB, 0),
        (true, false, false, VK_N) => (CMD_NEW_WINDOW, 0),
        (true, true, false, VK_N) => (CMD_TEAR, 0),
        (true, false, false, VK_W) | (true, false, false, VK_F4) => (CMD_CLOSE_ACTIVE, 0),
        (true, true, false, VK_T) => (CMD_REOPEN, 0),
        (true, false, false, VK_L) | (false, false, true, VK_D) | (false, false, false, VK_F6) => (CMD_FOCUS_BAR, 0),
        (true, false, false, VK_TAB) | (true, false, false, VK_NEXT) => (CMD_NEXT_TAB, 0),
        (true, true, false, VK_TAB) | (true, false, false, VK_PRIOR) => (CMD_PREV_TAB, 0),
        (true, false, false, k) if (VK_1.0..=VK_9.0).contains(&k.0) => (CMD_SELECT, (k.0 - VK_1.0) as isize),
        (true, false, false, VK_B) => (CMD_FOLD, 0),
        (true, true, false, VK_D) => (CMD_SPLIT, 0),
        (true, false, false, VK_G) => (CMD_GROUP, 0),
        (true, false, false, VK_D) => (CMD_BOOKMARK, 0),
        (true, false, false, VK_H) => (CMD_HISTORY, 0),
        (true, false, false, VK_J) => (CMD_DOWNLOADS, 0),
        (true, true, false, VK_O) => (CMD_BOOKMARKS, 0),
        (false, false, false, VK_F9) => (CMD_READER, 0),
        (false, false, true, VK_LEFT) => (CMD_BACK, 0),
        (false, false, true, VK_RIGHT) => (CMD_FWD, 0),
        (true, false, false, VK_R) | (false, false, false, VK_F5) => (CMD_RELOAD, 0),
        (true, true, false, VK_OEM_6) => (CMD_NEXT_SPACE, 0),
        (true, true, false, VK_OEM_4) => (CMD_PREV_SPACE, 0),
        (false, false, false, VK_F1) | (true, false, false, VK_OEM_2) => (CMD_HELP, 0),
        _ => return None,
    })
}

fn rgb3(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

fn pack(c: [f32; 3]) -> u32 {
    ((c[0].round() as u32) << 16) | ((c[1].round() as u32) << 8) | c[2].round() as u32
}

/// `a` moved a fraction `t` of the way towards `b`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (rgb3(a), rgb3(b));
    pack([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
}

fn hsl(h: f32, s: f32, l: f32) -> u32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let f = |v: f32| ((v + m) * 255.0) as u32;
    (f(r) << 16) | (f(g) << 8) | f(b)
}

/// A stable colour and letter for a site, used instead of fetching favicons.
fn avatar(url: &str) -> (u32, String) {
    if let Some(page) = url.strip_prefix("wisp:") {
        return (0x6C727C, page.chars().next().unwrap_or('?').to_uppercase().to_string());
    }
    let host = asm::host_of(url);
    // Name the site, not its subdomain: en.wikipedia.org is "W", not "E".
    let labels: Vec<&str> = host.split('.').collect();
    let host = match labels.as_slice() {
        [first, rest @ ..] if rest.len() >= 2 && first.len() <= 3 => &host[first.len() + 1..],
        _ => host.as_str(),
    };
    if host.is_empty() {
        return (0x6C727C, String::new());
    }
    let hue = (asm::hash_str(host) % 360) as f32;
    let letter = host.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
    (hsl(hue, 0.52, 0.52), letter)
}

fn open_downloads_folder() {
    let Some(home) = std::env::var_os("USERPROFILE") else { return };
    let dir = HSTRING::from(PathBuf::from(home).join("Downloads").as_os_str());
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, w!("open"), &dir, None, None, SW_SHOWNORMAL);
    }
}

/// The system's folder picker.
unsafe fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dialog.GetOptions().ok()?;
        dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = dialog.SetTitle(&HSTRING::from(title));
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const c_void));
        text.map(PathBuf::from)
    }
}

/// Two-letter language of the Windows UI, for translating pages into.
fn ui_language() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
    let name = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]);
    let lang: String = name.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if lang.is_empty() { "en".into() } else { lang.to_ascii_lowercase() }
}

/// Inbox address and brand colour for the mail providers we recognise.
fn provider(email: &str) -> (String, u32) {
    let domain = email.rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    let (url, color) = match domain.as_str() {
        "gmail.com" | "googlemail.com" => ("https://mail.google.com/", 0xE5493A),
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => ("https://outlook.live.com/mail/", 0x2F7FD6),
        "proton.me" | "protonmail.com" | "pm.me" => ("https://mail.proton.me/", 0x7D5CFF),
        "yahoo.com" | "ymail.com" => ("https://mail.yahoo.com/", 0x7B3FE4),
        "icloud.com" | "me.com" | "mac.com" => ("https://www.icloud.com/mail", 0x3A8DDE),
        _ => ("", hsl((asm::hash_str(&domain) % 360) as f32, 0.5, 0.52)),
    };
    (if url.is_empty() { format!("https://{domain}") } else { url.to_string() }, color)
}

struct TopGeom {
    fold: Rc,
    back: Rc,
    fwd: Rc,
    reload: Rc,
    pill: Rc,
    star: Rc,
    downloads: Option<Rc>,
    split: Option<Rc>,
    shield: Option<Rc>,
    menu: Rc,
    min: Rc,
    max: Rc,
    close: Rc,
}

struct Row {
    id: u32,
    group: u32,
    title: String,
    url: String,
    loading: bool,
    live: bool,
}

#[derive(Clone, Copy)]
enum Item {
    Hdr(usize),
    Tab(usize),
    New,
    Label,
    Acct(usize),
    AddAcct,
}

// ---- shared state -----------------------------------------------------------

impl App {
    fn new() -> Self {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        // WISP_DATA points the whole browser at another folder: a second,
        // fully separate copy of settings, session and sign-ins.
        let data_dir = std::env::var_os("WISP_DATA").map(PathBuf::from).unwrap_or_else(|| base.join("Wisp"));
        let _ = std::fs::create_dir_all(&data_dir);
        Self {
            env: None,
            pal: if system_dark() { DARK } else { LIGHT },
            adblock: true,
            table: Vec::new(),
            dirty: false,
            wins: Vec::new(),
            accounts: Vec::new(),
            next_id: 1,
            data_dir,
            search: "https://duckduckgo.com/?q=%s".into(),
            blocklist_url: BLOCKLIST_URL.into(),
            store: None,
            sync_dir: None,
            ticks: 0,
            extensions: Vec::new(),
            ext_profiles: Vec::new(),
            icons: Vec::new(),
            icon_miss: Vec::new(),
            downloads: Vec::new(),
            download_done: 0,
            hinst: HINSTANCE::default(),
        }
    }

    pub fn profile_dir(&self) -> PathBuf {
        self.data_dir.join("profile")
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    /// Three sources, merged: the list built into the program, the cached
    /// copy of the hosted list, and an optional file of your own.
    fn load_blocklist(&mut self) {
        let extra = std::fs::read_to_string(self.data_dir.join("blocklist.txt")).unwrap_or_default();
        let hosted = std::fs::read_to_string(self.data_dir.join("blocklist.hosted.txt")).unwrap_or_default();
        self.table = asm::build_table(&[include_str!("blocklist.txt"), &hosted, &extra]);
    }

    /// Download the hosted list on a background thread if the cached copy is
    /// missing or stale (or when `force`d), then tell the UI thread to reload.
    fn refresh_blocklist(&self, force: bool) {
        let file = self.data_dir.join("blocklist.hosted.txt");
        let age = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|d| d.as_secs())
            .unwrap_or(u64::MAX);
        if self.blocklist_url.is_empty() || (!force && age < BLOCKLIST_MAX_AGE) {
            return;
        }
        let url = HSTRING::from(self.blocklist_url.as_str());
        let tmp = self.data_dir.join("blocklist.download");
        let notify = self.wins.first().map(|w| unsafe { (**w).hwnd.0 as isize }).unwrap_or(0);
        std::thread::spawn(move || unsafe {
            let dst = HSTRING::from(tmp.as_os_str());
            let ok = windows::Win32::System::Com::Urlmon::URLDownloadToFileW(None, &url, &dst, 0, None).is_ok();
            // A real list is large; anything tiny is an error page.
            if ok && std::fs::metadata(&tmp).map(|m| m.len() > 4096).unwrap_or(false) && std::fs::rename(&tmp, &file).is_ok() {
                let _ = PostMessageW(Some(HWND(notify as *mut c_void)), WM_CMD, WPARAM(CMD_BLOCKLIST), LPARAM(0));
            } else {
                let _ = std::fs::remove_file(&tmp);
            }
        });
    }

    fn load_config(&mut self) {
        if let Ok(cfg) = std::fs::read_to_string(self.data_dir.join("config.txt")) {
            for line in cfg.lines() {
                if let Some(v) = line.trim().strip_prefix("search=")
                    && v.contains("%s")
                {
                    self.search = v.trim().to_string();
                }
                // "blocklist_url=" alone turns the hosted list off.
                if let Some(v) = line.trim().strip_prefix("blocklist_url=") {
                    self.blocklist_url = v.trim().to_string();
                }
                if let Some(v) = line.trim().strip_prefix("sync=")
                    && !v.trim().is_empty()
                {
                    self.sync_dir = Some(PathBuf::from(v.trim()));
                }
            }
        }
        // Accounts are only an address and an inbox link. Passwords never
        // pass through the shell; sign-in happens on the provider's own page.
        if let Ok(text) = std::fs::read_to_string(self.data_dir.join("accounts.txt")) {
            for line in text.lines() {
                let f: Vec<&str> = line.split('\t').collect();
                if let [id, email, url, ..] = f.as_slice()
                    && let Ok(id) = id.parse::<u32>()
                {
                    let added = f.get(3).and_then(|t| t.parse().ok()).unwrap_or(1);
                    self.accounts.push(Account { id, email: email.to_string(), url: url.to_string(), added });
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(self.data_dir.join("extensions.txt")) {
            for line in text.lines() {
                let mut f = line.split('\t');
                if let Some(name) = f.next().filter(|n| !n.is_empty() && self.ext_dir().join(n).is_dir()) {
                    self.extensions.push(Extension { name: name.to_string(), id: f.next().unwrap_or("").to_string() });
                }
            }
        }
    }

    fn save_config(&self) {
        let mut out = format!("search={}\nblocklist_url={}\n", self.search, self.blocklist_url);
        if let Some(dir) = &self.sync_dir {
            let _ = writeln!(out, "sync={}", dir.display());
        }
        let _ = std::fs::write(self.data_dir.join("config.txt"), out);
    }

    fn icon_file(&self, key: &str) -> PathBuf {
        self.data_dir.join("icons").join(format!("{:016x}.bgra", asm::hash_str(key)))
    }

    /// A site's icon pixels: from memory, else from disk, looked for once.
    fn icon_pixels(&mut self, key: &str) -> Option<&[u8]> {
        if key.is_empty() {
            return None;
        }
        if !self.icons.iter().any(|i| i.0 == key) {
            if self.icon_miss.iter().any(|m| m == key) {
                return None;
            }
            match std::fs::read(self.icon_file(key)) {
                Ok(px) if px.len() == (ICON * ICON * 4) as usize => self.icons.push((key.to_string(), px)),
                _ => {
                    self.icon_miss.push(key.to_string());
                    return None;
                }
            }
        }
        self.icons.iter().find(|i| i.0 == key).map(|i| i.1.as_slice())
    }

    /// A page announced its icon: keep it for this site, in memory and on disk.
    pub fn set_icon(&mut self, key: &str, pixels: Vec<u8>) {
        if key.is_empty() || pixels.len() != (ICON * ICON * 4) as usize {
            return;
        }
        let file = self.icon_file(key);
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, &pixels);
        self.icon_miss.retain(|m| m != key);
        self.icons.retain(|i| i.0 != key);
        self.icons.push((key.to_string(), pixels));
        for w in wins() {
            w.icon_bmps.retain(|b| b.0 != key);
            w.repaint();
        }
    }

    /// Progress of the downloads under way, 0 to 1; negative when the total
    /// is not known; `None` when nothing is downloading.
    pub fn download_progress(&self) -> Option<f32> {
        let live: Vec<&Download> = self.downloads.iter().filter(|d| d.live).collect();
        if live.is_empty() {
            return None;
        }
        if live.iter().any(|d| d.total <= 0) {
            return Some(-1.0);
        }
        let (got, total) = live.iter().fold((0i64, 0i64), |a, d| (a.0 + d.got, a.1 + d.total));
        Some((got as f32 / total as f32).clamp(0.0, 1.0))
    }

    pub fn ext_dir(&self) -> PathBuf {
        self.data_dir.join("extensions")
    }

    pub fn save_extensions(&self) {
        let mut out = String::new();
        for e in &self.extensions {
            let _ = writeln!(out, "{}\t{}", e.name, e.id);
        }
        let _ = std::fs::write(self.data_dir.join("extensions.txt"), out);
    }

    /// Called from the 20-second housekeeping timer; syncs about once a minute.
    pub fn tick_sync(&mut self) {
        self.ticks += 1;
        if self.ticks % 3 == 0 {
            self.sync_now();
        }
    }

    /// Exchange bookmarks and accounts with the other PCs sharing the sync
    /// folder. Cheap when nothing changed, so it runs often.
    pub fn sync_now(&mut self) {
        let (Some(dir), Some(st)) = (self.sync_dir.clone(), self.store.as_ref()) else { return };
        if !dir.is_dir() {
            return;
        }
        // WISP_DEVICE names this copy when two share one PC.
        let device: String = std::env::var("WISP_DEVICE")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| "pc".into())
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let mine: Vec<(String, String, i64)> =
            self.accounts.iter().map(|a| (a.email.clone(), a.url.clone(), a.added)).collect();
        let remote = st.sync(&dir, &device, &mine);
        let mut changed = false;
        let mut gone = Vec::new();
        for r in remote {
            let local = self.accounts.iter().find(|a| a.email.eq_ignore_ascii_case(&r.email)).map(|a| (a.id, a.added));
            match (r.removed, local) {
                // Removed elsewhere after we added it: remove it here too.
                (true, Some((id, added))) if added <= r.ts => {
                    st.set_tomb("A", &r.email, r.ts);
                    gone.push(id);
                }
                (true, None) => st.set_tomb("A", &r.email, r.ts),
                // Added elsewhere, and not removed here since.
                (false, None) if r.ts > st.tomb("A", &r.email) => {
                    self.next_id += 1;
                    let id = self.accounts.iter().map(|a| a.id + 1).max().unwrap_or(1).max(self.next_id);
                    self.next_id = id + 1;
                    self.accounts.push(Account { id, email: r.email, url: r.url, added: r.ts });
                    changed = true;
                }
                _ => {}
            }
        }
        for id in gone {
            for w in wins() {
                for t in w.tabs.iter().filter(|t| t.profile == id).map(|t| t.id).collect::<Vec<_>>() {
                    w.close_tab(t);
                }
            }
            self.accounts.retain(|a| a.id != id);
            changed = true;
        }
        if changed {
            self.save_accounts();
            // Publish what was just merged, rather than waiting a minute.
            let mine: Vec<(String, String, i64)> =
                self.accounts.iter().map(|a| (a.email.clone(), a.url.clone(), a.added)).collect();
            st.sync(&dir, &device, &mine);
        }
        for w in wins() {
            w.star.0.clear();
            w.repaint();
        }
    }

    fn save_accounts(&self) {
        let mut out = String::new();
        for a in &self.accounts {
            let _ = writeln!(out, "{}\t{}\t{}\t{}", a.id, a.email, a.url, a.added);
        }
        let _ = std::fs::write(self.data_dir.join("accounts.txt"), out);
    }

    fn resolve(&self, input: &str) -> String {
        let s = input.trim();
        if s.is_empty() {
            return String::new();
        }
        let lower = s.to_ascii_lowercase();
        let has_scheme = lower.contains("://")
            || ["about:", "edge:", "file:", "data:", "view-source:", "wisp:"].iter().any(|p| lower.starts_with(p));
        if has_scheme {
            return s.to_string();
        }
        let host = s.split(['/', '?', '#']).next().unwrap_or("");
        let has_port = host.rsplit_once(':').is_some_and(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if !s.contains(' ') && (host.contains('.') || host.starts_with("localhost") || has_port) {
            let local = host.starts_with("localhost") || host.starts_with("127.") || host.starts_with("192.168.");
            return format!("{}://{s}", if local { "http" } else { "https" });
        }
        let mut q = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(b as char),
                b' ' => q.push('+'),
                _ => {
                    let _ = write!(q, "%{b:02X}");
                }
            }
        }
        self.search.replace("%s", &q)
    }

    /// Read the saved windows. Tabs come back unloaded: only the one you are
    /// looking at starts a page, which is most of why startup is quick.
    fn load_session(&mut self) -> Vec<(Box<Win>, Option<(RECT, bool)>)> {
        let mut out: Vec<(Box<Win>, Option<(RECT, bool)>)> = Vec::new();
        let Ok(text) = std::fs::read_to_string(self.data_dir.join("session.txt")) else { return out };
        let mut gmap: Vec<(u32, u32)> = Vec::new();
        let p = |s: &str| s.parse::<i32>().unwrap_or(0);
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["B", n] => self.adblock = *n != "0",
                ["N", folded, cur, l, t, r, b, max] => {
                    let mut w = Win::new(0);
                    w.spaces.clear();
                    w.folded = *folded == "1";
                    w.side_w = if w.folded { SIDE_FOLD } else { SIDE_OPEN };
                    w.cur = cur.parse().unwrap_or(0);
                    let rc = RECT { left: p(l), top: p(t), right: p(r), bottom: p(b) };
                    let ok = rc.right - rc.left > 200 && rc.bottom - rc.top > 150;
                    out.push((w, ok.then_some((rc, *max == "1"))));
                    gmap.clear();
                }
                [kind, rest @ ..] => {
                    let Some((w, _)) = out.last_mut() else { continue };
                    match (*kind, rest) {
                        ("S", [color]) if w.spaces.len() < MAX_SPACES => {
                            w.spaces.push(Space { color: color.parse().unwrap_or(0) % MAX_SPACES, active: None })
                        }
                        ("G", [id, space, color, collapsed, name]) => {
                            let new = self.id();
                            gmap.push((id.parse().unwrap_or(0), new));
                            w.groups.push(Group {
                                id: new,
                                space: space.parse().unwrap_or(0),
                                name: name.to_string(),
                                color: color.parse().unwrap_or(0) % MAX_SPACES,
                                collapsed: *collapsed == "1",
                            });
                        }
                        ("T", [space, active, group, profile, url, title]) => {
                            let space: usize = space.parse().unwrap_or(0);
                            if space >= w.spaces.len() || url.is_empty() {
                                continue;
                            }
                            let id = w.push_tab(space, url.to_string());
                            let old: u32 = group.parse().unwrap_or(0);
                            let profile: u32 = profile.parse().unwrap_or(0);
                            let known = self.accounts.iter().any(|a| a.id == profile);
                            if let Some(t) = w.tab(id) {
                                t.title = title.to_string();
                                t.group = gmap.iter().find(|g| g.0 == old && old != 0).map(|g| g.1).unwrap_or(0);
                                t.profile = if known { profile } else { 0 };
                            }
                            if *active == "1" {
                                w.spaces[space].active = Some(id);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out.retain(|(w, _)| !w.spaces.is_empty() && !w.tabs.is_empty());
        for (w, _) in &mut out {
            w.cur = w.cur.min(w.spaces.len() - 1);
        }
        out
    }

    pub fn save_session(&mut self) {
        self.dirty = false;
        let mut out = String::new();
        let _ = writeln!(out, "B\t{}", self.adblock as u8);
        for w in wins() {
            // Spaces that hold no pages are dropped, so renumber the rest.
            let mut map = vec![usize::MAX; w.spaces.len()];
            let mut n = 0;
            let mut spaces = String::new();
            for (i, sp) in w.spaces.iter().enumerate() {
                if i == w.cur || w.tabs.iter().any(|t| t.space == i && !t.url.is_empty()) {
                    map[i] = n;
                    n += 1;
                    let _ = writeln!(spaces, "S\t{}", sp.color);
                }
            }
            unsafe {
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let place = match &w.fullscreen {
                    Some((saved, _)) => *saved,
                    None => {
                        let _ = GetWindowPlacement(w.hwnd, &mut wp);
                        wp
                    }
                };
                let r = place.rcNormalPosition;
                let max = place.showCmd == SW_SHOWMAXIMIZED.0 as u32;
                let _ = writeln!(
                    out,
                    "N\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    w.folded as u8, map[w.cur], r.left, r.top, r.right, r.bottom, max as u8
                );
            }
            out.push_str(&spaces);
            for g in &w.groups {
                if map[g.space] != usize::MAX {
                    let name: String = g.name.chars().filter(|c| !c.is_control()).collect();
                    let _ = writeln!(out, "G\t{}\t{}\t{}\t{}\t{}", g.id, map[g.space], g.color, g.collapsed as u8, name);
                }
            }
            for t in &w.tabs {
                if t.url.is_empty() || map[t.space] == usize::MAX {
                    continue;
                }
                let active = w.spaces[t.space].active == Some(t.id);
                let title: String = t.title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
                let _ = writeln!(
                    out,
                    "T\t{}\t{}\t{}\t{}\t{}\t{}",
                    map[t.space], active as u8, t.group, t.profile, t.url, title
                );
            }
        }
        let _ = std::fs::write(self.data_dir.join("session.txt"), out);
    }
}

// ---- windows ----------------------------------------------------------------

/// Create the native window for `w`. It stays hidden until `show`.
fn create_window(w: Box<Win>, place: Option<(RECT, bool)>, at: Option<RECT>) -> (&'static mut Win, SHOW_WINDOW_CMD) {
    unsafe {
        let a = app();
        let ptr = Box::into_raw(w);
        a.wins.push(ptr);
        let w = &mut *ptr;
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("WispWindow"),
            w!("Wisp"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            820,
            None,
            None,
            Some(a.hinst),
            Some(ptr as *const c_void),
        );
        let hwnd = w.hwnd;
        w.gfx = Gfx::new(w.scale).ok();
        w.edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            10,
            10,
            Some(hwnd),
            None,
            Some(a.hinst),
            None,
        )
        .unwrap_or_default();
        w.set_cue("Search or enter address");
        w.make_font();
        w.apply_theme();
        if std::env::var_os("WISP_NO_HALO").is_none() {
            w.halo = soft::new_halo(a.hinst);
        }
        if std::env::var_os("WISP_NO_CAPS").is_none() {
            for cap in &mut w.caps {
                *cap = soft::new_cap(hwnd, a.hinst);
            }
        }

        let mut show = SW_SHOWNORMAL;
        if let Some((rc, max)) = place {
            let wp = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE.0 as u32,
                rcNormalPosition: rc,
                ..Default::default()
            };
            let _ = SetWindowPlacement(hwnd, &wp);
            if max {
                show = SW_SHOWMAXIMIZED;
            }
        } else if let Some(r) = at {
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            let s = w.scale;
            let _ = SetWindowPos(hwnd, None, 0, 0, (1280.0 * s) as i32, (820.0 * s) as i32, SWP_NOMOVE | SWP_NOZORDER);
        }
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
        (w, show)
    }
}

impl Win {
    fn new(color: usize) -> Box<Self> {
        Box::new(Self {
            hwnd: HWND::default(),
            edit: HWND::default(),
            edit_font: HFONT::default(),
            edit_brush: HBRUSH::default(),
            scale: 1.0,
            gfx: None,
            tabs: Vec::new(),
            spaces: vec![Space { color, active: None }],
            groups: Vec::new(),
            cur: 0,
            split: None,
            closed: Vec::new(),
            folded: false,
            side_w: SIDE_OPEN,
            scroll: 0.0,
            scroll_to: 0.0,
            max_scroll: 0.0,
            hover: Hit::None,
            pressed: Hit::None,
            hits: Vec::new(),
            tracking: false,
            edit_focused: false,
            prompt: Prompt::None,
            drag: None,
            torn: false,
            fullscreen: None,
            anim: false,
            row_anim: Vec::new(),
            slots: Vec::new(),
            seeded: false,
            last_tick: Instant::now(),
            star: (String::new(), false),
            typed_len: 0,
            completing: false,
            pending_hide: Vec::new(),
            fades: Vec::new(),
            sel: None,
            sel_to: None,
            tint: rgb3(ACCENTS[color % MAX_SPACES]),
            split_t: 0.0,
            closing: None,
            icon_bmps: Vec::new(),
            halo: HWND::default(),
            halo_key: (0, 0, 0),
            caps: [HWND::default(); 8],
            cap_keys: [(0, 0, 0, 0); 8],
            tint_moving: false,
        })
    }

    /// Make sure there is something to look at, then put the window on screen.
    fn show(&mut self, cmd: SHOW_WINDOW_CMD) {
        if self.space_tabs().is_empty() {
            let id = self.push_tab(self.cur, String::new());
            self.spaces[self.cur].active = Some(id);
        }
        if self.active().is_none() {
            self.spaces[self.cur].active = self.space_tabs().first().copied();
        }
        if let Some(id) = self.active() {
            self.ensure_webview(id);
        }
        self.layout();
        self.sync_edit();
        self.sync_title();
        unsafe {
            let _ = ShowWindow(self.hwnd, cmd);
            let _ = UpdateWindow(self.hwnd);
            SetTimer(Some(self.hwnd), TIMER_HOUSE, 20_000, None);
        }
        self.focus_page();
    }

    pub fn tab(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn tabr(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn active(&self) -> Option<u32> {
        self.spaces[self.cur].active
    }

    fn space_tabs(&self) -> Vec<u32> {
        self.tabs.iter().filter(|t| t.space == self.cur).map(|t| t.id).collect()
    }

    /// The space colour as currently shown, mid-fade if the space just changed.
    pub fn accent(&self) -> u32 {
        pack(self.tint)
    }

    fn accent_to(&self) -> u32 {
        ACCENTS[self.spaces[self.cur].color % MAX_SPACES]
    }

    /// The shell's colours with a little of the space colour washed in, so
    /// each space feels like its own room.
    fn chrome(&self) -> Pal {
        let mut p = app().pal;
        let k = if p.bg == DARK.bg { 0.07 } else { 0.11 };
        let t = self.accent();
        p.bg = mix(p.bg, t, k);
        p.hover = mix(p.hover, t, k);
        p.active = mix(p.active, t, k * 1.3);
        p
    }

    /// A site's icon as a bitmap on this window's drawing surface.
    fn icon(&mut self, g: &Gfx, url: &str) -> Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap> {
        let key = site_key(url);
        if let Some(b) = self.icon_bmps.iter().find(|b| b.0 == key) {
            return Some(b.1.clone());
        }
        let bmp = g.bitmap(app().icon_pixels(&key)?, ICON)?;
        self.icon_bmps.push((key, bmp.clone()));
        Some(bmp)
    }

    /// How lit a control's hover highlight is, 0 to 1.
    fn glow(&self, h: Hit) -> f32 {
        self.fades.iter().find(|f| f.0 == h).map(|f| f.1).unwrap_or(0.0)
    }

    fn client(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        (r.right, r.bottom)
    }

    pub fn repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn start_anim(&mut self) {
        if !self.anim {
            self.anim = true;
            self.last_tick = Instant::now();
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_ANIM, 15, None);
            }
        }
    }

    /// Folded by choice, or because the window is too narrow for a sidebar.
    fn is_folded(&self) -> bool {
        self.folded || (self.client().0 as f32 / self.scale) < NARROW
    }

    // ---- tabs ---------------------------------------------------------------

    pub fn push_tab(&mut self, space: usize, url: String) -> u32 {
        let id = app().id();
        self.tabs.push(Tab {
            id,
            space,
            group: 0,
            profile: 0,
            url,
            title: String::new(),
            pane: HWND::default(),
            pane_shape: (0, 0, 0),
            ctrl: None,
            wv: None,
            creating: false,
            shown: false,
            loading: false,
            back: false,
            fwd: false,
            asleep: false,
            used: now(),
            blocked: 0,
            nav: Vec::new(),
            adopt: None,
        });
        id
    }

    pub fn new_tab(&mut self, url: &str) -> u32 {
        let id = self.push_tab(self.cur, url.to_string());
        app().dirty = true;
        self.activate(id);
        // Keep the new row in view.
        self.scroll_to = f32::MAX;
        self.start_anim();
        id
    }

    pub fn activate(&mut self, id: u32) {
        let Some(space) = self.tabr(id).map(|t| t.space) else { return };
        if space != self.cur {
            self.cur = space;
            self.split = None;
            self.scroll = 0.0;
            self.scroll_to = 0.0;
        }
        let prev = self.active();
        if let Some((l, r)) = self.split
            && id != l
            && id != r
        {
            // Put the tab into whichever pane had focus.
            self.split = Some(if prev == Some(r) { (l, id) } else { (id, r) });
        }
        self.spaces[self.cur].active = Some(id);
        if let Some(t) = self.tab(id) {
            t.used = now();
        }
        app().dirty = true;
        self.ensure_webview(id);
        self.layout();
        self.sync_edit();
        self.sync_title();
        self.focus_page();
        self.repaint();
    }

    /// Take a tab out of this window without closing its page.
    fn detach(&mut self, id: u32) -> Option<Tab> {
        let i = self.tabs.iter().position(|t| t.id == id)?;
        let t = self.tabs.remove(i);
        if let Some((l, r)) = self.split
            && (l == id || r == id)
        {
            self.split = None;
            if self.spaces[t.space].active == Some(id) {
                self.spaces[t.space].active = Some(if l == id { r } else { l });
            }
        }
        if self.spaces[t.space].active == Some(id) {
            // Prefer the tab that slid into this slot, else the one before it.
            let same: Vec<(usize, u32)> =
                self.tabs.iter().enumerate().filter(|(_, x)| x.space == t.space).map(|(n, x)| (n, x.id)).collect();
            self.spaces[t.space].active = same.iter().find(|(n, _)| *n >= i).or(same.last()).map(|(_, id)| *id);
        }
        app().dirty = true;
        Some(t)
    }

    /// After a tab left: show its neighbour, or an empty tab if none is left.
    fn settle(&mut self) {
        match self.active() {
            Some(n) => self.activate(n),
            None => {
                self.new_tab("");
            }
        }
    }

    pub fn close_tab(&mut self, id: u32) {
        let Some(t) = self.detach(id) else { return };
        unsafe {
            if let Some(c) = &t.ctrl {
                let _ = c.Close();
            }
            if let Some((_, deferral)) = &t.adopt {
                let _ = deferral.Complete();
            }
            if !t.pane.is_invalid() {
                let _ = DestroyWindow(t.pane);
            }
        }
        let was_empty = t.url.is_empty();
        if !was_empty {
            self.closed.push((t.space, t.url.clone(), t.title.clone()));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if t.space == self.cur {
            if self.active().is_none() && was_empty && self.tabs.is_empty() {
                // Closing the last, empty tab closes the window.
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                return;
            }
            self.settle();
        }
        self.layout();
        self.repaint();
    }

    fn reopen(&mut self) {
        if let Some((space, url, title)) = self.closed.pop() {
            let id = self.push_tab(space.min(self.spaces.len() - 1), url);
            if let Some(t) = self.tab(id) {
                t.title = title;
            }
            self.activate(id);
        }
    }

    fn cycle(&mut self, step: isize) {
        let ids = self.space_tabs();
        if ids.len() < 2 {
            return;
        }
        let i = self.active().and_then(|a| ids.iter().position(|x| *x == a)).unwrap_or(0) as isize;
        let n = ids.len() as isize;
        self.activate(ids[((i + step) % n + n) as usize % ids.len()]);
    }

    fn toggle_split(&mut self) {
        if let Some((l, r)) = self.split.take() {
            // Slide shut, unless the pane being kept is the right-hand one,
            // which would have to cross the window.
            if self.active() == Some(l) {
                self.closing = Some((l, r));
            } else {
                self.split_t = 0.0;
            }
            self.layout();
            self.start_anim();
            return;
        }
        let Some(left) = self.active() else { return };
        // Pair with the most recently used other tab, or a fresh one.
        let other =
            self.tabs.iter().filter(|t| t.space == self.cur && t.id != left).max_by_key(|t| t.used).map(|t| t.id);
        let right = other.unwrap_or_else(|| self.push_tab(self.cur, String::new()));
        self.split = Some((left, right));
        self.closing = None;
        self.ensure_webview(right);
        self.layout();
        self.start_anim();
    }

    fn switch_space(&mut self, i: usize) {
        if i >= self.spaces.len() || i == self.cur {
            return;
        }
        self.cur = i;
        self.split = None;
        self.scroll = 0.0;
        self.scroll_to = 0.0;
        self.spaces[i].active =
            self.spaces[i].active.filter(|id| self.tabr(*id).is_some()).or(self.space_tabs().first().copied());
        self.settle();
    }

    fn add_space(&mut self) {
        if self.spaces.len() >= MAX_SPACES {
            return;
        }
        let color = (0..MAX_SPACES).find(|c| self.spaces.iter().all(|s| s.color != *c)).unwrap_or(0);
        self.spaces.push(Space { color, active: None });
        self.switch_space(self.spaces.len() - 1);
    }

    // ---- groups -------------------------------------------------------------

    /// Move a tab so it sits directly after the last tab of a group; members
    /// of a group are always neighbours in the list.
    fn place_in_group(&mut self, id: u32, gid: u32) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let mut t = self.tabs.remove(i);
        t.group = gid;
        let at = self.tabs.iter().rposition(|x| x.group == gid && x.space == t.space).map(|n| n + 1).unwrap_or(i);
        self.tabs.insert(at.min(self.tabs.len()), t);
        app().dirty = true;
        self.repaint();
    }

    fn new_group(&mut self, id: u32) {
        let Some(space) = self.tabr(id).map(|t| t.space) else { return };
        let gid = app().id();
        let n = self.groups.iter().filter(|g| g.space == space).count();
        let color = (self.spaces[space].color + 1 + n) % MAX_SPACES;
        self.groups.push(Group { id: gid, space, name: format!("Group {}", n + 1), color, collapsed: false });
        if let Some(t) = self.tab(id) {
            t.group = gid;
        }
        app().dirty = true;
        // Straight into naming it.
        self.set_prompt(Prompt::RenameGroup(gid));
        self.repaint();
    }

    fn group_tabs(&self, gid: u32) -> Vec<u32> {
        self.tabs.iter().filter(|t| t.group == gid).map(|t| t.id).collect()
    }

    // ---- accounts -----------------------------------------------------------

    fn add_account(&mut self, text: &str) {
        let mut parts = text.split_whitespace();
        let Some(email) = parts.next().filter(|e| e.contains('@') && !e.ends_with('@')) else { return };
        let a = app();
        // "you@work.com mail.google.com" names the inbox for a custom domain.
        let url = parts.next().map(|u| a.resolve(u)).unwrap_or_else(|| provider(email).0);
        // Ids only ever grow, so a removed account's profile is never reused.
        let id = a.id().max(a.accounts.iter().map(|x| x.id + 1).max().unwrap_or(1));
        a.next_id = a.next_id.max(id + 1);
        a.accounts.push(Account { id, email: email.to_string(), url, added: store::unix_ms() });
        a.save_accounts();
        if let Some(st) = a.store.as_ref() {
            st.clear_tomb("A", email);
        }
        a.sync_now();
        self.open_account(id);
        for w in wins() {
            w.repaint();
        }
    }

    /// Jump to the account's tab, or open its inbox in its own profile.
    fn open_account(&mut self, aid: u32) {
        if let Some(id) = self.tabs.iter().filter(|t| t.profile == aid).max_by_key(|t| t.used).map(|t| t.id) {
            self.activate(id);
            return;
        }
        let Some(url) = app().accounts.iter().find(|a| a.id == aid).map(|a| a.url.clone()) else { return };
        let id = self.push_tab(self.cur, url);
        if let Some(t) = self.tab(id) {
            t.profile = aid;
        }
        self.activate(id);
    }

    fn remove_account(aid: u32) {
        for w in wins() {
            for id in w.tabs.iter().filter(|t| t.profile == aid).map(|t| t.id).collect::<Vec<_>>() {
                w.close_tab(id);
            }
            w.repaint();
        }
        let a = app();
        if let (Some(acct), Some(st)) = (a.accounts.iter().find(|x| x.id == aid), a.store.as_ref()) {
            st.set_tomb("A", &acct.email, store::unix_ms());
        }
        a.accounts.retain(|x| x.id != aid);
        a.save_accounts();
        a.sync_now();
    }

    // ---- address bar --------------------------------------------------------

    fn set_cue(&self, text: &str) {
        let text = HSTRING::from(text);
        unsafe {
            SendMessageW(self.edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(text.as_ptr() as isize)));
        }
    }

    /// Borrow the address bar to ask for a line of text.
    fn set_prompt(&mut self, p: Prompt) {
        self.prompt = p;
        match p {
            Prompt::None => {
                self.set_cue("Search or enter address");
                self.sync_edit();
            }
            Prompt::AddAccount => self.set_cue("Email address to add, then Enter  (you@gmail.com)"),
            Prompt::RenameGroup(_) => self.set_cue("Name this group, then Enter"),
        }
        if p != Prompt::None {
            unsafe {
                let _ = SetWindowTextW(self.edit, PCWSTR::null());
                let _ = SetFocus(Some(self.edit));
            }
        }
        self.repaint();
    }

    fn edit_text(&self) -> String {
        unsafe {
            let n = GetWindowTextLengthW(self.edit) as usize;
            let mut buf = vec![0u16; n + 1];
            let got = GetWindowTextW(self.edit, &mut buf) as usize;
            String::from_utf16_lossy(&buf[..got.min(n)])
        }
    }

    pub fn sync_edit(&mut self) {
        if self.edit_focused || self.prompt != Prompt::None {
            return;
        }
        let url = self.active().and_then(|id| self.tabr(id)).map(|t| t.url.clone()).unwrap_or_default();
        if self.edit_text() != url {
            unsafe {
                let _ = SetWindowTextW(self.edit, &HSTRING::from(url));
            }
        }
    }

    pub fn sync_title(&self) {
        let title = self.active().and_then(|id| self.tabr(id)).map(|t| t.title.as_str()).unwrap_or("");
        let title = if title.is_empty() { "Wisp".to_string() } else { format!("{title} - Wisp") };
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(title));
        }
    }

    fn focus_bar(&mut self) {
        unsafe {
            let _ = SetFocus(Some(self.edit));
            SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    /// Give keyboard focus to the active page, or to the address bar when the
    /// tab is empty.
    pub fn focus_page(&mut self) {
        if self.prompt != Prompt::None {
            return;
        }
        let Some(t) = self.active().and_then(|id| self.tabr(id)) else { return };
        if t.url.is_empty() && t.adopt.is_none() {
            self.focus_bar();
            return;
        }
        match t.ctrl.clone() {
            Some(c) => unsafe {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            },
            None => unsafe {
                let _ = SetFocus(Some(self.hwnd));
            },
        }
    }

    fn go(&mut self) {
        let text = self.edit_text();
        match self.prompt {
            Prompt::AddAccount => {
                self.edit_focused = false;
                self.set_prompt(Prompt::None);
                self.add_account(&text);
                self.focus_page();
                return;
            }
            Prompt::RenameGroup(gid) => {
                let name = text.trim();
                if !name.is_empty()
                    && let Some(g) = self.groups.iter_mut().find(|g| g.id == gid)
                {
                    g.name = name.chars().take(40).collect();
                    app().dirty = true;
                }
                self.edit_focused = false;
                self.set_prompt(Prompt::None);
                self.focus_page();
                return;
            }
            Prompt::None => {}
        }
        let url = app().resolve(&text);
        if url.is_empty() {
            return;
        }
        let id = match self.active() {
            Some(id) => id,
            None => self.push_tab(self.cur, String::new()),
        };
        self.spaces[self.cur].active = Some(id);
        self.edit_focused = false;
        self.navigate(id, url);
        self.focus_page();
    }

    // ---- geometry -----------------------------------------------------------

    fn top_geom(&self, w: f32) -> TopGeom {
        let y = (TOP - BTN) / 2.0;
        let nav = self.side_w.max(SIDE_FOLD) + 4.0;
        // Three round window buttons, inset from the corner.
        let step = BTN + 4.0;
        let cap = w - y - 3.0 * step + 4.0;
        let roomy = w >= TINY;
        let menu = Rc::new(cap - 10.0 - BTN, y, BTN, BTN);
        let shield = roomy.then(|| Rc::new(menu.x - 4.0 - 58.0, y, 58.0, BTN));
        let split = shield.map(|s| Rc::new(s.x - 4.0 - BTN, y, BTN, BTN));
        let downloads = split.map(|s| Rc::new(s.x - 4.0 - BTN, y, BTN, BTN));
        let lo = nav + 3.0 * step + 4.0;
        let hi = downloads.map(|s| s.x).unwrap_or(menu.x) - 8.0;
        let pw = (hi - lo).clamp(40.0, 720.0);
        let px = lo + ((hi - lo) - pw).max(0.0) / 2.0;
        let pill = Rc::new(px, y - 1.0, pw, BTN + 2.0);
        // The star is a circle centred on the pill's right end cap.
        let star = Rc::new(pill.x + pill.w - pill.h / 2.0 - 12.0, pill.y + pill.h / 2.0 - 12.0, 24.0, 24.0);
        TopGeom {
            fold: Rc::new((SIDE_FOLD - BTN) / 2.0, y, BTN, BTN),
            back: Rc::new(nav, y, BTN, BTN),
            fwd: Rc::new(nav + step, y, BTN, BTN),
            reload: Rc::new(nav + 2.0 * step, y, BTN, BTN),
            pill,
            star,
            downloads,
            split,
            shield,
            menu,
            min: Rc::new(cap, y, BTN, BTN),
            max: Rc::new(cap + step, y, BTN, BTN),
            close: Rc::new(cap + 2.0 * step, y, BTN, BTN),
        }
    }

    /// Visible page rectangles in device pixels.
    pub fn panes(&self) -> Vec<(u32, RECT)> {
        let (cw, ch) = self.client();
        let Some(active) = self.active() else { return Vec::new() };
        if self.fullscreen.is_some() {
            return vec![(active, RECT { left: 0, top: 0, right: cw, bottom: ch })];
        }
        let s = self.scale;
        let px = |v: f32| (v * s).round() as i32;
        let (l, t, r, b) = (px(self.side_w), px(TOP), cw - px(GAP), ch - px(GAP));
        if r - l < 8 || b - t < 8 {
            return Vec::new();
        }
        match self.split.or(self.closing) {
            Some((a, c)) => {
                // The right pane keeps its final width and slides in from the
                // edge, so its page is laid out once; the left one gives way.
                let k = self.split_t.clamp(0.0, 1.0);
                let mid = (l + r) / 2;
                let i = (px(2.0) as f32 * k).round() as i32;
                let half = px(GAP) / 2;
                let rest = mid + half + px(2.0);
                let width = r - px(2.0) - rest;
                let x = r + px(GAP) + ((rest - r - px(GAP)) as f32 * k).round() as i32;
                vec![
                    (a, RECT { left: l + i, top: t + i, right: (x - px(GAP) - i).max(l + 8), bottom: b - i }),
                    (c, RECT { left: x, top: t + i, right: x + width, bottom: b - i }),
                ]
            }
            None => vec![(active, RECT { left: l, top: t, right: r, bottom: b })],
        }
    }

    pub fn layout(&mut self) {
        if self.hwnd.is_invalid() {
            return;
        }
        let (cw, _) = self.client();
        let s = self.scale;
        let pill = self.top_geom(cw as f32 / s).pill;
        let eh = (20.0 * s).round() as i32;
        let full = self.fullscreen.is_some();
        unsafe {
            let _ = SetWindowPos(
                self.edit,
                None,
                ((pill.x + pill.h / 2.0) * s) as i32,
                ((pill.y + pill.h / 2.0) * s) as i32 - eh / 2,
                ((pill.w - pill.h - 20.0) * s).max(1.0) as i32,
                eh,
                SWP_NOZORDER | SWP_NOACTIVATE | if full { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW },
            );
        }
        let panes = self.panes();
        let radius = if full { 0 } else { (PANE_R * s).round() as i32 };
        let t0 = now();
        // An empty tab gets a pane too: a plain card with nothing loaded in
        // it, so the corner caps always have a page underneath them.
        let (hwnd, hinst) = (self.hwnd, app().hinst);
        for t in &mut self.tabs {
            if t.pane.is_invalid() && panes.iter().any(|p| p.0 == t.id) {
                t.pane = unsafe {
                    CreateWindowExW(WINDOW_EX_STYLE(0), w!("WispPane"), PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN, 0, 0, 8, 8, Some(hwnd), None, Some(hinst), None)
                        .unwrap_or_default()
                };
            }
        }
        let mut ops = Vec::new();
        for t in &mut self.tabs {
            if t.pane.is_invalid() {
                continue;
            }
            let r = panes.iter().find(|p| p.0 == t.id).map(|p| p.1);
            let changed = r.is_some() != t.shown;
            t.shown = r.is_some();
            if t.shown {
                t.used = t0;
                t.asleep = false;
            }
            let mut reshape = false;
            if let Some(r) = r {
                let shape = (r.right - r.left, r.bottom - r.top, radius);
                reshape = shape != t.pane_shape;
                t.pane_shape = shape;
            }
            ops.push((t.id, t.pane, t.ctrl.clone(), t.wv.clone(), r, changed, reshape));
        }
        // A plain tab switch covers the old page with the new one, so the old
        // one can linger underneath until the new one has painted.
        let soft = self.split.is_none() && !full && panes.len() == 1;
        // Window and COM calls can re-enter the app, so they run after the
        // borrow of the tab list ends.
        for (id, pane, ctrl, wv, r, changed, reshape) in ops {
            unsafe {
                match r {
                    Some(r) => {
                        let (w, h) = (r.right - r.left, r.bottom - r.top);
                        let _ = SetWindowPos(pane, Some(HWND_TOP), r.left, r.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        if reshape {
                            if let Some(c) = &ctrl {
                                let _ = c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                            }
                        }
                    }
                    None if changed && soft => {
                        self.pending_hide.push(id);
                        SetTimer(Some(self.hwnd), TIMER_HIDE, 160, None);
                        continue;
                    }
                    None if changed => {
                        let _ = ShowWindow(pane, SW_HIDE);
                    }
                    None => {}
                }
                if changed && let Some(c) = &ctrl {
                    let _ = c.SetIsVisible(r.is_some());
                    web::set_memory_low(wv.as_ref(), r.is_none());
                }
            }
        }
        let _ = radius;
        self.caps_sync();
    }

    /// Really hide the pages that were left up during a tab switch.
    fn flush_hidden(&mut self) {
        let ids = std::mem::take(&mut self.pending_hide);
        let ops: Vec<_> = self
            .tabs
            .iter()
            .filter(|t| ids.contains(&t.id) && !t.shown && !t.pane.is_invalid())
            .map(|t| (t.pane, t.ctrl.clone(), t.wv.clone()))
            .collect();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_HIDE);
            for (pane, ctrl, wv) in ops {
                let _ = ShowWindow(pane, SW_HIDE);
                if let Some(c) = &ctrl {
                    let _ = c.SetIsVisible(false);
                }
                web::set_memory_low(wv.as_ref(), true);
            }
        }
    }

    // ---- painting -----------------------------------------------------------

    fn btn(&mut self, g: &Gfx, h: Hit, r: Rc) {
        self.hits.push((r, h));
        let lit = self.glow(h);
        if lit > 0.01 {
            g.fill(r, r.h / 2.0, self.chrome().hover, lit);
        }
    }

    fn paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let (cw, ch) = self.client();
            let s = self.scale;
            let bg = self.chrome().bg;
            self.hits.clear();
            if self.fullscreen.is_some() {
                let b = CreateSolidBrush(COLORREF(0));
                FillRect(hdc, &RECT { left: 0, top: 0, right: cw, bottom: ch }, b);
                let _ = DeleteObject(b.into());
            } else if let Some(g) = self.gfx.take() {
                let top = (TOP * s).round() as i32;
                let side = (self.side_w * s).round() as i32;
                self.draw_content(hdc, side, top, cw, ch);
                if g.begin(hdc, &RECT { left: 0, top: 0, right: cw, bottom: top }, bg) {
                    self.draw_top(&g, cw as f32 / s);
                    g.end();
                }
                if g.begin(hdc, &RECT { left: 0, top, right: side, bottom: ch }, bg) {
                    self.draw_side(&g, ch as f32 / s);
                    g.end();
                }
                self.gfx = Some(g);
            }
            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    /// Everything under and around the pages. Plain GDI, so there is no
    /// window-sized back buffer.
    unsafe fn draw_content(&mut self, hdc: HDC, left: i32, top: i32, cw: i32, ch: i32) {
        unsafe {
            let p = self.chrome();
            let bg = CreateSolidBrush(cref(p.bg));
            FillRect(hdc, &RECT { left, top, right: cw, bottom: ch }, bg);
            let _ = DeleteObject(bg.into());
            let card = CreateSolidBrush(cref(p.card));
            let ring = CreateSolidBrush(cref(self.accent()));
            let old_font = SelectObject(hdc, self.edit_font.into());
            let old_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, cref(p.dim));
            for (id, rc) in self.panes() {
                if self.split.is_some() && self.active() == Some(id) {
                    // A ring around the focused half, concentric with the pane.
                    // Cut from the same kind of region as the pane itself, so
                    // the two corner arcs share one centre to the pixel.
                    let i = (2.0 * self.scale).round() as i32;
                    FillRect(hdc, &RECT { left: rc.left - i, top: rc.top - i, right: rc.right + i, bottom: rc.bottom + i }, ring);
                }
                let Some(t) = self.tabr(id) else { continue };
                if !t.pane.is_invalid() {
                    continue;
                }
                FillRect(hdc, &rc, card);
                let mut text: Vec<u16> = "New tab  \u{00B7}  type a search or an address".encode_utf16().collect();
                let mut r = rc;
                DrawTextW(hdc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }
            SelectObject(hdc, old_pen);
            SelectObject(hdc, old_font);
            let _ = DeleteObject(card.into());
            let _ = DeleteObject(ring.into());
        }
    }

    fn draw_top(&mut self, g: &Gfx, w: f32) {
        let a = app();
        let p = self.chrome();
        let geo = self.top_geom(w);
        let accent = self.accent();
        let (back, fwd, loading, blocked) = self
            .active()
            .and_then(|id| self.tabr(id))
            .map(|t| (t.back, t.fwd, t.loading, t.blocked))
            .unwrap_or((false, false, false, 0));

        // Sidebar toggle: a tiny window with its left column marked.
        self.btn(g, Hit::Fold, geo.fold);
        let (ix, iy) = (geo.fold.x + geo.fold.w / 2.0 - 8.0, geo.fold.y + geo.fold.h / 2.0 - 6.0);
        g.ring(Rc::new(ix, iy, 16.0, 12.0), 3.5, 1.2, p.text, 0.8);
        g.line(ix + 5.5, iy + 0.5, ix + 5.5, iy + 11.5, 1.2, p.text, 0.8);

        self.btn(g, Hit::Back, geo.back);
        g.text("\u{E72B}", geo.back, &g.icon, p.text, if back { 0.9 } else { 0.3 });
        self.btn(g, Hit::Fwd, geo.fwd);
        g.text("\u{E72A}", geo.fwd, &g.icon, p.text, if fwd { 0.9 } else { 0.3 });
        self.btn(g, Hit::Reload, geo.reload);
        g.text(if loading { "\u{E711}" } else { "\u{E72C}" }, geo.reload, &g.icon, p.text, 0.9);

        // Address pill. The text itself is a real edit control on top.
        self.hits.push((geo.pill, Hit::Pill));
        g.fill(geo.pill, geo.pill.h / 2.0, p.pill, 1.0);
        if self.edit_focused {
            g.ring(geo.pill.inset(0.75), geo.pill.h / 2.0, 1.5, accent, 1.0);
        }

        // Bookmark star, inside the pill.
        let url = self.active().and_then(|id| self.tabr(id)).map(|t| t.url.clone()).unwrap_or_default();
        if url.starts_with("http") {
            if self.star.0 != url {
                let on = a.store.as_ref().is_some_and(|st| st.is_bookmarked(&url));
                self.star = (url, on);
            }
            self.hits.insert(self.hits.len() - 1, (geo.star, Hit::Star));
            if self.hover == Hit::Star {
                g.fill(geo.star, 12.0, p.active, 1.0);
            }
            let on = self.star.1;
            g.text(if on { "\u{E735}" } else { "\u{E734}" }, geo.star, &g.icon_s, if on { accent } else { p.text }, if on { 1.0 } else { 0.6 });
        }

        // Everything else lives behind one button.
        self.btn(g, Hit::Menu, geo.menu);
        g.text("\u{E712}", geo.menu, &g.icon, p.text, 0.9);

        // Downloads: the arrow, with a bar under it while something is coming
        // down, and a moment in the space colour when it lands.
        if let Some(r) = geo.downloads {
            self.btn(g, Hit::Downloads, r);
            let progress = a.download_progress();
            let fresh = a.download_done != 0 && now().saturating_sub(a.download_done) < 4000;
            let lit = progress.is_some() || fresh;
            g.text("\u{E896}", Rc::new(r.x, r.y - if progress.is_some() { 2.0 } else { 0.0 }, r.w, r.h), &g.icon, if lit { accent } else { p.text }, 0.9);
            if let Some(done) = progress {
                let track = Rc::new(r.x + 7.0, r.y + r.h - 7.5, r.w - 14.0, 3.0);
                g.fill(track, 1.5, p.dim, 0.35);
                let part = if done < 0.0 { 1.0 } else { done.max(0.06) };
                let glow = if done < 0.0 { 0.45 + 0.4 * ((now() % 1000) as f32 / 1000.0 * std::f32::consts::TAU).sin().abs() } else { 1.0 };
                g.fill(Rc::new(track.x, track.y, track.w * part, track.h), 1.5, accent, glow);
            }
            if lit {
                self.start_anim();
            }
        }

        // Split view: two panes.
        if let Some(r) = geo.split {
            self.btn(g, Hit::Split, r);
            let (sx, sy) = (r.x + r.w / 2.0 - 8.0, r.y + r.h / 2.0 - 6.0);
            let (c, al) = if self.split.is_some() { (accent, 1.0) } else { (p.text, 0.8) };
            g.ring(Rc::new(sx, sy, 16.0, 12.0), 3.5, 1.2, c, al);
            g.line(sx + 8.0, sy + 0.5, sx + 8.0, sy + 11.5, 1.2, c, al);
        }

        // Shield pill; the icon sits on the centre of the left end cap.
        if let Some(r) = geo.shield {
            self.hits.push((r, Hit::Shield));
            g.fill(r, r.h / 2.0, p.pill, 1.0);
            g.fill(r, r.h / 2.0, p.hover, self.glow(Hit::Shield));
            let (c, al) = if a.adblock { (accent, 1.0) } else { (p.dim, 0.7) };
            g.text("\u{EA18}", Rc::new(r.x, r.y, r.h, r.h), &g.icon, c, al);
            let count = if !a.adblock { "off".to_string() } else if blocked > 999 { "999+".into() } else { blocked.to_string() };
            g.text(&count, Rc::new(r.x + r.h - 6.0, r.y, r.w - r.h, r.h), &g.small, p.dim, 1.0);
        }

        // Round window buttons.
        let zoomed = unsafe { IsZoomed(self.hwnd).as_bool() };
        for (h, r, glyph) in [
            (Hit::Min, geo.min, "\u{E921}"),
            (Hit::Max, geo.max, if zoomed { "\u{E923}" } else { "\u{E922}" }),
            (Hit::Close, geo.close, "\u{E8BB}"),
        ] {
            self.hits.push((r, h));
            let lit = self.glow(h);
            if lit > 0.01 {
                g.fill(r, r.h / 2.0, if h == Hit::Close { 0xC42B1C } else { p.hover }, lit);
            }
            g.text(glyph, r, &g.icon_s, if lit > 0.5 && h == Hit::Close { 0xFFFFFF } else { p.text }, 0.9);
        }
    }

    fn draw_side(&mut self, g: &Gfx, h: f32) {
        let a = app();
        let p = self.chrome();
        let sw = self.side_w;
        let open = sw > 150.0;
        let accent = self.accent();
        let list = Rc::new(0.0, TOP, sw, (h - TOP - BOTTOM).max(0.0));
        let live: Vec<u32> = self.tabs.iter().map(|t| t.group).collect();
        self.groups.retain(|gr| live.contains(&gr.id));

        // Spaces: one coloured dot each.
        let cy = h - BOTTOM / 2.0;
        if open {
            let x0 = OUTER_R;
            for i in 0..self.spaces.len() {
                let cx = x0 + i as f32 * 22.0;
                let c = ACCENTS[self.spaces[i].color % MAX_SPACES];
                self.hits.push((Rc::new(cx - 10.0, cy - 10.0, 20.0, 20.0), Hit::Space(i)));
                if i == self.cur {
                    g.dot(cx, cy, 5.0, c, 1.0);
                    g.circle(cx, cy, 8.5, 1.2, c, 0.6);
                } else {
                    g.dot(cx, cy, if self.hover == Hit::Space(i) { 5.0 } else { 4.0 }, c, 0.75);
                }
            }
            if self.spaces.len() < MAX_SPACES {
                let cx = x0 + self.spaces.len() as f32 * 22.0;
                let r = Rc::new(cx - 10.0, cy - 10.0, 20.0, 20.0);
                self.btn(g, Hit::AddSpace, r);
                g.text("\u{E710}", r, &g.icon_s, p.dim, 1.0);
            }
        } else {
            g.dot(sw / 2.0, cy, 5.0, accent, 1.0);
        }

        let active = self.active();
        let split = self.split;
        let rows: Vec<Row> = self
            .tabs
            .iter()
            .filter(|t| t.space == self.cur)
            .map(|t| Row {
                id: t.id,
                group: t.group,
                title: if !t.title.is_empty() {
                    t.title.clone()
                } else if !t.url.is_empty() {
                    t.url.clone()
                } else {
                    "New tab".into()
                },
                url: t.url.clone(),
                loading: t.loading,
                live: !t.pane.is_invalid() || t.url.is_empty(),
            })
            .collect();

        // Flatten tabs, group headers and accounts into one scrolling list.
        let mut items: Vec<(Item, f32)> = Vec::new();
        let mut last_group = 0;
        for (i, row) in rows.iter().enumerate() {
            let gi = self.groups.iter().position(|gr| gr.id == row.group);
            if row.group != last_group
                && let Some(gi) = gi
            {
                items.push((Item::Hdr(gi), ROW));
            }
            last_group = row.group;
            if gi.is_some_and(|gi| self.groups[gi].collapsed) {
                continue;
            }
            items.push((Item::Tab(i), ROW));
        }
        items.push((Item::New, ROW));
        items.push((Item::Label, 34.0));
        for i in 0..a.accounts.len() {
            items.push((Item::Acct(i), ROW));
        }
        items.push((Item::AddAcct, ROW));

        let total: f32 = items.iter().map(|i| i.1).sum::<f32>() + 8.0;
        self.max_scroll = (total - list.h).max(0.0);
        self.scroll_to = self.scroll_to.clamp(0.0, self.max_scroll);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        let pulse = 0.6 + 0.4 * ((now() % 1200) as f32 / 1200.0 * std::f32::consts::TAU).sin();

        // Hit areas are clipped to the list so a scrolled row cannot be
        // clicked through the top bar or the spaces row.
        let clip = |r: Rc| -> Option<Rc> {
            let y0 = r.y.max(list.y);
            let y1 = (r.y + r.h).min(list.y + list.h);
            (y1 > y0).then(|| Rc::new(r.x, y0, r.w, y1 - y0))
        };

        // Give every row an eased position. A row that is new fades in at its
        // slot; one being dragged is pinned to the cursor and drawn last so it
        // floats above the rows that make way for it.
        let base = TOP + 4.0 - self.scroll;
        let dragging = self.drag.as_ref().filter(|d| d.moved).map(|d| (d.id, d.cy));
        for ra in &mut self.row_anim {
            ra.seen = false;
        }
        self.slots.clear();
        let seeded = self.seeded;
        let mut placed: Vec<(Item, f32, f32, f32, bool)> = Vec::new();
        let mut moving = false;
        let mut sel_to = None;
        let mut content_y = 0.0;
        for (item, ih) in &items {
            let key = match *item {
                Item::Tab(i) => Hit::Tab(rows[i].id),
                Item::Hdr(gi) => Hit::Group(self.groups[gi].id),
                Item::New => Hit::NewTab,
                Item::Label => Hit::None,
                Item::Acct(i) => Hit::Account(a.accounts[i].id),
                Item::AddAcct => Hit::AddAccount,
            };
            let to = content_y;
            content_y += ih;
            self.slots.push((key, to));
            let at = match self.row_anim.iter().position(|ra| ra.key == key) {
                Some(n) => n,
                None => {
                    self.row_anim.push(RowAnim { key, y: to, to, alpha: if seeded { 0.0 } else { 1.0 }, seen: true });
                    self.row_anim.len() - 1
                }
            };
            if matches!(key, Hit::Tab(id) if Some(id) == active) {
                sel_to = Some(to);
            }
            let ra = &mut self.row_anim[at];
            ra.to = to;
            ra.seen = true;
            let lifted = matches!(dragging, Some((did, _)) if key == Hit::Tab(did));
            if let Some((_, cy)) = dragging
                && lifted
            {
                ra.y = cy - CAP - base;
                ra.alpha = 1.0;
            }
            if (ra.y - ra.to).abs() > 0.5 || ra.alpha < 0.99 {
                moving = true;
            }
            placed.push((*item, *ih, base + ra.y, ra.alpha, lifted));
        }
        self.row_anim.retain(|ra| ra.seen);
        // The selection is one pill that glides to the active row; it only
        // jumps when there was nothing selected before.
        self.sel_to = sel_to;
        if self.sel.is_none() || sel_to.is_none() || !self.seeded {
            self.sel = sel_to;
        }
        if let (Some(at), Some(to)) = (self.sel, self.sel_to)
            && (at - to).abs() > 0.5
        {
            moving = true;
        }
        self.seeded = true;
        if moving {
            self.start_anim();
        }
        placed.sort_by_key(|pl| pl.4);

        g.clip(list);
        if let Some(at) = self.sel {
            g.fill(Rc::new(PAD, base + at, sw - 2.0 * PAD, ROW_H), CAP, p.active, 1.0);
        }
        for (item, ih, top, fa, lifted) in placed {
            if top + ih < list.y || top > list.y + list.h {
                continue;
            }
            // A row is a pill; in the folded sidebar it becomes a circle.
            let r = Rc::new(PAD, top, sw - 2.0 * PAD, ROW_H);
            let lead = if open { r.x + CAP } else { sw / 2.0 };
            let mid = top + CAP;
            let text_r = Rc::new(r.x + ROW_H + 2.0, top, r.w - ROW_H - 2.0 - CAP, ROW_H);
            match item {
                Item::Tab(i) => {
                    let row = &rows[i];
                    let hot = self.hover == Hit::Tab(row.id) || self.hover == Hit::TabClose(row.id);
                    let is_active = active == Some(row.id);
                    let in_split = matches!(split, Some((l, r2)) if l == row.id || r2 == row.id);
                    if lifted {
                        // The slot it will land in, then the row itself,
                        // lifted off the list with an accent outline.
                        if let Some(slot) = self.slots.iter().find(|sl| sl.0 == Hit::Tab(row.id)) {
                            let hr = Rc::new(r.x, base + slot.1, r.w, ROW_H);
                            g.fill(hr, CAP, accent, 0.12);
                            g.ring(hr.inset(0.6), CAP, 1.2, accent, 0.5);
                        }
                        g.fill(r, CAP, p.active, 1.0);
                        g.ring(r.inset(0.6), CAP, 1.2, accent, 0.9);
                    } else if is_active {
                        // Drawn above, once, as the gliding selection pill.
                    } else if in_split {
                        g.fill(r, CAP, p.active, 0.5 * fa);
                    } else {
                        let lit = self.glow(Hit::Tab(row.id)).max(self.glow(Hit::TabClose(row.id)));
                        if lit > 0.01 {
                            g.fill(r, CAP, p.hover, fa * lit);
                        }
                    }
                    if let Some(gr) = self.groups.iter().find(|gr| gr.id == row.group) {
                        g.fill(Rc::new(2.5, top + 7.0, 3.0, ROW_H - 14.0), 1.5, ACCENTS[gr.color], 0.9);
                    }
                    let alpha = fa * if row.loading { pulse } else if row.live { 1.0 } else { 0.4 };
                    // The site's own icon when it has given one, else its letter.
                    match self.icon(g, &row.url) {
                        Some(bmp) => g.image(&bmp, Rc::new(lead - 9.0, mid - 9.0, 18.0, 18.0), 5.0, alpha),
                        None => {
                            let (color, letter) = avatar(&row.url);
                            g.dot(lead, mid, 10.0, color, alpha);
                            g.text(&letter, Rc::new(lead - 10.0, mid - 10.5, 20.0, 20.0), &g.bold, 0xFFFFFF, alpha.max(0.6 * fa));
                        }
                    }
                    if open {
                        let ta = fa * if is_active { 1.0 } else if row.live { 0.72 } else { 0.5 };
                        let tr = if hot && !lifted { Rc::new(text_r.x, top, text_r.w - 12.0, ROW_H) } else { text_r };
                        g.text(&row.title, tr, &g.ui, p.text, ta);
                        if hot && !lifted {
                            // Close button, centred on the right end cap.
                            let cx = r.x + r.w - CAP;
                            let cr = Rc::new(cx - 11.0, mid - 11.0, 22.0, 22.0);
                            if let Some(c) = clip(cr) {
                                self.hits.push((c, Hit::TabClose(row.id)));
                            }
                            let lit = self.glow(Hit::TabClose(row.id));
                            if lit > 0.01 {
                                g.dot(cx, mid, 11.0, if is_active { p.hover } else { p.active }, lit);
                            }
                            g.text("\u{E711}", cr, &g.icon_s, p.text, 0.8);
                        }
                    }
                    if let Some(c) = clip(r) {
                        self.hits.push((c, Hit::Tab(row.id)));
                    }
                }
                Item::Hdr(gi) => {
                    let gr = &self.groups[gi];
                    let (gid, color, collapsed, name) = (gr.id, ACCENTS[gr.color], gr.collapsed, gr.name.clone());
                    let n = self.tabs.iter().filter(|t| t.group == gid).count();
                    g.fill(r, CAP, color, fa * (0.18 + 0.12 * self.glow(Hit::Group(gid))));
                    g.dot(lead, mid, 5.0, color, fa);
                    if open {
                        let label = if collapsed { format!("{name}  \u{00B7}  {n}") } else { name };
                        g.text(&label, text_r, &g.label, p.text, 0.92);
                        let cx = r.x + r.w - CAP;
                        g.text(
                            if collapsed { "\u{E76C}" } else { "\u{E70D}" },
                            Rc::new(cx - 11.0, mid - 11.0, 22.0, 22.0),
                            &g.icon_s,
                            p.text,
                            0.7,
                        );
                    }
                    if let Some(c) = clip(r) {
                        self.hits.push((c, Hit::Group(gid)));
                    }
                }
                Item::New | Item::AddAcct => {
                    let hit = if matches!(item, Item::New) { Hit::NewTab } else { Hit::AddAccount };
                    g.fill(r, CAP, p.hover, self.glow(hit));
                    g.text("\u{E710}", Rc::new(lead - 10.0, mid - 10.0, 20.0, 20.0), &g.icon_s, p.dim, 1.0);
                    if open {
                        g.text(if hit == Hit::NewTab { "New tab" } else { "Add account" }, text_r, &g.ui, p.dim, 1.0);
                    }
                    if let Some(c) = clip(r) {
                        self.hits.push((c, hit));
                    }
                }
                Item::Label => {
                    if open {
                        g.text("ACCOUNTS", Rc::new(r.x + CAP - 5.0, top + 8.0, r.w - CAP, 22.0), &g.label, p.dim, 0.8);
                    } else {
                        g.fill(Rc::new(sw / 2.0 - 8.0, top + 16.0, 16.0, 2.0), 1.0, p.dim, 0.4);
                    }
                }
                Item::Acct(i) => {
                    let acct = &a.accounts[i];
                    let open_here = self.tabs.iter().any(|t| t.profile == acct.id);
                    g.fill(r, CAP, p.hover, self.glow(Hit::Account(acct.id)));
                    let color = provider(&acct.email).1;
                    let letter = acct.email.chars().next().unwrap_or('?').to_uppercase().to_string();
                    g.dot(lead, mid, 10.0, color, fa);
                    g.text(&letter, Rc::new(lead - 10.0, mid - 10.5, 20.0, 20.0), &g.bold, 0xFFFFFF, fa);
                    if open {
                        g.text(&acct.email, text_r, &g.ui, p.text, fa * if open_here { 0.95 } else { 0.7 });
                    }
                    if let Some(c) = clip(r) {
                        self.hits.push((c, Hit::Account(acct.id)));
                    }
                }
            }
        }
        g.unclip();
    }

    // ---- input --------------------------------------------------------------

    fn hit_at(&self, x: f32, y: f32) -> Hit {
        self.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h).unwrap_or(Hit::None)
    }

    fn click(&mut self, h: Hit) {
        unsafe {
            match h {
                Hit::Fold => self.run(CMD_FOLD, 0),
                Hit::Back => self.run(CMD_BACK, 0),
                Hit::Fwd => self.run(CMD_FWD, 0),
                Hit::Reload => self.run(CMD_RELOAD, 0),
                Hit::Pill => self.focus_bar(),
                Hit::Star => self.run(CMD_BOOKMARK, 0),
                Hit::Menu => self.main_menu(),
                Hit::Downloads => self.run(CMD_DOWNLOADS, 0),
                Hit::Split => self.toggle_split(),
                Hit::Shield => {
                    let a = app();
                    a.adblock = !a.adblock;
                    a.dirty = true;
                    for w in wins() {
                        w.repaint();
                    }
                }
                Hit::Min => {
                    let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
                }
                Hit::Max => {
                    let _ = ShowWindow(self.hwnd, if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                }
                Hit::Close => {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                Hit::TabClose(id) => self.close_tab(id),
                Hit::NewTab => self.run(CMD_NEW_TAB, 0),
                Hit::Group(gid) => {
                    if let Some(gr) = self.groups.iter_mut().find(|gr| gr.id == gid) {
                        gr.collapsed = !gr.collapsed;
                        app().dirty = true;
                    }
                    self.repaint();
                }
                Hit::Account(aid) => self.open_account(aid),
                Hit::AddAccount => self.set_prompt(Prompt::AddAccount),
                Hit::Space(i) => self.switch_space(i),
                Hit::AddSpace => self.add_space(),
                Hit::Tab(_) | Hit::None => {}
            }
        }
    }

    /// The shell's own popup menu at the pointer; returns the chosen id, or 0.
    unsafe fn menu(&self, items: &[(usize, String)]) -> usize {
        menu::popup(self.scale, self.chrome(), self.accent(), items, None)
    }

    fn context(&mut self, h: Hit) {
        let s = |t: &str| t.to_string();
        unsafe {
            match h {
                Hit::Tab(id) | Hit::TabClose(id) => {
                    let Some((group, url, space)) = self.tabr(id).map(|t| (t.group, t.url.clone(), t.space)) else { return };
                    let mut items = vec![(1, s("New group from tab\tCtrl+G"))];
                    let others: Vec<(u32, String)> = self
                        .groups
                        .iter()
                        .filter(|gr| gr.space == space && gr.id != group)
                        .map(|gr| (gr.id, gr.name.clone()))
                        .collect();
                    for (i, (_, name)) in others.iter().enumerate() {
                        items.push((100 + i, format!("Add to \u{201C}{name}\u{201D}")));
                    }
                    if group != 0 {
                        items.push((2, s("Remove from group")));
                    }
                    items.extend([
                        (0, s("")),
                        (3, s("Duplicate")),
                        (4, s("Move to new window\tCtrl+Shift+N")),
                        (0, s("")),
                        (5, s("Close tab\tCtrl+W")),
                    ]);
                    match self.menu(&items) {
                        1 => self.new_group(id),
                        2 => {
                            // Step out below the group so it stays in one piece.
                            self.place_in_group(id, group);
                            if let Some(t) = self.tab(id) {
                                t.group = 0;
                            }
                            self.repaint();
                        }
                        3 => {
                            self.new_tab(&url);
                        }
                        4 => self.tear(id, false),
                        5 => self.close_tab(id),
                        n if n >= 100 => {
                            if let Some((gid, _)) = others.get(n - 100) {
                                self.place_in_group(id, *gid)
                            }
                        }
                        _ => {}
                    }
                }
                Hit::Group(gid) => {
                    let items = [(1, s("Rename group")), (2, s("Change colour")), (0, s("")), (3, s("Ungroup")), (4, s("Close group"))];
                    match self.menu(&items) {
                        1 => self.set_prompt(Prompt::RenameGroup(gid)),
                        2 => {
                            if let Some(gr) = self.groups.iter_mut().find(|gr| gr.id == gid) {
                                gr.color = (gr.color + 1) % MAX_SPACES;
                            }
                        }
                        3 => {
                            for t in self.tabs.iter_mut().filter(|t| t.group == gid) {
                                t.group = 0;
                            }
                        }
                        4 => {
                            for id in self.group_tabs(gid) {
                                self.close_tab(id);
                            }
                        }
                        _ => {}
                    }
                    app().dirty = true;
                    self.repaint();
                }
                Hit::Account(aid) => {
                    let items = [(1, s("Open inbox")), (2, s("Open in new tab")), (0, s("")), (3, s("Remove account"))];
                    match self.menu(&items) {
                        1 => self.open_account(aid),
                        2 => {
                            if let Some(url) = app().accounts.iter().find(|a| a.id == aid).map(|a| a.url.clone()) {
                                let id = self.push_tab(self.cur, url);
                                if let Some(t) = self.tab(id) {
                                    t.profile = aid;
                                }
                                self.activate(id);
                            }
                        }
                        3 => Win::remove_account(aid),
                        _ => {}
                    }
                }
                Hit::Space(i) => {
                    if self.menu(&[(1, s("Change colour"))]) == 1 {
                        self.spaces[i].color = (self.spaces[i].color + 1) % MAX_SPACES;
                        app().dirty = true;
                        self.repaint();
                    }
                }
                _ => {}
            }
        }
    }

    pub fn run(&mut self, cmd: usize, arg: isize) {
        let wv = self.active().and_then(|id| self.tabr(id)).and_then(|t| t.wv.clone());
        unsafe {
            match cmd {
                CMD_NEW_TAB => {
                    self.new_tab("");
                }
                CMD_NEW_WINDOW => {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(self.hwnd, &mut r);
                    let d = (32.0 * self.scale) as i32;
                    let at = RECT { left: r.left + d, top: r.top + d, right: r.right + d, bottom: r.bottom + d };
                    let mut nw = Win::new(self.spaces[self.cur].color);
                    nw.folded = self.folded;
                    nw.side_w = self.side_w;
                    let (w, cmd) = create_window(nw, None, (!IsZoomed(self.hwnd).as_bool()).then_some(at));
                    w.show(cmd);
                }
                CMD_TEAR => {
                    if let Some(id) = self.active() {
                        self.tear(id, false)
                    }
                }
                CMD_CLOSE_ACTIVE => {
                    if let Some(id) = self.active() {
                        self.close_tab(id)
                    }
                }
                CMD_CLOSE_TAB => self.close_tab(arg as u32),
                CMD_ACTIVATE => self.activate(arg as u32),
                CMD_REOPEN => self.reopen(),
                CMD_FOCUS_BAR => self.focus_bar(),
                CMD_NEXT_TAB => self.cycle(1),
                CMD_PREV_TAB => self.cycle(-1),
                CMD_SELECT => {
                    let ids = self.space_tabs();
                    // Ctrl+9 jumps to the last tab, as in other browsers.
                    let i = if arg == 8 { ids.len().wrapping_sub(1) } else { arg as usize };
                    if let Some(id) = ids.get(i) {
                        self.activate(*id)
                    }
                }
                CMD_FOLD => {
                    self.folded = !self.folded;
                    app().dirty = true;
                    self.start_anim();
                }
                CMD_SPLIT => self.toggle_split(),
                CMD_GROUP => {
                    if let Some(id) = self.active() {
                        self.new_group(id)
                    }
                }
                CMD_HELP => self.open_page(HELP_URL),
                CMD_HISTORY => self.open_page(HISTORY_URL),
                CMD_BOOKMARKS => self.open_page(BOOKMARKS_URL),
                CMD_BOOKMARK => {
                    let page = self.active().and_then(|id| self.tabr(id)).map(|t| (t.url.clone(), t.title.clone()));
                    if let (Some((url, title)), Some(st)) = (page, app().store.as_ref())
                        && url.starts_with("http")
                    {
                        let on = st.toggle_bookmark(&url, &title);
                        app().sync_now();
                        self.star = (url, on);
                        self.repaint();
                    }
                }
                CMD_READER => {
                    if let Some(wv) = wv {
                        let _ = wv.ExecuteScript(
                            &HSTRING::from(web::READER_JS),
                            None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                        );
                    }
                }
                CMD_BLOCKLIST => {
                    app().load_blocklist();
                    self.repaint();
                }
                CMD_SYNC => app().sync_now(),
                CMD_DOWNLOADS => {
                    // The engine keeps the list, with its own safety checks;
                    // this opens or closes it. With no page, show the folder.
                    match wv.and_then(|w| w.cast::<ICoreWebView2_9>().ok()) {
                        Some(w9) => {
                            let mut open = windows::core::BOOL(0);
                            let _ = w9.IsDefaultDownloadDialogOpen(&mut open);
                            let _ = if open.as_bool() { w9.CloseDefaultDownloadDialog() } else { w9.OpenDefaultDownloadDialog() };
                        }
                        None => open_downloads_folder(),
                    }
                }
                CMD_REFRESH => {
                    // A wisp: page changed its own data; rebuild it.
                    if let Some(url) = self.tabr(arg as u32).map(|t| t.url.clone()).filter(|u| u.starts_with("wisp:")) {
                        self.navigate(arg as u32, url);
                    }
                }
                CMD_BACK => {
                    if let Some(wv) = wv {
                        let _ = wv.GoBack();
                    }
                }
                CMD_FWD => {
                    if let Some(wv) = wv {
                        let _ = wv.GoForward();
                    }
                }
                CMD_RELOAD => {
                    let loading = self.active().and_then(|id| self.tabr(id)).is_some_and(|t| t.loading);
                    if let Some(wv) = wv {
                        let _ = if loading { wv.Stop() } else { wv.Reload() };
                    }
                }
                CMD_NEXT_SPACE => self.switch_space((self.cur + 1) % self.spaces.len()),
                CMD_PREV_SPACE => self.switch_space((self.cur + self.spaces.len() - 1) % self.spaces.len()),
                CMD_FULLSCREEN => self.set_fullscreen(arg != 0),
                CMD_DISCARD => {
                    self.discard(arg as u32);
                    if self.panes().iter().any(|p| p.0 == arg as u32) {
                        self.ensure_webview(arg as u32);
                    }
                    self.layout();
                    self.repaint();
                }
                _ => {}
            }
        }
    }

    /// Show one of the built-in pages, reusing its tab if it is already open.
    fn open_page(&mut self, url: &str) {
        match self.tabs.iter().find(|t| t.url == url).map(|t| t.id) {
            Some(id) => {
                self.activate(id);
                self.navigate(id, url.to_string());
            }
            None => {
                self.new_tab(url);
            }
        }
    }

    fn main_menu(&mut self) {
        let s = |t: &str| t.to_string();
        let page = self.active().and_then(|id| self.tabr(id)).map(|t| t.url.clone()).unwrap_or_default();
        let on_page = page.starts_with("http");
        let mut items = Vec::new();
        if on_page {
            items.push((1, s(if self.star.1 { "Remove bookmark\tCtrl+D" } else { "Bookmark this page\tCtrl+D" })));
        }
        items.extend([
            (2, s("Bookmarks\tCtrl+Shift+O")),
            (3, s("History\tCtrl+H")),
            (13, s("Downloads\tCtrl+J")),
            (14, s("Open the downloads folder")),
            (0, s("")),
        ]);
        if on_page {
            items.extend([(4, s("Reading mode\tF9")), (5, s("Translate this page")), (0, s(""))]);
        }
        items.extend([
            (6, s("Import bookmarks and history from other browsers")),
            (7, format!("Update block list now  ({} domains)", app().table.len())),
            (0, s("")),
        ]);
        match &app().sync_dir {
            Some(dir) => {
                let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                items.extend([(10, format!("Syncing with \u{201C}{name}\u{201D}  (change folder)")), (11, s("Stop syncing"))]);
            }
            None => items.push((10, s("Sync bookmarks and accounts with a folder"))),
        }
        items.extend([(0, s("")), (12, s("Add Chrome extension from a folder"))]);
        let ext_names: Vec<String> = app().extensions.iter().map(|e| e.name.clone()).collect();
        for (i, name) in ext_names.iter().enumerate() {
            items.push((200 + i, format!("Remove extension \u{201C}{name}\u{201D}")));
        }
        items.extend([
            (0, s("")),
            (8, s("New window\tCtrl+N")),
            (9, s("Keyboard shortcuts\tF1")),
        ]);
        // The main menu hangs from its button, right edges aligned.
        let (cw, _) = self.client();
        let b = self.top_geom(cw as f32 / self.scale).menu;
        let mut at = POINT {
            x: ((b.x + b.w) * self.scale).round() as i32,
            y: ((b.y + b.h + 6.0) * self.scale).round() as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        match menu::popup(self.scale, self.chrome(), self.accent(), &items, Some(at)) {
            1 => self.run(CMD_BOOKMARK, 0),
            2 => self.run(CMD_BOOKMARKS, 0),
            3 => self.run(CMD_HISTORY, 0),
            4 => self.run(CMD_READER, 0),
            5 => {
                // Google's translating proxy; it is told the page address.
                if let Some(id) = self.active() {
                    let mut q = String::new();
                    for b in page.bytes() {
                        match b {
                            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(b as char),
                            _ => {
                                let _ = write!(q, "%{b:02X}");
                            }
                        }
                    }
                    self.navigate(id, format!("https://translate.google.com/translate?sl=auto&tl={}&u={q}", ui_language()));
                }
            }
            6 => self.import(),
            7 => app().refresh_blocklist(true),
            8 => self.run(CMD_NEW_WINDOW, 0),
            9 => self.run(CMD_HELP, 0),
            10 => {
                let picked = unsafe { pick_folder(self.hwnd, "Choose a folder that syncs between your PCs (OneDrive, Dropbox)") };
                if let Some(dir) = picked {
                    let a = app();
                    a.sync_dir = Some(dir);
                    a.save_config();
                    a.sync_now();
                }
            }
            11 => {
                let a = app();
                a.sync_dir = None;
                a.save_config();
            }
            12 => {
                if let Some(dir) = unsafe { pick_folder(self.hwnd, "Choose an unpacked extension folder (the one with manifest.json)") } {
                    let note = match app().add_extension(&dir) {
                        Ok(name) => format!("\u{201C}{name}\u{201D} was added.\n\nReload open pages for it to take effect."),
                        Err(why) => why,
                    };
                    unsafe {
                        MessageBoxW(Some(self.hwnd), &HSTRING::from(note), w!("Extensions"), MB_OK | MB_ICONINFORMATION);
                    }
                }
            }
            13 => self.run(CMD_DOWNLOADS, 0),
            14 => open_downloads_folder(),
            n if n >= 200 => {
                if let Some(name) = ext_names.get(n - 200) {
                    app().remove_extension(name);
                }
            }
            _ => {}
        }
    }

    /// Pull bookmarks and history in from whatever browsers are installed,
    /// then say what was found.
    fn import(&mut self) {
        let Some(st) = app().store.as_ref() else { return };
        let found = st.import_all();
        let mut text = String::new();
        for f in &found {
            let _ = writeln!(text, "{}:  {} bookmarks,  {} history entries", f.browser, f.bookmarks, f.history);
        }
        if found.is_empty() {
            text = "No supported browser was found on this PC.\n\nLooked for Chrome, Edge, Brave, Vivaldi, Opera, Arc and Firefox.".into();
        } else {
            text.push_str("\nCounts are what was new; anything already here was skipped.\nPasswords and cookies are never imported.");
        }
        unsafe {
            MessageBoxW(Some(self.hwnd), &HSTRING::from(text), w!("Import finished"), MB_OK | MB_ICONINFORMATION);
        }
        self.star.0.clear();
        if !found.is_empty() {
            self.open_page(BOOKMARKS_URL);
        }
    }

    /// Finish what is being typed from history: "you" becomes "youtube.com"
    /// with the added part selected, so the next keystroke replaces it.
    fn autocomplete(&mut self) {
        if self.completing || self.prompt != Prompt::None || !self.edit_focused {
            return;
        }
        let text = self.edit_text();
        let grew = text.len() > self.typed_len;
        self.typed_len = text.len();
        if !grew || text.len() < 2 || !text.is_ascii() || text.contains([' ', '%', '_', ':']) {
            return;
        }
        unsafe {
            let sel = SendMessageW(self.edit, EM_GETSEL, None, None).0 as u32;
            let (start, end) = ((sel & 0xFFFF) as usize, (sel >> 16) as usize);
            if start != end || end != text.len() {
                return;
            }
            let Some(full) = app().store.as_ref().and_then(|st| st.suggest(&text)) else { return };
            self.completing = true;
            let _ = SetWindowTextW(self.edit, &HSTRING::from(full.as_str()));
            SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(full.len())), Some(LPARAM(text.len() as isize)));
            self.completing = false;
        }
    }

    // ---- dragging tabs ------------------------------------------------------

    /// While a tab is dragged inside the sidebar, it trades places with the
    /// row under the cursor and joins that row's group.
    fn reorder(&mut self, id: u32, y: f32) {
        // Decide by where rows rest, not where they are mid-slide, so two rows
        // passing each other cannot swap back and forth.
        let cy = y - (TOP + 4.0 - self.scroll);
        let slot = self.slots.iter().find_map(|(k, to)| match k {
            Hit::Tab(o) if cy >= *to && cy < *to + ROW => Some(*o),
            _ => None,
        });
        let Some(other) = slot else { return };
        if other == id {
            return;
        }
        let (Some(from), Some(to)) =
            (self.tabs.iter().position(|t| t.id == id), self.tabs.iter().position(|t| t.id == other))
        else {
            return;
        };
        let group = self.tabs[to].group;
        let mut t = self.tabs.remove(from);
        t.group = group;
        self.tabs.insert(to, t);
        app().dirty = true;
        self.repaint();
    }

    /// Lift a tab into a window of its own. The page keeps running: only its
    /// host pane changes parent. With `dragging`, the new window is handed to
    /// the system's move loop so it follows the mouse until release.
    fn tear(&mut self, id: u32, dragging: bool) {
        unsafe {
            let _ = ReleaseCapture();
            self.drag = None;
            if self.tabs.len() <= 1 {
                // The only tab: carry the whole window instead.
                if dragging {
                    self.torn = true;
                    let _ = PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, WPARAM(SC_DRAGMOVE), LPARAM(0));
                }
                return;
            }
            let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(self.hwnd, &mut wp);
            let n = wp.rcNormalPosition;
            let (ww, wh) = (n.right - n.left, n.bottom - n.top);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let s = self.scale;
            let (x, y) = if dragging {
                (pt.x - (150.0 * s) as i32, pt.y - (TOP / 2.0 * s) as i32)
            } else {
                let mut r = RECT::default();
                let _ = GetWindowRect(self.hwnd, &mut r);
                (r.left + (40.0 * s) as i32, r.top + (40.0 * s) as i32)
            };
            let color = self.spaces[self.cur].color;
            let Some(mut t) = self.detach(id) else { return };
            self.settle();

            let mut nw = Win::new(color);
            nw.folded = self.folded;
            nw.side_w = if self.folded { SIDE_FOLD } else { SIDE_OPEN };
            let (w, cmd) = create_window(nw, None, Some(RECT { left: x, top: y, right: x + ww, bottom: y + wh }));
            t.space = 0;
            t.group = 0;
            t.shown = false;
            t.pane_shape = (0, 0, 0);
            if !t.pane.is_invalid() {
                let _ = SetParent(t.pane, Some(w.hwnd));
            }
            w.spaces[0].active = Some(t.id);
            w.tabs.push(t);
            w.show(cmd);
            if dragging {
                w.torn = true;
                let _ = PostMessageW(Some(w.hwnd), WM_SYSCOMMAND, WPARAM(SC_DRAGMOVE), LPARAM(0));
            }
        }
    }

    /// The window whose tab list the cursor is over, or close to, while this
    /// window is being carried.
    fn dock_target(&self) -> Option<&'static mut Win> {
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let me = self.hwnd;
            wins().find(|w| {
                if w.hwnd == me || !IsWindowVisible(w.hwnd).as_bool() || IsIconic(w.hwnd).as_bool() {
                    return false;
                }
                let mut c = pt;
                let _ = ScreenToClient(w.hwnd, &mut c);
                let (_, ch) = w.client();
                let (x, y) = (c.x as f32 / w.scale, c.y as f32 / w.scale);
                // A little slack around the list, but less than the distance
                // that tears a tab out, so the two cannot fight.
                x > -16.0 && x < w.side_w + 20.0 && y > TOP - 10.0 && y < ch as f32 / w.scale
            })
        }
    }

    /// A carried single-tab window joins the window whose tab list it is
    /// over. If the button is still down the tab stays in the hand, now as a
    /// row in that list, so it can be placed or pulled back out.
    fn try_merge(&mut self) {
        if self.tabs.len() != 1 {
            return;
        }
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let me = self.hwnd;
            let Some(target) = self.dock_target() else { return };
            let Some(mut t) = self.tabs.pop() else { return };
            self.spaces[self.cur].active = None;
            t.space = target.cur;
            t.group = 0;
            t.shown = false;
            t.pane_shape = (0, 0, 0);
            if !t.pane.is_invalid() {
                let _ = SetParent(t.pane, Some(target.hwnd));
            }
            let id = t.id;
            target.tabs.push(t);
            let _ = ShowWindow(me, SW_HIDE);
            target.activate(id);
            let _ = SetForegroundWindow(target.hwnd);
            if GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 {
                let mut c = pt;
                let _ = ScreenToClient(target.hwnd, &mut c);
                let (x, y) = (c.x as f32 / target.scale, c.y as f32 / target.scale);
                target.drag = Some(Drag { id, x, y, cy: y, moved: true });
                SetCapture(target.hwnd);
                target.reorder(id, y);
            }
            target.start_anim();
            let _ = PostMessageW(Some(me), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Cut the window to a rounded shape whose corners share a centre with
    /// the page's. Windows fixes its own corners at 8 px, too tight for that.
    /// The cut is one pixel inside the true outline: a region is a hard mask,
    /// so the visible, antialiased edge is drawn by the halo behind instead.
    /// Maximised and full-screen windows are left square.
    fn shape(&self) {
        unsafe {
            if self.fullscreen.is_some() || IsZoomed(self.hwnd).as_bool() {
                SetWindowRgn(self.hwnd, None, true);
                return;
            }
            let (cw, ch) = self.client();
            let mut origin = POINT::default();
            let _ = ClientToScreen(self.hwnd, &mut origin);
            let mut frame = RECT::default();
            let _ = GetWindowRect(self.hwnd, &mut frame);
            let (x, y) = (origin.x - frame.left, origin.y - frame.top);
            let d = ((OUTER_R * self.scale).round() as i32 - 1) * 2;
            // The window owns the region once it is set.
            SetWindowRgn(self.hwnd, Some(CreateRoundRectRgn(x + 1, y + 1, x + cw, y + ch, d, d)), true);
        }
    }

    /// Keep the halo directly behind the window, the same shape, a margin
    /// larger. It is redrawn only when the size or the chrome colour changes.
    fn halo_sync(&mut self) {
        unsafe {
            if self.halo.is_invalid() {
                return;
            }
            let plain = self.fullscreen.is_some()
                || IsZoomed(self.hwnd).as_bool()
                || IsIconic(self.hwnd).as_bool()
                || !IsWindowVisible(self.hwnd).as_bool();
            if plain {
                let _ = ShowWindow(self.halo, SW_HIDE);
                return;
            }
            let (cw, ch) = self.client();
            let mut origin = POINT::default();
            let _ = ClientToScreen(self.hwnd, &mut origin);
            let m = (44.0 * self.scale).round() as i32;
            let bg = self.chrome().bg;
            let key = (cw, ch, bg);
            if key != self.halo_key && cw > 0 && ch > 0 {
                self.halo_key = key;
                let dark = app().pal.bg == DARK.bg;
                let px = soft::halo(cw as usize, ch as usize, m as usize, (OUTER_R * self.scale).round(), bg, if dark { 0.42 } else { 0.24 });
                soft::present(self.halo, cw + 2 * m, ch + 2 * m, &px);
            }
            let _ = SetWindowPos(
                self.halo,
                Some(self.hwnd),
                origin.x - m,
                origin.y - m,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }

    /// Lay the smooth corner caps over each visible page. A page is a square
    /// child window; the caps are what round it.
    fn caps_sync(&mut self) {
        unsafe {
            let panes = if self.fullscreen.is_some() { Vec::new() } else { self.panes() };
            let bg = self.chrome().bg;
            let r = (PANE_R * self.scale).round() as i32;
            let ring = (2.0 * self.scale).round() as i32;
            for slot in 0..2 {
                let pane = panes.get(slot);
                for which in 0..4 {
                    let n = slot * 4 + which;
                    let cap = self.caps[n];
                    let Some((id, rc)) = pane else {
                        let _ = ShowWindow(cap, SW_HIDE);
                        continue;
                    };
                    // The focused half of a split wears a ring in the space colour.
                    let ringed = self.split.is_some() && self.active() == Some(*id);
                    let i = if ringed { ring } else { 0 };
                    let size = r + i;
                    let key = (size, i, bg, if ringed { self.accent() } else { bg });
                    if key != self.cap_keys[n] {
                        self.cap_keys[n] = key;
                        let px = soft::cap(size as usize, r as f32, i as f32, bg, key.3, which);
                        soft::present(cap, size, size, &px);
                    }
                    let x = if which & 1 == 0 { rc.left - i } else { rc.right + i - size };
                    let y = if which & 2 == 0 { rc.top - i } else { rc.bottom + i - size };
                    let _ = SetWindowPos(cap, Some(HWND_TOP), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
            }
        }
    }

    fn set_fullscreen(&mut self, on: bool) {
        unsafe {
            if on && self.fullscreen.is_none() {
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                self.fullscreen = Some((wp, style));
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN).0 as isize);
                let m = mi.rcMonitor;
                let _ = SetWindowPos(self.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            } else if !on && let Some((wp, style)) = self.fullscreen.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                let _ = SetWindowPlacement(self.hwnd, &wp);
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
        self.layout();
        self.repaint();
    }

    /// One animation frame. Easing is time-based, so motion is the same speed
    /// at 60 Hz and at 240 Hz.
    pub fn tick(&mut self) {
        let t = Instant::now();
        let dt = (t - self.last_tick).as_secs_f32();
        if dt < 0.002 {
            return;
        }
        self.last_tick = t;
        let k = 1.0 - (-dt.min(0.05) / EASE).exp();
        let mut busy = self.drag.as_ref().is_some_and(|d| d.moved);
        let mut relayout = false;
        for ra in &mut self.row_anim {
            if (ra.y - ra.to).abs() > 0.5 {
                ra.y += (ra.to - ra.y) * k;
                busy = true;
            } else {
                ra.y = ra.to;
            }
            if ra.alpha < 0.99 {
                ra.alpha += (1.0 - ra.alpha) * k;
                busy = true;
            } else {
                ra.alpha = 1.0;
            }
        }
        // Hover highlights ease towards lit or unlit.
        let hover = self.hover;
        if hover != Hit::None && !self.fades.iter().any(|f| f.0 == hover) {
            self.fades.push((hover, 0.0));
        }
        let quick = 1.0 - (-dt.min(0.05) / (EASE * 0.55)).exp();
        for f in &mut self.fades {
            let to = if f.0 == hover { 1.0 } else { 0.0 };
            if (f.1 - to).abs() > 0.02 {
                f.1 += (to - f.1) * quick;
                busy = true;
            } else {
                f.1 = to;
            }
        }
        self.fades.retain(|f| f.1 > 0.0 || f.0 == hover);

        // The selection pill glides to the active row.
        if let (Some(at), Some(to)) = (self.sel, self.sel_to) {
            if (at - to).abs() > 0.5 {
                self.sel = Some(at + (to - at) * k);
                busy = true;
            } else {
                self.sel = Some(to);
            }
        }

        // The space colour cross-fades.
        let want = rgb3(self.accent_to());
        let mut tinting = false;
        for (c, w) in self.tint.iter_mut().zip(want) {
            if (*c - w).abs() > 0.6 {
                *c += (w - *c) * k * 0.7;
                busy = true;
                tinting = true;
            } else {
                *c = w;
            }
        }
        // The corner caps are tiny, so they follow the colour every frame;
        // the halo is window-sized, so it is redrawn once the colour lands.
        if tinting {
            self.caps_sync();
        } else if self.tint_moving {
            self.caps_sync();
            self.halo_sync();
        }
        self.tint_moving = tinting;

        // The split view slides open and shut.
        let open = if self.split.is_some() { 1.0 } else { 0.0 };
        if self.split.is_none() && self.closing.is_none() {
            self.split_t = 0.0;
        } else if (self.split_t - open).abs() > 0.004 {
            self.split_t += (open - self.split_t) * k;
            busy = true;
            relayout = true;
        } else {
            self.split_t = open;
            if self.closing.take().is_some() {
                relayout = true;
            }
        }

        let target = if self.is_folded() { SIDE_FOLD } else { SIDE_OPEN };
        if (self.side_w - target).abs() > 0.5 {
            self.side_w += (target - self.side_w) * k;
            busy = true;
            relayout = true;
        } else if self.side_w != target {
            self.side_w = target;
            relayout = true;
        }
        self.scroll_to = self.scroll_to.clamp(0.0, self.max_scroll);
        if (self.scroll - self.scroll_to).abs() > 0.5 {
            self.scroll += (self.scroll_to - self.scroll) * k;
            busy = true;
        } else {
            self.scroll = self.scroll_to;
        }
        let loading = self.tabs.iter().any(|t| t.space == self.cur && t.loading);
        if relayout {
            self.layout();
        }
        self.repaint();
        unsafe {
            // Paint now rather than whenever the queue next goes idle.
            let _ = UpdateWindow(self.hwnd);
        }
        if !busy && !loading {
            self.anim = false;
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
        }
    }

    fn apply_theme(&mut self) {
        let p = app().pal;
        unsafe {
            if !self.edit_brush.is_invalid() {
                let _ = DeleteObject(self.edit_brush.into());
            }
            self.edit_brush = CreateSolidBrush(cref(p.pill));
            let dark = windows::core::BOOL::from(p.bg == DARK.bg);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const c_void, 4);
            let border = cref(p.hover);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, &border as *const _ as *const c_void, 4);
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
        self.repaint();
    }

    fn make_font(&mut self) {
        unsafe {
            if !self.edit_font.is_invalid() {
                let _ = DeleteObject(self.edit_font.into());
            }
            let mut lf = LOGFONTW {
                lfHeight: -(13.5 * self.scale).round() as i32,
                lfWeight: 400,
                lfQuality: CLEARTYPE_QUALITY,
                ..Default::default()
            };
            for (i, c) in "Segoe UI Variable Text".encode_utf16().enumerate() {
                lf.lfFaceName[i] = c;
            }
            self.edit_font = CreateFontIndirectW(&lf);
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(self.edit_font.0 as usize)), Some(LPARAM(1)));
        }
    }
}

// ---- window procedures ------------------------------------------------------

fn dip_point(w: &Win, lp: LPARAM) -> (f32, f32) {
    let x = (lp.0 & 0xFFFF) as i16 as f32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as f32;
    (x / w.scale, y / w.scale)
}

/// Host window for one page. It only paints the card colour until the page
/// has something to show.
unsafe extern "system" fn pane_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_ERASEBKGND {
            let mut r = RECT::default();
            let _ = GetClientRect(hwnd, &mut r);
            let hdc = HDC(wp.0 as *mut c_void);
            let b = CreateSolidBrush(cref(app().pal.card));
            FillRect(hdc, &r, b);
            let _ = DeleteObject(b.into());
            // With no page inside it, the pane is an empty tab: say so.
            let empty = GetWindow(hwnd, GW_CHILD).map(|c| c.is_invalid()).unwrap_or(true);
            let owner = GetParent(hwnd).unwrap_or_default();
            if empty && let Some(win) = wins().find(|w| w.hwnd == owner) {
                let old = SelectObject(hdc, win.edit_font.into());
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, cref(app().pal.dim));
                let mut text: Vec<u16> = "New tab  \u{00B7}  type a search or an address".encode_utf16().collect();
                DrawTextW(hdc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                SelectObject(hdc, old);
            }
            return LRESULT(1);
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = lp.0 as *const CREATESTRUCTW;
            let w = (*cs).lpCreateParams as *mut Win;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, w as isize);
            (*w).hwnd = hwnd;
            (*w).scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Win;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let a = &mut *ptr;
        match msg {
            // Keep the system's side and bottom resize borders, but take the
            // title bar area for ourselves.
            WM_NCCALCSIZE if wp.0 != 0 => {
                let p = lp.0 as *mut NCCALCSIZE_PARAMS;
                let mut top = (*p).rgrc[0].top;
                DefWindowProcW(hwnd, msg, wp, lp);
                if IsZoomed(hwnd).as_bool() {
                    let dpi = GetDpiForWindow(hwnd);
                    top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                }
                (*p).rgrc[0].top = top;
                return LRESULT(0);
            }
            WM_NCACTIVATE => return DefWindowProcW(hwnd, msg, wp, LPARAM(-1)),
            WM_NCHITTEST => {
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                if r.0 != HTCLIENT as isize || a.fullscreen.is_some() {
                    return r;
                }
                let mut pt = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut pt);
                let (cw, _) = a.client();
                let s = a.scale;
                // The window is cut to its own rounded shape, which leaves no
                // system resize border, so every edge is hit-tested here.
                if !IsZoomed(hwnd).as_bool() {
                    let (_, ch) = a.client();
                    let (e, c) = ((6.0 * s) as i32, (18.0 * s) as i32);
                    let (l, r, t, b) = (pt.x < e, pt.x >= cw - e, pt.y < e, pt.y >= ch - e);
                    let (nl, nr, nt, nb) = (pt.x < c, pt.x >= cw - c, pt.y < c, pt.y >= ch - c);
                    let ht = if (t && nl) || (l && nt) {
                        HTTOPLEFT
                    } else if (t && nr) || (r && nt) {
                        HTTOPRIGHT
                    } else if (b && nl) || (l && nb) {
                        HTBOTTOMLEFT
                    } else if (b && nr) || (r && nb) {
                        HTBOTTOMRIGHT
                    } else if t {
                        HTTOP
                    } else if b {
                        HTBOTTOM
                    } else if l {
                        HTLEFT
                    } else if r {
                        HTRIGHT
                    } else {
                        0
                    };
                    if ht != 0 {
                        return LRESULT(ht as isize);
                    }
                }
                let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
                if y < TOP && a.hit_at(x, y) == Hit::None {
                    return LRESULT(HTCAPTION as isize);
                }
                return LRESULT(HTCLIENT as isize);
            }
            WM_GETMINMAXINFO => {
                let m = lp.0 as *mut MINMAXINFO;
                (*m).ptMinTrackSize = POINT { x: (380.0 * a.scale) as i32, y: (300.0 * a.scale) as i32 };
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                a.paint();
                return LRESULT(0);
            }
            WM_SIZE => {
                if wp.0 as u32 != SIZE_MINIMIZED {
                    // Crossing the narrow threshold folds or unfolds the sidebar.
                    let target = if a.is_folded() { SIDE_FOLD } else { SIDE_OPEN };
                    if a.side_w != target {
                        a.start_anim();
                    }
                    a.shape();
                    a.layout();
                    a.repaint();
                }
                return LRESULT(0);
            }
            WM_MOVE | WM_MOVING => {
                if msg == WM_MOVING && a.torn && a.tabs.len() == 1 && a.dock_target().is_some() {
                    // Near another window's tab list: end the carry here.
                    // The move loop exits, and WM_EXITSIZEMOVE docks the tab
                    // while the button is still held.
                    let _ = ReleaseCapture();
                }
                let ctrls: Vec<_> = a.tabs.iter().filter(|t| t.shown).filter_map(|t| t.ctrl.clone()).collect();
                for c in ctrls {
                    let _ = c.NotifyParentWindowPositionChanged();
                }
            }
            WM_WINDOWPOSCHANGED => {
                // Moved, resized, shown, hidden or re-stacked: the halo follows.
                a.halo_sync();
            }
            WM_EXITSIZEMOVE => {
                if a.torn {
                    a.torn = false;
                    a.try_merge();
                }
                app().dirty = true;
            }
            WM_DPICHANGED => {
                a.scale = (wp.0 & 0xFFFF) as f32 / 96.0;
                if let Some(g) = a.gfx.as_mut() {
                    g.rescale(a.scale);
                }
                a.make_font();
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            WM_SETTINGCHANGE => {
                app().pal = if system_dark() { DARK } else { LIGHT };
                a.apply_theme();
                a.caps_sync();
                a.halo_sync();
            }
            WM_SETFOCUS => {
                if let Some(c) = a.active().and_then(|id| a.tabr(id)).and_then(|t| t.ctrl.clone()) {
                    let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => {
                let hdc = HDC(wp.0 as *mut c_void);
                SetTextColor(hdc, cref(app().pal.text));
                SetBkColor(hdc, cref(app().pal.pill));
                return LRESULT(a.edit_brush.0 as isize);
            }
            WM_COMMAND if lp.0 == a.edit.0 as isize => {
                match ((wp.0 >> 16) & 0xFFFF) as u32 {
                    EN_SETFOCUS => {
                        a.edit_focused = true;
                        // Posted, so it lands after the click places the caret.
                        let _ = PostMessageW(Some(a.edit), EM_SETSEL, WPARAM(0), LPARAM(-1));
                        a.repaint();
                    }
                    EN_CHANGE => a.autocomplete(),
                    EN_KILLFOCUS => {
                        a.edit_focused = false;
                        a.typed_len = 0;
                        if a.prompt != Prompt::None {
                            a.set_prompt(Prompt::None);
                        }
                        a.sync_edit();
                        a.repaint();
                    }
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if !a.tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    a.tracking = TrackMouseEvent(&mut tme).is_ok();
                }
                let (x, y) = dip_point(a, lp);
                if let Some(d) = a.drag.as_mut() {
                    if !d.moved && ((x - d.x).abs() > 6.0 || (y - d.y).abs() > 6.0) {
                        d.moved = true;
                    }
                    d.cy = y;
                    if d.moved {
                        let id = d.id;
                        a.start_anim();
                        a.repaint();
                        let (_, ch) = a.client();
                        let outside = x > a.side_w + 40.0 || x < -30.0 || y < -30.0 || y > ch as f32 / a.scale + 30.0;
                        if outside {
                            a.tear(id, true);
                        } else {
                            a.reorder(id, y);
                        }
                    }
                    return LRESULT(0);
                }
                let h = a.hit_at(x, y);
                if h != a.hover {
                    a.hover = h;
                    a.start_anim();
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                a.tracking = false;
                if a.hover != Hit::None {
                    a.hover = Hit::None;
                    a.start_anim();
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let (x, y) = dip_point(a, lp);
                let h = a.hit_at(x, y);
                a.pressed = h;
                if let Hit::Tab(id) = h {
                    a.activate(id);
                    a.drag = Some(Drag { id, x, y, cy: y, moved: false });
                    SetCapture(hwnd);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if a.drag.take().is_some() {
                    let _ = ReleaseCapture();
                    // Let the lifted row glide back into its slot.
                    a.start_anim();
                }
                let (x, y) = dip_point(a, lp);
                let h = a.hit_at(x, y);
                if h == a.pressed {
                    a.click(h);
                }
                a.pressed = Hit::None;
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => a.drag = None,
            WM_RBUTTONUP => {
                let (x, y) = dip_point(a, lp);
                let h = a.hit_at(x, y);
                a.context(h);
                return LRESULT(0);
            }
            WM_MBUTTONUP => {
                let (x, y) = dip_point(a, lp);
                if let Hit::Tab(id) | Hit::TabClose(id) = a.hit_at(x, y) {
                    a.close_tab(id);
                }
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
                a.scroll_to = (a.scroll_to - delta * ROW * 2.0).clamp(0.0, a.max_scroll);
                a.start_anim();
                return LRESULT(0);
            }
            WM_TIMER => {
                match wp.0 {
                    TIMER_ANIM => a.tick(),
                    TIMER_HOUSE => a.housekeeping(),
                    TIMER_HIDE => a.flush_hidden(),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_CMD => {
                a.run(wp.0, lp.0);
                return LRESULT(0);
            }
            WM_CLOSE => {
                // The last window to close is the session that comes back.
                if app().wins.len() == 1 {
                    app().save_session();
                }
                let ctrls: Vec<_> = a.tabs.iter_mut().filter_map(|t| t.ctrl.take()).collect();
                for c in ctrls {
                    let _ = c.Close();
                }
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                if !a.halo.is_invalid() {
                    let _ = DestroyWindow(a.halo);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let all = &mut app().wins;
                all.retain(|p| *p != ptr);
                let last = all.is_empty();
                drop(Box::from_raw(ptr));
                if last {
                    PostQuitMessage(0);
                } else {
                    app().dirty = true;
                }
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let a: &'static mut App = Box::leak(Box::new(App::new()));
        APP.store(a, Ordering::Relaxed);
        a.hinst = GetModuleHandleW(None).unwrap_or_default().into();
        a.load_config();

        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: a.hinst,
            hCursor: cursor,
            lpszClassName: w!("WispWindow"),
            ..Default::default()
        });
        menu::register(a.hinst);
        soft::register(a.hinst);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(pane_proc),
            hInstance: a.hinst,
            hCursor: cursor,
            lpszClassName: w!("WispPane"),
            ..Default::default()
        });

        let mut saved = a.load_session();
        if saved.is_empty() {
            saved.push((Win::new(0), None));
        }
        // A URL on the command line opens as a new tab in the first window.
        if let Some(url) = std::env::args().nth(1) {
            let url = a.resolve(&url);
            let w = &mut saved[0].0;
            let id = w.push_tab(w.cur, url);
            w.spaces[w.cur].active = Some(id);
        }
        // Windows go up before the engine has even started: the chrome is
        // native, so it appears at once.
        for (w, place) in saved {
            let (w, cmd) = create_window(w, place, None);
            w.show(cmd);
        }

        a.store = store::Store::open(&a.data_dir);
        a.sync_now();
        a.load_blocklist();
        a.refresh_blocklist(false);
        a.create_env();

        // While anything is animating, frames are paced by the compositor's
        // vertical blank instead of a coarse timer; otherwise the loop sleeps.
        let mut msg = MSG::default();
        loop {
            if wins().any(|w| w.anim) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    pump(&msg);
                }
                for w in wins() {
                    if w.anim {
                        w.tick();
                    }
                }
                let _ = DwmFlush();
            } else {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    return;
                }
                pump(&msg);
            }
        }
    }
}

/// Route one message, giving browser shortcuts first refusal on key presses.
unsafe fn pump(msg: &MSG) {
    unsafe {
        if (msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
            && let Some(w) = wins().find(|w| w.hwnd == msg.hwnd || w.edit == msg.hwnd)
        {
            let vk = VIRTUAL_KEY(msg.wParam.0 as u16);
            if msg.hwnd == w.edit && vk == VK_RETURN {
                w.go();
                return;
            }
            if msg.hwnd == w.edit && vk == VK_ESCAPE {
                w.edit_focused = false;
                w.set_prompt(Prompt::None);
                w.focus_page();
                return;
            }
            if let Some((cmd, arg)) = key_cmd(vk.0 as u32) {
                w.run(cmd, arg);
                return;
            }
        }
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}
