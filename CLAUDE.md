# Working on Companion for MultiViewer

A macOS app (Tauri 2) with overlay windows next to MultiViewer for F1. The Rust core
(`src-tauri/src`) polls MultiViewer's local GraphQL API and sends events to the windows;
each window is a Svelte page in `src/routes`. This file holds the agreements that are easy to
miss. The rest is in the documentation:

- `README.md`: what the project is, for visitors. `docs/user-guide.md`: every window and setting.
- `docs/architecture.md`, `docs/decisions.md`: how it is built and why.
- `docs/coding-standards.md`, `docs/testing.md`, `docs/design-system.md`: read these before changing code
  or anything visible.
- `PRIVACY.md`, `SECURITY.md`, `docs/data-sources.md`: connections, stored data, protection, licences.
- `docs/releasing.md`, `docs/how-it-was-built.md`, `docs/backlog.md` (open work only: take off what is solved).

## Checks before a pull request

- `npm run verify` runs everything; GitHub Actions runs the same, and starts the real app
  (`npm run app-check`, Linux only). On Linux, also run `npm run mac-check` after changing Mac-only code
  (`#[cfg(target_os = "macos")]`).
- Go past the list under "Documentation" in `docs/coding-standards.md`, with `docs/backlog.md` first, and change every
  `.md` file that no longer fits. Say in the pull request which ones changed, or why none.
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
  `npm run latest` (newest `main` and packages, also when npm changed `package-lock.json`).
- Prefer open source and European services. New connections or stored data also go in
  the About texts (`src/lib/about.ts`) and `PRIVACY.md`.
- Documentation is good enough, not complete: as short as possible, and no story of how it went. Correct what is outdated
  around your change too. After changing a colour: `npm run palette`.
- All windows work the same way: opened in placement mode, locked with Done or Esc.

## After a merge

Read the documentation on `main` against everything that was just merged, and solve what does not fit in a new pull
request, without being asked. Then offer the owner the choice: build for own use, or also publish.

## Where things are

- `src-tauri/src/client.rs` is the polling loop; `multiviewer.rs` asks the questions,
  `session.rs` holds everything remembered during a session (with one `reset`), and
  `publish.rs` tells the windows what changed. `model`, `crash`, `pits` and `sync` are folders; the top
  of their `mod.rs` says what is where.
- `src-tauri/src/phone.rs` is the web server for the phone (without Tauri), `phone_task.rs`
  connects it to the app. `phone_seal.rs` and `src/lib/phone/seal.ts` are the two sides of its
  encryption: change them together, with the test vectors. The page is `src/routes/phone`, its
  parts are in `src/lib/phone`. It runs in a normal browser: no `invoke` there, only `link.act`,
  and each action must be in the list `Act`.
- `src/lib/config` holds the parts of the settings window, `src/lib/windows.ts` the list
  of all overlay windows.
- `src/lib/coreTypes.ts` is made from the Rust types: after changing one, `npm run types`.
- Colours used in more than one place have a name in `src/lib/theme.css` (settings
  window: `src/lib/config/config.css`).

## Adding a window

Start with an entry in `src/lib/windows.ts`: name, smallest size, its group in the
list, when it is useful. Then
run `npm test`; it names every place that is still missing:

- `src-tauri/src/windows.rs`, `src-tauri/tauri.conf.json` and
  `src-tauri/capabilities/default.json`
- its page in `src/routes` (with `minSize`), its icon in `src/lib/configIcons.ts`, all
  locale files, the README and `docs/user-guide.md`

The screen tests also need an entry in `src/screens/screens.spec.ts`. Settings for that
window only go in `src/lib/config/WindowOptions.svelte`. A new Rust command also goes in
`src-tauri/build.rs` and in a file in `src-tauri/capabilities`.
