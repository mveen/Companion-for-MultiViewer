# Companion for MultiViewer

Small, always-on-top live windows for [MultiViewer for F1](https://multiviewer.app/):
race control, crash alerts, battles, undercuts, tyre wear, long runs, the knockout board and more, on top
of the video. Built natively for Apple Silicon with [Tauri 2](https://tauri.app/)
and Svelte.

**Download:** [Companion-for-MultiViewer.dmg](https://github.com/mveen/companion-for-multiviewer-releases/releases/latest/download/Companion-for-MultiViewer.dmg)
· [feature page](https://mveen.github.io/companion-for-multiviewer-releases/)
· [all versions](https://github.com/mveen/companion-for-multiviewer-releases/releases)

> **Not affiliated with MultiViewer, Formula 1 or any related company.**
> This is an independent hobby project.

## Requirements

- macOS on Apple Silicon
- MultiViewer for F1 with Live Timing (or a replay) running

## Install

Download [Companion-for-MultiViewer.dmg](https://github.com/mveen/companion-for-multiviewer-releases/releases/latest/download/Companion-for-MultiViewer.dmg)
(always the newest version; all versions are on
[the downloads page](https://github.com/mveen/companion-for-multiviewer-releases/releases)),
open it and drag **Companion for MultiViewer** to **Applications**.

### First start

The app is not signed with a paid Apple developer account and not notarised by
Apple, so macOS blocks a downloaded copy the first time:

1. Open the app once and close the warning with **Done**.
2. Go to **System Settings > Privacy & Security**, scroll down and click **Open Anyway**.
3. Confirm. Later starts work normally.

### Updates

When Companion starts, it checks whether there is a newer version (switch this off
at the bottom of the settings window; **Check for Updates…** in the app menu
always works). A new version is only downloaded and installed when you press
**Install and restart**, and only when it is signed with the project's own key.
Updates installed this way do not need the **Open Anyway** step again.

## Windows

- **Race control message**: each new message from race control (including DRS,
  overtake and pit lane), shown briefly over the video.
- **Sector overview**: session time left, track status, and flags and slippery
  surface per marshal sector: as blocks, or drawn on the shape of the circuit with,
  if you like, your drivers or all cars on it (choose this in the window's settings).
  A window that is too small for the circuit shows the blocks; the settings then say so,
  with a button to make it larger.
  The circuit has north at the top; you can turn it, and every circuit remembers how.
  Where race control numbers the sectors differently from MultiViewer's circuit data
  (Suzuka and Abu Dhabi), the map names the sectors with a flag instead of colouring them.
- **Crash detection**: invisible until a car stops on track, then flashes the
  driver's name. It watches speed and engine revs, and also the car's position: after
  a heavy crash the last speed can stay on screen while the car stands still.
- **Rain radar**: rain around the circuit over the last 10 minutes and the
  next hour, with a 3-hour rain outlook.
- **Moments**: the race control list, filtered by incidents, penalties or your
  drivers. In a replay, click a row to rewind every screen to just before it.
  After you have stepped away, **What I missed** lists everything since then.
- **What I missed**: invisible until you come back from stepping away (see below),
  then one line over the video with what you missed, which opens into the full list.
- **My driver** (up to four windows): for the driver you choose, position, tyres
  and how fast they wear, the gaps ahead and behind and how fast they change,
  penalties not yet served, and race control messages about that car. From the
  weekend it shows the driver's long-run rank in practice (in a race also whether
  they are now ahead of or behind that pace). Under a Safety Car or VSC it also shows
  whether a stop now would cost places, and between which two cars it would come out.
  A car that stands still on track shows **Stopped on track** instead. During a
  pit stop the title bar says **Pit**, then **Out lap**; in a race a block shows
  the time in the pit lane, where the car went in and where it should rejoin,
  and on the out lap the result: places and tyres before and after.
- **Battle radar**: the fights now and the fights coming, with rules you can
  adjust in the settings window.
- **Knockout board**: in qualifying, who is out, by how much, and who on a flying
  lap can still change that.
- **Potential**: in qualifying and practice, each driver's ideal lap (their best
  three sectors added up), how much faster that is than their best lap, how far
  each sector is from the fastest, and the theoretical pole.
- **Pit stops**: every stop (pit lane time, tyres, positions), who wins the
  undercut, under a Safety Car or VSC who can make a "free" stop, and where every
  car would rejoin if it pitted now.
- **Tyre wear**: per driver how much time each lap costs on the current set, a
  **CLIFF?** warning when the lap times suddenly climb, and in a race whether the
  driver has used two dry compounds yet (that column can be switched off in the
  settings window).
- **Long runs**: the race simulations from free practice. Each driver's best long
  run per tyre in a table, the laps of up to four drivers in a chart, and who is on
  a long run right now. Practice sessions you did not watch are filled in afterwards.
- **Crossover**: in a wet or drying race, slicks against intermediates (or
  intermediates against wets) per sector and per lap, per driver whether a switch
  pays back the pit loss before the finish, and who gambled first and how many
  places that gained. The first signal comes from the out lap's second sector, not
  after two laps. When watching live it also shows the rain outlook.
- **Director**: puts one MultiViewer onboard on the most exciting moment by
  itself: a car stopped on track, the start, a pit stop, the last lap, a battle and
  more. When nothing happens, your drivers and the top 3 take turns. You choose
  which of these count; the settings window explains how it decides.

### Pit stops

**Stops** lists every stop of the race, newest first: the lap, the time from pit
entry to pit exit, the tyres before and after, and the position before the stop and
after the out lap. A time with **~** is measured by Companion itself (to within
about a quarter of a second); without it, the time comes from F1. Stationary time
only appears when F1 sends it.

**Undercut** follows a car that pits within 5 s behind the car ahead: the gap per
lap, and whether the undercut worked once the other car has pitted and finished its
out lap. On the right, **If he pits now** shows where a chosen driver would rejoin.
The pit loss it uses is measured in the race itself (from the gap to the leader
before and after clean stops) as soon as there are two. Until then it uses the usual
pit loss at that circuit, measured from clean stops in past races (built into the
app from [TracingInsights RaceData](https://github.com/TracingInsights/RaceData),
public domain); only at a circuit it does not know does it use the value from the
settings window. Your own value from the broadcast (see below) goes above all of
this. Stops under a Safety Car, VSC or red flag do not count towards it. Under a
Safety Car or VSC it uses the lower cost of a stop at that moment (see below).

To see these values for every circuit, open **Pit loss per circuit** in the Pit
stops settings. A table shows, per circuit, the pit loss and the pit loss under the
VSC, each with where it comes from: **Race data** (with the number of stops and the
years), **Little data** (fewer than 20 stops), **Default** (no data, so the setting
or the VSC share is used) or **Your value**. Type a number into a box to use your
own value, empty the box or click **Reset** to use the data again.

**Safety Car** appears as an extra tab, and opens by itself, as soon as the Safety
Car or Virtual Safety Car is out in a race. It goes away again when race control
says "Safety Car in this lap" or F1 reports "VSC ending". For every car it shows
where he would rejoin if he pitted now, the car he would come out ahead of, and the
verdict: **Free stop**, **Free · tight** (less than 1.5 s to spare) or the number
of places it costs and to whom. It assumes nobody else stops. Behind the Safety Car
the field closes up lap by lap, so a free stop can disappear; under the VSC the gaps
stay about the same. Cars that stand still on track are left out.

What a stop costs then:

- **Your own values** first. The broadcast shows the pit loss and the pit loss under
  the VSC before the race; click **Enter broadcast values** under the pit loss line,
  or use **Pit loss per circuit** in the settings, to type them in. They are kept
  per circuit and go above everything else.
- **Under the VSC**, at circuits where it was measured often enough: the time a stop
  under the VSC saved there in 2023–2026 (from [OpenF1](https://openf1.org), the
  change in gap to the leader against the cars that did not stop).
- Otherwise a share of the normal pit loss: 55 % under the Safety Car and 70 % under
  the VSC by default, both adjustable in the settings window. Under the Safety Car
  it is always a share, because the loss depends on where the Safety Car picks up
  the field.

In the same period, each **My driver** window shows a bar under the driver's name:
the gap in seconds, a yellow zone for what a stop costs now, and the cars inside
that zone, which would get past him if he pitted.

**Strategy** does the same for every car at once. A table shows, in race order,
where each car would rejoin, how many places that costs, which cars it would come
out between, and how much room it has: **Traffic** (less than 1.0 s behind a car),
**Close** (within 2.0 s), **Clear air**, or **Free stop** (no places lost). Above
the table, a strip shows every car by its gap to the leader. Click a car (in the
strip or the table) and a dashed box shows where it would rejoin. Drag that box
between two other cars, or move it with the arrow keys, to see what it would take
to come out there: how many seconds it must gain on the car behind first, or the
pit loss it would need and whether a Virtual Safety Car would be enough. In a narrow
window only the table is shown.

### Tyre wear

**Loss per lap** is how much slower each lap gets on the current set, worked out
from the clean laps of this stint and corrected for fuel (a lighter car is about
0.04 s per lap faster; an estimate). Laps behind the Safety Car or VSC, in and out
laps, and laps less than a second behind another car are left out. A number appears
after four clean laps. **Rising** means the last five laps got slower faster than
the rest of the stint; **CLIFF?** means the last three laps in a row got at
least 0.4 s per lap slower, clearly faster than earlier in the stint.
**Two compounds** shows, in a race (not a sprint), whether the driver has used two
different dry compounds; after intermediates or wets the rule no longer applies.

MultiViewer only sends the last lap time, so Companion collects the laps while you
watch. Rewinding keeps them: going back to where you were shows everything again.
After a jump forward the laps in between are missing; in a replay (at least an hour
after the session) Companion then fetches them once from
[OpenF1](https://openf1.org/).

### Long runs

A **long run** is at least six laps on one set within 3 s of the stint's normal lap:
how teams rehearse the race in practice. In and out laps and laps behind the Safety
Car or VSC are left out; laps under yellow or far off the pace show as open dots in
the chart and do not count. **Average** is corrected for the car getting lighter as
fuel burns off (about 0.04 s per lap, an estimate), so tyre wear is not hidden. How
much fuel a team starts with is unknown, so a fast run may simply be a light car.
**Wear / lap** is how
much slower each lap gets; **≈0** means the laps got faster, usually because the track
gains grip during practice. Filter by tyre, click rows to choose up to six drivers for
the chart, or click up to three teams; the second driver of a team is dashed. **On a long run now** lists the
cars that are on one in the current session.

Companion builds the long runs live while you watch a practice session. Sessions
you missed are fetched once from [OpenF1](https://openf1.org/) about 45 minutes
after they end, as long as MultiViewer shows a session of that weekend and a
Companion window is open. Only earlier sessions of the
same weekend are used, so a replay never shows what is still to come. The weekend
is kept in the app's cache until the next race weekend.

### Director

Open one onboard in MultiViewer and then the Director window: that onboard becomes
the director screen (with more onboards open, pick which one in the window). The
director switches it to the car with the best reason, in this order. The first five
cut in right away, unless something higher in the list is on screen; the others wait
until the current shot had 20 seconds.

1. A car stopped on track (from the crash detection or a "car stopped" message from
   race control): once, for 20 seconds. Later messages about the same car do not
   bring it back.
2. Lights out (also after a red flag) and restarts: your first driver from My driver
   (none chosen: the car in second), from "Safety Car in this lap" until 10 seconds
   after the green.
3. A car rejoining from the pits right next to another one (within the battle gap),
   up to 15 seconds after leaving.
4. A pit stop of a top-10 car, while the stop lasts (up to 25 seconds). A stop of a
   car higher up takes over.
5. The last lap, from 10 seconds before the leader is expected at the line (his
   previous lap as a guide): the car in second if it is within 2 seconds, otherwise
   the leader; after the chequered flag the winner, for 20 seconds.
6. A flying lap that gets a car through the cut-off (or on for pole in Q3).
7. The first car of the session on intermediates or wets.
8. Team-mates battling within the gap.
9. Every other battle within the gap from the battle radar settings, also in a train
   of cars and below the rows the battle radar shows. Higher places first.
10. The leader about to lap a backmarker: while he is within 1.5 seconds of it (his
    last lap minus that car's gap; once lapped, F1 shows "1 LAP" instead of seconds),
    until 3 seconds after the pass, without the usual 20 seconds. Not when his last
    lap was disturbed.
11. Nothing of that: your drivers (from My driver) and the top 3 take turns, 30
    seconds each. A battle or flying lap takes over from such a turn after 10 seconds.

The settings window shows this list with its switches under **How the director
works**. Incident messages and overtakes are not used: by the time they come, the
moment is over. **Hold this shot** stops all switching until you release it, **Next** switches
right away, **Pause** stops the director. Drivers already on another onboard screen
are skipped. While the video is paused, nothing switches. The same goes while the
director screen is on a macOS desktop you are not looking at (or minimised):
MultiViewer opens new windows on the visible desktop, so the director waits until
you are back.

MultiViewer cannot change the driver of an open onboard, so a switch opens the new
onboard in exactly the same place, but hidden behind the old one and muted. Once it
plays, MultiViewer's own sync lines it up with the main feed (a new onboard usually
starts at the beginning of the broadcast); Companion checks that this worked, tries
again if not, and waits until the new onboard plays at its new place. Only then does
it come to the front, with the sound setting of the old one, and the old one closes.
If it cannot be lined up, the switch is called off and the old onboard stays: the
start of the broadcast never comes into view. You keep seeing the old onboard while
the new one loads; a switch takes a few seconds and the other screens may stutter
briefly during the sync.

### Rain radar

The radar shows the weather **now**, so it does not match an old replay. It follows
the circuit of the session, or one you pick in the settings window, at 25, 50 or
150 km around it. It covers the last 10 minutes and the next hour.

Where there is no ground radar it says **Satellite estimate**. At Melbourne,
Shanghai, Istanbul, Mexico City and São Paulo the past comes from real radar (the
last 20 minutes) and only the hour ahead is estimated; it then says
**Radar + estimate**.

Below the map, **Rain outlook** shows the next three hours according to a weather
model: rain per quarter of an hour, the chance of rain per hour, and how detailed
the model is at that circuit. Where the model only has hourly values (most places
outside central Europe and North America), the quarters are worked out from those,
and the window says so. In a low window only the one-line summary remains.

This is not a safety or forecast service.

## Using the windows

**Keep screens in sync** (on by default): every minute, shortly after you open
or close a screen, and straight after you scrub the video, everything is synced to
the video screen titled **F1 LIVE** (changeable in the settings window): the other
video screens, MultiViewer's Live Timing, and with it every Companion window. This
also works with only one video screen open. When that screen is closed, everything
follows the INTERNATIONAL screen, or else the first open screen. Nothing happens
while the followed screen is paused.

### Stepping away

The doorbell rings, the phone goes: press ⌃⌥A (or **Step away** in Moments) before
you leave the room, and the same key again when you are back. Companion then shows
what happened in between, in the order it happened: overtakes, pit stops, race
control messages, penalties, Safety Cars and flags, cars that stopped on track, and
who gained or lost places. **What I missed** puts it in one line over the video, which
closes by itself: after 3 seconds when nothing happened, 5 seconds for one to four
rows, 10 seconds for five or more. The ring around ✕ fills up until then, and waits
while you open the list or move the mouse over the line. In Moments it stays under
**What I missed** until you step away again. In a replay, click a row to watch it.

Overtakes are not sent by F1: Companion sees them in the running order. A change of
places counts only when it happened on track, so not through a pit stop, a car
retiring, under a Safety Car, VSC or red flag, or on the grid and in the formation
lap. Checked against two races of 2026
(São Paulo and Qatar), 98% of the overtakes Companion found were also found
independently by OpenF1.

### Keyboard shortcuts

These work everywhere, also while MultiViewer or another app is in front, and act on
all MultiViewer screens at once (Companion follows):

| Keys | What it does |
| --- | --- |
| ⌃⌥ Space | Pause or resume all screens, then put them on the same picture |
| ⌃⌥R | Skip a red flag: lands 30 seconds (adjustable) before the restart (replays only) |
| ⌃⌥G | Jump to just before the start of the session (replays only) |
| ⌃⌥← / ⌃⌥→ | All screens 10 seconds back or forward; press quickly several times to go further |
| ⌃⌥B | Return to where you were before your first jump or skip |
| ⌃⌥O | Hide all open overlays; press again to bring the same ones back |
| ⌃⌥A | Step away, and again when you are back: see what you missed |

⌃ is Control, ⌥ is Option. Change or switch off each key under **Shortcuts** at the
bottom of the settings window; it also says whether each key works, or whether another
app already uses it. The same actions are in the **Playback** menu. When a shortcut
cannot do its job (for example, no red flag right now) macOS plays its alert sound.

MultiViewer does not tell other apps when a red flag ends or a session starts (its
own *Skip red flag* button is not in its API). Companion reads it from the
[OpenF1](https://openf1.org/) archive instead, which has the race control messages of
the whole session ("SESSION STARTED" when the lights go out, "SESSION ABORTED" at a red
flag, and "SESSION STARTED" again at the restart). So it jumps there in one go without
showing anything of what comes next. Without OpenF1 (for example a live session, or a
replay soon after the session), Jump to session start uses the messages so far or the
planned start time, and Skip red flag looks ahead in the recording step by step (press
the key again to stop and return).

Click a window to unlock it, then drag it or its edges (in the Moments window,
click its title bar first); press Esc or Done to lock it again. A window also
catches clicks where it is transparent, so a click there does not reach the video
behind it.

**About Companion** (in the app menu, or the button at the bottom of the settings
window) lists every connection the app makes, everything it stores on your Mac, its
security measures and all open-source packages in it with their licences. That package
list is made anew on every build (`tools/licences.mjs`), so it always matches the app.

**Cmd+W** closes the active window (closing the settings window quits the
app) and **Cmd+Q** quits.

Right-click a window for **Reload** and **Always on top**; in a My driver window
also for **Switch driver**. Every window, the settings window included, is on top
by default; your choice is remembered per window. When on top, the settings window
stays above the overlays. You can also switch the settings window itself with the
**Always on top** toggle at the top of the settings window, next to the
appearance and language controls.

The settings window opens on the screen where your mouse pointer is. So does
a window you have never placed; placed windows return to where you left them.

## Settings window

The list on the left holds everything you can set: setup, screen sync, text size,
lights and phone at the top, then every window with a switch to show or hide it. Click a line to
see its settings on the right (in a narrow window they take the place of the list, and
**All settings** brings you back). The bar at the top says whether MultiViewer is
running, whether a session is open, and what starts by itself.

**All**, **Race**, **Qualifying** and **Practice** above the windows choose which ones
are listed. During a session the list starts with the windows that are useful in it; a
sprint counts as a race. Windows that are open always stay in the list. **Show these**
opens all windows of the chosen session at once.

The settings window also has:

- **Appearance** of the settings window: Auto (follows macOS), Light or Dark.
- **Language**: English (British English), Dutch, German, French or Spanish. The macOS
  menu bar follows. Every language uses a 24-hour clock and a decimal point, as in F1 timing.
- **Text size**: per window, text either grows with the window or stays fixed, so a
  smaller window scrolls instead of shrinking the text. All windows with fixed text
  share one size, which you set under **Text size**.
- **Setup**: save the windows that are open now, with their place and size, under
  a name of your own. A setup can be marked to show automatically when MultiViewer shows
  a new practice, qualifying or race session (sprint included), with the screens that
  are connected now.
- **Export settings** and **Import settings** (at the bottom): all settings, window
  positions and setups in one file, as a backup or to move to another Mac. Importing
  asks for confirmation first. Logs are not included.
- **Shortcuts** (at the bottom): change, switch off or reset each keyboard shortcut,
  and how many seconds before the restart a skip lands.
- A notice when MultiViewer sends data that Companion does not recognise, for
  example after a MultiViewer update.

**Cmd+=**, **Cmd+-** and **Cmd+0** zoom the settings window in, out and back to
normal. The window remembers its size.

## Lights (Philips Hue)

Your Philips Hue lights can follow the flags. This is separate from the overlay
windows: it also works when none is open. It is off until you set it up.

1. Click **Lights (Philips Hue)** at the top of the list in the settings window and
   press **Find my Bridge**. macOS asks whether Companion may find devices on your
   local network: allow it.
2. Choose your Bridge, or type its address, and press the round button on the Bridge.
3. Choose a room or zone, and what the lights go back to: a scene you made in the Hue
   app, a fixed colour, or off.
4. Set the colour, brightness and length for each situation: yellow flag, Safety Car,
   Virtual Safety Car and its ending, red flag, track clear again, chequered flag and
   Companion's own crash alert (off by default). **Try** shows it for a few seconds.

The newest situation wins, except that a yellow flag does not cut a crash alert short.
Lights fade and never flash. They follow what MultiViewer shows, so also in a replay,
and go back when a situation is over, when MultiViewer closes and when you quit
Companion. Companion leaves them alone until the first situation.

Everything stays within your own network: no Hue account, no internet. Only Philips
Hue with a Hue Bridge is supported. If the lights stop working after an update, check
**System Settings > Privacy & Security > Local Network**: macOS may have forgotten the
permission, because the app is not signed with an Apple certificate.

## Phone as a remote and third screen

Your phone can show what the overlays know and steer the video, in its own browser and
without an app. It is off until you switch it on.

1. Click **Phone** at the top of the list in the settings window and switch it on. If
   macOS asks whether Companion may accept incoming connections, allow it.
2. Put your phone on the same Wi-Fi network and scan the QR code with its camera.
3. For next time, choose **Add to home screen** in the browser's menu. On an iPhone it is
   under **Share**.

The buttons at the bottom always stay: 10 seconds back, pause or play, 10 seconds
forward, and **…** for the rest: skip the red flag, back to where you were, hold or change
the [Director's](#director) shot (while its window is open) and **Step away**. Above them you swipe
between your driver, the battles, where everyone rejoins after a stop, and the moments;
tap a moment to see it on all screens. Tap the driver's name to follow another one on the
phone. On its side, the phone shows two of these pages next to each other.

After **Step away** the phone shows in large letters whether the track is clear, how your
driver is doing and what you have missed so far. **I'm back** opens the list.
Rewinding and jumping only work in a replay.

If the page does not open:

- **VPN.** A VPN on the phone or the Mac can block your own network. Switch on "Allow LAN
  connections" (or "local network") in the VPN app, on both.
  In Proton VPN on Android: **Settings > Connection > Advanced settings > LAN connections**,
  then **Reconnect now**. On the Mac or an iPhone: **Settings > Connection > Allow LAN connections**, with
  the kill switch off.
- The phone must be on the same network; a guest network usually keeps devices apart.
- If it worked before, your router may have given the Mac another address: scan the code
  again.

The QR code holds a key. Without it the page shows nothing, and **Unpair all phones** makes
a new one. The phone can only do what its buttons do; it cannot reach MultiViewer itself.
The connection is not encrypted, because a browser does not accept a certificate made at
home without warnings: use it on a network you trust.

It is made for Android and iPhone, but has not been tried on a real iPhone yet. An iPhone
differs in a few ways:

- The key stays in the address of the page, because an icon on the home screen knows only
  that address. So do not share the address with others.
- After **Unpair all phones** the icon no longer works: scan the new code, remove the icon
  and add the page to the home screen again.
- There is no full screen button. Opened from the home screen, the page has no browser bars.
- If the screen still turns off, set **Settings > Display & Brightness > Auto-Lock** to
  **Never** while you watch.

## Privacy

No account, no analytics, no telemetry and no personal data. Companion reads the
local MultiViewer API on your own Mac. Besides that it only goes online for:

- the circuit layout (its shape and marshal sectors), once per circuit, from
  MultiViewer's own public API (`api.multiviewer.app`);
- at startup, one small file that says which version is the newest (from GitHub;
  can be switched off);
- lap times from [OpenF1](https://openf1.org/) (`api.openf1.org`; open source,
  free for non-commercial use): in a replay when lap times are missing after a jump
  forward, its race control messages when you press Skip red flag or Jump to session
  start, and during a race weekend the practice sessions you did not watch (at most 13
  small requests per weekend, only while MultiViewer shows a session of that weekend
  and a Companion window is open). Only the session or weekend number is sent;
- while the rain radar window is open: radar images from
  [LibreWXR](https://librewxr.net/) (CC BY 4.0; tiles with Italian radar
  CC BY-SA 4.0), a rain forecast from [Open-Meteo](https://open-meteo.com/)
  (CC BY 4.0, free for non-commercial use) and a background map from
  [OpenFreeMap](https://openfreemap.org/) (© OpenStreetMap contributors). For
  Melbourne, Shanghai, Istanbul, Mexico City and São Paulo also radar images from
  [RainViewer](https://www.rainviewer.com/) (free for personal and educational use).
  Only the circuit's position is sent, never yours.

If you use the lights, Companion also talks to your Hue Bridge, only within your own
network and encrypted. The key for it stays on your Mac, in a file only your user
account can read, and is left out of exported settings.

If you switch on Phone, Companion answers your paired phones on port 10133, only within your
own network. Nothing goes over the internet.

Keyboard shortcuts use the hot-key service of macOS: Companion only hears its own key
combinations, never anything else you type, and needs no Accessibility or Input
Monitoring permission.

The About view in the app lists every connection and everything it stores.

## Build it yourself

Needs [Node.js](https://nodejs.org/) and [Rust](https://rustup.rs/).

```
npm install
npm run dmg
```

The `.dmg` appears in `src-tauri/target/release/bundle/dmg/`. The version is
`0.1.<build>`, where the build number is the number of commits on `main`
(`tools/version.mjs`). The settings window shows the version, build number and
build date.

## Publishing a version

On the Mac, on an up-to-date `main`:

```
npm run release:setup   # once: signing key, and checks that the GitHub CLI (gh) is signed in
npm run release         # builds, signs and publishes
```

`npm run release` builds the app, signs the update with the private key in
`~/.tauri/companion-for-multiviewer.key` (its password is in the login keychain) and
publishes the `.dmg`, the update archive and `latest.json` as a new release in the
public repository `mveen/companion-for-multiviewer-releases`. The app reads
`latest.json` from the newest release there. `npm run release -- --dry-run` builds
without uploading. Publishing is always done by hand; nothing is released
automatically.

The release notes (**What's new** in the app's update bar and on the downloads
page) are the titles of the pull requests merged since the previous release, so
write those in British English. Keep a backup of the key file and its password in a password
manager: without them, installed copies can never be updated again.

## Development

```
npm install
npm test                                         # frontend tests
npm run build && npm run test:screens            # opens every window in Chrome with example data
cargo test --manifest-path src-tauri/Cargo.toml  # core tests
npm run verify                                   # everything, run before merging
npm run tauri dev                                # run the app
```

The screen tests open the built app in Google Chrome (or the browser `CHROME_PATH`
points to), without internet access. A new window needs an entry in
`src/screens/screens.spec.ts`; the test fails without one. The page for the phone has its
own tests in `src/screens/phone.spec.ts`. When the core sends
something new, renew the example data with `npm run screens:data` (about a minute
and a half).

Without MultiViewer you can use the fake server: `node tools/mock-multiviewer.mjs`
(`MODE=race` for a race with pit stops and tyre wear, `MODE=quali` for qualifying;
add `REPLAY=1` to make the race look like a replay, so Companion asks OpenF1 for
missing laps).

Every pull request and every push to `main` runs the same checks as
`npm run verify` on GitHub Actions (`.github/workflows/ci.yml`). Every Monday,
`npm audit` and `cargo audit` look for known vulnerabilities in the dependencies
(`audit.yml`). The Mac-specific code is only compiled by `npm run dmg` on a Mac.

The app writes logs (`jumps.log`, `laptimer.log`, `crash.log`) to
`~/Library/Logs/com.mveen.companion-for-multiviewer/`.

To analyse a missed or false crash alert, record what MultiViewer reports while
the moment plays: `node tools/record-session.mjs` (stop with Ctrl+C). The
recording is saved in your Downloads folder. For a small recording to use as a test,
take one measurement every 5 seconds (`EVERY=5 node tools/record-session.mjs`) and put
the file in `src-tauri/tests/fixtures`.

### After a MultiViewer update

Companion depends on MultiViewer's local GraphQL API. Two checks show whether
an update changed something Companion uses:

```
node tools/mv-check.mjs                          # with MultiViewer open: queries, sync/seek controls, player type
node tools/director-check.mjs --switch           # with a replay and one onboard open: can the director switch it?
COMPANION_RECORDINGS=~/Downloads npm run contract  # recorded sessions still give what Companion expects
```

`npm run contract` always checks the bundled recordings
(`src-tauri/tests/fixtures`); with `COMPANION_RECORDINGS` it also checks every
`*.jsonl.gz` recording in that folder. In the app, the settings window says so
when MultiViewer sends data Companion does not recognise (after 10 seconds),
instead of letting windows go quiet.

The app is in English (default), Dutch, German, French and Spanish; texts are in
`src/lib/i18n/locales`, including those of the macOS menu bar (`menu.bar.*`). English is
the source language, and every other language must have exactly the same keys. The tests
check this, and also that no text is written straight into a page.

To add a language, create its file in `src/lib/i18n/locales` and register it in
`src/lib/i18n/core.ts`, `src/lib/i18n/format.ts` and `src/lib/config/Flag.svelte`.

When Companion gets a new connection or stores something new, also update the
About texts in `src/lib/about.ts` and the locales: `about.test.ts` fails otherwise.

## Licence

[MIT](LICENSE)
