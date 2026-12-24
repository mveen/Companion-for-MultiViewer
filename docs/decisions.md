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
radar was found ([decision 12](#12-rainviewer-stays-for-five-circuits-december-2026)). GitHub (Microsoft, United States), for the code and downloads: Codeberg, the European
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

## 12. RainViewer stays for five circuits (December 2026)

**Situation.** Searched on 24 December 2026 for an open radar to replace RainViewer: free, without an account,
key or own server, allowed to show, and as pictures that a web page can load.

| Circuit | What exists | Why it does not fit |
| --- | --- | --- |
| All five | [LibreWXR](https://github.com/JoshuaKimsey/LibreWXR) 1.2.0, already used elsewhere | No ground radar in these countries, only a satellite estimate |
| Melbourne | [Bureau of Meteorology](https://www.bom.gov.au/catalogue/data-feeds.shtml) | Pictures over FTP only; [publishing needs an agreement](https://www.bom.gov.au/copyright) |
| Istanbul | [MGM](https://www.mgm.gov.tr/sondurum/radar.aspx?rG=anm&rR=34C) | [No reuse without permission](https://mgm.gov.tr/site/yasal-uyari.aspx) |
| Istanbul | [European composite](https://eumetnet.github.io/openradardata-documentation/1-ORD-API-overview/), CC BY 4.0 | Raw files, no map pictures; we found nothing that says Türkiye is in it |
| São Paulo | [REDEMET](https://ajuda.decea.mil.br/base-de-conhecimento/api-redemet-produtos-radar/) | Needs an account and a key |
| São Paulo | [INPE](https://www.gov.br/pt-br/servicos/obter-dados-para-previsao-de-curtissimo-prazo-em-tempo-quase-real-inpe) | A website; no documented way for an app to ask |
| Mexico City | The website of the weather service (SMN) | No open licence or interface found, only [an archive from 2004](https://data.ucar.edu/hu/dataset/42681651-534f-43ae-9cbc-4992ba7d9a48) |
| Shanghai | [CMA](https://www.uni-jena.de/394405/nmdsc) | Needs registration, with little data per day for foreign users |

**Decision.** Keep RainViewer there. This was judged from documentation and terms; the services themselves
were not tried.
**Not chosen.** The satellite estimate of LibreWXR, which is coarser than ground radar, and turning raw radar files
into pictures on an own server.
**Consequence.** One commercial service remains, for five circuits. The first to look at again is LibreWXR: a
country it adds needs only a small change in the app.
