# Backlog

What is not good enough yet, and what we check regularly. New features are not on this list; those start as an
[issue](https://github.com/mveen/Companion-for-MultiViewer/issues).

Updated on 24 December 2026. **Priority:** 1 = before or right after going public, 2 = next, 3 = when it fits.

## Regular checks

| How often | Check | Now | Goal |
| --- | --- | --- | --- |
| Every change | Tests, types, rules, layout, screens, the whole app on Linux, and the Mac-only code | Automatic | Keep |
| Daily | The tests of the core on a real Mac, if it changed | Automatic, at night | Keep; the Mac is not always free ([Q1](#quality)) |
| Every change | Secrets in the code | GitHub refuses a push with a known kind of key | Keep |
| Daily | Do the outside services still answer in the form we expect: OpenF1, circuit data, radar, forecast, map? | [Automatic](testing.md#the-daily-check), with an issue when it fails twice | Keep |
| Daily | Is there a new version of MultiViewer? Its old player disappears on 1 February 2027 | Automatic issue, then `mv-check` on the Mac | Keep |
| Daily | Can the newest version be downloaded, and do `latest.json` and the signed checksums fit it? | Automatic, with an issue when it fails twice | Keep |
| Weekly | Known vulnerabilities in packages | Automatic, on Monday | Keep |
| Weekly | Updates of packages and GitHub Actions | Automatic pull requests on Monday, merged by hand | Keep |
| Weekly | Suspicious patterns in the code | Clippy and ESLint with every change; CodeQL every week, which does not read Svelte files | Keep |
| Weekly | All tests with the newest Rust | Automatic, on Monday | Keep |
| Monthly | Broken links and outdated texts in the documentation | Links between files at every change | Also links to the internet |
| Every release | [Checks by hand on a Mac](testing.md#by-hand-on-a-mac) | From memory | Tick the list in the release pull request |
| Every two months | Are the scheduled checks still on? GitHub stops them after 60 days without activity | By hand | Keep |
| Every three months | Can the signing key be restored from its backup? | Unknown | Try it, and note the date |
| Every season | Pit loss per circuit, new circuits, changed F1 rules, terms of data sources | By hand | A fixed moment before the first race |

## Security

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| S6 | 2 | No independent review of the code | Ask for one once the code is public, starting with `phone.rs`, `hue.rs` and the updater |
| S7 | 2 | The phone connection is not encrypted | Investigate encryption inside the page, or an app per phone |
| S10 | 3 | rustls advises against its ring encryption, because that has no post-quantum protection | Try `aws-lc-rs` for the connections to the internet; check the size of the app and the build on the Mac |
| S8 | 3 | Users can check that a download [comes from the maintainer](../SECURITY.md#check-a-download), but not that it was built from this code: two builds are never the same | See which differences are left when the time of the build and folder names are fixed |
| S9 | 3 | Not notarised by Apple | Needs a paid account; reconsider if many people use the app |

## Quality

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| Q1 | 3 | GitHub sometimes has no Mac free at night, so the tests on a Mac can lag behind | See how often it happens; `npm run verify` on a Mac does the same |
| Q7 | 2 | How often crash alerts are missed or false is unknown | Collect recordings of crashes and quiet laps, and count |
| Q8 | 3 | Large files: `crash.rs`, `model.rs`, `sync.rs`, `pits.rs` | Split when they need work anyway |
| Q9 | 3 | Rust and TypeScript describe the same data separately | Investigate generating the types |
| Q11 | 3 | In a practice replay the missing laps and the weekend are fetched at the same time, possibly over the limit of OpenF1 (3 per second) | Let both wait for the same clock |
| Q12 | 3 | Restoring a backup writes file by file; if one fails, the rest is already replaced | Write everything next to it first, then swap |
| Q10 | 3 | Svelte is not on the newest version; that one warns about older notation | Convert the notation, then update, and remove the exception in `.github/dependabot.yml` |

## Operations

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| O4 | 2 | One person, one Mac and one key can publish | Describe who could take over, and test the backup of the key |
| O6 | 3 | The [test channel](releasing.md#publish-a-test-version) was never used for real, only with a fake GitHub | Publish one test version, and install it from an app with **Also get test versions** on |

## Users

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| U1 | 2 | The settings window was never tried with VoiceOver on a Mac | Try it; the names and announcements are there |
| U3 | 2 | German, French and Spanish were not read by native speakers | Ask users for corrections, per language |
| U4 | 2 | The phone page was never tried on a real iPhone | Find a tester |
| U6 | 3 | A few texts still have little contrast: race control over a white picture, and knocked-out rows in Potential | Choose colours together with the maintainer |
| U7 | 3 | On the circuit map, cars without a name differ only by team colour | Try numbers or shapes on a real race |
| U8 | 3 | “now” in the rain radar is always in English | Use a translated text |

## Data and terms

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| D2 | 2 | Small recordings with F1 timing data are in the tests | Replace them with made-up data in the same form |
| D3 | 3 | Values measured with OpenF1 have a stricter licence than the code | Keep them apart, or measure them during races |
| D4 | 3 | RainViewer is commercial and not open source | Look again for an open radar for its five circuits |

## Going public

The code and the downloads come together in this repository. In this order, because installed apps look for updates in
the downloads repository:

1. [x] Translate the comments.
2. [x] Point the updater, `tools/release.mjs`, the README, the feature page and the About view to this repository, in one
   pull request.
3. [ ] The maintainer reads the README, [How it was built](how-it-was-built.md) and [LICENSE](../LICENSE) once more. The whole
   history becomes visible, with names and every pull request.
4. [x] Tell the makers of MultiViewer.
5. [x] Make this repository public (24 December 2026).
6. [x] Straight after: private vulnerability reporting, secret scanning, code scanning and a rule for `main`: only
   through a pull request, with green checks, no force push.
7. [x] Switch on GitHub Pages with **GitHub Actions** as the source, and start the workflow **Feature page** once.
8. [x] Publish a version. `npm run release` puts it in **both** repositories: installed apps get it from the old one,
   and look here from then on.
9. [ ] A month or so later: let the old README and feature page point here, remove the second update address from
   `src-tauri/tauri.conf.json`, and archive the old repository. **Never delete it**: an app that was
   not updated for a year still looks there.
