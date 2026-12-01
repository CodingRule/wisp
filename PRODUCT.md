# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Astro (user's choice, 2026-12-01), as a static site in `site/`, deployed to GitHub Pages from the project repository by a GitHub Actions workflow. The browser itself is a native Windows program (Rust and x86-64 assembly); this record's platform and stack describe its website.

## Users

Three audiences, confirmed by the owner as equally primary:

- People who want speed: tired of heavy browsers, they want something that opens at once, downloads in a second and idles on almost no memory.
- Power users and developers: they want vertical tabs, spaces, split view, tab groups, keyboard-first control, and source they can read.
- Privacy-minded people: they want no account, ads and trackers blocked by default, and sign-ins kept apart from each other.

All are on Windows 10 or 11. They arrive comparing Wisp with the browser they already run, usually Chrome or Edge, and with small-browser projects such as Search (searchbrowser.app, macOS only).

## Product Purpose

Wisp is a small web browser for Windows. It exists to show that a browser's own shell can be tiny and instant when the rendering engine is the one the operating system already ships. Success for the website is a visitor understanding that claim, trusting the measured numbers, and downloading or starring the project.

## Positioning

The shell is native code that draws its own interface and borrows the WebView2 engine already present on Windows, so the program is 1.6 MB and an empty tab starts no engine process at all. The request path of the ad blocker is hand-written assembly. Search makes the same borrowed-engine argument on macOS with WebKit; Wisp is that idea for Windows, at about a tenth of the size.

## Operating Context

- Distributed as a single `wisp.exe`; no installer yet.
- Settings, session, bookmarks and history live in `%LOCALAPPDATA%\Wisp`.
- Source is public on GitHub under the MIT licence.
- The reference site the owner wants to beat is searchbrowser.app: minimal, a comparison table, measured figures.

## Capabilities and Constraints

Built and working:

- Vertical tab sidebar that folds to icons, drag to reorder, tab groups, spaces, split view.
- Tabs tear off into their own window without reloading and dock back into another window.
- Ad and tracker blocking on by default, with a hosted block list fetched and cached.
- Accounts: each added email account opens in its own isolated sign-in profile. The shell stores the address and inbox link only; sign-in happens on the provider's page inside the engine, and the shell never reads or stores a password.
- Bookmarks, history, address-bar completion from history.
- Import of bookmarks and history from Chrome, Edge, Brave, Vivaldi, Opera, Arc and Firefox.
- Reading mode, page translation (through Google Translate), folder sync of bookmarks and accounts, unpacked Chrome extensions.
- Idle tabs are suspended after 3 minutes and unloaded after 20.

Honest limits the site must not hide:

- Windows only.
- Pages render in WebView2 (Chromium), so an open page costs Chromium's memory; one article measured about 226 MB in engine processes.
- Extensions load from a folder; there is no one-click Web Store install and no toolbar popups.
- No self-updater, no installer, no code signing yet.
- No private window, settings page or password-manager screen; address-bar suggestions are a single inline completion from history.
- Since v0.1.4 tabs show the site's own icon (a coloured letter until one arrives), a toolbar button shows download progress and opens the engine's download list, and menus are drawn by the shell.

Undecided: release cadence, an installer, a signed build, whether a block list of the project's own replaces the public one it fetches now.

## Brand Commitments

- Name: Wisp.
- The shell's interface is all pills and circles, with nested shapes sharing a centre, and every state change is animated. The owner asked for this explicitly.
- Tone the owner uses and likes: direct, a little irreverent, numbers over adjectives.

## Evidence on Hand

Measured on the owner's Windows 11 PC on 2026-12-01 (release build):

- Program size: 1,637,376 bytes (1.6 MB), the `wisp.exe` in the v0.1.5 release built by CI (v0.1.3 was 1,606,656). Local builds differ by a few tens of kilobytes with the toolchain.
- Zipped: 950,807 bytes, the `wisp-windows-x64.zip` in the same release (PowerShell `Compress-Archive`). That is 929 of the 1,024-byte kilobytes a floppy is sold in, against 1,440 on a 1.44 MB disk (65%). CI fails the build if the zip exceeds 1,474,560 bytes.
- Launch to window: 74 to 90 ms over four warm runs; 240 ms on the first run.
- Memory at rest, one empty tab, 30 s after launch: 8.7 to 14.8 MB private, zero engine processes.
- One Wikipedia article open: about 14 MB shell plus 226 MB across six engine processes.
- Import dry run: 350 bookmarks and 21,004 history entries read from Chrome in 0.7 s.
- The Verge: 9 requests blocked on load.

Published figures for Search, read from searchbrowser.app on 2026-12-01: 14.9 MB on disk, 42 MB of memory at rest with no site open, 1 process at rest, WebKit as its engine, macOS 14 or later, source under the MIT licence. These are that vendor's claims, not measurements made here. It publishes no zipped size, launch time or per-page memory figure.

Real screenshots of the running shell can be captured from the build. There are no testimonials, users counts, press, awards or independent benchmarks; none may be invented. No figures exist for Chrome, Edge, Firefox or Brave measured on this machine, so the site may not state any.

## Product Principles

1. Borrow the engine, own the shell. Nothing is bundled that Windows already has.
2. A number is only worth printing if it was measured and the method is stated beside it.
3. Say what it does not do as plainly as what it does.
4. Empty costs nothing: no page open means no engine running.
5. Shape and motion are part of the product, not decoration on it.

## Accessibility & Inclusion

No product-specific requirement was set. The site should meet WCAG 2.2 AA for contrast and keyboard use and respect reduced-motion settings.
