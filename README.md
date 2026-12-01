# Wisp

A web browser for Windows that is 1.6 MB.

**[Download wisp.exe](https://github.com/CodingRule/wisp/releases/latest/download/wisp.exe)** · [Website](https://codingrule.github.io/wisp/) · [All releases](https://github.com/CodingRule/wisp/releases)

There is nothing to install: download the file and run it. It is not code-signed yet, so Windows may show a warning the first time.

![The Wisp window showing its own website: tabs and accounts down the left, a rounded address bar, the page beside them](site/src/assets/wisp-window.png)

Wisp is a native shell, written in Rust with an assembly ad-block matcher, around the WebView2 engine that Windows already ships. It bundles no engine of its own, which is why it is small, and it draws its own interface, which is why it opens at once.

## Numbers

Measured on one Windows 11 PC with the release build. Your machine will differ.

| | Wisp |
|---|---|
| Program size | 1,628,672 bytes (945,498 zipped), v0.1.4 |
| Launch to window | 74 to 90 ms warm, 240 ms first run |
| Memory at rest, one empty tab | 9 to 15 MB, no engine process running |
| One article open | about 14 MB shell + 226 MB engine |

The last row is the honest one. Pages render in WebView2, which is Chromium, so an open page costs what Chromium costs. What Wisp controls is everything around the page: an empty tab starts no engine at all, hidden tabs are suspended after 3 minutes and unloaded after 20.

## What it does

- **Tabs down the side.** The sidebar folds to icons. Drag to reorder, group tabs, split two side by side, keep separate sets in coloured spaces.
- **Tear-off tabs.** Drag a tab out and it becomes its own window without reloading. Carry it over another window's list and it docks back in.
- **Blocks ads and trackers by default.** Every request is checked by a matcher written in x86-64 assembly against a list that is fetched and cached, not bundled.
- **Accounts.** Add an email address and it opens in its own isolated sign-in profile, so two accounts on the same service never collide. Wisp stores the address only; passwords never pass through it.
- **Bookmarks and history**, with address-bar completion, site icons on tabs, and a downloads button with live progress.
- **Import** bookmarks and history from Chrome, Edge, Brave, Vivaldi, Opera, Arc and Firefox.
- **Reading mode**, page translation, folder sync of bookmarks and accounts, and unpacked Chrome extensions.

Press F1 in the app for every shortcut.

## What it does not do

- It runs on Windows 10 and 11 only.
- Extensions load from a folder. There is no one-click install from the Chrome Web Store, and extensions that need a toolbar button have nowhere to show it.
- There is no installer, no self-updater and no code signing yet, so Windows may warn you the first time you run it.
- There is no private window, settings page or password-manager screen yet.
- Translation goes through Google Translate, which is told the address of the page.

## Build

You need Rust (stable, MSVC toolchain) and the WebView2 runtime, which is part of Windows 11 and of current Windows 10.

```powershell
cargo build --release
```

The program is `target\release\wisp.exe`. Run the tests with `cargo test`.

## Where things are

| Path | What |
|---|---|
| `src/asm.rs` | The ad-block matcher: host scan, hash and table search in assembly, with tests |
| `src/main.rs` | Windows, tabs, groups, spaces, drawing, input |
| `src/web.rs` | WebView2: pages, profiles, extensions, the block hook, sleeping tabs |
| `src/store.rs` | Bookmarks, history, importers and sync, on SQLite |
| `src/gfx.rs` | Direct2D drawing for the shell |
| `site/` | The website |

Wisp keeps its data in `%LOCALAPPDATA%\Wisp`. Set `WISP_DATA` to point it at another folder.

## Licence

MIT. See [LICENSE](LICENSE).
