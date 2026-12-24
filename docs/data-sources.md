# Data sources and licences

The code of Companion is under the [MIT licence](../LICENSE). That licence does **not** cover what comes
from others. What is sent to each service is in [PRIVACY.md](../PRIVACY.md).

## Live data

| Source | Used for | Terms | Kind |
| --- | --- | --- | --- |
| MultiViewer’s local API | All timing data | Data from Formula 1, through MultiViewer; for your own use | Free app, not open source |
| MultiViewer’s public API | Shape of the circuits | No published licence known to us | Free service |
| [OpenF1](https://openf1.org/) | Laps and messages of finished sessions | CC BY-NC-SA 4.0, non-commercial | Open source |
| [LibreWXR](https://librewxr.net/) | Rain radar | CC BY 4.0; Italian radar CC BY-SA 4.0 | Open source |
| [Open-Meteo](https://open-meteo.com/) | Rain outlook | CC BY 4.0, free for non-commercial use | Open source |
| [OpenFreeMap](https://openfreemap.org/) | Map | © OpenStreetMap contributors (ODbL) | Open source |
| [RainViewer](https://www.rainviewer.com/) | Radar at five circuits | Free for personal and educational use | Commercial |

Because of these terms, **Companion is free and non-commercial**. If you use the code for something you
sell, you need other sources.

## Data inside the app

| File | From | Terms |
| --- | --- | --- |
| `src/lib/pitLossHistory.ts`, the usual pit loss | [TracingInsights RaceData](https://github.com/TracingInsights/RaceData) | CC0 1.0, public domain |
| `tools/data/vsc-pit-loss.json`, and the `vsc` values in the file above | Calculated from OpenF1 | Treat as CC BY-NC-SA 4.0, like the source |

Both can be made again with `tools/pit-loss-history.mjs` and `tools/pit-loss-openf1.mjs`.

## Recordings in the tests

`src-tauri/tests/fixtures` holds three recordings of sessions in 2026, each of thirteen measurements.
They show in what form MultiViewer delivers its data, so a test can notice a change. They are not a data
set to reuse, and the MIT licence does not cover them. If you hold rights to this data and object,
[open an issue](../CONTRIBUTING.md#report-a-problem) and they will be removed.

## Fonts, icons and packages

- [Unbounded, Lexend and Lexend Exa](https://fontsource.org/): SIL Open Font License 1.1.
- [Tabler Icons](https://tabler.io/icons) (MIT) and [Lucide](https://lucide.dev/) (ISC). The icons of race
  control messages and the app icon were drawn for this project.
- All packages with their licence texts are listed in the app under **About Companion**. The list is
  made anew at every build, so it always matches.

## Names

F1, FORMULA 1 and related marks are trademarks of Formula One Licensing B.V. MultiViewer is a product of
its own makers. Companion uses these names only to say what it works with, and uses no logos of either.
