# Privacy

Companion has no account, no analytics, no telemetry and no adverts. The maker receives nothing
about you or how you use the app, and cannot see who uses it. GitHub does show the maker how often
a file was downloaded, as a total.

The app shows the same facts under **About Companion**, and automatic tests compare both this page
and that view with the code.

## Connections

This is the complete list. The app’s windows cannot reach any other address. As with any website,
a server on the internet sees your IP address; Companion adds no name, device ID, cookies or
tracking.

| Service | Address | What for | When | What is sent |
| --- | --- | --- | --- | --- |
| **MultiViewer on your Mac** | `127.0.0.1:10101` | All timing data, and moving the video | All the time while Companion runs | Nothing leaves your Mac |
| **MultiViewer circuit data** | `api.multiviewer.app` | The shape of the circuit and its sectors | Once per circuit while the app runs | Circuit number and year |
| **[OpenF1](https://openf1.org/)** | `api.openf1.org` | Lap times and race control messages of finished sessions | In a replay when laps are missing or you use a spoiler-free jump; in a race weekend for earlier practice sessions | Session or weekend number; or year, circuit and session name |
| **Update check** | `github.com`, `release-assets.githubusercontent.com` | Is there a newer version? | At startup (can be switched off), when you ask, and when you switch on test versions | A request for one small file, or two if you also get test versions, and for the download if you install it |
| **[LibreWXR](https://librewxr.net/)** | `api.librewxr.net` | Radar images | While the rain radar is open | Position of the circuit |
| **[Open-Meteo](https://open-meteo.com/)** | `api.open-meteo.com` | Rain outlook | While the rain radar is open | Position of the circuit |
| **[OpenFreeMap](https://openfreemap.org/)** | `tiles.openfreemap.org` | The map under the radar | While the rain radar is open | Which map pieces are needed |
| **[RainViewer](https://www.rainviewer.com/)** | `api.rainviewer.com`, `tilecache.rainviewer.com` | Radar estimate at Melbourne, Shanghai, Istanbul, Mexico City and São Paulo | While the rain radar is open there | Position of the circuit |
| **Philips Hue Bridge** | in your own network | Lights that follow the flags | Only if you set up the lights | The key from pairing, and the colour or scene |
| **Your phone** | port 10133, in your own network | Remote control and third screen | Only if you switch on Phone | To the phone: timing data and window settings. From it: button presses |

Everything on the internet goes over HTTPS. The Hue Bridge is reached over HTTPS too. The page for
your phone itself comes over HTTP, because a browser does not accept a home-made certificate without
warnings. Everything after that is encrypted by the page, with the key from the QR code, which is never
sent. Someone who only listens in on your network learns nothing useful; someone who can change its
traffic could still replace the page while it loads. So use it on a network you trust.

Your own location is never used or sent.

## What is stored

Everything stays on your Mac, in these folders. To remove it all, quit Companion and delete them.

**Settings**, in `~/Library/Application Support/com.mveen.companion-for-multiviewer`

| File | What |
| --- | --- |
| `window-positions.json` | Where each window is and how big |
| `window-setups.json` | Your named setups |
| `always-on-top.json` | Which windows stay on top |
| `zoom.json`, `config-window.json` | Zoom and size of the settings window |
| `hue-bridge.json` | Address and key of your Hue Bridge; only your user account can read it |
| `phone.json` | Whether Phone is on, and its key; only your user account can read it |

**Logs**, in `~/Library/Logs/com.mveen.companion-for-multiviewer`. Each starts over above about 1 MB.

| File | What |
| --- | --- |
| `jumps.log` | When the screens were moved, and by how much |
| `laptimer.log` | How accurate the running lap time was |
| `crash.log` | If Companion itself crashes: where and why |

**Cache**, in `~/Library/Caches/com.mveen.companion-for-multiviewer`: `weekend.json`, the long runs
of the current race weekend.

**Web storage of the windows**, in `~/Library/WebKit/com.mveen.companion-for-multiviewer`:

| Key | What |
| --- | --- |
| `companion.settings` | Your settings |
| `companion.locale` | The language you chose |
| `companion.lastSetup`, `companion.setupSession` | The setup you opened last, and for which session one opened by itself |
| `companion.momentsFilter`, `companion.pitsTab` | The filter and tab you chose |

**On a paired phone**, in its browser: `companion.phone`, with the key, the driver you chose and
whether the screen stays on.

**Export settings** writes your settings to one file, where you choose. The Hue and phone keys and
the logs are left out. Timing data is kept in memory only, except for the long runs above.

## If you report something

A report on GitHub is public. **Report a problem**, under **About Companion**, makes a text to paste
there: versions, language, open windows, the state of the connections, changed settings and the last
part of the logs. It is made from a list of what may be in it, so your keys, addresses, name, folders, setup
names and other texts you typed are left out. The app shows the whole text first, copies it only
when you say so, and sends or stores nothing.

The log files themselves can also hold titles of your screens, network addresses in an error, and
folder names. Have a look before you attach them, or a recording.

## Changes

A new connection or a new stored file changes this page in the same pull request; a test fails
otherwise. The history of this file shows every change.
