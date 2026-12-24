# How it was built

**The code, the tests and most of the texts of Companion were written by Claude, an AI from
[Anthropic](https://www.anthropic.com/).** A person decided what to make, chose between designs, tried it on
a real Mac with real sessions, and merged every change. This page explains how that went, so you can judge
for yourself how far to trust the result.

## Who did what

| The maintainer (a person) | Claude (an AI) |
| --- | --- |
| Had the idea and chose what to build, and what not | Researched what was possible and proposed options |
| Set the rules: privacy, open source and European first, no costs, language | Kept to them, and turned many into automatic tests |
| Chose between sketches and gave feedback on the look and use | Made the sketches, the design and the texts, including the translations |
| Tried the app on a Mac with MultiViewer and reported what was wrong | Wrote the code, the tests and the documentation, and looked for the causes of bugs |
| Merged every pull request, holds the signing key and publishes | Opened the pull requests; cannot merge or publish |

The tool was Claude Code, with the models Claude Sonnet 5.5, Opus 5.5 and Opus 5.6.

## How a change is made

1. The maintainer describes a wish or a problem in ordinary words, often with a screenshot.
2. For something visible, Claude first makes two or three sketches. Building starts after one is chosen.
3. For something that depends on MultiViewer or a data source, Claude first measures how it really behaves.
4. Claude writes the change with its tests and documentation on a branch, runs all checks and opens a pull request that says
   what was tested and what was not.
5. GitHub Actions repeats the checks.
6. The maintainer merges, builds the app and uses it. What turns out wrong becomes a new change.
7. After a merge Claude reads the documentation once more against the code.

Each task starts without the memory of the one before. What must not be forgotten is therefore written down:
in [CLAUDE.md](../CLAUDE.md), in this documentation, and preferably in a test that fails.

## Check it yourself

- The [pull requests](https://github.com/mveen/Companion-for-MultiViewer/pulls?q=is%3Apr) show every step since
  1 December 2026, including mistakes and corrections. The early ones are partly in Dutch.
- Commits by the AI have **Claude** as author, or a `Co-Authored-By: Claude` line that names the model. Some
  link to the working session; those links are private and only open for the maintainer.
- In the first 356 commits, 212 have Claude as author. Most of the others are the maintainer’s merges.

## What this means for trust

**What speaks for it.** The behaviour is described in hundreds of tests that run at every change. The app asks for
few rights, and its connections are limited technically, not only on paper. Everything is open to read. And it is
used with real sessions.

**What you should know.**

- **No independent software developer has reviewed the code.** Reviews of security, architecture and quality were
  done by Claude too, and an AI can miss its own kind of mistakes.
- Tests written by the same AI as the code can share a wrong assumption. Use with real sessions and on a
  real Mac reduce that, but do not remove it.
- The translations were not checked by native speakers, apart from Dutch.
- It is a hobby project: fine for watching a race, not meant for anything where a mistake matters.

Do you see something that is wrong or could be better? [Tell us](../CONTRIBUTING.md). That is one of the reasons the
code is public.

## Rights

The project is published under the [MIT licence](../LICENSE). In many countries it is not settled how far
copyright applies to code written by an AI. As far as rights exist, this licence covers them. Open-source packages are
used as packages, with their licences, and are listed in the app.
