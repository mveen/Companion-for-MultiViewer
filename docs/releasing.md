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

   `npm run release -- --dry-run` does everything except uploading, and leaves all files of the release in
   `src-tauri/target/release/bundle/upload`.
4. Install the new version through the bar in the app, and check the build number.

The command builds the app, signs the update and puts the `.dmg`, the update archive, `latest.json`, the
[list of packages and the signed checksums](#checksums-and-the-list-of-packages) in a [new release](https://github.com/mveen/Companion-for-MultiViewer/releases) of this repository. The
app reads `latest.json` from the newest release. A release stays a draft until every file is
uploaded, so an interrupted upload never reaches users.

Until December 2026 the downloads were in
[companion-for-multiviewer-releases](https://github.com/mveen/companion-for-multiviewer-releases), and
apps installed before then only look there. So the command publishes in both, until the old one is
archived. New apps look here first, and in the old place when there is nothing here yet. If one of the two
uploads fails, run the command again: it only does what is missing. While this repository is private the
command stops, because nobody could download from it.

## Publish a test version

For changes you want tried by a few people first. From `main`, like a normal version:

```
git switch main && git pull --ff-only && npm install && npm run release -- --test
```

- It becomes a **pre-release** with the tag `test-v0.1.<build>`. GitHub never counts that as the newest, so the
  download link, the normal update check and the old repository stay on the normal version.
- Only apps with **Also get test versions** on (at the bottom of the settings window) are offered it. A tester
  who does not have the app yet can take the `.dmg` from the page of the release.
- Those apps read one fixed address: `latest.json` in the pre-release
  [`test-channel`](https://github.com/mveen/Companion-for-MultiViewer/releases/tag/test-channel). The command makes it
  the first time and renews the file every time. **Never delete it**, and do not delete the newest test version
  either: that file points to it. Older test versions may go.
- They look at the normal address as well and offer the highest version, so testers get the next normal version
  by themselves. Someone who switches test versions off keeps the build they have until a normal one is higher.
- When a test version is good, publish normally. That can be the same build; testers who have it are not asked
  to install it again. “What’s new” covers everything since the last **normal** version, for both kinds.
- If something fails halfway, run the same command again: it only does what is missing.
- **A test version is broken:** fix it and publish the next one. Until then, stop offering it with
  `gh release delete-asset test-channel latest.json --repo mveen/Companion-for-MultiViewer --yes`.

The updates of test versions are signed with the same key, and checked in the same way.

## Checksums and the list of packages

Every release, test versions too, has three files to check it with:

- `SHA256SUMS.txt`: the checksum of every other file.
- `SHA256SUMS.txt.minisig`: its signature, made with the key for updates. The command checks it with the public key
  in the app before it uploads anything.
- `sbom.cdx.json`: the npm packages and Rust crates in the app, in CycloneDX form, from the same list as the About
  view. It also holds the commit, and the versions of Rust and Node that built it.

[SECURITY.md](../SECURITY.md#check-a-download) tells users how to check a download and what that does not prove. The
two repositories each get their own list, because `latest.json` differs. The
[daily check](testing.md#the-daily-check) compares the newest normal release with its list. It knows from
`latest.json` whether a version should have one, so it says nothing about versions from before this existed.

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

The page with all windows is in [`website/`](../website). A change on `main` is published by
[`pages.yml`](../.github/workflows/pages.yml), once GitHub Pages is switched on. Change it only together
with a release, or it promises what the download does not have yet.
