# Companion for MultiViewer

Small, always-on-top overlay windows for [MultiViewer for F1](https://multiviewer.app/),
built natively for Apple Silicon with [Tauri 2](https://tauri.app/) and Svelte.

> **Not affiliated with MultiViewer, Formula 1 or any related company.**
> This is an independent hobby project. It reads data from the local
> MultiViewer API on your own computer. The only other request it makes is one
> download per circuit of the circuit layout (the number of marshal sectors) from
> MultiViewer's own public API (`api.multiviewer.app`), with no personal data
> and no telemetry.

## Windows

| Window | Status |
| --- | --- |
| Race control messages (incl. DRS, overtake and pit lane) | working |
| Sector status (track status and session time left; flags and slippery surface per marshal sector) | working |
| Crash detection (invisible until a car stops on track) | working |

Click a window to unlock it, then move or resize it; press Esc or Done to lock
it. Open windows catch all clicks, also where they are invisible.

The configuration window opens on the screen where your mouse pointer is. So does
a window you have never placed; placed windows return to where you left them.

## Requirements

- macOS on Apple Silicon
- MultiViewer for F1 with Live Timing (or a Replay) running
- [Node.js](https://nodejs.org/) and [Rust](https://rustup.rs/) for development

## Development

```
npm install
npm test                                         # frontend tests
cargo test --manifest-path src-tauri/Cargo.toml  # core tests
npm run tauri dev                                # run the app
```

Without MultiViewer you can use the fake server: `node tools/mock-multiviewer.mjs`.

The UI is English by default and ready for more languages (`src/lib/i18n`).

## License

[MIT](LICENSE)
