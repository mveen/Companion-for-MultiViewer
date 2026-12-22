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
  Every text exists in English and Dutch (`src/lib/i18n/locales`), with the same keys.
- Open pull requests as ready for review. The owner merges.
- Tell the owner build numbers or dates, never commit hashes.
- Build commands for the owner always start with
  `git switch main && git pull --ff-only && npm install`.
- Prefer open source and European services. New connections or stored data also go in
  the About texts (`src/lib/about.ts`).
- When changing the README or other texts, also correct what is outdated around it.
- All windows work the same way: opened in placement mode, locked with Done or Esc.

## Adding a window

Add the label in each of these places; tests catch most omissions:

- `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`,
  `src-tauri/src/windows.rs` (label, smallest size and the page in the test)
- `src/lib/placing.ts`, `src/lib/configView.ts`, `src/lib/configIcons.ts`, and
  `src/lib/textSize.ts` when the text should grow with the window by default
- `src/routes/config/+page.svelte`, both locale files
- `src/screens/screens.spec.ts`, and the README
