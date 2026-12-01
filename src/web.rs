//! Everything that talks to WebView2: the environment, one controller per
//! loaded tab, the ad-block hook, and putting idle tabs to sleep.

use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    DocumentTitleChangedEventHandler, FocusChangedEventHandler, HistoryChangedEventHandler,
    Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebMessageReceivedEventHandler,
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler, FaviconChangedEventHandler,
    GetFaviconCompletedHandler, StateChangedEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, ProfileAddBrowserExtensionCompletedHandler,
    BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler, SourceChangedEventHandler, TrySuspendCompletedHandler,
    WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::CoTaskMemFree,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, PostMessageW, WINDOW_EX_STYLE, WS_CHILD, WS_CLIPCHILDREN,
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};

use crate::{
    App, BOOKMARKS_URL, CMD_ACTIVATE, CMD_SYNC, Download, Extension, ICON, site_key, CMD_CLOSE_TAB, CMD_DISCARD, CMD_FULLSCREEN, CMD_REFRESH, DISCARD_MS, HELP_URL,
    HISTORY_URL, SUSPEND_MS, WM_CMD, Win, app, asm, key_cmd, now, win_of, wins,
};

/// Reading mode: find the block that holds the most paragraph text, and show
/// only that, set in a comfortable column. Running it again reloads the page.
pub const READER_JS: &str = r#"(()=>{
if(window.__wispReader){location.reload();return}
let best=null,top=0;
for(const e of document.querySelectorAll('article,main,[role=main]')){
  let n=0;for(const p of e.querySelectorAll('p'))n+=p.innerText.length;
  if(n>top){top=n;best=e}
}
if(top<1500){
  best=null;top=0;
  for(const e of document.querySelectorAll('section,div')){
    let n=0;for(const p of e.querySelectorAll(':scope>p,:scope>*>p'))n+=p.innerText.length;
    if(n>top){top=n;best=e}
  }
}
if(!best||top<400)return;
for(const e of best.querySelectorAll('*')){
  const cs=getComputedStyle(e);
  if(cs.display==='none'||cs.visibility==='hidden'||cs.position==='fixed'||cs.position==='sticky')e.setAttribute('data-wisp-x','');
}
const title=document.title,body=best.innerHTML;
document.head.innerHTML='<meta name=viewport content="width=device-width">';
document.title=title;
const st=document.createElement('style');
st.textContent=':root{color-scheme:dark light}html{background:#1b1c20;color:#e8e9ec}@media(prefers-color-scheme:light){html{background:#f7f8fa;color:#1e2024}}body{margin:0;padding:clamp(20px,6vw,72px) 20px;font:19px/1.7 Georgia,"Times New Roman",serif}main{max-width:700px;margin:0 auto}h1{font:600 34px/1.2 "Segoe UI Variable Display","Segoe UI",sans-serif;margin:0 0 28px}img,video,figure,svg{max-width:100%;height:auto;border-radius:16px}figure{margin:28px 0}figcaption{font:13px/1.5 "Segoe UI",sans-serif;opacity:.65}a{color:#5b8def}pre,code{font:14px/1.6 Consolas,monospace}pre{overflow:auto;padding:16px;border-radius:16px;background:#8881}blockquote{margin:24px 0;padding-left:20px;border-left:3px solid #5b8def;opacity:.9}table{border-collapse:collapse;font-size:15px}td,th{padding:6px 10px;border-bottom:1px solid #8884}';
document.head.appendChild(st);
document.body.removeAttribute('class');document.body.removeAttribute('style');
document.body.innerHTML='<main><h1></h1><div id=wisp-c></div></main>';
document.querySelector('h1').textContent=title;
const c=document.getElementById('wisp-c');c.innerHTML=body;
for(const e of c.querySelectorAll('[data-wisp-x],script,style,iframe,nav,aside,form,button,input,[aria-hidden=true]'))e.remove();
for(const e of [...c.querySelectorAll('ul,ol,div,section,header,footer')]){
  if(!e.isConnected||e.querySelector('p'))continue;
  const t=e.innerText.trim().length;let l=0;for(const a of e.querySelectorAll('a'))l+=a.innerText.length;
  if(t===0||l/t>0.6)e.remove();
}
if(c.querySelector('h1'))document.querySelector('main>h1').remove();
for(const e of c.querySelectorAll('*')){e.removeAttribute('style');e.removeAttribute('class');e.removeAttribute('id')}
window.__wispReader=1;scrollTo(0,0)})()"#;

