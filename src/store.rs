//! Bookmarks and history, kept in one small SQLite file, plus importers that
//! read other browsers' own files.
//!
//! Importing only ever reads. Each source database is copied to a temporary
//! file first, because browsers keep theirs locked while running. Passwords
//! and cookies are never touched.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, params};

pub struct Store {
    db: Connection,
}

pub struct Imported {
    pub browser: &'static str,
    pub bookmarks: usize,
    pub history: usize,
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Milliseconds, so two edits a moment apart on different PCs still order.
pub fn unix_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// An account another device added or removed, found while syncing.
pub struct RemoteAccount {
    pub email: String,
    pub url: String,
    pub ts: i64,
    pub removed: bool,
}

fn web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Merge rule for history rows that already exist: keep the larger visit
/// count and the later visit, and fill in a missing title.
const UPSERT: &str = "ON CONFLICT(url) DO UPDATE SET visits = max(visits, excluded.visits), \
     last = max(last, excluded.last), title = CASE WHEN title = '' THEN excluded.title ELSE title END";

impl Store {
    pub fn open(dir: &Path) -> Option<Self> {
        let db = Connection::open(dir.join("wisp.db")).ok()?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA cache_size = -400;
             CREATE TABLE IF NOT EXISTS history(
                 url TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT '',
                 visits INTEGER NOT NULL DEFAULT 1, last INTEGER NOT NULL) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS history_last ON history(last DESC);
             CREATE TABLE IF NOT EXISTS bookmarks(
                 id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '',
                 folder TEXT NOT NULL DEFAULT '', added INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS tombs(
                 kind TEXT NOT NULL, key TEXT NOT NULL, ts INTEGER NOT NULL, PRIMARY KEY(kind, key)) WITHOUT ROWID;",
        )
        .ok()?;
        Some(Self { db })
    }

    // ---- history ------------------------------------------------------------

    pub fn visit(&self, url: &str, title: &str) {
        if !web(url) {
            return;
        }
        let _ = self.db.execute(
            "INSERT INTO history(url, title, visits, last) VALUES(?1, ?2, 1, ?3)
             ON CONFLICT(url) DO UPDATE SET visits = visits + 1, last = excluded.last",
            params![url, title, unix_now()],
        );
    }

    pub fn set_title(&self, url: &str, title: &str) {
        if web(url) && !title.is_empty() {
            let _ = self.db.execute("UPDATE history SET title = ?2 WHERE url = ?1", params![url, title]);
            let _ = self.db.execute("UPDATE bookmarks SET title = ?2 WHERE url = ?1 AND title = ''", params![url, title]);
        }
    }

    /// Most visited address whose host starts with what was typed, written the
    /// way the user is typing it (no scheme, no "www." unless they typed it).
    pub fn suggest(&self, typed: &str) -> Option<String> {
        let t = typed.to_ascii_lowercase();
        let url: String = self
            .db
            .query_row(
                "SELECT url FROM history
                 WHERE url LIKE 'https://' || ?1 || '%' OR url LIKE 'https://www.' || ?1 || '%'
                    OR url LIKE 'http://' || ?1 || '%'
                 ORDER BY visits DESC, last DESC LIMIT 1",
                params![t],
                |r| r.get(0),
            )
            .ok()?;
        let rest = url.split_once("://")?.1;
        let rest = if t.starts_with("www.") { rest } else { rest.strip_prefix("www.").unwrap_or(rest) };
        // Complete to the site unless they have started on a path.
        let rest = if t.contains('/') { rest } else { rest.split('/').next()? };
        let lower = rest.to_ascii_lowercase();
        (lower.starts_with(&t) && lower.len() > t.len()).then(|| format!("{typed}{}", &rest[t.len()..]))
    }

