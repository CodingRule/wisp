// Every figure on the site comes from here, and every figure here comes from
// PRODUCT.md's "Evidence on Hand". Change a number only when it has been
// measured again.

export const repo = "https://github.com/CodingRule/wisp";
export const download = `${repo}/releases/latest/download/wisp.exe`;
export const releases = `${repo}/releases`;

// Sizes are those of the files in the release named here. Kilobytes here are the
// 1,024-byte kind a floppy is sold in: 1,440 of them make "1.44 MB".
export const size = {
  version: "0.1.4",
  bytes: "1,628,672",
  mb: "1.6 MB",
  zippedBytes: 945498,
  zippedKb: 923,
  floppyKb: 1440,
};

export type Row = { what: string; wisp: string; search: string; note?: boolean; num?: boolean };

// The Search column quotes searchbrowser.app. Those are its maker's figures
// and were not measured here; "not published" means the site gives none.
export const rows: Row[] = [
  { what: "Size on disk", wisp: "1.6 MB", search: "14.9 MB", num: true },
  { what: "Zipped", wisp: "923 KB", search: "not published", num: true },
  { what: "Launch to window", wisp: "74 to 90 ms", search: "not published", num: true },
  { what: "Memory at rest, no page open", wisp: "9 to 15 MB", search: "42 MB", num: true },
  { what: "Engine processes at rest", wisp: "0", search: "1", num: true },
  { what: "One article open", wisp: "about 240 MB", search: "not published", note: true, num: true },
  { what: "Engine", wisp: "WebView2, part of Windows", search: "WebKit, part of macOS" },
  { what: "Runs on", wisp: "Windows 10 and 11", search: "macOS 14 and later" },
  { what: "Licence", wisp: "MIT", search: "MIT" },
];

export const features = [
  {
    title: "Tabs down the side",
    text: "The list folds to icons. Group tabs, split two side by side, and keep separate sets in coloured spaces.",
  },
  {
    title: "Tear a tab off",
    text: "Drag one out and it becomes its own window without reloading. Carry it over another window's list and it docks back in.",
  },
  {
    title: "Ads stopped at the door",
    text: "Every request is checked before it leaves your PC, by a matcher hand-written in assembly. On by default.",
  },
  {
    title: "A profile per account",
    text: "Add an email address and it opens in its own sign-in profile, so two accounts on one service never collide. Wisp keeps the address and its inbox link, and never a password.",
  },
  {
    title: "Bring your things",
    text: "Bookmarks and history come over from Chrome, Edge, Brave, Vivaldi, Opera, Arc and Firefox. A full Chrome profile took under a second in testing.",
  },
  {
    title: "Empty costs nothing",
    text: "No page open means no engine running. Idle tabs sleep after 3 minutes and unload after 20.",
  },
];

export const extras = ["Reading mode", "Page translation", "Folder sync", "Unpacked Chrome extensions", "No account, ever"];

export const limits = [
  {
    title: "Windows only.",
    text: "It leans on an engine that ships with Windows 10 and 11. There is no Mac or Linux build.",
  },
  {
    title: "Pages still cost what pages cost.",
    text: "Rendering is Chromium's, through WebView2. One article measured about 226 MB in engine processes; Wisp adds 14.",
  },
  {
    title: "Extensions come from a folder.",
    text: "No one-click install from the Web Store, and an extension that needs a toolbar button has nowhere to put it.",
  },
  {
    title: "No installer, no updater, no signature.",
    text: "You get one exe. Windows may warn you the first time you run it, and new versions are a fresh download.",
  },
  {
    title: "Thin where Chrome is thick.",
    text: "No private window, no settings page, no password manager screen, and address suggestions stop at one completion from your history.",
  },
];
