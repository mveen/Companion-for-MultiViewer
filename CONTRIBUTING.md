# Contributing

Thank you for looking. This is a hobby project by one person, so the rules are simple.

**Problems and ideas are welcome. Code only after we agreed on it in an issue.** Every change has to be
tried on a real Mac with MultiViewer, and that is the scarce part. A pull request without an agreed
issue will probably be closed, however good it is. The licence lets you do what you like in your own copy.

## Report a problem

Open an [issue](https://github.com/mveen/Companion-for-MultiViewer/issues/new/choose) and tell us:

- your MultiViewer version, and the report from the app: **About Companion**, **Report a problem**, at the
  bottom of the settings window. Or only the build number, which is there too;
- the session and roughly the lap or time, and whether it was live or a replay;
- what you saw and what you expected. A screenshot helps.

English is easiest; Dutch is fine too. A security problem goes [another way](SECURITY.md).

## Suggest an idea

Describe the moment you missed something while watching, rather than the solution. Ideas that fit best
use data MultiViewer already has, work without an account, and cost nothing to run. Open source and
European services go first.

## If we agreed on a code change

1. Read [Architecture](docs/architecture.md) and [Coding standards](docs/coding-standards.md); for
   anything visible also the [Design system](docs/design-system.md).
2. Set up: [Node.js](https://nodejs.org/) 24 and [Rust](https://rustup.rs/), then `npm install`.
   Without MultiViewer, `MODE=race node tools/mock-multiviewer.mjs` plays a fake one and
   `npm run tauri dev` runs the app.
3. Run `npm run verify` before you open the pull request. See [Testing](docs/testing.md).
4. Give the pull request a title in British English that a user understands: it appears as “What’s new”
   in the app.
5. Say so if you used AI, and which parts you checked yourself. It is allowed; this project does the same.

By contributing you agree that your work is published under the [MIT licence](LICENSE).

## Be kind

Be friendly and to the point. Unkind, discriminating or harassing messages are removed, and whoever
keeps going is blocked.