    pub fn recent(&self, limit: usize) -> Vec<(String, String, i64)> {
        let Ok(mut q) = self.db.prepare("SELECT url, title, last FROM history ORDER BY last DESC LIMIT ?1") else {
            return Vec::new();
        };
        q.query_map(params![limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    pub fn delete_history(&self, url: &str) {
        let _ = self.db.execute("DELETE FROM history WHERE url = ?1", params![url]);
    }

    pub fn clear_history(&self) {
        let _ = self.db.execute("DELETE FROM history", []);
    }

    // ---- bookmarks ----------------------------------------------------------

    pub fn bookmarks(&self) -> Vec<(String, String, String)> {
        let Ok(mut q) = self.db.prepare("SELECT url, title, folder FROM bookmarks ORDER BY folder, added DESC, id DESC")
        else {
            return Vec::new();
        };
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.db.query_row("SELECT 1 FROM bookmarks WHERE url = ?1", params![url], |_| Ok(())).is_ok()
    }

    /// Returns whether the page is bookmarked afterwards.
    pub fn toggle_bookmark(&self, url: &str, title: &str) -> bool {
        if self.is_bookmarked(url) {
            self.delete_bookmark(url);
            return false;
        }
        let _ = self.db.execute("DELETE FROM tombs WHERE kind = 'B' AND key = ?1", params![url]);
        self.db
            .execute("INSERT INTO bookmarks(url, title, added) VALUES(?1, ?2, ?3)", params![url, title, unix_ms()])
            .is_ok()
    }

    pub fn delete_bookmark(&self, url: &str) {
        let _ = self.db.execute("DELETE FROM bookmarks WHERE url = ?1", params![url]);
        // Remember the removal, so sync does not bring the bookmark back.
        self.set_tomb("B", url, unix_ms());
    }

    // ---- sync ---------------------------------------------------------------
    //
    // Each PC writes one file of its own into the shared folder and only ever
    // reads the others', so OneDrive or Dropbox never sees two writers on one
    // file. Removals travel as tombstones; for any item the newest change wins.

    pub fn tomb(&self, kind: &str, key: &str) -> i64 {
        self.db
            .query_row("SELECT ts FROM tombs WHERE kind = ?1 AND key = ?2", params![kind, key], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn set_tomb(&self, kind: &str, key: &str, ts: i64) {
        let _ = self.db.execute(
            "INSERT INTO tombs(kind, key, ts) VALUES(?1, ?2, ?3)
             ON CONFLICT(kind, key) DO UPDATE SET ts = max(ts, excluded.ts)",
            params![kind, key, ts],
        );
    }

    pub fn clear_tomb(&self, kind: &str, key: &str) {
        let _ = self.db.execute("DELETE FROM tombs WHERE kind = ?1 AND key = ?2", params![kind, key]);
    }

    /// Merge every other device's file into this database, then rewrite our
    /// own. Bookmarks are applied here; account changes are handed back.
    pub fn sync(&self, dir: &Path, device: &str, accounts: &[(String, String, i64)]) -> Vec<RemoteAccount> {
        let mine = format!("wisp-{device}.txt");
        let mut remote = Vec::new();
        let files = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
        let _ = self.db.execute_batch("BEGIN");
        for f in files {
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if !name.starts_with("wisp-") || !name.ends_with(".txt") || name == mine {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            for line in text.lines() {
                let p: Vec<&str> = line.split('\t').collect();
                let ts = p.get(1).and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
                match p.as_slice() {
                    ["B", _, url, folder, title] if web(url) => {
                        if ts > self.tomb("B", url) {
                            let _ = self.db.execute(
                                "INSERT OR IGNORE INTO bookmarks(url, title, folder, added) VALUES(?1, ?2, ?3, ?4)",
                                params![url, title, folder, ts],
                            );
                        }
                    }
                    ["X", _, url] => {
                        let _ = self.db.execute("DELETE FROM bookmarks WHERE url = ?1 AND added <= ?2", params![url, ts]);
                        if !self.is_bookmarked(url) {
                            self.set_tomb("B", url, ts);
                        }
                    }
                    ["A", _, email, url] => {
                        remote.push(RemoteAccount { email: email.to_string(), url: url.to_string(), ts, removed: false })
                    }
                    ["Y", _, email] => {
                        remote.push(RemoteAccount { email: email.to_string(), url: String::new(), ts, removed: true })
                    }
                    _ => {}
                }
            }
        }
        let _ = self.db.execute_batch("COMMIT");

        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut out = String::new();
        if let Ok(mut q) = self.db.prepare("SELECT added, url, folder, title FROM bookmarks ORDER BY url") {
            let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)));
            for (ts, url, folder, title) in rows.map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default() {
                let _ = writeln!(out, "B\t{ts}\t{url}\t{}\t{}", clean(&folder), clean(&title));
            }
        }
        if let Ok(mut q) = self.db.prepare("SELECT kind, ts, key FROM tombs ORDER BY kind, key") {
            let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)));
            for (kind, ts, key) in rows.map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default() {
                let _ = writeln!(out, "{}\t{ts}\t{key}", if kind == "B" { "X" } else { "Y" });
            }
        }
        for (email, url, ts) in accounts {
            let _ = writeln!(out, "A\t{ts}\t{email}\t{url}");
        }
        // Only touch the file when something changed, so the sync client is
        // not kept busy re-uploading it.
        let path = dir.join(&mine);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(out.as_str()) {
            let tmp = dir.join(format!("{mine}.tmp"));
            if std::fs::write(&tmp, &out).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
        remote
    }

    // ---- importing ----------------------------------------------------------

    /// Copy another browser's database (and its write-ahead log) somewhere we
    /// can open it without fighting that browser for the lock.
    fn snapshot(src: &Path) -> Option<PathBuf> {
        if !src.is_file() {
            return None;
        }
        let dst = std::env::temp_dir().join(format!("wisp-import-{}.db", std::process::id()));
        Self::discard(&dst);
        std::fs::copy(src, &dst).ok()?;
        let wal = PathBuf::from(format!("{}-wal", src.display()));
        if wal.is_file() {
            let _ = std::fs::copy(wal, format!("{}-wal", dst.display()));
        }
        Some(dst)
    }

    fn discard(copy: &Path) {
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", copy.display()));
        }
    }

