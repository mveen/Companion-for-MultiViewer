# Backlog

What is not good enough yet, and what we check regularly. New features are not on this list; those start as an
[issue](https://github.com/mveen/Companion-for-MultiViewer/issues).

Updated on 24 December 2026. **Priority:** 1 = before or right after going public, 2 = next, 3 = when it fits.

## Regular checks

| How often | Check | Now | Goal |
| --- | --- | --- | --- |
| Every change | Tests, types, screens, clippy | Automatic | Also compile the Mac-only code ([Q1](#quality)) |
| Every change | Secrets in the code | Not done | Automatic ([S1](#security)) |
| Daily | Do the outside services still answer in the form we expect: OpenF1, circuit data, radar, forecast, map? | Not done | Automatic, with an issue when it fails twice ([O1](#operations)) |
| Daily | Is there a new version of MultiViewer? | When the maintainer notices | Automatic issue, then `mv-check` on the Mac ([O2](#operations)) |
| Daily | Can the newest version be downloaded, and does `latest.json` fit it? | Not done | Automatic ([O3](#operations)) |
| Weekly | Known vulnerabilities in packages | Automatic, on Monday | Keep |
| Weekly | Updates of packages and GitHub Actions | By hand, now and then | One grouped pull request per week ([S3](#security)) |
| Weekly | Suspicious patterns in the code | Clippy only | Code scanning ([S2](#security)) |
| Weekly | All tests with the newest Rust | Only when something changes | Scheduled run |
| Monthly | Broken links and outdated texts in the documentation | Links between files at every change | Also links to the internet |
| Every release | [Checks by hand on a Mac](testing.md#by-hand-on-a-mac) | From memory | Tick the list in the release pull request |
| Every three months | Can the signing key be restored from its backup? | Unknown | Try it, and note the date |
| Every season | Pit loss per circuit, new circuits, changed F1 rules, terms of data sources | By hand | A fixed moment before the first race |

## Security

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| S1 | 1 | Nothing stops a key or password from being committed by accident | Switch on secret scanning with push protection; free for public repositories |
| S2 | 1 | No code scanning | Switch on CodeQL for TypeScript, Rust and Actions; free for public repositories. It does not read Svelte files |
| S3 | 1 | Packages are only updated when someone thinks of it | Choose Renovate (open source) or Dependabot; group updates, and wait a few days after a release |
| S4 | 1 | `main` can be changed without checks | A rule for `main`: only through a pull request, with green checks, no force push |
| S5 | 2 | GitHub Actions of others are pinned to a version that can be moved, not to a fixed commit | Pin them, and let S3 keep them current |
| S6 | 2 | No independent review of the code | Ask for one once the code is public, starting with `phone.rs`, `hue.rs` and the updater |
| S7 | 2 | The phone connection is not encrypted | Investigate encryption inside the page, or an app per phone |
| S8 | 3 | Users cannot check that a download was built from this code | List the packages per release (SBOM) and publish checksums |
| S9 | 3 | Not notarised by Apple | Needs a paid account; reconsider if many people use the app |

## Quality

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| Q1 | 1 | A mistake in the Mac-only code shows only when building on the Mac | Add a check on a macOS machine of GitHub; free for public repositories |
| Q2 | 1 | Comments in the Rust core, some tools and the workflows are in Dutch | Translate them in one pull request that changes no code |
| Q3 | 2 | No automatic layout of the code: `cargo fmt` would change most Rust files | Agree on settings, apply once in a separate pull request, then check |
| Q4 | 2 | No rules check for TypeScript and Svelte besides the types | Try ESLint with the Svelte rules; keep only rules that find real mistakes |
| Q5 | 2 | Nobody knows which code is never tested | Measure coverage once, and look only at the gaps in the core |
| Q6 | 2 | The real app is never tested automatically, only its two halves | Start the app on Linux against the fake MultiViewer; this was done by hand before |
| Q7 | 2 | How often crash alerts are missed or false is unknown | Collect recordings of crashes and quiet laps, and count |
| Q8 | 3 | Large files: `crash.rs`, `model.rs`, `sync.rs`, `pits.rs` | Split when they need work anyway |
| Q9 | 3 | Rust and TypeScript describe the same data separately | Investigate generating the types |
| Q10 | 3 | Svelte is not on the newest version; that one warns about older notation | Convert the notation, then update |
| Q11 | 3 | Leftovers: template logos in `static/`, the unused colour `--c-hidden-line` | Remove |

## Operations

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| O1 | 2 | We hear from users that a service has changed | A daily check that asks each service one small question and compares the form of the answer |
| O2 | 2 | MultiViewer updates come as a surprise. Its old player disappears on 1 February 2027 | A daily look at its changelog; run `mv-check` after each update |
| O3 | 2 | A broken download or update file would go unnoticed | Daily check of the newest release |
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
| D1 | 1 | The makers of MultiViewer were not asked what they think of an app that uses their API and name | Ask before going public |
| D2 | 2 | Small recordings with F1 timing data are in the tests | Replace them with made-up data in the same form |
| D3 | 3 | Values measured with OpenF1 have a stricter licence than the code | Keep them apart, or measure them during races |
| D4 | 3 | RainViewer is commercial and not open source | Look again for an open radar for its five circuits |

## Going public

The code and the downloads come together in this repository. In this order, because installed apps look for updates in
the downloads repository:

1. [ ] Translate the comments (Q2).
2. [ ] Point the updater, `tools/release.mjs`, the README, the feature page and the About view to this repository, in one
   pull request.
3. [ ] The maintainer reads the README, [How it was built](how-it-was-built.md) and [LICENSE](../LICENSE) once more. The whole
   history becomes visible, with names and every pull request.
4. [ ] Ask MultiViewer (D1).
5. [ ] Make this repository public.
6. [ ] Straight after: private vulnerability reporting, secret scanning (S1), code scanning (S2) and the rule for `main`
   (S4). Set a description, topics and the address of the feature page.
7. [ ] Publish the feature page from `website/` with GitHub Pages.
8. [ ] Publish a version in **both** repositories. Installed apps get it from the old one, and look here from then on.
9. [ ] Let the old README and feature page point here, and archive the old repository. **Never delete it**: an app that was
   not updated for a year still looks there.
