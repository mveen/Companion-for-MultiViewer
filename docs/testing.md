# Testing

## The idea

Bugs during a live race cannot be repeated, so the behaviour is tested without one: with made-up
recordings, a fake MultiViewer and a fake phone or Hue Bridge. What cannot be faked, the behaviour of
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
| Same types | `src/lib/coreTypes.ts` matches the Rust types; `npm run types` renews it | cargo test, [ts-rs](https://github.com/Aleph-Alpha/ts-rs) | with the core |
| Contract | Companion still finds everything it needs in recordings in the form of MultiViewer | cargo test | `npm run contract` |
| The real app | It starts on Linux with a fake MultiViewer, shows the race and keeps running | [`app-check.mjs`](../tools/app-check.mjs) | `npm run app-check` (Linux only) |
| Screens | Every window of the built app in a real browser, in five languages | Playwright with Chrome | `npm run build && npm run test:screens` |
| Rust quality | The layout, and suspicious code with no warnings allowed | rustfmt, clippy | part of `npm run verify` |
| Mac-only code | Whether it compiles, and suspicious code, without a Mac | clippy, [`mac-check.mjs`](../tools/mac-check.mjs) | `npm run mac-check` (Linux only) |
| The core on a Mac | clippy and the Rust tests on a Mac of GitHub | [`mac.yml`](../.github/workflows/mac.yml) | every night, if `src-tauri` changed |
| Known vulnerabilities | npm and Rust packages | npm audit, cargo audit | every Monday |
| Suspicious patterns | Rust, TypeScript and the workflows, but not Svelte files | CodeQL | every change and every week |
| Secrets | A known kind of key in the code | GitHub refuses the push | every push |
| Newer packages | npm, Rust and GitHub Actions, as pull requests to merge by hand | Dependabot | every Monday |
| Newest Rust | Everything in `ci.yml` on `main`, also when nothing changed | [`weekly.yml`](../.github/workflows/weekly.yml) | every Monday |
| The outside world | Services, the published version, new versions of MultiViewer | [`health.yml`](../.github/workflows/health.yml) | every day |

**`npm run verify` runs everything except the two checks for Linux only and what has a moment instead of a command.** GitHub Actions
([`ci.yml`](../.github/workflows/ci.yml)) does the same for every pull request and every change on
`main`, and those two as well. All of that runs on Linux, so a pull request never waits for a Mac.

GitHub often has no Mac free. That is why the tests on a Mac run at night, on `main`. If no Mac was free then
either, the check fails and is tried again the next night; **Actions → Mac** starts it by hand. To be sure before
merging a change to the Mac-only code, run `npm run verify` on a Mac: that tests the same.

The screen tests use the installed Google Chrome, or the browser `CHROME_PATH` points to, and have no
internet access.

## Starting the real app

`npm run app-check` builds the app, starts it on a screen in memory with empty settings of its own and
`tools/mock-multiviewer.mjs`, and looks from the outside. It fails when:

- the app stops, panics or writes a `crash.log`, or no longer follows the race after ten seconds;
- the race does not reach the web server for the phone, or a jump back on the phone does not reach
  MultiViewer;
- the settings window, **Battles** or **Director** does not appear, or stays empty. A saved setup opens
  those two, so that is tested as well;
- the page of the **Director** does not work with the race. Only this page tells the phone something back.

It needs Linux, the packages `xvfb` and `x11-utils`, and port 10133, so quit Companion first. It uses no
internet. With `-- --app <file>` it takes an app that was already built with
`--features tauri/custom-protocol`. It says nothing about macOS: no menus, desktops, shortcuts or quitting,
and not whether a picture is right.

## The daily check

`tools/health-check.mjs` asks every outside service one small question and looks for the fields the app
reads. It also checks that the newest version can be downloaded, fits its `latest.json` and has the checksums that
were signed for it (so GitHub counts one more download a day), and whether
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
- The encryption of the phone has one set of test vectors for Rust and TypeScript,
  `src-tauri/tests/fixtures/phone-seal.json`, made with a third implementation. A change to one side alone fails.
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

Keep recordings of real sessions to yourself: they never go into the repository. See
[Data sources](data-sources.md#recordings-in-the-tests).

### The made-up recordings, and what they miss

The recordings in `src-tauri/tests/fixtures` come from a script with a fixed seed, so it makes the same files each
time. Need another situation in a test? Put it in the script:

```
node tools/made-up-recordings.mjs                              # make the three recordings again
node tools/compare-recordings.mjs <real> <made-up>             # is a field missing, or of another type?
```

They notice when a change in Companion breaks reading the data. **They cannot notice that MultiViewer or
Formula 1 changed the data**, nor an odd case that nobody has seen yet. Only a real recording can, so make one
**after every update of MultiViewer and at the first race weekend of a season**: a few minutes each of practice,
qualifying and the race, with `EVERY=5`. Then run the contract test on the folder with `COMPANION_RECORDINGS`, and
compare each with the made-up one of the same kind. If the form differs, change the script to match.

## By hand, on a Mac

Before a release, with a replay open:

1. Open every window from the settings window; place one, lock it, quit and start again. It must return
   to its place.
2. Jump with a click in **Moments** and with the shortcuts. All screens and windows must follow.
3. Close and reopen MultiViewer while Companion runs.
4. Switch desktops with a few windows open. **Bring here** must fetch a window from another desktop.
   A window closed on a second screen must come back in view after that screen is disconnected.
5. If they changed: phone, lights, Director, import and export.
6. Install the update over the previous version from within the app.

## Regular checks by hand

| How often | Check |
| --- | --- |
| A new version of MultiViewer | [What the issue asks](#the-daily-check), and [new recordings](#the-made-up-recordings-and-what-they-miss). The old player of MultiViewer disappears on 1 February 2027 |
| Every two months | Are the scheduled checks still on? GitHub stops them after 60 days without activity |
| Every three months | Can the signing key still be restored from its [backup](releasing.md#the-key)? |
| Before every season | Pit loss per circuit, new circuits, changed F1 rules and the terms of the [data sources](data-sources.md) |

## What is not covered

There is no automatic test of the real Mac app or a live broadcast, no comparison of pictures and no
minimum for coverage. Accessibility is only checked in part: text sizes, reduced motion, flashing, the
keyboard in the settings window, and the contrast of race control messages and grey text, but not other
contrast, colour blindness or a screen reader. See the [backlog](backlog.md).

**Measured on 24 December 2026:** the Rust tests run 85% of the lines of the core; Vitest runs 75% of the
TypeScript in `src/lib`. There is no minimum: a percentage says which code never runs, not whether a test
is any good. Knowingly left out:

- **The thin files between the rules and real windows**: `lib`, `placement`, `profile_windows`, `phone_task`,
  and the menus and shortcuts. Their rules are tested in `geometry`, `profiles` and `phone`; starting the
  real app runs part of the rest.
- **Finding a Hue Bridge in the network**, and what happens when it gets another address.
- **The stores of the pages** (`*.svelte.ts`) and dragging windows (`resize.ts`): the screen tests use
  them, but that is not counted.
- `lap_log`: only a log.

To measure again; look at rules, errors, stored files and security, not at the total:

```
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --html      # src-tauri/target/llvm-cov/html

git worktree add --detach ../coverage && cd ../coverage         # so that nothing is added to package.json
npm ci && npx svelte-kit sync
npm install --no-save @vitest/coverage-v8@$(node -p "require('vitest/package.json').version")
npx vitest run --coverage --coverage.include='src/lib/**/*.ts'
```