    /// Run `sql` with the copied database attached as `src`.
    fn with_attached(&self, file: &Path, sql: &str, label: &str) -> usize {
        let Some(copy) = Self::snapshot(file) else { return 0 };
        let mut n = 0;
        if self.db.execute("ATTACH DATABASE ?1 AS src", params![copy.to_string_lossy()]).is_ok() {
            n = self.db.execute(sql, params![label, unix_now()]).unwrap_or(0);
            let _ = self.db.execute("DETACH DATABASE src", []);
        }
        Self::discard(&copy);
        n
    }

    /// One Chromium profile folder: a JSON `Bookmarks` file and a SQLite
    /// `History` file. SQLite's own JSON reader walks the bookmark tree.
    fn chromium_profile(&self, dir: &Path, label: &str) -> (usize, usize) {
        let mut marks = 0;
        if let Ok(json) = std::fs::read_to_string(dir.join("Bookmarks")) {
            marks = self
                .db
                .execute(
                    "INSERT OR IGNORE INTO bookmarks(url, title, folder, added)
                     SELECT json_extract(j.value, '$.url'), coalesce(json_extract(j.value, '$.name'), ''), ?2, ?3
                     FROM json_tree(?1) AS j
                     WHERE j.type = 'object' AND json_extract(j.value, '$.type') = 'url'
                       AND json_extract(j.value, '$.url') LIKE 'http%'",
                    params![json, label, unix_now()],
                )
                .unwrap_or(0);
        }
        // Chromium counts microseconds from 1601.
        let hist = self.with_attached(
            &dir.join("History"),
            &format!(
                "INSERT INTO history(url, title, visits, last)
                 SELECT url, coalesce(title, ''), max(visit_count, 1), last_visit_time / 1000000 - 11644473600
                 FROM src.urls WHERE url LIKE 'http%' AND hidden = 0 AND ?1 <> '' AND ?2 > 0
                 ORDER BY last_visit_time DESC LIMIT 20000 {UPSERT}"
            ),
            label,
        );
        (marks, hist)
    }

