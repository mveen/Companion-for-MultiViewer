# Backlog

What is not good enough yet: **only open work**. Something solved is taken off; what was done is in the
[merged pull requests](https://github.com/mveen/Companion-for-MultiViewer/pulls?q=is%3Apr+is%3Amerged). New features
start as an [issue](https://github.com/mveen/Companion-for-MultiViewer/issues), and what comes back regularly is in
[Testing](testing.md#regular-checks-by-hand).

Updated on 31 December 2026. **Priority:** 1 = now, 2 = next, 3 = when it fits.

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
| Q14 | 2 | **Old data** was only tried with a fake MultiViewer; a real one may stand still at moments we do not know | Watch a live session and a replay, also with a pause and a red flag |

## Operations

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| O4 | 2 | One person, one Mac and one key can publish | Describe who could take over, and try once to restore the key from its backup |

## Users

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| U1 | 2 | The settings window was never tried with VoiceOver on a Mac | Try it; the names and announcements are there |
| U3 | 2 | German, French and Spanish were not read by native speakers | Ask users for corrections, per language |
| U4 | 2 | The phone page was never tried on a real iPhone | Find a tester |
| U7 | 3 | On the circuit map, cars close together in a small window have no room for their number and differ only by team colour; the numbers were only tried with made-up positions | Look at it during a real race |
| U8 | 3 | The running difference (`~`) in **Flying laps** was only checked with recorded positions and a fake qualifying, not next to a real MultiViewer | Watch a qualifying session on the Mac |
| U9 | 2 | Setups with MultiViewer’s video windows were only tried with a fake MultiViewer | Save and show one on the Mac: two screens, full screen, an onboard that is not open |
| U10 | 2 | Opening the live session after starting MultiViewer was only tried with a made-up live session: the start page of F1 TV was real, but nothing was live, and the links were never tried in MultiViewer | Start Companion with MultiViewer closed during the test days in Bahrain, from 24 February 2027 |

## Data and terms

| # | Prio | What is missing | First step |
| --- | --- | --- | --- |
| D4 | 3 | RainViewer is commercial and not open source; on 24 December 2026 [no open radar fitted](decisions.md#12-rainviewer-stays-for-five-circuits-december-2026) its five circuits | Look again when LibreWXR covers one of them |
