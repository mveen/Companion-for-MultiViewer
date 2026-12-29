# Design system

How Companion looks and behaves, so that a new window feels like the ones that are there. The code is
the source: `src/lib/theme.css`, `src/lib/overlay.css`, `src/lib/Panel.svelte` and `src/lib/config`.

## Principles

1. **The race comes first.** Windows lie over the video. Show the answer, not the data behind it, and
   nothing when there is nothing to say.
2. **Readable in one glance, from the sofa.** Large, few words, strong contrast.
3. **It looks like part of the broadcast**, without copying it: dark panels, one red accent, sharp
   corners, the flag colours of the TV graphics. No logos of Formula 1 or MultiViewer.
4. **Every window works the same way.** Learn one and you know them all.
5. **Never make people guess.** Say what an estimate is, what is missing, and where an invisible window
   is.
6. **Calm.** Movement only when something happens on track.

## Two looks

| | Overlay windows | Settings window |
| --- | --- | --- |
| Purpose | Glance at during the race | Read and change things in peace |
| Look | Broadcast: always dark, sharp corners | Mac app: dark, light or following macOS |
| Font | Lexend Exa, names in Unbounded | Lexend, titles in Unbounded |
| Accent | Red, `--f1-red` | Blue, `--c-accent` |
| Corners | 2 px, `--corner` | 6 px for controls, 10 px for cards |
| Colours in | `theme.css` | `config/config.css`, names start with `--c-` |

The phone page uses the overlay look with Lexend, and buttons made for a thumb.

<p>
  <img src="images/settings-dark.webp" alt="The settings window in dark" width="400">
  <img src="images/settings-light.webp" alt="The settings window in light" width="400">
</p>

## Colours

![All named colours](images/palette.svg)

`npm run palette` draws this picture from the code, and a test fails when it is out of date.

What they mean in the overlay windows:

| Group | Names | Use |
| --- | --- | --- |
| Surfaces | `--panel`, `--panel-raised`, `--hairline` | Window, title bar and raised parts, thin lines |
| Text | `--text`, `--text-soft`, `--text-muted` | Main text, supporting text, labels and units |
| Accent | `--f1-red` | The stripe that marks a title. **Not for text** on a panel (3.5:1): red words use `--red-text` (5.2:1) |
| Flags | `--flag-yellow`, `--flag-red`, `--flag-green`, `--flag-blue` | Only for flags and track status |
| Better or worse | `--good`, `--bad`; as a label with `-bg` and `-soft`; `--doubt-bg`, `--doubt-soft` | Time, places and tyres gained or lost, and doubt in between |
| Pits | `--pit-orange` | A car in the pit lane or on its out lap |
| Tyres | `--tyre-soft`, `--tyre-medium`, `--tyre-hard`, `--tyre-intermediate`, `--tyre-wet` | The ring of a compound, always with its letter |
| Gap closing | `--closing` | A car that is catching the one ahead |
| Placement mode | `--placing` | The yellow frame around a window you can move |
| Over the picture | `--shade`, `--see-through` | Dark behind text on a map; an area that looks empty but still takes the mouse |
| Attention | `--alert-yellow` | Needs a look now |
| Controls | `--focus`, `--control-on` | The ring around the control with the keyboard; one that is switched on |
| Text on a bright colour | `--ink` | On yellow and orange |

Rules:

- **Never colour alone.** Green or red always comes with a word, a sign or a position, because about one
  in twelve men sees red and green differently. Check a new window with the simulation in Chrome (DevTools, Rendering).
- Flag colours are measured from the TV graphics, not the official FIA values.
- Team colours come from the data. Use `readableColour` in `rcm.ts`, which lightens dark ones.
- A colour used in more than one place gets a name in the theme (a test checks this). A colour with its own meaning gets its own
  name, even when the value is the same: `--flag-red` and `--f1-red`.
- Text has a contrast of at least 4.5:1; large text and signs at least 3:1 (WCAG 2.2 AA), also for a race control message
  over a white picture (a test checks this).
- What no longer counts, such as a driver who is knocked out, is all in `--text-muted`. Never fade text with
  `opacity`: that takes the contrast away.

## Type

- **Unbounded** 700 for names and titles, **Lexend Exa** for the overlays, **Lexend** for longer texts. All
  are open source and inside the app; nothing is loaded from the internet.
- The digits come from **Inter** in every window (`digits.css`): those of Lexend and Lexend Exa differ in width. Numbers
  that change use `font-variant-numeric: tabular-nums`, so columns stand still **(test)**.
- The user can replace the three fonts of the overlays (`ownFonts.ts`). So always use `--font-display` or `--font-ui` there,
  and leave room for a wider font. The settings window and the phone page keep theirs, to stay readable.
- Sizes in an overlay are in `em`, relative to one text size per window:

  | Mode | For | How it works |
  | --- | --- | --- |
  | **Grows with the window** | Windows on the picture: race control, sectors, crash, My driver as a line | The size follows the width and height |
  | **Fixed** | Lists and tables | One shared size, 14 px unless the user changes it (10 to 32); a small window scrolls |

- In an overlay, use `1em` for content, `var(--size-small)` for supporting text and `var(--size-label)` for labels. With a
  fixed size those two stay at least 11 px. Larger: `1.15em` for a name, `1.3em` for an answer, `1.6em` and `2em` for
  the one big thing in a window. A test checks this list.