    fn firefox_profile(&self, dir: &Path, label: &str) -> (usize, usize) {
        let places = dir.join("places.sqlite");
        let marks = self.with_attached(
            &places,
            "INSERT OR IGNORE INTO bookmarks(url, title, folder, added)
             SELECT p.url, coalesce(b.title, p.title, ''), ?1, ?2
             FROM src.moz_bookmarks b JOIN src.moz_places p ON b.fk = p.id
             WHERE b.type = 1 AND p.url LIKE 'http%'",
            label,
        );
        let hist = self.with_attached(
            &places,
            &format!(
                "INSERT INTO history(url, title, visits, last)
                 SELECT url, coalesce(title, ''), max(visit_count, 1), coalesce(last_visit_date, 0) / 1000000
                 FROM src.moz_places WHERE url LIKE 'http%' AND visit_count > 0 AND ?1 <> '' AND ?2 > 0
                 ORDER BY last_visit_date DESC LIMIT 20000 {UPSERT}"
            ),
            label,
        );
        (marks, hist)
    }

    /// Import from every supported browser found on this machine.
    pub fn import_all(&self) -> Vec<Imported> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        let subdirs = |p: &Path| -> Vec<PathBuf> {
            std::fs::read_dir(p).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
        };

        // Arc installs as a packaged app, under a folder with a hashed suffix.
        let arc = subdirs(&local.join("Packages"))
            .into_iter()
            .find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("TheBrowserCompany.Arc")))
            .map(|p| p.join("LocalCache/Local/Arc/User Data"))
            .unwrap_or_default();
        let chromium: [(&'static str, PathBuf); 6] = [
            ("Chrome", local.join("Google/Chrome/User Data")),
            ("Edge", local.join("Microsoft/Edge/User Data")),
            ("Brave", local.join("BraveSoftware/Brave-Browser/User Data")),
            ("Vivaldi", local.join("Vivaldi/User Data")),
            ("Opera", roaming.join("Opera Software/Opera Stable")),
            ("Arc", arc),
        ];

        let mut out = Vec::new();
        for (browser, base) in chromium {
            if base.as_os_str().is_empty() || !base.is_dir() {
                continue;
            }
            // Profiles are "Default" and "Profile N"; Opera keeps one at the root.
            let mut profiles: Vec<PathBuf> = subdirs(&base)
                .into_iter()
                .filter(|p| p.join("Bookmarks").is_file() || p.join("History").is_file())
                .collect();
            if base.join("Bookmarks").is_file() || base.join("History").is_file() {
                profiles.push(base.clone());
            }
            let (mut b, mut h) = (0, 0);
            for p in &profiles {
                let (pb, ph) = self.chromium_profile(p, browser);
                b += pb;
                h += ph;
            }
            if !profiles.is_empty() {
                out.push(Imported { browser, bookmarks: b, history: h });
            }
        }

        let profiles: Vec<PathBuf> = subdirs(&roaming.join("Mozilla/Firefox/Profiles"))
            .into_iter()
            .filter(|p| p.join("places.sqlite").is_file())
            .collect();
        if !profiles.is_empty() {
            let (mut b, mut h) = (0, 0);
            for p in &profiles {
                let (pb, ph) = self.firefox_profile(p, "Firefox");
                b += pb;
                h += ph;
            }
            out.push(Imported { browser: "Firefox", bookmarks: b, history: h });
        }
        out
    }
}

// ---- pages ------------------------------------------------------------------

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn host(url: &str) -> &str {
    url.split_once("://").map(|x| x.1).unwrap_or(url).split('/').next().unwrap_or("")
}

