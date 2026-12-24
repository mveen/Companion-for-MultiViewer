# Decisions

The choices that shaped Companion, with what was given up for them. A short form of
[architecture decision records](https://adr.github.io/). Add a new one at the bottom; do not rewrite an
old one but mark it as replaced.

## 1. A new app instead of continuing an existing one (December 2026)

**Situation.** An older open-source viewer with similar ideas existed, but did not run well on modern
Macs.
**Decision.** Build a new, small app and start with only the windows that were really used: race control
messages, sector status and crash detection.
**Consequence.** Everything had to be made again, but nothing old had to be kept alive.

## 2. Tauri, Rust and Svelte (December 2026)

**Situation.** Several always-on-top windows run next to a number of video streams.
**Decision.** Tauri, which uses the web engine of macOS, with a Rust core and Svelte pages.
**Not chosen.** Electron, which brings a whole browser along and uses more memory and battery.
**Consequence.** A small app. macOS details sometimes need separate code, and the app has to be tested on
a real Mac.

## 3. One connection to MultiViewer (December 2026)

**Decision.** Only the core talks to MultiViewer; windows receive events.
**Not chosen.** Each window asking for its own data, which is simpler to write.
**Consequence.** All windows show the same moment, MultiViewer gets the same few questions however many
windows are open, and there is one place for errors and memory.

## 4. Rules separate from the app (December 2026)

**Decision.** Whatever decides something is written without Tauri, and where possible without network.
**Consequence.** Hundreds of fast tests that run on any computer. The price is some extra files that only
connect things.

## 5. Open and European services first (December 2026)

**Decision.** Prefer open source and European services; no service that needs an account or a key.
**Exceptions, on purpose.** RainViewer, a commercial service, at five circuits where no open ground
radar was found. GitHub (Microsoft, United States), for the code and downloads: Codeberg, the European
alternative, [excludes projects mostly written by AI](https://linuxiac.com/codeberg-bans-projects-mostly-written-by-generative-ai/).
**Consequence.** Some data is less detailed, and the app says so where it matters.

## 6. No Apple developer account (December 2026)

**Situation.** Notarisation needs a paid yearly membership; the project should cost nothing.
**Decision.** Sign the app without an Apple certificate, and sign updates with a key of the project.
**Consequence.** macOS asks for confirmation at the first start. Later updates need no extra step and are
refused when the signature is wrong.

## 7. Publishing by hand (December 2026)

**Decision.** `npm run release` on the maintainer’s Mac. GitHub Actions only checks.
**Not chosen.** Automatic releases, because the signing key would have to be stored at GitHub.
**Consequence.** Someone who takes over the GitHub account cannot make an update that the app accepts.
Releases do depend on one person and one Mac.

## 8. OpenF1 as the archive for replays (December 2026)

**Situation.** MultiViewer only gives the state at the moment on screen. Formula 1’s own archive, used
at first, started refusing requests.
**Decision.** Use [OpenF1](https://openf1.org/) for laps and race control messages of finished sessions.
**Consequence.** Skipping a red flag without spoilers became possible. It is only free for
non-commercial use, and data appears some time after a session.

## 9. The phone page over plain HTTP (December 2026)

*Replaced by [decision 15](#15-encryption-inside-the-phone-page-december-2026).*

**Situation.** A phone browser shows heavy warnings for a certificate made at home.
**Decision.** A page over HTTP within the own network, off by default, with a key in the QR code and a
fixed list of actions.
**Not chosen.** An app per phone, or a connection through a server on the internet.
**Consequence.** Works on Android and iPhone without installing anything, but only belongs on a network
you trust.

## 10. One public repository with its full history (December 2026)

**Situation.** The code was private and the downloads were in a second, public repository.
**Decision.** Bring both together in this repository and keep the whole history, including every pull
request.
**Not chosen.** A clean start without history, which would hide how the app was made.
**Consequence.** Older descriptions are partly in Dutch, and early mistakes are visible too. Installed apps
still look in the old repository: it gets one more version and is then archived, never deleted.

## 11. Dependabot for package updates (December 2026)

**Situation.** Packages were updated when someone thought of it.
**Decision.** Dependabot: one grouped pull request a week per kind of package, only for versions of a week old.
**Not chosen.** Renovate: also open source and with more options, but its hosted version is one more
company with write access to the code.
**Consequence.** The maintainer still merges every update, after the automatic checks.

## 15. Encryption inside the phone page (December 2026)

**Situation.** Over plain HTTP ([decision 9](#9-the-phone-page-over-plain-http-december-2026)) anyone listening in
on the Wi-Fi could copy the key and press the buttons. A certificate made at home still gives heavy warnings.
**Decision.** The page still comes over HTTP, but encrypts everything after that itself. Phone and Mac already share a
256-bit key from the QR code, in the part of the address that a browser never sends. Per connection both add
32 random bytes, and HKDF-SHA256 makes separate keys for each purpose, much like TLS 1.3 with a key known
beforehand. Messages are encrypted with ChaCha20-Poly1305 and numbered; a button also carries the Mac’s clock,
so that one that was held up for 20 seconds does nothing. Texts are filled up to 512 bytes, because the length would
give away the button.
**The packages.** A browser has no `crypto.subtle` on an HTTP page. `@noble/ciphers` and `@noble/hashes` are small,
maintained, MIT-licensed, without other packages, and audited by Cure53 (in 2024 and 2022, for version 1.0). The Mac
uses `ring`, which was there already. Both sides are tested against published examples and the same test vectors.
**Not chosen.** A key exchange (X25519, as in Noise). It would protect old recordings if the key leaks later, but
those only hold race data and button presses, and it needs a third package and more steps to get wrong. An app per
phone, or a server on the internet: see decision 9. Keeping the old way for old pages: that would keep the hole.
**Consequence.** Listening in gives nothing useful, and paired phones keep working. Someone who can change the traffic
can still replace the page while it loads; only HTTPS or an app solves that. So it still belongs on a network
you trust.