/// The shortcuts sheet, shown by F1. Same shapes as the shell: pills and
/// circles on the shell's own colours.
const HELP_HTML: &str = r#"<!doctype html><meta charset=utf-8><title>Shortcuts</title>
<style>
:root{color-scheme:dark light;--bg:#1b1c20;--card:#25272c;--key:#32353b;--text:#e8e9ec;--dim:#8b9099}
@media(prefers-color-scheme:light){:root{--bg:#edeff2;--card:#fff;--key:#e0e3e8;--text:#1e2024;--dim:#6c727c}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:14px/1.5 "Segoe UI Variable Text","Segoe UI",sans-serif;padding:clamp(16px,5vw,56px)}
h1{font-size:22px;font-weight:600;margin:0 0 4px}
p{color:var(--dim);margin:0 0 24px}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr));gap:16px;max-width:1100px}
section{background:var(--card);border-radius:24px;padding:20px}
h2{font-size:12px;letter-spacing:.08em;text-transform:uppercase;color:var(--dim);margin:0 0 10px;font-weight:600}
.row{display:flex;justify-content:space-between;align-items:center;gap:12px;padding:6px 0}
kbd{font:inherit;font-size:12px;background:var(--key);border-radius:999px;padding:3px 10px;white-space:nowrap}
.keys{display:flex;gap:4px;flex-wrap:wrap;justify-content:flex-end}
</style>
<h1>Shortcuts</h1><p>Right-click a tab, a group, an account or a space dot for more. Translate, import and the block list are under the &hellip; button.</p>
<div class=grid>
<section><h2>Tabs</h2>
<div class=row>New tab<span class=keys><kbd>Ctrl</kbd><kbd>T</kbd></span></div>
<div class=row>Close tab<span class=keys><kbd>Ctrl</kbd><kbd>W</kbd></span></div>
<div class=row>Reopen closed tab<span class=keys><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>T</kbd></span></div>
<div class=row>Next / previous tab<span class=keys><kbd>Ctrl</kbd><kbd>Tab</kbd></span></div>
<div class=row>Jump to tab 1 to 9<span class=keys><kbd>Ctrl</kbd><kbd>1</kbd>..<kbd>9</kbd></span></div>
<div class=row>Group this tab<span class=keys><kbd>Ctrl</kbd><kbd>G</kbd></span></div>
<div class=row>Bookmark this page<span class=keys><kbd>Ctrl</kbd><kbd>D</kbd></span></div>
<div class=row>Reorder, or pull out into a window<span class=keys><kbd>Drag</kbd></span></div>
<div class=row>Close a tab<span class=keys><kbd>Middle-click</kbd></span></div>
</section>
<section><h2>Windows and layout</h2>
<div class=row>New window<span class=keys><kbd>Ctrl</kbd><kbd>N</kbd></span></div>
<div class=row>Move tab to a new window<span class=keys><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>N</kbd></span></div>
<div class=row>Split view<span class=keys><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>D</kbd></span></div>
<div class=row>Fold the sidebar<span class=keys><kbd>Ctrl</kbd><kbd>B</kbd></span></div>
<div class=row>Next / previous space<span class=keys><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>]</kbd> <kbd>[</kbd></span></div>
</section>
<section><h2>Pages</h2>
<div class=row>Address bar<span class=keys><kbd>Ctrl</kbd><kbd>L</kbd></span></div>
<div class=row>Back / forward<span class=keys><kbd>Alt</kbd><kbd>&larr;</kbd> <kbd>&rarr;</kbd></span></div>
<div class=row>Reload<span class=keys><kbd>Ctrl</kbd><kbd>R</kbd></span></div>
<div class=row>Reading mode<span class=keys><kbd>F9</kbd></span></div>
<div class=row>History<span class=keys><kbd>Ctrl</kbd><kbd>H</kbd></span></div>
<div class=row>Bookmarks<span class=keys><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>O</kbd></span></div>
<div class=row>Find in page<span class=keys><kbd>Ctrl</kbd><kbd>F</kbd></span></div>
<div class=row>Zoom<span class=keys><kbd>Ctrl</kbd><kbd>+</kbd> <kbd>-</kbd> <kbd>0</kbd></span></div>
<div class=row>Downloads<span class=keys><kbd>Ctrl</kbd><kbd>J</kbd></span></div>
<div class=row>Print<span class=keys><kbd>Ctrl</kbd><kbd>P</kbd></span></div>
<div class=row>Developer tools<span class=keys><kbd>F12</kbd></span></div>
<div class=row>This sheet<span class=keys><kbd>F1</kbd></span></div>
</section>
</div>"#;

/// Commands raised inside a WebView2 callback are posted to the tab's window,
/// never run in place: closing a tab from inside its own event handler would
/// pull the controller out from under the caller.
fn post(id: u32, cmd: usize, arg: isize) {
    if let Some(w) = win_of(id) {
        unsafe {
            let _ = PostMessageW(Some(w.hwnd), WM_CMD, WPARAM(cmd), LPARAM(arg));
        }
    }
}

/// Ask the engine to trim a hidden page's memory, or restore it when shown.
pub unsafe fn set_memory_low(wv: Option<&ICoreWebView2>, low: bool) {
    unsafe {
        if let Some(wv) = wv.and_then(|w| w.cast::<ICoreWebView2_19>().ok()) {
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            let _ = wv.SetMemoryUsageTargetLevel(level);
        }
    }
}

unsafe fn string(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if get(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

/// Go to an address. The wisp: pages are built here rather than fetched.
unsafe fn load(wv: &ICoreWebView2, url: &str) {
    unsafe {
        let store = app().store.as_ref();
        let page = match url {
            HELP_URL => Some(HELP_HTML.to_string()),
            HISTORY_URL => store.map(|s| s.history_page()),
            BOOKMARKS_URL => store.map(|s| s.bookmarks_page()),
            _ => None,
        };
        let _ = match page {
            Some(html) => wv.NavigateToString(&HSTRING::from(html)),
            None => wv.Navigate(&HSTRING::from(url)),
        };
    }
}

impl App {
    pub fn create_env(&mut self) {
        unsafe {
            let opts = CoreWebView2EnvironmentOptions::default();
            // Smooth, Edge-style scrolling, and nothing phoning home that the
            // browser does not need.
            opts.set_additional_browser_arguments(
                "--enable-features=WindowsScrollingPersonality,msEdgeFluentOverlayScrollbar \
                 --enable-smooth-scrolling --no-pings --disable-domain-reliability --disable-breakpad"
                    .into(),
            );
            opts.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_FLUENT_OVERLAY);
            opts.set_is_custom_crash_reporting_enabled(true);
            opts.set_are_browser_extensions_enabled(true);
            let opts: ICoreWebView2EnvironmentOptions = opts.into();
            let dir = HSTRING::from(self.profile_dir().as_os_str());
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|_err, env| {
                app().env = env;
                for w in wins() {
                    let ids: Vec<u32> = w.panes().iter().map(|p| p.0).collect();
                    for id in ids {
                        w.ensure_webview(id);
                    }
                    w.layout();
                }
                Ok(())
            }));
            let _ = CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &opts, &handler);
        }
    }
}

