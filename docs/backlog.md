# Backlog

What is not good enough yet, and what we check regularly. New features are not on this list; those start as an
[issue](https://github.com/mveen/Companion-for-MultiViewer/issues).

Updated on 24 December 2026. **Priority:** 1 = before or right after going public, 2 = next, 3 = when it fits.

## Regular checks

| How often | Check | Now | Goal |
| --- | --- | --- | --- |
| Every change | Tests, types, rules, layout, screens, the whole app on Linux, and the core on a Mac | Automatic | Keep; the Mac is not always free ([Q1](#quality)) |
| Every change | Secrets in the code | Not done | Automatic ([S1](#security)) |
| Daily | Do the outside services still answer in the form we expect: OpenF1, circuit data, radar, forecast, map? | [Automatic](testing.md#the-daily-check), with an issue when it fails twice | Keep |
| Daily | Is there a new version of MultiViewer? Its old player disappears on 1 February 2027 | Automatic issue, then `mv-check` on the Mac | Keep |
| Daily | Can the newest version be downloaded, and does `latest.json` fit it? | Automatic, with an issue when it fails twice | Keep |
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
| S1 | 1 | Nothing stops a key or password from being committed by accident | Switch on secret scanning with push protection; free for public repositories |
| S4 | 1 | `main` can be changed without checks | A rule for `main`: only through a pull request, with green checks, no force push |
| S6 | 2 | No independent review of the code | Ask for one once the code is public, starting with `phone.rs`, `hue.rs` and the updater |
| S7 | 2 | The phone connection is not encrypted | Investigate encryption inside the page, or an app per phone |
| S10 | 3 | rustls advises against its ring encryption, because that has no post-quantum protection | Try `aws-lc-rs` for the connections to the internet; check the size of the app and the build on the Mac |
| S8 | 3 | Users cannot check that a download was built from this code | List the packages per release (SBOM) and publish checksums |
| S9 | 3 | Not notarised by Apple | Needs a paid account; reconsider if many people use the app |

## Quality

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| Q1 | 2 | The Mac check sometimes waits long, or fails, because GitHub has no Mac free | See how often it happens; run it again by hand then |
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
| O5 | 3 | Test versions reach testers by hand | A separate channel for test versions |

## Users

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| U1 | 2 | No check with a screen reader or on colour blindness | Check the settings window with VoiceOver, and every window in a colour blindness simulation |
| U2 | 2 | The crash alert flashes even if macOS is set to reduce motion | Show it without flashing then |
| U3 | 2 | German, French and Spanish were not read by native speakers | Ask users for corrections, per language |
| U4 | 2 | The phone page was never tried on a real iPhone | Find a tester |
| U5 | 2 | Reporting a problem takes work: collecting the version, logs and settings | A button that copies this, without private keys |
| U6 | 3 | Loose colours and too many text sizes, some under 11 px | Bring them in line with the [design system](design-system.md) |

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
6. [ ] Straight after: private vulnerability reporting, secret scanning (S1), code scanning and the rule for `main`
   (S4). Set a description, topics and the address of the feature page.
7. [ ] Switch on GitHub Pages with **GitHub Actions** as the source, and start the workflow **Feature page** once.
8. [ ] Publish a version. `npm run release` puts it in **both** repositories: installed apps get it from the old one,
   and look here from then on.
9. [ ] A month or so later: let the old README and feature page point here, remove the second update address from
   `src-tauri/tauri.conf.json`, and archive the old repository. **Never delete it**: an app that was
   not updated for a year still looks there.
