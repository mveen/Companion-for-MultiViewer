<p align="center"><img src="website/img/hero.png" alt="Companion windows: a yellow flag on the circuit map, the crash alert for Albon and the battle radar" width="720"></p>

<h1 align="center">Companion for MultiViewer</h1>

<p align="center"><b>See what the broadcast doesn’t show you.</b><br>
Sixteen small live windows on top of <a href="https://multiviewer.app/">MultiViewer for F1</a>: who is about to be
overtaken, where a pit stop would put them, and what just happened in sector 7.</p>

<p align="center">
  <a href="https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/Companion-for-MultiViewer.dmg"><b>Download for Mac, free</b></a>
  &nbsp;·&nbsp;
  <a href="https://mveen.github.io/Companion-for-MultiViewer/">Feature page</a>
  &nbsp;·&nbsp;
  <a href="docs/user-guide.md">User guide</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/mveen/Companion-for-MultiViewer/releases">All versions</a>
</p>

<p align="center">Mac with Apple Silicon · live or replay · no account, no adverts, no tracking<br>
English · Nederlands · Deutsch · Français · Español</p>

---

## What it is

MultiViewer lets you watch several Formula 1 streams side by side. Companion is a separate,
free Mac app that works next to it. It reads the live timing MultiViewer already has on your Mac,
works out what matters, and shows it in small windows over the video. It also keeps all
your screens on the same second.

It is an **independent hobby project**, not affiliated with MultiViewer or Formula 1. You need
MultiViewer, and whatever subscription it needs for the streams; Companion itself shows no video.

**Good to know before you look at the code:** the code was written by an AI, Claude, directed and
tested by one person. [How it was built](docs/how-it-was-built.md) is open about what that means.

## The windows

Open only the ones you need, put them where you like, and save the arrangement.

### Track and weather

- **Race control message**: every penalty, investigation and deleted lap, briefly over the video.
- **Sector overview**: the flags on the real shape of the circuit, with your drivers on it, or as a
  small row of blocks.
- **Crash detection**: the driver’s name as soon as a car stops. Companion watches the cars itself,
  so it usually does not wait for a message.
- **Rain radar**: rain at the circuit for the last 10 minutes and the next hour, and the outlook for
  three hours.

<p>
  <img src="website/img/sectors.webp" alt="Circuit map with yellow flags in sectors 6 and 7 and Albon standing still between them" width="400">
  <img src="website/img/radar.webp" alt="Rain radar around Spa-Francorchamps" width="330">
</p>

### Battles and strategy

- **Battle radar**: the fights now and the fights about to start. Over 23 races of 2026, about three
  in four predicted battles happened ([how that was tested](tools/battle-backtest.md)).
- **Pit stops**: every stop, who wins the undercut, and where every car would rejoin if it stopped
  now, with open time penalties counted in. Under a Safety Car it shows who gets a free stop.
- **Tyre wear**: the time each driver loses per lap, corrected for fuel, and a warning when the tyres
  suddenly give up.
- **Crossover**: in changing weather, slicks against intermediates, and whether a stop still pays off.

<p><img src="website/img/strategy.webp" alt="Strategy tab: Leclerc would rejoin in P14 between Bearman and Lawson" width="740"></p>

### Drivers and pace

- **My driver**: position, gaps, tyres, penalties and messages of your favourite; up to four at once, each as a panel or as one line over the video.
- **Long runs**: the race simulations hidden in free practice.
- **Knockout board**: in qualifying, who is out, and who can still save themselves.
- **Flying laps**: every qualifying lap in progress, with sector times, and whether it will be enough.
- **Potential**: each driver’s best three sectors added up, and the theoretical pole.

<p>
  <img src="website/img/driver.webp" alt="Max Verstappen in P3, 0.7 seconds behind Piastri and closing" width="330">
  <img src="website/img/quali.webp" alt="Q2 with the cut-off under P10 and Hadjar on course for P7" width="400">
</p>
<p><img src="website/img/line-pass.webp" alt="My driver as one line: Leclerc in P5, and below it that he passes Hamilton" width="740"></p>
<p><img src="website/img/flying.webp" alt="Flying laps in Q2: Hadjar heads for P8 and would go through, Sainz falls short" width="370"></p>

### Replay and camera

