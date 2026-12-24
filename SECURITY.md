# Security policy

## Supported versions

Only the newest version gets fixes, also when you use test versions. The app checks for it at startup, unless you switched that off.

## Report a vulnerability

Please do **not** open a public issue. Use **Report a vulnerability** on the
[Security tab](https://github.com/mveen/Companion-for-MultiViewer/security/advisories/new) of this
repository; only the maintainer can read it.

Useful to include: the build number (at the bottom of the settings window), what an attacker needs
and can do, and the steps to repeat it.

This is a hobby project by one person, so there is no guaranteed response time and no
reward. You do get a fix or an honest explanation, and credit in the release notes if you like.

## Check a download

You do not have to do this. Updates from within the app are checked by the app itself, and it refuses a
download that was not signed by the maintainer. You can check the first download
yourself. Every [release](https://github.com/mveen/Companion-for-MultiViewer/releases) has these files, except the
oldest ones:

| File | What is in it |
| --- | --- |
| `SHA256SUMS.txt` | The checksum of every file: a number that changes completely when anything in the file changes |
| `SHA256SUMS.txt.minisig` | The signature of that list, made with the key that also signs updates |
| `sbom.cdx.json` | Every open-source package in the app with its version (an SBOM in [CycloneDX](https://cyclonedx.org/) form), and the exact code the app was built from |

**Is the download complete and unchanged?** Download the newest `.dmg` to **Downloads**, open **Terminal** and
paste this. Everything it uses is already on your Mac:

```
cd ~/Downloads
curl -sLO https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/SHA256SUMS.txt
grep ' Companion-for-MultiViewer.dmg$' SHA256SUMS.txt | shasum -a 256 -c
```

It should answer `Companion-for-MultiViewer.dmg: OK`. If it says `FAILED`, do not open the file: download both
again, because an older `.dmg` does not fit the newest list either. For another version, take both files from the
page of that version.

**Does it come from the maintainer?** The list is in the same place as the download, so someone who takes over
the GitHub account could replace both. They cannot make the signature: that key is only on the maintainer’s Mac.
macOS has no program to check it, so this needs [minisign](https://jedisct1.github.io/minisign/)
(`brew install minisign`), in the same folder:

```
curl -sLO https://github.com/mveen/Companion-for-MultiViewer/releases/latest/download/SHA256SUMS.txt.minisig
minisign -Vm SHA256SUMS.txt -P RWSW9DKwJ5FbnuiPX/IXYobu+MuHdeh5s8hnotk/ieqfkoaPj+iuTtPl
```

It should answer `Signature and comment signature verified`, with the version behind `version:`. The app shows the
number of the same key under **About Companion**.

**What this does not prove.** It proves that the file comes from the maintainer and was not changed on the way, not
that it was built from exactly the code in this repository. For that you have to believe the maintainer, or build
the app yourself from the tag of that version (see the [README](README.md#documentation)). A build of your own is
never the same byte for byte: the time of the build, folder names of the Mac and the packaging are in it. So you can
compare what is inside, such as the list of packages, but equal checksums are not possible yet.

## What we protect against

| Risk | What is in place | Where |
| --- | --- | --- |
| A window loads or runs foreign code | A strict Content Security Policy: scripts only from the app, connections only to listed hosts | `src-tauri/tauri.conf.json` |
| One window misuses the app’s powers | Each window may call only the commands it needs; a test compares the list with the code, both ways | `src-tauri/capabilities`, `src/lib/permissions.test.ts` |
| A tampered update | Updates are signed (minisign); the app refuses a wrong signature, and installs only when you say so. The same goes for test versions | `tools/release.mjs` |
| A tampered first download | Every release has signed checksums, which you can [check](#check-a-download), and which are compared with the files every day | `tools/checksums.mjs`, `tools/health-check.mjs` |
| Someone else on the network uses the phone page | Off by default. Only private addresses on a real network interface, a 256-bit key from the QR code, a check of the `Host` header against DNS rebinding, a fixed list of actions | `src-tauri/src/phone.rs` |
| Someone listens in on the connection to the phone, or copies and repeats a button press | Everything after the page itself is encrypted with ChaCha20-Poly1305. The key is never sent; every connection gets new keys, and every message works once, in order and only shortly after it was made | `src-tauri/src/phone_seal.rs`, `src/lib/phone/seal.ts` |
| A fake Hue Bridge | The certificate’s fingerprint is stored at pairing and must match from then on; only addresses in your own network | `src-tauri/src/hue.rs` |
| Stolen keys | The Hue and phone keys are readable only by your user account and left out of exports | `src-tauri/src/storage.rs` |
| A damaged or hostile settings file | Only known file names, valid JSON and at most 2 MB are restored, all or nothing | `src-tauri/src/backup.rs` |
| Vulnerable packages | `npm audit` and `cargo audit` every Monday and when a lock file changes; versions are locked | `.github/workflows/audit.yml` |
| Secrets in the repository | None are stored here. The update key is only on the maintainer’s Mac; publishing is by hand | [Releasing](docs/releasing.md) |

The app needs no administrator rights and no Accessibility or Input Monitoring permission.

## Known limits

- The app is **not notarised by Apple**, so macOS cannot vouch for the first download. Download it only
  from the links in the [README](README.md), and [check it](#check-a-download) if you want to be sure.
- Nobody can **prove that a download was built from this code**: two builds are never the same byte for byte.
- The **page for the phone itself comes over HTTP**, because a browser does not accept a certificate made at
  home. Someone who only listens in learns that a phone is connected, when something happens and roughly how much
  data that is, but not the key, the data or which button you pressed. Someone who can **change** the traffic,
  such as whoever controls the router, could replace the page while it loads and so get the key. Use Phone on a
  network you trust. After doubt: **Unpair all phones**, clear the page’s data in the phone’s browser, and scan again.
- Versions before December 2026 did send the phone’s key without encryption. Did you use Phone on a network with
  strangers then? **Unpair all phones** once.
- All paired phones share one key, and there is no forward secrecy: someone who recorded the traffic and gets
  hold of the key later can still read that recording. It holds timing data and button presses.
- Companion trusts **MultiViewer’s local API**, which has no password. Any program on your Mac can use
  that API, with or without Companion.
- **No independent security review** has been done. Reviews so far were by Claude, the AI that also
  wrote the code. See [How it was built](docs/how-it-was-built.md).

What we still want to improve is in the [backlog](docs/backlog.md).
