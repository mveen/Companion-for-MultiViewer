# Security policy

## Supported versions

Only the newest version gets fixes. The app checks for it at startup, unless you switched that off.

## Report a vulnerability

Please do **not** open a public issue. Use **Report a vulnerability** on the
[Security tab](https://github.com/mveen/Companion-for-MultiViewer/security/advisories/new) of this
repository; only the maintainer can read it.

Useful to include: the build number (at the bottom of the settings window), what an attacker needs
and can do, and the steps to repeat it.

This is a hobby project by one person, so there is no guaranteed response time and no
reward. You do get a fix or an honest explanation, and credit in the release notes if you like.

## Check a download

You do not have to: updates from within the app are checked by the app itself. To check the first download, get the
newest `.dmg` in **Downloads**, open **Terminal** and paste:

```
cd ~/Downloads
curl -sLO https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/SHA256SUMS.txt
grep ' Companion-for-MultiViewer.dmg$' SHA256SUMS.txt | shasum -a 256 -c
```

It should answer `Companion-for-MultiViewer.dmg: OK`. On `FAILED`, do not open the file, but download both again.

Someone who takes over the GitHub account could replace both files, but cannot sign them: that key is only on the
maintainer’s Mac. To check the signature too, install [minisign](https://jedisct1.github.io/minisign/)
(`brew install minisign`) and run this in the same folder:

```
curl -sLO https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/SHA256SUMS.txt.minisig
minisign -Vm SHA256SUMS.txt -P RWSW9DKwJ5FbnuiPX/IXYobu+MuHdeh5s8hnotk/ieqfkoaPj+iuTtPl
```

It should answer `Signature and comment signature verified`. This proves that the file comes from the maintainer, not that
it was built from exactly the code in this repository. Every release also has `sbom.cdx.json`, the list of all packages in
the app. The oldest releases have none of these files.

## What we protect against

| Risk | What is in place | Where |
| --- | --- | --- |
| A window loads or runs foreign code | A strict Content Security Policy: scripts only from the app, connections only to listed hosts | `src-tauri/tauri.conf.json` |
| One window misuses the app’s powers | Each window may call only the commands it needs; a test compares the list with the code, both ways | `src-tauri/capabilities`, `src/lib/permissions.test.ts` |
| A tampered update | Updates are signed (minisign); the app refuses a wrong signature, and installs only when you say so | `tools/release.mjs` |
| A tampered first download | Every release has signed checksums, which you can [check](#check-a-download), and which are compared with the files every day | `tools/checksums.mjs`, `tools/health-check.mjs` |
| Someone else on the network uses the phone page | Off by default. Only private addresses on a real network interface, a 256-bit key from the QR code, a check of the `Host` header against DNS rebinding, a fixed list of actions | `src-tauri/src/phone.rs` |
| Someone listens in on the connection to the phone, or copies and repeats a button press | Everything after the page itself is encrypted with ChaCha20-Poly1305. The key is never sent; every connection gets new keys, and every message works once, in order and only shortly after it was made | `src-tauri/src/phone_seal.rs`, `src/lib/phone/seal.ts` |
| A fake Hue Bridge | The certificate’s fingerprint is stored at pairing and must match from then on; only addresses in your own network | `src-tauri/src/hue.rs` |
| Stolen keys | The Hue and phone keys are readable only by your user account and left out of exports | `src-tauri/src/storage.rs` |
| A damaged or hostile settings file | Only known file names, valid JSON and at most 2 MB are restored, all or nothing | `src-tauri/src/backup.rs` |
| A damaged or hostile font file | Only a font you choose yourself, at most 5 MB; the browser part of macOS checks it, as with a font on a website | `src-tauri/src/fonts.rs` |
| Vulnerable packages | `npm audit` and `cargo audit` every Monday and when a lock file changes; versions are locked | `.github/workflows/audit.yml` |
| Secrets in the repository | None are stored here. The update key is only on the maintainer’s Mac; publishing is by hand | [Releasing](docs/releasing.md) |

The app needs no administrator rights and no Accessibility or Input Monitoring permission.

## Known limits

- The app is **not notarised by Apple**, so macOS cannot vouch for the first download. Download it only
  from the links in the [README](README.md), and [check it](#check-a-download) if you want to be sure.
- Nobody can **prove that a download was built from this code**: two builds are never the same byte for byte.
- The **page for the phone comes over HTTP**; everything after that is encrypted. Someone who only listens in learns
  that a phone is connected and when something happens. Someone who can **change** the traffic, such as whoever controls
  the router, could replace the page and get the key. Use Phone on a network you trust. In doubt: **Unpair all phones**.
- Versions before 0.1.430 sent the phone’s key without encryption. If you used Phone on a network with strangers then,
  **Unpair all phones** once.
- All paired phones share one key. Someone who recorded the traffic and gets the key later can read that recording:
  timing data and button presses.
- Companion trusts **MultiViewer’s local API**, which has no password. Any program on your Mac can use
  that API, with or without Companion.
- **No independent security review** has been done. Reviews so far were by Claude, the AI that also
  wrote the code. See [How it was built](docs/how-it-was-built.md).

What we still want to improve is in the [backlog](docs/backlog.md).
