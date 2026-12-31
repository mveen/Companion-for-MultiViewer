# Testing

Bugs during a live race cannot be repeated, so the behaviour is tested without one: with made-up recordings, a fake
MultiViewer and a fake phone or Hue Bridge. What cannot be faked, macOS and the real MultiViewer, is tried by hand.

## What runs where

`npm run verify` runs everything in this table except the two that need Linux:

| What | Tool | Command |
| --- | --- | --- |
| Rules of the web side, and whether windows, permissions, languages and documentation match the code | [Vitest](https://vitest.dev/) | `npm test` |
| Probable mistakes in TypeScript and Svelte | [ESLint](https://eslint.org/) | `npm run lint` |
| Types, also in the scripts of `tools` | svelte-check, TypeScript | `npm run check` |
| Every window in a real browser, in five languages | Playwright with Chrome | `npm run build && npm run test:screens` |
| Rules of the core, the whole loop against fake servers, and whether `coreTypes.ts` fits | cargo test | `cargo test --manifest-path src-tauri/Cargo.toml` |
| Everything Companion needs is in recordings in the form of MultiViewer | cargo test | `npm run contract` |
| Layout and suspicious Rust code | rustfmt, clippy | part of `npm run verify` |
| Mac-only code compiles | clippy | `npm run mac-check` (Linux only) |
| The real app starts, shows the race and keeps running | [`app-check.mjs`](../tools/app-check.mjs) | `npm run app-check` (Linux only) |

GitHub Actions runs all of it for every pull request, on Linux, so **a pull request never waits for a Mac**. When only
`.md` files change, it runs just `npm test`. By themselves also run:

| When | What |
| --- | --- |
| Every day | [Outside services, the published version, new versions of MultiViewer](#the-daily-check) |
| Every night, if the core changed | The Rust tests on a Mac of GitHub ([`mac.yml`](../.github/workflows/mac.yml)). Without a free Mac it tries again the next night |
| Every week | All tests with the newest Rust, known vulnerabilities, and pull requests with newer packages |
| Every week, and after a merge | CodeQL looks for security mistakes. For Rust that takes seven minutes, so a pull request leaves that part out |
| Every push | GitHub refuses a known kind of key |

## Starting the real app

`npm run app-check` starts the app on a screen in memory with a fake MultiViewer. It fails when the app stops, loses the
race, leaves a window empty, forgets a place on a screen that is not connected, or when a press on the phone does not
arrive. It needs `xvfb`, `x11-utils` and port 10133, so quit Companion first. It says nothing about macOS itself.

## The daily check

`node tools/health-check.mjs` asks every outside service one small question, and checks the newest download. What still
fails after ten minutes becomes an issue with the label `health-check`, which closes by itself when all is well again.
For a new version of MultiViewer, and every February for the new season, the issue says what to do. On the first of the
month it also looks for broken links in the documentation.

## Writing a test

- A rule gets a test next to it that reads like the rule: `under_a_safety_car_a_stop_costs_less`.
- **A bug first gets a test that fails**, then the fix.
- Test what the user would notice, not how the code does it. No real network and no real waiting.
- The encryption of the phone has one set of test vectors for Rust and TypeScript, so a change to one side fails.

## Without MultiViewer

```
MODE=race node tools/mock-multiviewer.mjs            # or MODE=quali; REPLAY=1 makes it a replay
npm run tauri dev                                    # run the app next to it
npm run screens:data                                 # renew the example data of the screen tests
```

More options are at the top of the file.

## With MultiViewer

```
node tools/mv-check.mjs                            # after an update: did something change that we use?
node tools/director-check.mjs --switch             # a replay with one onboard: can the Director switch it?
node tools/record-session.mjs                      # record a missed or false alert; EVERY=5 keeps it small
COMPANION_RECORDINGS=~/Downloads npm run contract  # check your own recordings
```

Recordings of real sessions never go into the repository. See [Data sources](data-sources.md#recordings-in-the-tests).

### The made-up recordings, and what they miss

`node tools/made-up-recordings.mjs` makes the recordings in `src-tauri/tests/fixtures`. They show when a change in
Companion breaks reading the data, **not when MultiViewer or Formula 1 changed it**. Only a real recording can. Run the
contract test on it, and compare it with `node tools/compare-recordings.mjs <real> <made-up>`.

## By hand, on a Mac

Before a release, with a replay open. `npm run release` shows this list and asks whether it was done:

1. Open every window; place one, lock it, quit and start again. It must return to its place.
2. Jump with a click in **Moments** and with the shortcuts. All screens and windows must follow.
3. Start Companion with MultiViewer closed: it must start by itself. Close and reopen it while Companion runs.
4. Switch desktops with a few windows open. **Bring here** must fetch a window from another desktop.
   A window closed on a second screen must come back in view after that screen is disconnected.
5. If they changed: phone, lights, Director, setups with video windows, own fonts, import and export.

## Regular checks by hand

| When | Check |
| --- | --- |
| A new version of MultiViewer, and the first race weekend of a season | `mv-check`, and a short [real recording](#the-made-up-recordings-and-what-they-miss) of practice, qualifying and the race. MultiViewer’s old player disappears on 1 February 2027 |
| Every two months | Are the scheduled checks still on, under **Actions**? GitHub stops them after 60 days without activity |
| Every three months | Can the signing key still be restored from its [backup](releasing.md#the-key)? |

## What is not covered

The real Mac app, a live broadcast, differences in pictures, colour blindness and screen readers. On 24 December 2026 the
tests ran 85% of the core and 75% of the TypeScript in `src/lib`. There is no minimum: look at whether rules, errors and
security are tested, not at the total. See also the [backlog](backlog.md).