/// Decode the icon the engine hands over (a PNG stream) to 32 by 32
/// premultiplied BGRA, using the image codecs that ship with Windows.
unsafe fn decode_icon(stream: &windows::Win32::System::Com::IStream) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let frame = wic.CreateDecoderFromStream(stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&frame, ICON, ICON, WICBitmapInterpolationModeFant).ok()?;
        let convert = wic.CreateFormatConverter().ok()?;
        convert
            .Initialize(&scaler, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .ok()?;
        let mut px = vec![0u8; (ICON * ICON * 4) as usize];
        convert.CopyPixels(std::ptr::null(), ICON * 4, &mut px).ok()?;
        Some(px)
    }
}

/// Ask the engine for the page's icon as a PNG and keep it for the site.
unsafe fn fetch_icon(id: u32, wv: &ICoreWebView2) {
    unsafe {
        let Ok(wv15) = wv.cast::<ICoreWebView2_15>() else { return };
        // The site is fixed now, so a slow answer cannot land on the next page.
        let key = site_key(&string(|p| wv.Source(p)));
        let done = GetFaviconCompletedHandler::create(Box::new(move |_err, stream| {
            let still_there = win_of(id).and_then(|w| w.tab(id)).is_some_and(|t| site_key(&t.url) == key);
            if still_there && let Some(px) = stream.and_then(|s| decode_icon(&s)) {
                app().set_icon(&key, px);
            }
            Ok(())
        }));
        let _ = wv15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done);
    }
}

