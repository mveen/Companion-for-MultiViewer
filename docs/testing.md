# Testing

## The idea

Bugs during a live race cannot be repeated, so the behaviour is tested without one: with recorded
sessions, a fake MultiViewer and a fake phone or Hue Bridge. What cannot be faked, the behaviour of
macOS and of the real MultiViewer, is tried by hand on a Mac.

## What runs where

| Layer | What it checks | Tool | Command |
| --- | --- | --- | --- |
| Rules, web side | Calculations and display rules in `src/lib` | [Vitest](https://vitest.dev/) | `npm test` |
| Agreements | Windows, permissions, languages, privacy page and documentation match the code | Vitest | `npm test` |
| Mistakes | Code that is probably wrong in `src` and `tools`: a forgotten promise, something unused | [ESLint](https://eslint.org/) | `npm run lint` |
| Types | TypeScript and Svelte | svelte-check | `npm run check` |
| Rules, core | Calculations in `src-tauri/src`, tested in the file itself | cargo test | `cargo test --manifest-path src-tauri/Cargo.toml` |
| Whole core | The real loop against a fake server for MultiViewer, the phone and the Hue Bridge | cargo test | in `src-tauri/tests` |
| Contract | Recorded real sessions still hold everything Companion needs | cargo test | `npm run contract` |
| Screens | Every window of the built app in a real browser, in five languages | Playwright with Chrome | `npm run build && npm run test:screens` |
| Rust quality | The layout, and suspicious code with no warnings allowed | rustfmt, clippy | part of `npm run verify` |
| Mac-only code | clippy and the Rust tests on a Mac of GitHub | [`mac.yml`](../.github/workflows/mac.yml) | when `src-tauri` changes |
| Known vulnerabilities | npm and Rust packages | npm audit, cargo audit | every Monday |
| Newest Rust | Everything in `ci.yml` on `main`, also when nothing changed | [`weekly.yml`](../.github/workflows/weekly.yml) | every Monday |
| The outside world | Services, the published version, new versions of MultiViewer | [`health.yml`](../.github/workflows/health.yml) | every day |

**`npm run verify` runs everything except the last four.** GitHub Actions
([`ci.yml`](../.github/workflows/ci.yml)) does the same for every pull request and every change on
`main`, in about three minutes. It runs on Linux, so it does not compile the Mac-only code. That happens in
`mac.yml` and with `npm run dmg` on a Mac. Macs of GitHub are free only for public repositories: as long as
this one is private, `mac.yml` runs only when started by hand (**Actions → Mac → Run workflow**).

The screen tests use the installed Google Chrome, or the browser `CHROME_PATH` points to, and have no
internet access.

## The daily check

`tools/health-check.mjs` asks every outside service one small question and looks for the fields the app
reads. It also checks that the newest version can be downloaded and fits its `latest.json`, and whether
MultiViewer has a newer version than the one in `tools/data/multiviewer-version.json`. By hand:

```
node tools/health-check.mjs        # prints a summary; changes nothing
```

GitHub runs it every morning. What still fails after ten minutes becomes an issue with the label
`health-check`: one per kind of problem, which closes by itself when the check is good again. The run
itself stays green then; it is red only when the check could not do its work.

For a new version of MultiViewer the issue says what to do: run `node tools/mv-check.mjs` on the Mac, then
put the version and the date in `tools/data/multiviewer-version.json`.

**GitHub switches scheduled runs off after 60 days without activity in a public repository.** Switch
them on again under **Actions**, per workflow: the daily check, the weekly checks and the vulnerabilities.

## Writing a test

- A rule gets a test next to it that reads like the rule: `under_a_safety_car_a_stop_costs_less`.
- **A bug first gets a test that fails**, then the fix.
- Test what the user would notice, not how the code does it.
- No real network and no real waiting: pass in the time and use a fake server.
- A new window needs an entry in `src/screens/screens.spec.ts` **(a test checks this)**; settings and
  the phone page have their own screen tests.

## Without MultiViewer

```
node tools/mock-multiviewer.mjs                # changes track status every few seconds
MODE=race node tools/mock-multiviewer.mjs      # a race with pit stops and tyre wear
MODE=quali node tools/mock-multiviewer.mjs     # qualifying
MODE=race REPLAY=1 node tools/mock-multiviewer.mjs   # the race as a replay, so OpenF1 is asked for laps
npm run tauri dev                              # run the app next to it
```

More options, such as rain and a Safety Car, are at the top of the file. When the core sends something
new, renew the example data of the screen tests with `npm run screens:data` (about a minute and a half).

## With MultiViewer

After an update of MultiViewer, these show whether something Companion uses has changed:

```
node tools/mv-check.mjs                            # MultiViewer open: questions, sync and player type; changes nothing
node tools/director-check.mjs --switch             # a replay with one onboard: can the Director switch it?
COMPANION_RECORDINGS=~/Downloads npm run contract  # check your own recordings too
```

To analyse a missed or false alert, record what MultiViewer reports while the moment plays:

```
node tools/record-session.mjs              # stop with Ctrl+C; saved in Downloads
EVERY=5 node tools/record-session.mjs      # one measurement per 5 seconds: small, for a test
```

A recording for a test goes in `src-tauri/tests/fixtures`. Keep it short: see
[Data sources](data-sources.md#recordings-in-the-tests).

## By hand, on a Mac

Before a release, with a replay open:

1. Open every window from the settings window; place one, lock it, quit and start again. It must return
   to its place.
2. Jump with a click in **Moments** and with the shortcuts. All screens and windows must follow.
3. Close and reopen MultiViewer while Companion runs.
4. Switch desktops with a few windows open.
5. If they changed: phone, lights, Director, import and export.
6. Install the update over the previous version from within the app.

## What is not covered

There is no automatic test of the real Mac app or a live broadcast, no comparison of pictures, no
automatic accessibility check and no measured coverage. See the [backlog](backlog.md).
