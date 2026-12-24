# Releasing

Publishing is always done by hand, by the maintainer, on a Mac. Nothing is released automatically: the
key that signs updates never leaves that Mac.

## Build for yourself

```
git switch main && git pull --ff-only && npm install && npm run dmg
```

The `.dmg` appears in `src-tauri/target/release/bundle/dmg/`. Check that the build number in the
settings window is higher than before.

## Publish a version

Once, on a new Mac: `npm run release:setup`. It makes the signing key and checks that the GitHub CLI
(`gh`) is signed in. On a replacement Mac, restore the old key first: a new key cannot update
installed copies.

Then, for every version:

1. Do the [checks by hand](testing.md#by-hand-on-a-mac).
2. Read the titles of the pull requests merged since the previous version; they become “What’s new”.
   Correct unclear ones on GitHub, in British English.
3. Publish:

   ```
   git switch main && git pull --ff-only && npm install && npm run release
   ```

   `npm run release -- --dry-run` does everything except uploading.
4. Install the new version through the bar in the app, and check the build number.

The command builds the app, signs the update and puts the `.dmg`, the update archive and `latest.json`
in a new release of
[companion-for-multiviewer-releases](https://github.com/mveen/companion-for-multiviewer-releases). The
app reads `latest.json` from the newest release there. A release stays a draft until every file is
uploaded, so an interrupted upload never reaches users.

## Version numbers

The version is `0.1.<build>`, where the build number is the number of commits on `main`
(`tools/version.mjs`). Every version on `main` is therefore newer than the one before.

## The key

- Private key: `~/.tauri/companion-for-multiviewer.key`. Its password is in the login keychain, item
  `companion-updater-key`. The public key is in `src-tauri/tauri.conf.json`.
- **Keep a copy of the file and its password in a password manager.** Without them installed copies can
  never be updated again; everyone would have to download the app by hand.
- If the key leaks: publish a version with a new public key, signed with the old key, as soon as
  possible, and ask users to update.

## If it goes wrong

- **Making the `.dmg` fails with a Finder error.** Usually disk images from an earlier attempt are still
  mounted. Nothing has been published yet. Detach them and try again:

  ```
  hdiutil info | grep -o '/Volumes/dmg\.[^ ]*' | xargs -I{} hdiutil detach "{}" -force
  ```
- **A published version is broken.** Fix it and publish a new one: the app only offers higher numbers. In
  the meantime, mark the previous release as **latest** on GitHub, so new users get that one.

## The feature page

The page with all windows is in [`website/`](../website). For now it is published from the downloads
repository; the [backlog](backlog.md#going-public) says how that moves here. Change it only together
with a release, or it promises what the download does not have yet.