/// Follow a download so the toolbar button can show how far along it is.
unsafe fn track_download(op: ICoreWebView2DownloadOperation) {
    unsafe {
        let a = app();
        if !a.downloads.iter().any(|d| d.live) {
            a.downloads.clear();
        }
        let mut total = 0i64;
        let _ = op.TotalBytesToReceive(&mut total);
        let mut tok = 0i64;
        let refresh = || {
            for w in wins() {
                w.start_anim();
                w.repaint();
            }
        };
        let _ = op.add_BytesReceivedChanged(
            &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let (mut got, mut total) = (0i64, 0i64);
                let _ = op.BytesReceived(&mut got);
                let _ = op.TotalBytesToReceive(&mut total);
                if let Some(d) = app().downloads.iter_mut().find(|d| d.op == op) {
                    d.got = got;
                    d.total = total;
                }
                refresh();
                Ok(())
            })),
            &mut tok,
        );
        let _ = op.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |op, _| {
                let Some(op) = op else { return Ok(()) };
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                let _ = op.State(&mut state);
                if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                    let a = app();
                    if let Some(d) = a.downloads.iter_mut().find(|d| d.op == op) {
                        d.live = false;
                    }
                    a.download_done = now();
                }
                refresh();
                Ok(())
            })),
            &mut tok,
        );
        a.downloads.push(Download { op, got: 0, total, live: true });
        refresh();
    }
}

fn copy_dir(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        // Chrome's own bookkeeping folder; the engine refuses to load it.
        if name == "_metadata" {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dst.join(&name))?;
        } else {
            std::fs::copy(entry.path(), dst.join(&name))?;
        }
    }
    Ok(())
}

unsafe fn profile7(wv: &ICoreWebView2) -> Option<ICoreWebView2Profile7> {
    unsafe { wv.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast().ok() }
}

impl App {
    /// One live web view per profile in use.
    fn live_profiles(&self) -> Vec<(u32, ICoreWebView2)> {
        let mut out: Vec<(u32, ICoreWebView2)> = Vec::new();
        for w in wins() {
            for t in &w.tabs {
                if let Some(wv) = &t.wv
                    && !out.iter().any(|o| o.0 == t.profile)
                {
                    out.push((t.profile, wv.clone()));
                }
            }
        }
        out
    }

