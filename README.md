# Companion for MultiViewer

Small, always-on-top overlay windows for [MultiViewer for F1](https://multiviewer.app/),
built natively for Apple Silicon with [Tauri 2](https://tauri.app/) and Svelte.

> **Not affiliated with MultiViewer, Formula 1 or any related company.**
> This is an independent hobby project. It only reads data from the local
> MultiViewer API on your own computer and sends nothing anywhere else.

## Windows

| Window | Status |
| --- | --- |
| Track status (flag colour, session state) | working |
| Race control messages | working |
| Track info (DRS, pit lane, session timer) | planned |
| Sector status (mini-sectors, slippery) | planned |
| Crash detection (invisible until a car stops on track) | working |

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