const PAGE_HEAD: &str = r#"<!doctype html><meta charset=utf-8><style>
:root{color-scheme:dark light;--bg:#1b1c20;--card:#25272c;--key:#32353b;--text:#e8e9ec;--dim:#8b9099;--acc:#5b8def}
@media(prefers-color-scheme:light){:root{--bg:#edeff2;--card:#fff;--key:#e0e3e8;--text:#1e2024;--dim:#6c727c}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:14px/1.5 "Segoe UI Variable Text","Segoe UI",sans-serif;padding:clamp(16px,5vw,56px)}
.wrap{max-width:860px;margin:0 auto}
header{display:flex;gap:12px;align-items:center;flex-wrap:wrap;margin-bottom:20px}
h1{font-size:22px;font-weight:600;margin:0;flex:1}
h2{font-size:12px;letter-spacing:.08em;text-transform:uppercase;color:var(--dim);margin:22px 0 8px 16px;font-weight:600}
input{font:inherit;color:inherit;background:var(--card);border:0;outline:0;border-radius:999px;padding:8px 16px;min-width:min(100%,260px)}
input:focus{box-shadow:0 0 0 2px var(--acc)}
button{font:inherit;color:inherit;background:var(--key);border:0;border-radius:999px;padding:8px 16px;cursor:pointer}
button:hover{filter:brightness(1.15)}
.row{display:flex;align-items:center;gap:12px;padding:5px 5px 5px 16px;border-radius:999px;min-height:40px}
.row:hover{background:var(--card)}
.row a{color:inherit;text-decoration:none;flex:1;min-width:0;display:flex;gap:10px;align-items:baseline}
.row b{font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.row span{color:var(--dim);font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex-shrink:2}
.row time{color:var(--dim);font-size:12px;white-space:nowrap}
.row button{width:30px;height:30px;padding:0;opacity:0;flex:none}
.row:hover button{opacity:1}
.empty{color:var(--dim);padding:40px 16px}
</style>
<script>
const send=m=>chrome.webview.postMessage(m);
function filter(q){q=q.toLowerCase();for(const r of document.querySelectorAll('.row'))r.hidden=!r.textContent.toLowerCase().includes(q)}
</script>"#;

impl Store {
    pub fn history_page(&self) -> String {
        let rows = self.recent(1500);
        let mut s = String::from(PAGE_HEAD);
        s.push_str("<title>History</title><div class=wrap><header><h1>History</h1><input placeholder=\"Search history\" oninput=\"filter(this.value)\" autofocus><button onclick=\"if(confirm('Clear all history?'))send('clear-history')\">Clear all</button></header>");
        if rows.is_empty() {
            s.push_str("<div class=empty>Nothing here yet. Pages you visit will show up here.</div>");
        }
        let now = unix_now();
        let mut day = i64::MIN;
        for (url, title, last) in rows {
            let ago = (now - last).max(0) / 86400;
            if ago != day {
                day = ago;
                let label = match ago {
                    0 => "Today".to_string(),
                    1 => "Yesterday".to_string(),
                    n if n < 60 => format!("{n} days ago"),
                    n => format!("{} months ago", n / 30),
                };
                let _ = write!(s, "<h2>{label}</h2>");
            }
            let shown = if title.is_empty() { url.as_str() } else { title.as_str() };
            let _ = write!(
                s,
                "<div class=row><a href=\"{u}\"><b>{t}</b><span>{h}</span></a><button title=Remove onclick=\"send('forget:'+this.dataset.u);this.parentNode.remove()\" data-u=\"{u}\">&#x2715;</button></div>",
                u = esc(&url),
                t = esc(shown),
                h = esc(host(&url)),
            );
        }
        s.push_str("</div>");
        s
    }

    pub fn bookmarks_page(&self) -> String {
        let rows = self.bookmarks();
        let mut s = String::from(PAGE_HEAD);
        s.push_str("<title>Bookmarks</title><div class=wrap><header><h1>Bookmarks</h1><input placeholder=\"Search bookmarks\" oninput=\"filter(this.value)\" autofocus></header>");
        if rows.is_empty() {
            s.push_str("<div class=empty>No bookmarks yet. Press Ctrl+D on a page, or click the star in the address bar.</div>");
        }
        let mut folder: Option<String> = None;
        for (url, title, f) in rows {
            if folder.as_deref() != Some(f.as_str()) {
                let _ = write!(s, "<h2>{}</h2>", if f.is_empty() { "Saved here".to_string() } else { format!("From {}", esc(&f)) });
                folder = Some(f);
            }
            let shown = if title.is_empty() { url.as_str() } else { title.as_str() };
            let _ = write!(
                s,
                "<div class=row><a href=\"{u}\"><b>{t}</b><span>{h}</span></a><button title=Remove onclick=\"send('unbookmark:'+this.dataset.u);this.parentNode.remove()\" data-u=\"{u}\">&#x2715;</button></div>",
                u = esc(&url),
                t = esc(shown),
                h = esc(host(&url)),
            );
        }
        s.push_str("</div>");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wisp-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn history_and_suggest() {
        let d = temp("hist");
        let s = Store::open(&d).unwrap();
        s.visit("https://www.youtube.com/watch?v=1", "Video");
        s.visit("https://www.youtube.com/", "YouTube");
        s.visit("https://www.youtube.com/", "YouTube");
        s.visit("https://yourbank.example/", "Bank");
        s.visit("about:blank", "");
        assert_eq!(s.recent(10).len(), 3);
        assert_eq!(s.suggest("you").as_deref(), Some("youtube.com"));
        assert_eq!(s.suggest("YOU").as_deref(), Some("YOUtube.com"));
        assert_eq!(s.suggest("your").as_deref(), Some("yourbank.example"));
        assert_eq!(s.suggest("youtube.com/w").as_deref(), Some("youtube.com/watch?v=1"));
        assert_eq!(s.suggest("www.you").as_deref(), Some("www.youtube.com"));
        assert_eq!(s.suggest("zzz"), None);
        assert_eq!(s.suggest("youtube.com"), None);
        s.delete_history("https://yourbank.example/");
        assert_eq!(s.suggest("your"), None);
        s.clear_history();
        assert!(s.recent(10).is_empty());
    }

    #[test]
    fn bookmarks_toggle() {
        let d = temp("marks");
        let s = Store::open(&d).unwrap();
        assert!(s.toggle_bookmark("https://a.example/", "A"));
        assert!(s.is_bookmarked("https://a.example/"));
        assert!(!s.toggle_bookmark("https://a.example/", "A"));
        assert!(s.bookmarks().is_empty());
    }

    #[test]
    fn sync_between_two_devices() {
        let (da, db, shared) = (temp("sync-a"), temp("sync-b"), temp("sync-shared"));
        let (a, b) = (Store::open(&da).unwrap(), Store::open(&db).unwrap());
        let pause = || std::thread::sleep(std::time::Duration::from_millis(3));
        let round = |n: usize| {
            for _ in 0..n {
                a.sync(&shared, "A", &[]);
                b.sync(&shared, "B", &[]);
            }
        };

        // An addition on A reaches B.
        assert!(a.toggle_bookmark("https://one.example/", "One"));
        round(1);
        assert!(b.is_bookmarked("https://one.example/"));
        assert_eq!(b.bookmarks()[0].1, "One");

        // Both add different things; both end up with both.
        a.toggle_bookmark("https://two.example/", "Two");
        b.toggle_bookmark("https://three.example/", "Three");
        round(2);
        assert_eq!(a.bookmarks().len(), 3);
        assert_eq!(b.bookmarks().len(), 3);

        // A removal on B reaches A and does not bounce back.
        pause();
        b.delete_bookmark("https://one.example/");
        round(3);
        assert!(!a.is_bookmarked("https://one.example/"));
        assert!(!b.is_bookmarked("https://one.example/"));
        assert_eq!(a.bookmarks().len(), 2);

        // Adding it again later beats the old removal, on both sides.
        pause();
        assert!(a.toggle_bookmark("https://one.example/", "One again"));
        round(3);
        assert!(a.is_bookmarked("https://one.example/"));
        assert!(b.is_bookmarked("https://one.example/"));

        // Accounts are handed back to the caller, removals included.
        a.set_tomb("A", "gone@example.com", 50);
        a.sync(&shared, "A", &[("me@example.com".into(), "https://mail.example/".into(), 100)]);
        let seen = b.sync(&shared, "B", &[]);
        assert!(seen.iter().any(|r| r.email == "me@example.com" && r.ts == 100 && !r.removed));
        assert!(seen.iter().any(|r| r.email == "gone@example.com" && r.removed));

        // Settled: another round changes no file.
        round(2);
        let before = std::fs::read_to_string(shared.join("wisp-A.txt")).unwrap();
        round(2);
        assert_eq!(before, std::fs::read_to_string(shared.join("wisp-A.txt")).unwrap());
    }

    #[test]
    fn imports_chromium_and_firefox_formats() {
        let d = temp("import");
        let s = Store::open(&d).unwrap();

        // A Chromium profile, built the way Chromium writes it.
        let chrome = d.join("chrome");
        std::fs::create_dir_all(&chrome).unwrap();
        std::fs::write(
            chrome.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"children":[
                {"name":"Rust","type":"url","url":"https://www.rust-lang.org/"},
                {"name":"Folder","type":"folder","children":[
                    {"name":"Nested <b>","type":"url","url":"https://nested.example/a?b=1"},
                    {"name":"Script","type":"url","url":"javascript:alert(1)"}]}],
              "name":"Bookmarks bar","type":"folder"},
              "other":{"children":[],"name":"Other","type":"folder"}},"version":1}"#,
        )
        .unwrap();
        let h = Connection::open(chrome.join("History")).unwrap();
        h.execute_batch(
            "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, typed_count INTEGER, last_visit_time INTEGER, hidden INTEGER);
             INSERT INTO urls VALUES(1,'https://news.example/','News',7,0,13350000000000000,0);
             INSERT INTO urls VALUES(2,'chrome://settings/','Settings',3,0,13350000000000000,0);
             INSERT INTO urls VALUES(3,'https://hidden.example/','Hidden',1,0,13350000000000000,1);",
        )
        .unwrap();
        drop(h);
        assert_eq!(s.chromium_profile(&chrome, "Chrome"), (2, 1));

        // A Firefox profile.
        let fx = d.join("firefox");
        std::fs::create_dir_all(&fx).unwrap();
        let p = Connection::open(fx.join("places.sqlite")).unwrap();
        p.execute_batch(
            "CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, title TEXT);
             INSERT INTO moz_places VALUES(1,'https://mozilla.example/','Mozilla',4,1700000000000000);
             INSERT INTO moz_places VALUES(2,'place:sort=8','Most Visited',0,NULL);
             INSERT INTO moz_places VALUES(3,'https://news.example/','News again',2,1700000000000000);
             INSERT INTO moz_bookmarks VALUES(1,1,1,'Mozilla mark');
             INSERT INTO moz_bookmarks VALUES(2,1,2,'Smart folder');
             INSERT INTO moz_bookmarks VALUES(3,2,NULL,'A folder');",
        )
        .unwrap();
        drop(p);
        assert_eq!(s.firefox_profile(&fx, "Firefox"), (1, 2));

        let marks = s.bookmarks();
        assert_eq!(marks.len(), 3);
        assert!(marks.iter().any(|m| m.0 == "https://nested.example/a?b=1" && m.2 == "Chrome"));
        assert!(marks.iter().all(|m| m.0.starts_with("http")));
        // The page seen in both browsers is one row, with the larger count.
        let hist = s.recent(10);
        assert_eq!(hist.len(), 2);
        assert_eq!(s.suggest("news").as_deref(), Some("news.example"));
        // Importing twice adds nothing.
        assert_eq!(s.chromium_profile(&chrome, "Chrome").0, 0);
        assert_eq!(s.bookmarks().len(), 3);
        // Titles with markup are escaped on the page.
        assert!(s.bookmarks_page().contains("Nested &lt;b&gt;"));
        assert!(!s.bookmarks_page().contains("Nested <b>"));
    }

    /// Reads the browsers actually installed on this machine into a throwaway
    /// database and prints only how many rows each gave. Run by hand:
    /// `cargo test real_import -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_import() {
        let d = temp("real");
        let s = Store::open(&d).unwrap();
        for f in s.import_all() {
            println!("{:8} {:6} bookmarks {:6} history", f.browser, f.bookmarks, f.history);
        }
        println!("total: {} bookmarks, {} history rows", s.bookmarks().len(), s.recent(1_000_000).len());
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }
}
