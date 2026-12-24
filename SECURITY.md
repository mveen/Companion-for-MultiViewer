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

## What we protect against

| Risk | What is in place | Where |
| --- | --- | --- |
| A window loads or runs foreign code | A strict Content Security Policy: scripts only from the app, connections only to listed hosts | `src-tauri/tauri.conf.json` |
| One window misuses the app’s powers | Each window may call only the commands it needs; a test compares the list with the code, both ways | `src-tauri/capabilities`, `src/lib/permissions.test.ts` |
| A tampered update | Updates are signed (minisign); the app refuses a wrong signature, and installs only when you say so | `tools/release.mjs` |
| Someone else on the network uses the phone page | Off by default. Only private addresses on a real network interface, a 256-bit key from the QR code, a check of the `Host` header against DNS rebinding, a fixed list of actions | `src-tauri/src/phone.rs` |
| A fake Hue Bridge | The certificate’s fingerprint is stored at pairing and must match from then on; only addresses in your own network | `src-tauri/src/hue.rs` |
| Stolen keys | The Hue and phone keys are readable only by your user account and left out of exports | `src-tauri/src/storage.rs` |
| A damaged or hostile settings file | Only known file names, valid JSON and at most 2 MB are restored, all or nothing | `src-tauri/src/backup.rs` |
| Vulnerable packages | `npm audit` and `cargo audit` every Monday and when a lock file changes; versions are locked | `.github/workflows/audit.yml` |
| Secrets in the repository | None are stored here. The update key is only on the maintainer’s Mac; publishing is by hand | [Releasing](docs/releasing.md) |

The app needs no administrator rights and no Accessibility or Input Monitoring permission.

## Known limits

- The app is **not notarised by Apple**, so macOS cannot vouch for the first download. Download it only
  from the links in the [README](README.md).
- The connection to the **phone is not encrypted**. Someone who can listen in on your Wi-Fi could copy
  the key and press the same buttons. **Unpair all phones** makes a new key.
- Companion trusts **MultiViewer’s local API**, which has no password. Any program on your Mac can use
  that API, with or without Companion.
- **No independent security review** has been done. Reviews so far were by Claude, the AI that also
  wrote the code. See [How it was built](docs/how-it-was-built.md).

What we still want to improve is in the [backlog](docs/backlog.md).