    unsafe fn load_extension_into(&self, wv: &ICoreWebView2, name: &str) {
        unsafe {
            let Some(profile) = profile7(wv) else { return };
            let dir = HSTRING::from(self.ext_dir().join(name).as_os_str());
            let name = name.to_string();
            let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |_err, ext| {
                // Keep the id the engine assigned, so it can be removed later.
                if let Some(ext) = ext {
                    let id = string(|p| ext.Id(p));
                    let a = app();
                    if let Some(e) = a.extensions.iter_mut().find(|e| e.name == name)
                        && e.id != id
                    {
                        e.id = id;
                        a.save_extensions();
                    }
                }
                Ok(())
            }));
            let _ = profile.AddBrowserExtension(&dir, &done);
        }
    }

    /// Give a profile this session's extensions the first time it is used.
    pub fn load_extensions(&mut self, profile: u32, wv: &ICoreWebView2) {
        if self.ext_profiles.contains(&profile) {
            return;
        }
        self.ext_profiles.push(profile);
        for e in &self.extensions {
            unsafe { self.load_extension_into(wv, &e.name) };
        }
    }

    /// Copy an unpacked extension into the data folder and load it. Works
    /// with a folder taken from Chrome's own Extensions directory.
    pub fn add_extension(&mut self, src: &std::path::Path) -> std::result::Result<String, String> {
        if !src.join("manifest.json").is_file() {
            return Err("That folder has no manifest.json, so it is not an unpacked extension.\n\nChrome keeps installed ones under\nUser Data\\Default\\Extensions\\<id>\\<version>.".into());
        }
        // Chrome names the folder after the version; use the id above it.
        let leaf = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let raw = if leaf.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            src.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or(leaf)
        } else {
            leaf
        };
        let name: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || "-_. ".contains(*c)).take(48).collect();
        if name.is_empty() {
            return Err("That folder name cannot be used.".into());
        }
        let dst = self.ext_dir().join(&name);
        let _ = std::fs::remove_dir_all(&dst);
        copy_dir(src, &dst).map_err(|e| format!("Could not copy the extension: {e}"))?;
        if !self.extensions.iter().any(|e| e.name == name) {
            self.extensions.push(Extension { name: name.clone(), id: String::new() });
        }
        self.save_extensions();
        for (_, wv) in self.live_profiles() {
            unsafe { self.load_extension_into(&wv, &name) };
        }
        Ok(name)
    }

    pub fn remove_extension(&mut self, name: &str) {
        let Some(i) = self.extensions.iter().position(|e| e.name == name) else { return };
        let gone = self.extensions.remove(i);
        self.save_extensions();
        let _ = std::fs::remove_dir_all(self.ext_dir().join(&gone.name));
        for (_, wv) in self.live_profiles() {
            unsafe {
                let Some(profile) = profile7(&wv) else { continue };
                let id = gone.id.clone();
                let listed = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_err, list| {
                    let Some(list) = list else { return Ok(()) };
                    let mut n = 0u32;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let ext = list.GetValueAtIndex(i)?;
                        if !id.is_empty() && string(|p| ext.Id(p)) == id {
                            let _ = ext.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(()))));
                        }
                    }
                    Ok(())
                }));
                let _ = profile.GetBrowserExtensions(&listed);
            }
        }
    }
}

