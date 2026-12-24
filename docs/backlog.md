# Backlog

What is not good enough yet: **only open work**. Something solved is taken off; what was done is in the
[merged pull requests](https://github.com/mveen/Companion-for-MultiViewer/pulls?q=is%3Apr+is%3Amerged). New features
start as an [issue](https://github.com/mveen/Companion-for-MultiViewer/issues), and what comes back regularly is in
[Testing](testing.md#regular-checks-by-hand).

Updated on 24 December 2026. **Priority:** 1 = now, 2 = next, 3 = when it fits.

## Security

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| S6 | 2 | No independent review of the code | Ask for one, starting with `phone_seal.rs`, `phone.rs`, `hue.rs` and the updater |
| S7 | 3 | The phone page itself still loads over HTTP; someone who can change traffic on the network could replace it ([decision 15](decisions.md#15-encryption-inside-the-phone-page-december-2026)) | Look every year whether browsers offer something for devices at home |
| S8 | 3 | Nobody can check that a download was built from this code: two builds are never the same | See which differences are left when the time of the build and folder names are fixed |
| S9 | 3 | Not notarised by Apple | Needs a paid account; reconsider if many people use the app |

## Quality

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| Q1 | 3 | GitHub sometimes has no Mac free at night, so the tests on a Mac can lag behind | See how often it happens; `npm run verify` on a Mac does the same |
| Q7 | 2 | How often crash alerts are missed or false is unknown | Collect recordings of crashes and quiet laps, and count |
| Q13 | 3 | Nobody notices when a link to the internet in the documentation breaks | Let a monthly check open an issue |
| Q14 | 2 | **Old data** was only tried with a fake MultiViewer; a real one may stand still at moments we do not know | Watch a live session and a replay, also with a pause and a red flag |

## Operations

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| O4 | 2 | One person, one Mac and one key can publish | Describe who could take over, and try once to restore the key from its backup |
| O6 | 3 | The [test channel](releasing.md#publish-a-test-version) was never used for real, only with a fake GitHub | Publish one test version, and install it from an app with **Also get test versions** on |
| O7 | 3 | The old [downloads repository](https://github.com/mveen/companion-for-multiviewer-releases) is still in use, because apps installed before 24 December 2026 look for updates there | From the end of January 2027: let its README and page point here, remove the second update address from `src-tauri/tauri.conf.json`, and archive it. **Never delete it**: an app that was not updated for a year still looks there |
| O8 | 3 | The [checks by hand](testing.md#by-hand-on-a-mac) before a release are done from memory | Let `npm run release` show the list and ask |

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
| D5 | 3 | Nothing reminds us of the [checks before a season](testing.md#regular-checks-by-hand) | Let a yearly check open an issue in February |
