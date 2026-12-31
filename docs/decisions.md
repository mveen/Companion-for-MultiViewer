# Decisions

The choices that shaped Companion, in a few lines each: what, why, and what it costs. Add a new one at the bottom, just
as short. Do not change the choice in an old one, but mark it as replaced.

## 1. A new app instead of continuing an existing one (December 2026)

An older open-source viewer with similar ideas did not run well on modern Macs. So we built a small new app, starting
with the windows that were really used: race control messages, sector status and crash detection.

## 2. Tauri, Rust and Svelte (December 2026)

Several windows run next to a number of video streams, so the app has to be light. Tauri uses the web engine of macOS;
Electron brings a whole browser along. The price: macOS details sometimes need separate code.

## 3. One connection to MultiViewer (December 2026)

Only the core talks to MultiViewer; the windows receive events. So all windows show the same moment, and MultiViewer
gets the same few questions however many windows are open.

## 4. Rules separate from the app (December 2026)

Whatever decides something is written without Tauri, and where possible without network. That gives hundreds of fast
tests that run on any computer, at the price of some extra files that only connect things.

## 5. Open and European services first (December 2026)

No service that needs an account or a key, and preferably open source and European. Two exceptions: RainViewer
([decision 12](#12-rainviewer-stays-for-five-circuits-december-2026)), and GitHub for the code and downloads. The
European alternative, Codeberg, [excludes projects mostly written by AI](https://linuxiac.com/codeberg-bans-projects-mostly-written-by-generative-ai/).

## 6. No Apple developer account (December 2026)

Notarisation needs a paid yearly membership, and the project should cost nothing. So macOS asks for confirmation at the
first start. Updates are signed with a key of the project and need no extra step.

## 7. Publishing by hand (December 2026)

`npm run release` runs on the maintainer’s Mac. Automatic releases would need the signing key at GitHub; now someone who
takes over the GitHub account cannot make an update that the app accepts. The price: releases depend on one person and
one Mac.

## 8. OpenF1 as the archive for replays (December 2026)

MultiViewer only gives the moment on screen, and Formula 1’s own archive started refusing requests.
[OpenF1](https://openf1.org/) has the laps and messages of finished sessions, which also made skipping a red flag without
spoilers possible. It is only free for non-commercial use.

## 9. The phone page over plain HTTP (December 2026)

*Replaced by [decision 15](#15-encryption-inside-the-phone-page-december-2026).*

A phone browser shows heavy warnings for a certificate made at home. So the page comes over HTTP within the own network,
off by default, with a key in the QR code. No app per phone, and no server on the internet.

## 10. One public repository with its full history (December 2026)

Code and downloads come together here, with every earlier pull request: a clean start would hide how the app was made.
The separate downloads repository from before is no longer used.

## 11. Dependabot for package updates (December 2026)

One grouped pull request a week per kind of package, merged by the maintainer. Renovate is also open source and can do
more, but its hosted version is one more company with write access to the code.

## 12. RainViewer stays for five circuits (December 2026)

For Melbourne, Shanghai, Istanbul, Mexico City and São Paulo we found no open radar that is free, needs no account and
gives pictures an app may show. LibreWXR, used everywhere else, only has a coarser satellite estimate there. We judged
this from documentation and terms, on 24 December 2026.

## 13. Checksums signed with our own key (December 2026)

Checksums are signed with the key for updates. Only a build by GitHub could prove what a download was made from,
and that goes against [decision 7](#7-publishing-by-hand-december-2026).

## 14. Encryption by ring, not aws-lc-rs (December 2026)

`aws-lc-rs` also protects against future quantum computers, but made the app 2 MB larger, the build minutes slower and
the updater harder to set up. What Companion sends over the internet is not worth recording now to read in many years.
Look again when Tauri’s updater offers the choice, or when `ring` is no longer maintained.

## 15. Encryption inside the phone page (December 2026)

Over plain HTTP anyone on the Wi-Fi could copy the key and press the buttons. Now the page itself encrypts everything
after it has loaded, with the key from the QR code (ChaCha20-Poly1305, new keys for every connection). A browser offers
no encryption on an HTTP page, so it uses two small, audited packages. We left out a key exchange: it would only protect
old recordings of race data. Someone who can change the traffic can still replace the page while it loads.

## 16. TypeScript types made from the Rust types (December 2026)

Both sides described the same data by hand and had drifted apart. [ts-rs](https://github.com/Aleph-Alpha/ts-rs) now makes
the TypeScript side with `npm run types`; it is only used in the tests. The alternative, `specta`, had no finished version
for Tauri 2. Which command gives which type is still written by hand.

## 17. The live session from F1 TV’s start page (December 2026)

MultiViewer can only open a session by its number, and has no way to ask which one is live. Its own list of sessions is
closed to other apps and OpenF1 does not know the numbers, so only F1 TV is left. The page is not documented and may
change; then nothing opens. It can be switched off.
