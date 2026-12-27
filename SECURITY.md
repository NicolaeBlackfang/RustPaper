# Security Policy

## Supported versions

Security fixes are provided for the latest release line only. Please update to the newest version before reporting an issue.

| Version | Supported |
| --- | --- |
| 0.3.x | ✅ |
| < 0.3.0 | ❌ |

## Reporting a vulnerability

Please **do not** open a public issue for a suspected security vulnerability.

- Use GitHub's **Security → Report a vulnerability** (private vulnerability reporting) on [NicolaeBlackfang/RustPaper](https://github.com/NicolaeBlackfang/RustPaper/security/advisories/new).
- Include the version, platform (Linux distribution/compositor or Windows build), steps to reproduce, and potential impact.
- If private reporting is unavailable, contact the maintainer (`NicolaeBlackfang`) via GitHub directly.

**What to expect:**
- Acknowledgement within 7 days, and an initial assessment within 14 days.
- Coordinated disclosure: we will agree on a fix and release timeline with you before publishing details.
- There is no paid bug-bounty program at this time.

## Security design

RustPaper is built to keep its attack surface small:

- **Least privilege:** the player and GUI run as the normal logged-in user. No elevated privileges, no background system service, no kernel drivers.
- **No telemetry or account data:** no analytics, no cloud account, no network access except the Windows updater's check against GitHub Releases.
- **Verified Windows updates:** the updater checks `SHA256SUMS.txt` from the release before installing, stops playback before replacing files, and relaunches the app afterwards. (The installer itself is currently unsigned.)
- **Local-only configuration:** settings live in the user's config directory; autostart uses a user `systemd` unit (Linux) or a per-user `Run` registry value (Windows). The Windows static desktop wallpaper registry setting is never overwritten.
- **Restricted external links:** the GUI only opens trusted RustPaper/GPL URLs in the system browser.
- **Upstream media tooling:** the Windows installer bundles a GPL build of `ffmpeg` from the upstream CI workflow; Linux uses the distro's `ffmpeg`/`gst-launch-1.0` and QtMultimedia packages.

No application can be guaranteed "fully secure". RustPaper relies on the security of your operating system, webview runtime (WebKitGTK/WebView2), QtMultimedia, and media decoders.

## Known limitations

- The **Windows installer is unsigned**, so SmartScreen may warn on first run. Verify the SHA256 hash against `SHA256SUMS.txt` before installing.
- Video decoding is performed by third-party libraries (`ffmpeg`, GStreamer, QtMultimedia). Malformed or malicious media files can exploit bugs in those parsers — **only open videos from sources you trust**.
- The Windows updater trusts GitHub HTTPS plus the checksums published in the same release; it does not use code-signing certificates. If you need stronger guarantees, download manually and verify `SHA256SUMS.txt` against an independent copy of the checksums.
- RustPaper does not sandbox the media decoder or the GUI webview, and does not protect against someone who already has access to your user account or desktop session.

## Safe use

- Keep your OS, WebKitGTK/WebView2, and QtMultimedia packages up to date.
- On Linux, verify release archives with `sha256sum -c SHA256SUMS.txt`.
- On Windows, check the installer hash before running it if you downloaded it manually.
