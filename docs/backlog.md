# Backlog

What is not good enough yet, and what we check regularly. New features are not on this list; those start as an
[issue](https://github.com/mveen/Companion-for-MultiViewer/issues).

Updated on 24 December 2026. **Priority:** 1 = now, 2 = next, 3 = when it fits.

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
| Every change | Does the documentation still fit? | By hand, along a [fixed list](coding-standards.md#documentation), and again after the merge; links between files automatically | Keep |
| Monthly | Broken links to the internet in the documentation | Not checked | Automatic |
| Every release | [Checks by hand on a Mac](testing.md#by-hand-on-a-mac) | From memory | Tick the list in the release pull request |
| Every two months | Are the scheduled checks still on? GitHub stops them after 60 days without activity | By hand | Keep |
| Every three months | Can the signing key be restored from its backup? | The key and its password are in a password manager; restoring was never tried | Try it, and note the date |
| Every season | Pit loss per circuit, new circuits, changed F1 rules, terms of data sources | By hand | A fixed moment before the first race |

## Security

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| S6 | 2 | No independent review of the code | Ask for one, starting with `phone_seal.rs`, `phone.rs`, `hue.rs` and the updater |
| S7 | 3 | The phone page itself still loads over HTTP; someone who can change traffic on the network could replace it ([decision 15](decisions.md#15-encryption-inside-the-phone-page-december-2026)) | Look every year whether browsers offer something for devices at home |
| S8 | 3 | Users can check that a download [comes from the maintainer](../SECURITY.md#check-a-download), but not that it was built from this code: two builds are never the same | See which differences are left when the time of the build and folder names are fixed |
| S9 | 3 | Not notarised by Apple | Needs a paid account; reconsider if many people use the app |

## Quality

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| Q1 | 3 | GitHub sometimes has no Mac free at night, so the tests on a Mac can lag behind | See how often it happens; `npm run verify` on a Mac does the same |
| Q7 | 2 | How often crash alerts are missed or false is unknown | Collect recordings of crashes and quiet laps, and count |

## Operations

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| O4 | 2 | One person, one Mac and one key can publish | Describe who could take over, and test the backup of the key |
| O6 | 3 | The [test channel](releasing.md#publish-a-test-version) was never used for real, only with a fake GitHub | Publish one test version, and install it from an app with **Also get test versions** on |
| O7 | 3 | The old [downloads repository](https://github.com/mveen/companion-for-multiviewer-releases) is still in use, because apps installed before 24 December 2026 look for updates there | From the end of January 2027: let its README and page point here, remove the second update address from `src-tauri/tauri.conf.json`, and archive it. **Never delete it**: an app that was not updated for a year still looks there |

## Users

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| U1 | 2 | The settings window was never tried with VoiceOver on a Mac | Try it; the names and announcements are there |
| U3 | 2 | German, French and Spanish were not read by native speakers | Ask users for corrections, per language |
| U4 | 2 | The phone page was never tried on a real iPhone | Find a tester |
| U7 | 3 | On the circuit map, cars close together in a small window have no room for their number and differ only by team colour; the numbers were only tried with made-up positions | Look at it during a real race |

## Data and terms

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| D4 | 3 | RainViewer is commercial and not open source; on 24 December 2026 [no open radar fitted](decisions.md#12-rainviewer-stays-for-five-circuits-december-2026) its five circuits | Look again when LibreWXR covers one of them |

## Done lately

Newest first. Older ones are in the [merged pull requests](https://github.com/mveen/Companion-for-MultiViewer/pulls?q=is%3Apr+is%3Amerged).

| # | What | When |
| --- | --- | --- |
| | A window outside the screens comes back: by itself, with **Bring here** or from the menu | 24 December 2026, #162 |
| Q8, Q9 | The largest Rust files split, TypeScript types made from Rust | 24 December 2026, #158 |
| Q10 | The newest Svelte, without old notation | 24 December 2026, #157 |
| S7 | Connection with the phone encrypted; what remains is under Security | 24 December 2026, #156 |
| O5, S8, S10 | A channel for test versions, signed checksums, and a choice about the encryption library; part of S8 remains | 24 December 2026, #155 |
| D2, D3 | Made-up recordings in the tests, values from OpenF1 apart | 24 December 2026, #154 |
| Q11, Q12, U6, U8 | OpenF1 asked in turns, safer importing, better contrast, “now” translated; and numbers on the circuit map (U7, partly) | 24 December 2026, #153 |
| Q1 | Mac-only code checked on Linux, so pull requests no longer wait for a Mac | 24 December 2026, #151 |
| U2 | Nothing flashes with **Reduce motion**, small texts easier to read | 24 December 2026, #150 |
| U5 | **Report a problem** in the app | 24 December 2026, #149 |
| Q3–Q6 | ESLint, more tests, the whole app started automatically, one layout for Rust | 24 December 2026, #147 and #148 |
| | Repository public with its downloads, protected `main`, private reporting of vulnerabilities, scans and the feature page | 24 December 2026, #138 to #141 |