- **Moments**: every incident in a list. Click one and all screens go back to it.
- **What I missed**: one key when you leave the room, the same key when you are back.
- **Director**: one onboard that switches to the most exciting car by itself.

<p>
  <img src="website/img/moments.webp" alt="List of penalties, incidents and flags" width="400">
  <img src="website/img/director.webp" alt="The Director shows Albon, who has stopped on track" width="250">
</p>

### And also

- **Click a driver** in one window and he lights up in all of them, on your phone too.
- **Always in sync**: the other screens, Live Timing and every Companion window follow the main video.
- **Keyboard shortcuts** for all screens at once, including a spoiler-free skip of a red flag in a
  replay.
- **Phone** as a remote control and third screen, on your own Wi-Fi.
- **Philips Hue lights** that follow the flags.
- **Your own fonts** in the overlay windows, if you like others better.
- **Setups** per session that open by themselves, with MultiViewer’s video windows if you like, and a backup of your settings in one file.

The [user guide](docs/user-guide.md) explains every window and setting. The pictures show
sample data.

## Install

1. [Download the app](https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/Companion-for-MultiViewer.dmg),
   open the file and drag **Companion for MultiViewer** to **Applications**.
2. Open the app once and close the warning with **Done**.
3. Go to **System Settings > Privacy & Security**, scroll down, click **Open Anyway** and confirm.

Want to be sure the download is the real one? [Check it](SECURITY.md#check-a-download).

macOS asks this once, because the app is not notarised by Apple: that needs a paid developer
account. Later versions install from within the app, only when you press **Install and restart**, and
only when they are signed with the project’s own key.

Then start MultiViewer, open a session with Live Timing, and switch on the windows you want.

## Privacy and security in short

- No account, no analytics, no crash reports sent. Settings and logs stay on your Mac.
- The app only connects to the services it needs, and all of them are listed: in
  [PRIVACY.md](PRIVACY.md) and in the app under **About Companion**. Your own location is never used.
- Every window may only do what it needs, and can only reach the addresses on that list.
- Found a vulnerability? Please [report it privately](SECURITY.md).

## How it works

A core written in [Rust](https://www.rust-lang.org/) asks MultiViewer’s local API for the timing
data, about four times a second, and does the calculations. Each window is a small
[Svelte](https://svelte.dev/) page that only shows the result. [Tauri](https://tauri.app/) makes it
one Mac app, using the web engine that is already in macOS.

```mermaid
flowchart LR
  MV["MultiViewer<br>on your Mac"] -->|live timing| Core["Companion core<br>(Rust)"]
  Core -->|sync and jump| MV
  Core -->|results| W["16 windows<br>(Svelte)"]
  Core -.->|if switched on| P["Phone, Hue lights<br>own network"]
  Net["Internet<br>OpenF1, circuit shapes, F1 TV"] --> Core
  Rain["Radar and forecast<br>only for the rain radar"] --> W
```

## Documentation

| For | Read |
| --- | --- |
| Users | [User guide](docs/user-guide.md) · [Privacy](PRIVACY.md) · [Data sources and licences](docs/data-sources.md) |
| Curious readers | [How it was built, with Claude](docs/how-it-was-built.md) · [Decisions and why](docs/decisions.md) · [Backlog: what is not good enough yet](docs/backlog.md) |
| Developers | [Architecture](docs/architecture.md) · [Design system](docs/design-system.md) · [Coding standards](docs/coding-standards.md) · [Testing](docs/testing.md) · [Releasing](docs/releasing.md) |
| Everyone who wants to help | [Contributing](CONTRIBUTING.md) · [Security policy](SECURITY.md) |

To build it yourself on a Mac with [Node.js](https://nodejs.org/) 24 and [Rust](https://rustup.rs/):

```
npm ci
npm run dmg
```

The `.dmg` appears in `src-tauri/target/release/bundle/dmg/`.

## Licence

The code is under the [MIT licence](LICENSE). Data, fonts and packages from others keep their own
licence, also the values from OpenF1 in `src/lib/openf1`: see [Data sources and licences](docs/data-sources.md).

<sub>Companion for MultiViewer is not affiliated with MultiViewer, Formula 1 or any related company.
F1, FORMULA 1 and related marks are trademarks of Formula One Licensing B.V. The rain radar is not a
safety or forecast service.</sub>
