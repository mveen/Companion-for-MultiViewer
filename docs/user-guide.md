# User guide

Everything Companion can do. New here? The [README](../README.md) shows it in pictures and is quicker to read.

- [Requirements](#requirements) · [Install](#install)
- [Windows](#windows): [Pit stops](#pit-stops) · [Tyre wear](#tyre-wear) · [Long runs](#long-runs) ·
  [Director](#director) · [Rain radar](#rain-radar)
- [Using the windows](#using-the-windows): [Stepping away](#stepping-away) ·
  [Keyboard shortcuts](#keyboard-shortcuts) · [Moving and locking](#moving-and-locking)
- [Settings window](#settings-window) · [Lights (Philips Hue)](#lights-philips-hue) ·
  [Phone as a remote and third screen](#phone-as-a-remote-and-third-screen)
- [Something does not work](#something-does-not-work)

What Companion stores and which connections it makes is in [PRIVACY.md](../PRIVACY.md).

## Requirements

- macOS on Apple Silicon
- MultiViewer for F1 with Live Timing (or a replay) running

## Install

Download [Companion-for-MultiViewer.dmg](https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/Companion-for-MultiViewer.dmg)
(always the newest version; all versions are on
[the downloads page](https://github.com/mveen/Companion-for-MultiViewer/releases)),
open it and drag **Companion for MultiViewer** to **Applications**. If you like, first
[check that the download is the real one](../SECURITY.md#check-a-download).

### First start

The app is not signed with a paid Apple developer account and not notarised by
Apple, so macOS blocks a downloaded copy the first time:

1. Open the app once and close the warning with **Done**.
2. Go to **System Settings > Privacy & Security**, scroll down and click **Open Anyway**.
3. Confirm. Later starts work normally.

### Updates

At startup Companion checks whether there is a newer version (you can switch this off at the bottom of the settings
window; **Check for Updates…** in the app menu always works). It is only installed when you press **Install and
restart**, and only when it is signed with the project's own key.

## Windows

- **Race control message**: each new message from race control, shown briefly over the video.
- **Sector overview**: session time left, track status and flags per marshal sector, as blocks or on the shape of the
  circuit with your drivers or all cars on it. A larger window shows more racing numbers. You can turn the circuit; a compass shows where north is. Where
  race control numbers the sectors differently (Suzuka and Abu Dhabi), the map names the sectors with a flag.
- **Crash detection**: invisible until a car stops on track, then flashes the driver's name. With **Reduce motion** on
  in macOS it stays red instead. If a car's signal is lost, the alert can wait for the yellow flag.
- **Rain radar**: rain around the circuit over the last 10 minutes and the next hour, with a 3-hour outlook.
- **Moments**: the race control list, filtered by incidents, penalties or your drivers. In a replay, click a row to
  rewind every screen to just before it. In a narrow window the buttons become icons; hold the mouse over one for its name.
- **What I missed**: invisible until you come back from [stepping away](#stepping-away), then one line over the video.
- **My driver** (up to four windows): position, tyres and wear, gaps, penalties and messages of the driver you choose.
  During a pit stop it shows the time in the pit lane and where the car should rejoin; under a Safety Car or VSC whether
  a stop now would cost places. It also compares the race with the long runs in practice.
  In the settings, **Line** makes a window one line over the video: position, tyre and the gaps ahead and behind, with a
  pit stop, overtake, Safety Car or penalty below it for a moment. With **Race control message** open, the line leaves
  Safety Cars and penalties to that window. Make the window as low as it goes and everything stands on one row, which fits
  above the timing tower of the broadcast; the news then takes the place of the gaps for a moment. The same driver can be a line and a panel at once. Choosing **Line** switches **Always on top** on.
- **Battle radar**: the fights now and the fights coming, with rules you can adjust in the settings window.
- **Knockout board**: in qualifying, who is out, by how much, and who on a flying lap can still change that.
  **Show flying laps as a bar** in its settings adds their mini sectors, also of drivers higher up.
- **Flying laps**: every qualifying lap in progress as a narrow tower, closest to the finish line first: the running lap
  time, mini sectors, and sector times against the driver's own best before this lap. Purple is the fastest of everyone,
  green the driver's own best, yellow slower, white where the car is now. **EXP** in an outline is the place the lap
  should give; it fills in when the place is real. Green gets through (in Q3: pole), red falls short. Sectors still to
  come are estimated from the driver's own best ones, the last fast laps of the others, and the session before (usually
  Practice 3, only when the weather is alike). Over 28 dry qualifying sessions of 2026 the place was right or one off 82%
  of the time; in rain it is less sure. Companion remembers practice if it was open while MultiViewer showed it, and
  otherwise asks [OpenF1](https://openf1.org), which is closed from half an hour before a live session. From a
  driver's second fast lap on, `~ −0.1` is the difference so far, estimated from the positions of the cars. In four
  qualifying sessions, half were within 0.03 s of the official sector time, nine in ten within 0.1 s.
- **Potential**: in qualifying and practice, each driver's best three sectors added up, and the theoretical pole.
- **Pit stops**: every stop, who wins the undercut, and where every car would rejoin if it pitted now.
- **Tyre wear**: per driver how much time each lap costs on the current set, and a warning when the lap times climb.
- **Long runs**: the race simulations from free practice, in a table and a chart.
- **Crossover**: in a wet or drying race, slicks against intermediates (or intermediates against wets), whether a
  switch still pays off per driver, and who gambled first.
- **Director**: puts one MultiViewer onboard on the most exciting moment by itself.

### Click a driver

Click a name and that driver lights up in every window: a strip in his team colour, or a line under his name in a row
about others. **My driver** shows him too, until you click him again or press **✕ Clicked** there. If no My driver window
is open, one opens for you to place. With more of them, the first one changes, unless one shows him already; a line only when no panel is open. In Moments and
in the table of Long runs a click does something else, so there he only lights up.

### Pit stops

- **Stops** lists every stop, newest first: lap, time in the pit lane, tyres, and the position before and after. A time
  with **~** is measured by Companion, to about a quarter of a second; the others come from F1.
- **Undercut** follows a car that pits within 5 s behind the car ahead, until both have stopped. **If he pits now** shows
  where a chosen driver would rejoin.
- **Safety Car** opens by itself under a Safety Car or VSC in a race. For every car it shows where he would rejoin:
  **Free stop**, **Free · tight** (less than 1.5 s to spare), or how many places it costs. It assumes nobody else stops.
- **Strategy** shows the same for every car at once, with the room it would have: **Traffic** (less than 1.0 s behind a
  car), **Close** (within 2.0 s), **Clear air** or **Free stop**. Click a car, then drag the dashed box or use the arrow
  keys, to see what it would take to come out somewhere else. A narrow window only shows the table.

**+5 s** behind a name is a time penalty he still has to serve. He serves it at his next stop, so it counts in where he
would rejoin. The battle radar shows it too, and **My driver** says which place he would have with all open penalties
added. Drive-through and stop-and-go penalties are not counted.

**Where the pit loss comes from**, in this order:

1. Your own value. The broadcast shows it before the race: click **Enter broadcast values**, or open **Pit loss per
   circuit** in the Pit stops settings, which lists every circuit and its source.
2. Measured in this race, after two clean stops.
3. The usual loss at that circuit, from past races ([TracingInsights RaceData](https://github.com/TracingInsights/RaceData)).
4. The value from the settings window.

Under a Safety Car or VSC a stop costs less: by default 55 % and 70 % of the normal loss, adjustable in the settings. At
circuits where the loss under the VSC was measured often enough, with [OpenF1](https://openf1.org), it uses that.

### Tyre wear

**Loss per lap** is how much slower each lap gets on the current set, corrected for the car getting lighter (an
estimate). It appears after four clean laps; laps behind a Safety Car or close behind another car do not count.
**Rising** means the last five laps got slower faster than before; **CLIFF?** means the last three each lost at least
0.4 s. **Two compounds** shows, in a race, whether the driver has used two different dry compounds.

Companion collects the laps while you watch. After a jump forward in a replay it fetches the missing ones from
[OpenF1](https://openf1.org/), from an hour after the session.

### Long runs

A **long run** is at least six laps on one set within 3 s of its normal lap: how teams rehearse the race. **Average** is
corrected for fuel burning off, but how much fuel a team starts with is unknown, so a fast run may simply be a light car.
**Wear / lap** is how much slower each lap gets; **≈0** means they got faster, usually because the track gains grip.
Filter by tyre, and click up to six drivers or three teams for the chart.

Sessions you missed are fetched from [OpenF1](https://openf1.org/) about 45 minutes after they end. Only earlier sessions
of the same weekend are used, so a replay never shows what is still to come.

### Director

Open one onboard in MultiViewer and then the Director window. That onboard then switches to the car with the best
reason, in this order:

1. A car stopped on track
2. The start and restarts
3. A car that rejoins from the pits right next to another one
4. A pit stop of a top-10 car
5. The last lap and the winner
6. A flying lap that gets a car through the cut-off, or on for pole
7. The first car on intermediates or wets
8. Team-mates battling, then every other battle
9. The leader about to lap a backmarker
10. Nothing of that: your drivers and the top 3 take turns

The first five cut in right away; the others wait until the current shot had 20 seconds. **How the director works** in
the settings window explains each one, with a switch. **Hold this shot** stops all switching until you release it,
**Next** switches right away, and **Pause** stops the director.

MultiViewer cannot change the driver of an open onboard. So Companion loads the new one hidden behind the old one, lines
it up and then swaps them. That takes a few seconds, and the other screens may stutter briefly. If it cannot be lined
up, the old one stays. Nothing switches while the video is paused or the onboard is on a desktop you are not looking at.

### Rain radar

The radar shows the weather **now**, so it does not match an old replay. It follows the circuit of the session, or one you
pick in the settings window, at 25, 50 or 150 km around it. Without ground radar it says **Satellite estimate**. At
Melbourne, Shanghai, Istanbul, Mexico City and São Paulo only the hour ahead is estimated: **Radar + estimate**.

**Rain outlook** shows the next three hours according to a weather model. In a low window only one line remains.

This is not a safety or forecast service.

## Using the windows

**Keep screens in sync** (on by default) puts everything on the same moment as the screen titled **F1 LIVE**, which you can
change in the settings window: every minute, after you open or close a screen, and after you scrub. If that
screen is closed, everything follows the INTERNATIONAL screen, or else the first open one. Nothing happens while the
followed screen is paused.

### Stepping away

Press ⌃⌥A (or **Step away** in Moments) before you leave the room, and again when you are back. **What I missed** then
shows in one line what happened: overtakes, pit stops, messages, flags and stopped cars. It closes by itself, but waits
while you open the list or hold the mouse over it. In Moments the list stays until you step away again or another
session starts. In a replay, click a row to watch it.

Overtakes are not sent by F1: Companion sees them in the running order. In two races of 2026, 98% of what it found
was also in OpenF1.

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

⌃ is Control, ⌥ is Option. Change or switch off each key under **Shortcuts** at the bottom of the settings window, where you
also see whether another app already uses it. The same actions are in the **Playback** menu. When a shortcut cannot do its
job, macOS plays its alert sound.

Where a red flag ends or a session starts comes from [OpenF1](https://openf1.org/), so the jump shows nothing of what comes
next. Soon after a session OpenF1 does not have it yet. Skip red flag then searches the recording step by step; press
the key again to stop and return.

### Moving and locking

Click a window to unlock it, but not on a name (in one with buttons, its title bar), then drag it or its edges; press Esc or Done to lock it
again. A window also catches clicks where it is transparent.

Right-click a window for **Reload** and **Always on top**, and in a My driver window for **Switch driver**. **Cmd+W** closes
the active window; closing the settings window quits the app. **Cmd+Q** quits.

A window you have never placed opens on the screen with your mouse pointer; the others return to where you left them.
A place on a screen that is not connected is kept until you place the window somewhere else.

## Settings window

The list on the left holds everything you can set, with a switch per window to show or hide it. Click a line to see its
settings. The bar at the top says whether MultiViewer is running and whether a session is open. If it is not running,
Companion starts it once at its own start, and opens the page of the session that is live, with Live Timing. You can switch
both off under **Setup**, or use **Start MultiViewer** in the bar.

- **All**, **Race**, **Qualifying** and **Practice** choose which windows are listed; **Show these** opens them all.
- **Appearance** of the settings window: Auto (follows macOS), Light or Dark.
- **Language**: English, Dutch, German, French or Spanish.
- **Text size**: per window, text either grows with the window or stays fixed. All windows with fixed text share one size.
- **Fonts**, under **Text and fonts**: which font is used for names and large numbers, for other text and for digits, with an
  example. **Choose a file…** puts your own TTF, OTF, WOFF or WOFF2 file (up to 5 MB) in its place in every overlay window,
  also after a restart. **Back to default** undoes that. A font can be wider or taller: if text no longer fits,
  make the window larger.
- **Setup**: save the open windows, with their place and size, under a name. A setup can open by itself when a new
  practice, qualifying or race session starts. It can also hold MultiViewer’s **video windows**: Companion moves those that
  are open, opens what is missing and closes the rest. One video has to be open, so that it knows which broadcast. Live
  Timing, the track map and other windows can only be saved in
  [MultiViewer itself](https://multiviewer.app/docs/configuration/setups).
- **Export settings** and **Import settings**: everything except your own fonts in one file, as a backup or for another Mac. If an import goes
  wrong, your old settings stay.
- **Shortcuts**: change, switch off or reset each key.
- **About Companion**: every connection, everything that is stored, and all open-source packages with their licences.

**Cmd+=**, **Cmd+-** and **Cmd+0** zoom the settings window.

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

The newest situation wins, except that a yellow flag does not cut a crash alert short. Lights fade and never flash. They
follow what MultiViewer shows, also in a replay, and go back when a situation is over or you quit Companion.

Everything stays within your own network: no Hue account, no internet. If the lights stop working after an update, check
**System Settings > Privacy & Security > Local Network**: macOS may have forgotten the permission.

## Phone as a remote and third screen

Your phone can show what the overlays know and steer the video, in its own browser and
without an app. It is off until you switch it on.

1. Click **Phone** at the top of the list in the settings window and switch it on. If
   macOS asks whether Companion may accept incoming connections, allow it.
2. Put your phone on the same Wi-Fi network and scan the QR code with its camera.
3. For next time, choose **Add to home screen** in the browser's menu. On an iPhone it is
   under **Share**.

The buttons at the bottom always stay: 10 seconds back, pause or play, 10 seconds forward, and **…** for the rest, such as
skipping a red flag, the [Director](#director) and **Step away**. Swipe between your driver, the battles, where everyone
rejoins, and the moments. Tap a moment to see it on all screens, or the driver's name to follow another one. Tap a name
in the battles or the rejoin list to [light him up](#click-a-driver) in the windows. On its side,
the phone shows two pages next to each other. Rewinding and jumping only work in a replay.

If the page does not open:

- **VPN.** A VPN on the phone or the Mac can block your own network. Switch on "Allow LAN
  connections" (or "local network") in the VPN app, on both.
  In Proton VPN on Android: **Settings > Connection > Advanced settings > LAN connections**,
  then **Reconnect now**. On the Mac or an iPhone: **Settings > Connection > Allow LAN connections**, with
  the kill switch off.
- The phone must be on the same network; a guest network usually keeps devices apart.
- If it worked before, your router may have given the Mac another address: scan the code
  again.
- If an open page stays on **Connecting…** after an update of Companion, load it again. An icon on the
  home screen: close the page completely and open it again.
- An icon on the home screen keeps the picture it was made with. If that is an old one, remove the icon and
  add the page again.

The QR code holds a key. Without it the page shows nothing, and **Unpair all phones** makes a new one. What goes back and
forth is encrypted with that key. The page itself comes over HTTP, so use it on
[a network you trust](../SECURITY.md#known-limits).

It is made for Android and iPhone, but has not been tried on a real iPhone yet. An iPhone
differs in a few ways:

- The key stays in the address of the page, because an icon on the home screen knows only
  that address. So do not share the address with others.
- After **Unpair all phones** the icon no longer works: scan the new code, remove the icon
  and add the page to the home screen again.
- There is no full screen button. Opened from the home screen, the page has no browser bars.
- If the screen still turns off, set **Settings > Display & Brightness > Auto-Lock** to
  **Never** while you watch.

## Something does not work

- **A window stays empty.** Check the bar at the top of the settings window: it says whether
  MultiViewer is running and whether a session is open. Live timing windows need MultiViewer's
  Live Timing, live or in a replay.
- **The bar says that MultiViewer sends data Companion does not recognise.** MultiViewer was
  probably updated. Choose **Check for Updates…** in the app menu.
- **A window has disappeared.** Choose it in the settings window and press **Bring here**: it comes to
  your screen and desktop with a yellow frame. **Window > Bring Back Lost Windows** in the menu bar
  does this for all windows outside your screens, also the settings window.
- **A window says Old data.** MultiViewer still answers, but its live timing has not changed for 10 seconds while the
  session goes on. It disappears by itself when the data moves again; if not, restart MultiViewer’s live timing.
- **A shortcut does nothing.** **Shortcuts** in the settings window says whether another app
  already uses the key.
- **The phone page does not open.** See [the list under Phone](#phone-as-a-remote-and-third-screen).

Still stuck? [Report it](../CONTRIBUTING.md#report-a-problem). Under **About Companion**, **Report a problem** makes a text
with what helps to find the cause. You see it first, copy it and paste it into the form. It holds no keys, addresses, names
or anything you typed, and nothing is sent by itself.
