# Coding standards

The agreements for code in this repository. Rules marked **(test)** are checked automatically; the rest
is up to whoever writes and reviews. [CLAUDE.md](../CLAUDE.md) holds the short version that the AI reads
at the start of every task.

## In general

- **Keep it small.** Solve today’s problem. No options, layers or packages for later.
- **Decide in one place, show in another.** Calculations and rules go in plain Rust or TypeScript
  files without Tauri, Svelte or network, with a test. Pages and thin connecting files only use them.
- **Pass in time, data and addresses** instead of reading them inside, so a test can choose them.
- **Data from outside is never trusted.** MultiViewer, OpenF1, a settings file or a phone can send
  something missing, damaged or enormous. Read it carefully, and carry on without it.
- **Fail visibly but gently.** Tell the user in plain words what does not work; keep the rest running.
- **A number with a meaning gets a name** and a comment with where it comes from.

## Language

- Names, comments, commits and pull requests are in **British English**.
- A comment says **why**, or what surprised us; not what the code already says.
- Each file starts with a few lines on what it is for and what it does not do.
- Use the same words as the app: *window*, *setup*, *settings window*, *step away*.

## Texts in the app

- Every text exists in English, Dutch, German, French and Spanish, with the same keys **(test)**.
- Never write a text straight into a page **(test)**.
- English is British. Address the user as *du* in German, *vous* in French, *tú* in Spanish.
- 24-hour clock, international dates, and a decimal point in every language, as in F1 timing.
- Official race control messages stay in English.

## Rust

- Edition 2024. `cargo fmt` decides the layout **(test)**; its few settings are in `src-tauri/rustfmt.toml`.
- A file that gets too long to oversee becomes a folder with one file per subject, not per kind of code. `mod.rs`
  holds the main part and says at the top what is where. Tests go along with what they test; what several of
  them share is in `testing.rs`.
- `cargo clippy` must pass without a single warning **(test)**.
- No `unwrap` or `expect` on anything that comes from outside. In the released app a panic closes
  everything.
- `unsafe` only for calls to macOS that have no other way, as small as possible, with the reason.
- Write settings through `storage.rs`, and keys with `write_private`.
- Mac-only code is behind `#[cfg(target_os = "macos")]`. Linux checks it with `npm run mac-check`
  **(test)**, but cannot run it, so mention it in the pull request.
- Network requests have a time limit and never hold up the polling loop.

## TypeScript and Svelte

- Strict TypeScript; `npm run check` must pass **(test)**. No `any` to silence an error.
- `npm run lint` must pass without a single warning **(test)**. It looks for mistakes, not for style. A rule
  that finds none is switched off in `eslint.config.js` with the reason, not with comments in the code.
- A promise is awaited, or marked with `void` **(test)**. Handle its failure with `.catch`.
- Svelte 5 with runes (`$state`, `$derived`, `$props`), and no notation that Svelte is phasing out **(test)**:
  - a class with a condition: `class={["name", { on: condition }]}`, not `class:on`. Do not give a name both as a
    fixed class and with a condition;
  - a value inside the page: `{const x = $derived(…)}`, not `{@const}`. Without `$derived` it never changes;
  - code for an element: an attachment, `{@attach …}`, not `use:`. It starts again when something it read
    changes, so pass a function for values it only needs later, as `edgeResize` does.
- Shared state is in a `.svelte.ts` file; pure logic in a `.ts` file with a `.test.ts` next to it.
- Colours used in more than one place have a name in `theme.css` or `config.css`; see the
  [design system](design-system.md).
- The phone page runs in a normal browser: no `invoke` there, only `link.act`.

## Fixed steps

- **A new window** starts in `src/lib/windows.ts`; `npm test` then names every place that is missing
  **(test)**.
- **A new command** goes in `lib.rs`, `build.rs` and a file in `capabilities/`, only for the windows
  that use it **(test)**.
- **A type that the core sends or a window sends back** is written in Rust only, with
  `#[cfg_attr(test, derive(ts_rs::TS))]`. If an event or command sends it itself, it also goes in the list in
  `ts_types.rs`. `npm run types` then renews `src/lib/coreTypes.ts` **(test)**. A list with all values of
  such a type is made with `everyOf`, so that `npm run check` finds what is missing.
- **A new connection or stored file** also goes in `src/lib/about.ts`, the texts of the About view and
  [PRIVACY.md](../PRIVACY.md) **(test)**.
- **A new package** needs a reason in the pull request. Prefer what is already there, open source and
  maintained. The licence must fit the MIT licence; the app lists every package by itself.

## Git and pull requests

- One subject per pull request, from a branch, into `main`. Nobody pushes to `main` directly.
- The title says what the user notices, in British English: it becomes “What’s new” in the app.
- The description says what changed, why, what was tested and **what was not**.
- All checks are green before merging. Never switch off a test to get there.
- The maintainer merges, and tries visible changes on a Mac.
- The [documentation](#documentation) is part of the change, not something for later.

## Documentation

**Every pull request goes past this list** and changes what no longer fits, in the same pull request. The description
says which documents changed, or why none had to. A new document gets a row here **(test)**.

| Document | Look at it when |
| --- | --- |
| [backlog.md](backlog.md) | Always: take off what is solved and put it under **Done lately**, add what was found wanting, correct what is half solved |
| [README.md](../README.md) | A window or main feature comes, goes or changes; the way to install changes |
| [user-guide.md](user-guide.md) | The user sees or can set something new, or it works differently |
| [PRIVACY.md](../PRIVACY.md) | A connection, a stored file, or something that is sent |
| [SECURITY.md](../SECURITY.md) | Protection, permissions, keys, updates, or a limit that is new or gone |
| [data-sources.md](data-sources.md) | A source, its terms, a font or an icon |
| [architecture.md](architecture.md) | A file of the core, a part, or how parts work together |
| [decisions.md](decisions.md) | A choice with a serious alternative, or an old one that no longer holds |
| [design-system.md](design-system.md) | A colour, size, shape or way of working on screen; also `npm run palette` |
| [coding-standards.md](coding-standards.md) | An agreement about the code, or a check |
| [testing.md](testing.md) | A kind of test, a command, or something that is not tested |
| [releasing.md](releasing.md) | Building, publishing, signing or the feature page |
| [how-it-was-built.md](how-it-was-built.md) | The way of working, who does what, or an outside review |
| [CONTRIBUTING.md](../CONTRIBUTING.md) | What we ask of others |
| [CLAUDE.md](../CLAUDE.md) | An agreement or a place in the code that is easy to miss |
| [battle-backtest.md](../tools/battle-backtest.md) | The rules of the battle radar |

**After a merge**, whoever made the change reads these documents on `main` once more: pull requests that were
merged together can contradict each other. What does not fit goes in a new pull request straight away.