impl Win {
    /// Start a web view for this tab if it should have one and does not.
    /// Tabs with no address never get one, so an empty tab costs nothing.
    pub fn ensure_webview(&mut self, id: u32) {
        let a = app();
        let Some(env) = a.env.clone() else { return };
        let hwnd = self.hwnd;
        let Some(t) = self.tab(id) else { return };
        if t.ctrl.is_some() || t.creating || (t.url.is_empty() && t.adopt.is_none()) {
            return;
        }
        t.creating = true;
        let profile = t.profile;
        unsafe {
            if t.pane.is_invalid() {
                t.pane = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("WispPane"),
                    PCWSTR::null(),
                    WS_CHILD | WS_CLIPCHILDREN,
                    0,
                    0,
                    8,
                    8,
                    Some(hwnd),
                    None,
                    Some(a.hinst),
                    None,
                )
                .unwrap_or_default();
            }
            let pane = t.pane;
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_err, ctrl| {
                on_controller(id, ctrl);
                Ok(())
            }));
            // An account's tabs live in that account's own profile, so two
            // sign-ins to the same service never collide.
            let started = if profile != 0 {
                env.cast::<ICoreWebView2Environment10>().and_then(|env10| {
                    let o = env10.CreateCoreWebView2ControllerOptions()?;
                    o.SetProfileName(&HSTRING::from(format!("account{profile}")))?;
                    env10.CreateCoreWebView2ControllerWithOptions(pane, &o, &handler)
                })
            } else {
                env.CreateCoreWebView2Controller(pane, &handler)
            };
            if started.is_err()
                && let Some(t) = self.tab(id)
            {
                t.creating = false;
            }
        }
    }

    pub fn navigate(&mut self, id: u32, url: String) {
        let Some(t) = self.tab(id) else { return };
        t.url = url.clone();
        t.used = now();
        match t.wv.clone() {
            Some(wv) => unsafe { load(&wv, &url) },
            None => self.ensure_webview(id),
        }
        app().dirty = true;
        self.layout();
        self.sync_edit();
        self.repaint();
    }

    /// Unload a tab completely. Its row stays; clicking it loads the page again.
    pub fn discard(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let ctrl = t.ctrl.take();
        let pane = std::mem::take(&mut t.pane);
        t.wv = None;
        t.shown = false;
        t.creating = false;
        t.loading = false;
        t.asleep = false;
        t.back = false;
        t.fwd = false;
        unsafe {
            if let Some(c) = ctrl {
                let _ = c.Close();
            }
            if !pane.is_invalid() {
                let _ = DestroyWindow(pane);
            }
        }
    }

    /// Runs every 20 seconds: suspend hidden tabs, unload long-idle ones, and
    /// write the session if it changed.
    pub fn housekeeping(&mut self) {
        let t0 = now();
        let mut suspend = Vec::new();
        let mut drop = Vec::new();
        for t in &mut self.tabs {
            let Some(wv) = t.wv.clone() else { continue };
            if t.shown || t.loading {
                continue;
            }
            let idle = t0.saturating_sub(t.used);
            if idle > DISCARD_MS {
                drop.push((t.id, wv));
            } else if idle > SUSPEND_MS && !t.asleep {
                t.asleep = true;
                suspend.push(wv);
            }
        }
        unsafe {
            for wv in suspend {
                if let Ok(wv) = wv.cast::<ICoreWebView2_3>() {
                    let _ = wv.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
                }
            }
            for (id, wv) in drop {
                // Never unload something the user can hear.
                let mut playing = BOOL(0);
                if let Ok(wv) = wv.cast::<ICoreWebView2_8>() {
                    let _ = wv.IsDocumentPlayingAudio(&mut playing);
                }
                if !playing.as_bool() {
                    self.discard(id);
                }
            }
        }
        if app().dirty {
            app().save_session();
        }
        app().tick_sync();
        self.repaint();
    }
}

