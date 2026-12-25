# Windows notes & troubleshooting

RustPaper on Windows 10/11 renders into a desktop host window (`Progman`/`WorkerW`) behind the desktop icons using Win32 GDI, and bundles a GPL build of `ffmpeg.exe`. The Windows installer is produced by CI and compile-checked, but has not been runtime-tested on physical Windows hardware; report anything unexpected with your Windows build, GPU, and monitor layout.

## Common issues

### SmartScreen / "Windows protected your PC"
The installer is **unsigned**. Choose **More info → Run anyway**, and verify the installer's SHA256 against `SHA256SUMS.txt` from the release first. Managed/enterprise PCs may block unsigned executables entirely — ask your IT admin or build from source.

### Antivirus / Defender warnings
The app launches hidden helper processes (`CREATE_NO_WINDOW`), writes a per-user `Run` registry value, uses `taskkill`, and bundles `ffmpeg.exe`. Some antivirus or EDR tools flag or quarantine these. If `rustpaper.exe` or `ffmpeg.exe` disappears, restore it from quarantine and add the RustPaper install folder to your allowlist.

### WebView2 / GUI won't start
The GUI requires the WebView2 runtime (installed by the setup if missing; preinstalled on Windows 11). On older or offline Windows 10 systems, install [WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) manually. Windows 10 must be build 1809 or newer.

### Wallpaper disappears after Explorer restarts or sleep
The desktop host window depends on Explorer's `WorkerW`. If you restart `explorer.exe`, use a shell replacement, or wake from sleep and the video doesn't reappear, press **Apply** in RustPaper. Desktop customization tools (Wallpaper Engine, Rainmeter, TranslucentTB, ExplorerPatcher) can also change `WorkerW` stacking — try disabling them to confirm.

### Multiple monitors
- Use the **Monitor / Output** dropdown (Auto = primary monitor, or `\\.\DISPLAY1`, `\\.\DISPLAY2`, …).
- **All monitors** (`--output all`) stretches one video across the whole virtual desktop; mixed resolutions, aspect ratios, or DPI scaling can distort it. For exact per-monitor sizing, run one `rustpaper.exe --file ... --output <device>` process per screen.
- Plugging/unplugging a monitor or changing display scale may require **Apply** again.

### Auto-updater doesn't show an update
The updater uses Windows' built-in `curl.exe` to reach `api.github.com` and GitHub Releases. Corporate firewalls, proxies, offline machines, or GitHub's unauthenticated API rate limit can block the check silently. You can always download the latest installer manually and verify `SHA256SUMS.txt`. Updates are not signed; if the silent install is blocked, close RustPaper and run the installer manually.

### No sound
RustPaper's player is video-only (`ffmpeg -an`): it never plays audio on Windows. The Mute switch in the GUI affects the KDE Plasma plugin only.

### Black desktop / video won't play
Only files supported by the bundled `ffmpeg.exe` play (see [Supported formats](../README.md#supported-formats)). Decoder errors are not surfaced as GUI dialogs, so an unsupported codec or a corrupted file results in a black wallpaper. Try a standard H.264 MP4 first, or pass your own `ffmpeg.exe` with `--ffmpeg`.

### High CPU / battery drain
Playback runs at the video's original speed by default with single-threaded CPU decoding (~105 MB RAM at 1080p, up to one full CPU core for demanding videos). Use the **Balanced (20 fps)** or **Low RAM (720p/15)** preset, or lower the resolution. There is no pause-on-fullscreen or pause-on-battery yet.

### Autostart not working
Autostart uses a single per-user `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value named `RustPaper`, pointing to the selected video. Startup managers, group policies, or security tools can disable it. If the video file is moved or deleted, autostart has nothing to play — re-select a video and enable autostart again.

### Lock screen / remote desktop
The wallpaper renders on the interactive desktop only; it is not shown on the lock screen or guaranteed in RDP sessions.
