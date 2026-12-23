# Working on Companion for MultiViewer

A macOS app (Tauri 2) with overlay windows next to MultiViewer for F1. The Rust core
(`src-tauri/src`) polls MultiViewer's local GraphQL API and sends events to the windows;
each window is a Svelte page in `src/routes`. The README explains use, development and
publishing; this file holds the agreements that are easy to miss.

## Checks before a pull request

- `npm run verify` runs everything; GitHub Actions runs the same. Mac-only code
  (`#[cfg(target_os = "macos")]`) is only compiled on a Mac, by `npm run dmg`.
- Never build or publish a release unless the owner asks. Publishing is always done by
  hand, on the Mac.

## Agreements

- Pull request titles are in British English: they appear as "what's new" in the app.
- English texts in the app are British, with a 24-hour clock and international dates.
  Every text exists in English, Dutch, German, French and Spanish
  (`src/lib/i18n/locales`), with the same keys. Never write a text straight into a page.
- Numbers have a decimal point in every language, as in F1 timing.
- Open pull requests as ready for review. The owner merges.
- Tell the owner build numbers or dates, never commit hashes.
- Build commands for the owner always start with
  `git switch main && git pull --ff-only && npm install`.
- Prefer open source and European services. New connections or stored data also go in
  the About texts (`src/lib/about.ts`).
- When changing the README or other texts, also correct what is outdated around it.
- All windows work the same way: opened in placement mode, locked with Done or Esc.

## Where things are

- `src-tauri/src/client.rs` is the polling loop; `multiviewer.rs` asks the questions,
  `session.rs` holds everything remembered during a session (with one `reset`), and
  `publish.rs` tells the windows what changed.
- `src-tauri/src/phone.rs` is the web server for the phone (without Tauri), `phone_task.rs`
  connects it to the app. The page is `src/routes/phone`, its parts are in `src/lib/phone`.
  It runs in a normal browser: no `invoke` there, only `link.act`, and each action must be
  in the list `Act`.
- `src/lib/config` holds the parts of the settings window, `src/lib/windows.ts` the list
  of all overlay windows.
- Colours used in more than one place have a name in `src/lib/theme.css` (settings
  window: `src/lib/config/config.css`).

## Adding a window

Start with an entry in `src/lib/windows.ts`: name, smallest size, its group in the
list, when it is useful. Then
run `npm test`; it names every place that is still missing:

- `src-tauri/src/windows.rs`, `src-tauri/tauri.conf.json` and
  `src-tauri/capabilities/default.json`
- its page in `src/routes` (with `minSize`), its icon in `src/lib/configIcons.ts`, all
  locale files, and the README

The screen tests also need an entry in `src/screens/screens.spec.ts`. Settings for that
window only go in `src/lib/config/WindowOptions.svelte`. A new Rust command also goes in
`src-tauri/build.rs` and in a file in `src-tauri/capabilities`.