fn on_controller(id: u32, ctrl: Option<ICoreWebView2Controller>) {
    let a = app();
    let Some(ctrl) = ctrl else {
        if let Some(t) = win_of(id).and_then(|w| w.tab(id)) {
            t.creating = false;
        }
        return;
    };
    // The tab may have been closed, or unloaded, while the engine started.
    let pane: HWND = win_of(id).and_then(|w| w.tab(id)).map(|t| t.pane).unwrap_or_default();
    if pane.is_invalid() {
        unsafe {
            let _ = ctrl.Close();
        }
        return;
    }
    let bg = a.pal.card;
    let env = a.env.clone();
    unsafe {
        let Ok(wv) = ctrl.CoreWebView2() else { return };
        let _ = ctrl.SetIsVisible(false);
        if let Ok(c2) = ctrl.cast::<ICoreWebView2Controller2>() {
            // Match the shell so a loading page never flashes white.
            let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: (bg >> 16) as u8,
                G: (bg >> 8) as u8,
                B: bg as u8,
            });
        }
        if let Ok(s) = wv.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            let _ = s.SetIsPasswordAutosaveEnabled(true);
            let _ = s.SetIsGeneralAutofillEnabled(true);
        }
        let mut tok = 0i64;

        let _ = wv.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |wv, _| {
                let Some(w) = win_of(id) else { return Ok(()) };
                if let Some(wv) = wv {
                    let url = string(|p| wv.Source(p));
                    if let Some(t) = w.tab(id)
                        && !url.is_empty()
                        && url != "about:blank"
                    {
                        if let Some(st) = app().store.as_ref() {
                            st.visit(&url, &t.title);
                        }
                        t.url = url;
                    }
                }
                app().dirty = true;
                if w.active() == Some(id) {
                    w.sync_edit();
                }
                w.repaint();
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |wv, _| {
                let Some(w) = win_of(id) else { return Ok(()) };
                if let Some(wv) = wv {
                    let title = string(|p| wv.DocumentTitle(p));
                    if let Some(t) = w.tab(id) {
                        t.title = if title == "about:blank" { String::new() } else { title };
                        if let Some(st) = app().store.as_ref() {
                            st.set_title(&t.url, &t.title);
                        }
                    }
                }
                app().dirty = true;
                if w.active() == Some(id) {
                    w.sync_title();
                }
                w.repaint();
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(w) = win_of(id) else { return Ok(()) };
                let nav = args.map(|args| string(|p| args.Uri(p))).unwrap_or_default();
                if let Some(t) = w.tab(id) {
                    t.loading = true;
                    t.blocked = 0;
                    t.nav = nav.encode_utf16().collect();
                }
                w.start_anim();
                w.repaint();
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |wv, args| {
                let Some(w) = win_of(id) else { return Ok(()) };
                if let Some(t) = w.tab(id) {
                    t.loading = false;
                }
                w.repaint();
                // Only a page that really arrived may set the tab's icon.
                let mut ok = BOOL(0);
                if let Some(args) = args {
                    let _ = args.IsSuccess(&mut ok);
                }
                if let Some(wv) = wv.filter(|_| ok.as_bool()) {
                    fetch_icon(id, &wv);
                }
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |wv, _| {
                let Some(w) = win_of(id) else { return Ok(()) };
                if let Some(wv) = wv {
                    let (mut b, mut f) = (BOOL(0), BOOL(0));
                    let _ = wv.CanGoBack(&mut b);
                    let _ = wv.CanGoForward(&mut f);
                    if let Some(t) = w.tab(id) {
                        t.back = b.as_bool();
                        t.fwd = f.as_bool();
                    }
                }
                w.repaint();
                Ok(())
            })),
            &mut tok,
        );

        // Links that want a new window open as a tab. The new tab adopts the
        // request, so window.opener and sign-in popups keep working, and it
        // stays in the opener's account profile and group.
        let _ = wv.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(w) = win_of(id) else { return Ok(()) };
                let Some(args) = args else { return Ok(()) };
                let deferral = args.GetDeferral()?;
                let (space, profile) = w.tab(id).map(|t| (t.space, t.profile)).unwrap_or((w.cur, 0));
                let new = w.push_tab(space, String::new());
                if let Some(t) = w.tab(new) {
                    t.profile = profile;
                    t.adopt = Some((args, deferral));
                }
                w.ensure_webview(new);
                post(new, CMD_ACTIVATE, new as isize);
                Ok(())
            })),
            &mut tok,
        );

        // Site icons. The handler asks the engine for the icon as a PNG and
        // keeps it for the site, so sleeping tabs and later sessions have it.
        if let Ok(wv15) = wv.cast::<ICoreWebView2_15>() {
            let _ = wv15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |wv, _| {
                    // Mid-navigation the icon may belong to a page that never
                    // arrives (a download, a redirect); wait for it to land.
                    let loading = win_of(id).and_then(|w| w.tab(id)).is_none_or(|t| t.loading);
                    if let Some(wv) = wv.filter(|_| !loading) {
                        fetch_icon(id, &wv);
                    }
                    Ok(())
                })),
                &mut tok,
            );
        }

        // Downloads stay the engine's job, list and safety checks included;
        // the shell only watches them for its progress button.
        if let Ok(wv4) = wv.cast::<ICoreWebView2_4>() {
            let _ = wv4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        track_download(args.DownloadOperation()?);
                    }
                    Ok(())
                })),
                &mut tok,
            );
        }

        // The history and bookmarks pages ask the shell to change their data.
        // Only a wisp: page is listened to; a website's messages are ignored.
        let _ = wv.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let ours = win_of(id).and_then(|w| w.tab(id)).is_some_and(|t| t.url.starts_with("wisp:"));
                let Some(st) = app().store.as_ref().filter(|_| ours) else { return Ok(()) };
                let msg = string(|p| args.TryGetWebMessageAsString(p));
                if msg == "clear-history" {
                    st.clear_history();
                    post(id, CMD_REFRESH, id as isize);
                } else if let Some(url) = msg.strip_prefix("forget:") {
                    st.delete_history(url);
                } else if let Some(url) = msg.strip_prefix("unbookmark:") {
                    st.delete_bookmark(url);
                    post(id, CMD_SYNC, 0);
                }
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                post(id, CMD_CLOSE_TAB, id as isize);
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| {
                if let Some(wv) = wv {
                    let mut on = BOOL(0);
                    let _ = wv.ContainsFullScreenElement(&mut on);
                    post(id, CMD_FULLSCREEN, on.as_bool() as isize);
                }
                Ok(())
            })),
            &mut tok,
        );

        let _ = wv.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(0);
                    let _ = args.ProcessFailedKind(&mut kind);
                    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                        post(id, CMD_DISCARD, id as isize);
                    }
                }
                Ok(())
            })),
            &mut tok,
        );

        // Ad and tracker blocking: every request is checked by the assembly
        // matcher before it leaves the machine.
        let _ = wv.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        let _ = wv.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let a = app();
                if !a.adblock || a.table.is_empty() {
                    return Ok(());
                }
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                if uri.is_null() {
                    return Ok(());
                }
                let len = PCWSTR(uri.0).len();
                let hit = asm::wisp_url_blocked(uri.0, len, a.table.as_ptr(), a.table.len()) != 0;
                let mut block = hit;
                let w = if hit { win_of(id) } else { None };
                if let Some(t) = w.and_then(|w| w.tab(id)) {
                    // A page the user navigated to on purpose is never blocked.
                    block = t.nav.as_slice() != core::slice::from_raw_parts(uri.0, len);
                }
                CoTaskMemFree(Some(uri.0 as *const _));
                if block && let Some(env) = &env {
                    let resp = env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&resp)?;
                    if let Some(w) = win_of(id) {
                        if let Some(t) = w.tab(id) {
                            t.blocked += 1;
                        }
                        w.repaint();
                    }
                }
                Ok(())
            })),
            &mut tok,
        );

        let _ = ctrl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND(0);
                args.KeyEventKind(&mut kind)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    let mut vk = 0u32;
                    args.VirtualKey(&mut vk)?;
                    if let Some((cmd, arg)) = key_cmd(vk) {
                        args.SetHandled(true)?;
                        post(id, cmd, arg);
                    }
                }
                Ok(())
            })),
            &mut tok,
        );

        // Clicking into the other half of a split makes it the active tab.
        let _ = ctrl.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                if let Some(w) = win_of(id)
                    && w.active() != Some(id)
                    && matches!(w.split, Some((l, r)) if l == id || r == id)
                {
                    post(id, CMD_ACTIVATE, id as isize);
                }
                Ok(())
            })),
            &mut tok,
        );

        let profile = win_of(id).and_then(|w| w.tab(id)).map(|t| t.profile).unwrap_or(0);
        a.load_extensions(profile, &wv);

        let Some(w) = win_of(id) else { return };
        let Some(t) = w.tab(id) else { return };
        t.creating = false;
        t.ctrl = Some(ctrl);
        t.wv = Some(wv.clone());
        t.shown = false;
        // Force the next layout to size the page to its pane.
        t.pane_shape_reset();
        match t.adopt.take() {
            Some((args, deferral)) => {
                let _ = args.SetNewWindow(&wv);
                let _ = args.SetHandled(true);
                let _ = deferral.Complete();
            }
            None => load(&wv, &t.url.clone()),
        }
        w.layout();
        if w.active() == Some(id) && !w.edit_focused {
            w.focus_page();
        }
        w.repaint();
    }
}
