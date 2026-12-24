# Releasing

Publishing is always done by hand, by the maintainer, on a Mac: the key that signs updates never leaves that Mac.

## Build for yourself

```
git switch main && git pull --ff-only && npm install && npm run dmg
```

The `.dmg` appears in `src-tauri/target/release/bundle/dmg/`. Check that the build number in the settings window is higher
than before.

## Publish a version

Once, on a new Mac: `npm run release:setup`. On a replacement Mac, restore the old key first: a new key cannot update
installed copies. Then, for every version:

1. Do the [checks by hand](testing.md#by-hand-on-a-mac). The command in step 3 asks for them.
2. Read the titles of the pull requests merged since the previous version; they become “What’s new”. Correct unclear ones
   on GitHub, in British English.
3. Publish:

   ```
   git switch main && git pull --ff-only && npm install && npm run release
   ```

   With `npm run release -- --dry-run` nothing is uploaded.
4. Install the new version through the bar in the app, and check the build number.

A release stays a draft until every file is uploaded. If it fails halfway, run the command again: it only does what is
missing. It publishes here and in the
[old downloads repository](https://github.com/mveen/companion-for-multiviewer-releases), because apps installed before
24 December 2026 only look there, until that one is archived.

## Publish a test version

```
git switch main && git pull --ff-only && npm install && npm run release -- --test
```

- It becomes a pre-release, `test-v0.1.<build>`. Only apps with **Also get test versions** on are offered it; the
  download link and everyone else stay on the normal version.
- Those apps read the fixed pre-release `test-channel`. **Never delete that one**, nor the newest test version.
- When it is good, publish normally; that can be the same build. Testers get normal versions too.
- **It is broken:** publish a next one. Until then, stop offering it with
  `gh release delete-asset test-channel latest.json --repo mveen/Companion-for-MultiViewer --yes`.

## Checksums and the list of packages

Every release has `SHA256SUMS.txt`, its signature `SHA256SUMS.txt.minisig`, and `sbom.cdx.json` with all packages in the app.
[SECURITY.md](../SECURITY.md#check-a-download) tells users how to check a download, and the
[daily check](testing.md#the-daily-check) does the same.

## Version numbers

The version is `0.1.<build>`, where the build number is the number of commits on `main` (`tools/version.mjs`).

## The key

- The private key is `~/.tauri/companion-for-multiviewer.key`, its password is in the login keychain as
  `companion-updater-key`, and the public key is in `src-tauri/tauri.conf.json`.
- **Keep a copy of the file and its password in a password manager.** Without them installed copies can never be updated
  again.
- If the key leaks: publish a version with a new public key, signed with the old key, as soon as possible.

## If it goes wrong

- **Making the `.dmg` fails with a Finder error.** Usually disk images from an earlier attempt are still mounted. Detach
  them and try again:

  ```
  hdiutil info | grep -o '/Volumes/dmg\.[^ ]*' | xargs -I{} hdiutil detach "{}" -force
  ```
- **A published version is broken.** Publish a new one: the app only offers higher numbers. Until then, mark the previous
  release as **latest** on GitHub, so new users get that one.

## The feature page

A change in [`website/`](../website) on `main` is published by itself on GitHub Pages. Change it only together with a
release, or it promises what the download does not have yet.
