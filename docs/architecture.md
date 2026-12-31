# Architecture

How Companion is put together, and why. The structure loosely follows [arc42](https://arc42.org/).
Choices with their alternatives are in [Decisions](decisions.md).

## Goals

1. **Reliable during a live session.** A window that shows something wrong or freezes is worse than no
   window. A hiccup in MultiViewer or on the internet must not take the rest down.
2. **Always the same moment as the video**, live and in a replay, also after a jump.
3. **Light.** It runs next to several video streams, often on a laptop.
4. **Private and small.** No server of our own, no account, as few connections as possible.
5. **Changeable by one person with an AI.** Rules that matter are guarded by tests, not by memory.

## Around the app

```mermaid
flowchart TB
  User([You])
  subgraph Mac["Your Mac"]
    MV["MultiViewer<br>GraphQL on 127.0.0.1:10101"]
    C["Companion"]
  end
  subgraph Home["Your own network, only if switched on"]
    Phone["Phone browser"]
    Hue["Philips Hue Bridge"]
  end
  subgraph Web["Internet"]
    Circ["MultiViewer circuit data"]
    OF["OpenF1"]
    FT["F1 TV: which session is live"]
    GH["GitHub: updates"]
    Rain["LibreWXR, Open-Meteo,<br>OpenFreeMap, RainViewer"]
  end
  User --> C
  C <-->|timing, sync, seek| MV
  Phone <-->|port 10133, encrypted| C
  C --> Hue
  C --> Circ
  C --> OF
  C --> FT
  C --> GH
  C -->|rain radar window only| Rain
```

What each connection is for and what it sends is in [PRIVACY.md](../PRIVACY.md).

## Inside the app

Companion is one [Tauri 2](https://tauri.app/) app with two halves:

- **The core** (`src-tauri/src`, Rust) talks to the outside world, remembers the session and does
  the calculations that need every measurement.
- **The windows** (`src/`, Svelte 5 and TypeScript) show the result. Each window is its own web page in
  WebKit, the web engine of macOS. A window never asks MultiViewer anything itself.

```mermaid
flowchart LR
  MV["MultiViewer"] --> M["multiviewer.rs<br>asks"]
  M --> L["client.rs<br>the loop, every 250 ms"]
  L --> S["session.rs<br>remembers and calculates"]
  S --> P["publish.rs<br>sends what changed"]
  P -->|events| W["windows<br>live.svelte.ts"]
  P --> T["phone_task.rs<br>lights_task.rs"]
  W -->|commands| R["lib.rs"]
  R --> Y["sync, director.rs<br>placement.rs, ..."]
  Y --> MV
```

### One measurement, step by step

1. `client.rs` asks MultiViewer for the current state: every 250 ms while an overlay is visible or the
   lights are on, otherwise every 2 seconds and without the large car data.
2. `contract.rs` checks that everything Companion relies on is there. If something stays missing for
   10 seconds, the settings window says so.
3. `session.rs` updates everything that has a memory: laps, tyres, pit stops, crashes, qualifying,
   moments. What has to start again after a jump does so in one function, `reset`, so nothing is
   overlooked.
4. `publish.rs` compares the result with what it sent before and emits only what changed. It also keeps
   the last state, so a window that opens later is filled at once (`current_state`).
5. In the window, `live.svelte.ts` receives the events and Svelte redraws what depends on them.
   Display rules that need no memory, such as which battles to show, are plain functions in `src/lib`.

### Where things are

| Part | Files in `src-tauri/src` |
| --- | --- |
| Connection with MultiViewer | `client`, `multiviewer`, `graphql`, `contract`, `publish` |
| The session and its calculations | `session`, `model`, `timing`, `laps`, `quali`, `lap_estimate`, `lap_delta`, `pits`, `tyres`, `passes`, `crash`, `positions`, `weekend` |
| Other data | `circuits`, `openf1`, `lap_archive`, `weekend_fetch`, `timeline`, `pit_topics` |
| Steering MultiViewer | `sync`, `director`, `player_layout` (video windows in a setup), `desktops`, `shortcuts`, `away`, `start_multiviewer`, `live_session` (which one is live on F1 TV) |
| Windows and menus | `windows`, `clicked` (the driver you clicked), `placement`, `places`, `geometry`, `fonts` (your own), `on_top`, `window_menu`, `app_menu`, `zoom`, `profiles`, `profile_windows` |
| Own network | `phone`, `phone_seal` (its encryption) and `phone_task`, `hue`, `lights` and `lights_task` |
| Files and logs | `storage`, `backup`, `lap_log`, `panic_log`, `problem_report` |
| Start and shared helpers | `main`, `lib`, `common`, `reading` (single values from MultiViewer) |
| Only in the tests | `ts_types` (makes `lib/coreTypes.ts`) |

`model`, `crash`, `pits` and `sync` are folders with one file per subject. The top of their `mod.rs` says what
is where; the rest of the app uses the names from `mod.rs`.

| Part | Files in `src` |
| --- | --- |
| One page per window | `routes/<window>/+page.svelte` |
| The list of all windows | `lib/windows.ts` |
| Types of what the core and the windows send each other | `lib/coreTypes.ts`, made from the Rust types ([decision 16](decisions.md#16-typescript-types-made-from-the-rust-types-december-2026)) |
| Rules and calculations for display | `lib/*.ts`, each with a `.test.ts` next to it |
| Settings window | `routes/config`, `lib/config` |
| Rain radar | `routes/radar`, `lib/radar` |
| Phone page | `routes/phone`, `lib/phone` |
| Languages | `lib/i18n` |
| Look | `lib/theme.css`, `lib/overlay.css`, `lib/Panel.svelte`; see the [design system](design-system.md) |

### The most important pattern: rules without the app around them

Files that decide something do not know Tauri, and most do not know the network either. Time, data and
the receiver of events are passed in (`EventSink`, `Host`). So the rules can be tested in milliseconds
on any computer, and the whole polling loop runs in a test against a fake MultiViewer. Only thin files,
such as `placement.rs` (its rules are in `places.rs`) and `phone_task.rs`, connect the rules to real windows.

## Steering MultiViewer

- **Sync** uses MultiViewer’s own sync command: once a minute, after a screen opens or closes and
  after you scrub. Everything follows one leading screen, normally **F1 LIVE**.
- **A command from you goes first.** A press on a key interrupts the sync in the background.
- **A jump** moves the leading screen, syncs the rest, and checks that the live timing really
  follows. The session then starts again what no longer fits the new moment.
- **The Director** cannot change the driver of an open onboard, because MultiViewer has no command for
  it. It loads a new one hidden behind the old one, lines it up and then swaps them. If lining up
  fails, the old one stays.

## When something goes wrong

| What | What Companion does |
| --- | --- |
| One slow or failed answer from MultiViewer | Nothing changes for 3 seconds; crash alerts stay |
| Slow car positions | The rest does not wait for them |
| MultiViewer answers, but the data stands still for 10 seconds during a session | The settings window says so, and the windows show **Old data** |
| MultiViewer closed | Says so, waits longer between attempts, continues by itself |
| MultiViewer changed its API | Falls back to a simpler question, and names what is missing |
| One failed answer from OpenF1 | Asked once more after 2 seconds, unless you are waiting for it |
| OpenF1 or the circuit data unreachable | The window works with less, for example blocks instead of the map |
| F1 TV unreachable or changed | No session opens by itself; you choose it in MultiViewer |
| Several windows need OpenF1 at once | All questions wait for the same turns in `openf1.rs`, half a second apart, without holding up the measurements |
| Importing settings fails halfway | Everything is written next to the real files first, then swapped by renaming; the old files and the stored choices of the windows come back |
| The app stops while saving | Files are written to a temporary file first, so the old one stays whole |
| The file with your setups is damaged | It is kept apart, so that saving a new setup does not wipe it |
| Companion itself crashes | Place and reason go to `crash.log` on your Mac |

## Security and rights

Windows run under a strict Content Security Policy and may call only the commands listed for them in
`src-tauri/capabilities`. The full table is in [SECURITY.md](../SECURITY.md).

## Building and distributing

GitHub Actions checks every change on Linux, and starts the app there once with a fake MultiViewer. The
app itself is built, signed and published by hand on a Mac: see [Releasing](releasing.md). The version is
`0.1.<build>`, where the build number is the number of commits on `main`.

## Known weak spots

- **Everything rests on MultiViewer’s local API**, which can change with any update. That is why the
  contract check and `tools/mv-check.mjs` exist.
- **The Mac-only code is compiled by the automatic checks, but not tried**: windows, menus and desktops are
  only looked at by hand on a Mac.

These and others are in the [backlog](backlog.md).