- In the settings window: 14 px for text, 13 px for explanations, 12 px for notes and 18 px for the title of a page.
- Title bars and column headings of overlays are in capitals; everything else is in sentence case.

## Space, lines and depth

- Space comes in steps of 2 px, mostly 8, 10, 12 and 16; in overlays in `em`, so it grows along.
- Text in the settings window uses the full width of its card; a list of long sentences gets two columns when there is
  room (`columns`, as in About).
- Separate rows with `--hairline`, not with boxes in boxes.
- No shadows. A coloured stripe of 3 px on the left marks a row that needs attention.

## Icons

- [Tabler](https://tabler.io/icons) outline icons, 24 × 24, in the colour of the text; one from
  [Lucide](https://lucide.dev/). Add them in `src/lib/configIcons.ts`, never as a loose drawing.
- Race control messages have their own set in `src/lib/rcmIcons.ts`.
- One logo: `src-tauri/icons/icon.png`. Every other size and format is made from it, and
  `src/screens/logo.spec.ts` fails for a picture that is something else.
- An icon without a text next to it has an `aria-label`. No emoji.

## Window behaviour

![A window in placement mode, with a yellow frame](images/placing.webp)

- **Opening** always starts in **placement mode**: yellow frame, handles on every side, and a bar with
  **Done**. So even a window that is normally invisible can be found.
- **Moving**: drag anywhere. **Locking**: Done, Esc or Enter. **Unlocking**: click the window; in a window
  with buttons, its title bar.
- **Names of drivers** can be clicked in every window (`driverName.ts`), unless the whole row already does something. The
  clicked driver gets a strip in his team colour (`clicked.css`), which goes above other marks of a row.
- **Never out of reach**: a window that is not on any screen comes to the active one when you show or move it,
  and **Bring here** in the settings window fetches it from anywhere, also from another desktop.
- Place and size are remembered per window, and per named setup.
- **On top** by default. Right-click for Reload and Always on top.
- A window has a smallest size, in `src/lib/windows.ts`, at which it is still readable. When it gets
  narrower, drop the least important columns first.

## Building blocks

| Part | For | File |
| --- | --- | --- |
| `Panel` | Frame of every data window: title bar, label, content, placement mode; with `hug` it ends below its content | `src/lib/Panel.svelte` |
| `PlacementFrame` | The yellow frame, also for windows without a panel | `src/lib/PlacementFrame.svelte` |
| `Tyre` | Tyre with its compound letter and colour | `src/lib/Tyre.svelte` |
| `PenaltyTag`, `LapBar` | An open time penalty behind a name; the mini sectors of a lap in progress | `src/lib` |
| `RcmIcon` | Icon of a race control message | `src/lib/RcmIcon.svelte` |
| `TrackMap` | The circuit with flags and cars | `src/lib/TrackMap.svelte` |
| `Switch` | On or off, works at once | `src/lib/config/Switch.svelte` |
| `Stepper`, `StepRow` | A number with minus and plus; the same with a label | `src/lib/config` |
| `TextMode`, `DriverSelect` | How text grows; choose a driver | `src/lib/config` |
| `Subpage` | A page with a back button, such as About; its cards and texts are under `.subpage` in `config.css` | `src/lib/config/Subpage.svelte` |
| `StatusBar` | The one place that says how things are going | `src/lib/config/StatusBar.svelte` |
| Classes `primary`, `ghost`, `link`, `segmented`, `panel`, `row`, `say` | Buttons, choices, cards, rows and status lines | `src/lib/config/config.css` |

At most one `primary` button per page: the thing you most likely came for. A button that cannot be used is
grey, not a paler blue.

## States

Every window has an answer to each of these:

| State | Show |
| --- | --- |
| No session yet | One friendly line in the middle, class `empty`; windows for alerts stay invisible |
| Data on its way or partly missing | What is there, and a dash for what is not. Never `0`, `NaN` or an empty cell |
| An estimate | Say so: `~` before the number or the word *estimate* |
| An error | What does not work and what you can do, without a technical message |
| In the settings window | `--c-ok-*`, `--c-warn-*` or `--c-error`, always with words |

## Words

- Short, plain and concrete: “Pits now: P9 → P14”, not “Projected position delta”.
- A button says what happens: **Install and restart**, not **OK**.
- F1 words are fine where viewers know them (undercut, stint); explain the others in the settings.
- All texts exist in five languages, and German and French are often a third longer. Test with those. The
  rules are in [Coding standards](coding-standards.md#texts-in-the-app).

## Accessibility

- Everything in the settings window works with the keyboard and shows a visible focus.
- Use real buttons and inputs, and give switches and steppers their role and name.
- Respect the text size of the user: nothing may break between 10 and 32 px.
- A message that appears by itself goes in a live region that is always on the page (class `announce`), and
  text only for a screen reader gets the class `unseen`. Both are in `config.css`.
- When a view opens or closes, the keyboard goes along: to the new view, and back to the button it came from.
- Avoid flashing. Only the crash alert flashes, twice a second for 2.5 seconds; the limit is three times a
  second (WCAG 2.3.1). The Hue lights fade.
- With **Reduce motion** in macOS nothing flashes, slides or glides, but what must be noticed stays noticeable. Every
  `@keyframes` needs such a calm version.

## A new window, in short

Use `Panel`, the named colours and `em` sizes. Decide what it shows without a session. Look at it at its
smallest size, in German, with fixed and with growing text, over a light and a dark picture. The steps
in the code are in [CLAUDE.md](../CLAUDE.md#adding-a-window).
