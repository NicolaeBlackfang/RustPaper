# Performance baseline (Linux)

Measured on Arch Linux, KDE Plasma 6.8.3 (Wayland), 1920×1080 `HDMI-A-1`, playing
`anime-santa-girl.1920x1080.mp4` at original speed, muted.

Use the helper to reproduce:

```bash
python3 tools/bench.py --label "layer-shell" --pid $(pgrep -x plasmashell) --seconds 8 -- \
    ./target/release/rustpaper --file /path/to/video.mp4
```

`PSS` (proportional set size) is the fair memory metric because shared library pages
are divided among processes; `RSS` counts shared pages in full for every process.

## Baseline — v0.3.0 (before Phase 1)

| Configuration | Process tree | RSS | PSS | CPU (avg / peak) |
| --- | --- | ---: | ---: | ---: |
| Idle desktop (no video) | `plasmashell` | 334.4 MB | 232.2 MB | 0.0% / 0.0% |
| Plasma plugin `org.rustpaper.video` | `plasmashell` delta over idle | +97.7 MB | +89.3 MB | 4.3% / 7.8% |
| Layer-shell player (GUI closed) | `rustpaper` | 11.1 MB | 5.2 MB | — |
| Layer-shell player (GUI closed) | `ffmpeg` child | 150.5 MB | 129.2 MB | — |
| Layer-shell player (GUI closed) | player + ffmpeg total | 161.6 MB | 134.4 MB | 28.9% / 52.9% |
| Tauri/WebKit GUI (setup-only) | `rustpaper-gui` + WebKitGTK children | 597.9 MB | 332.5 MB | — |

Notes:
- **GUI RAM is not counted as wallpaper RAM**: the Tauri GUI is only for setup. Close it and it uses 0 MB; the player keeps running. GUI RAM is intentionally not optimized — features and familiar Tauri UI win over footprint here.
- On KDE Plasma the video decode happens inside `plasmashell` (QtMultimedia FFmpeg
  backend); the ~89 MB PSS / 4.3% CPU delta is the incremental cost of the wallpaper
  on this machine.
- The generic layer-shell player uses a single-threaded ffmpeg process decoding to
  raw BGRA into SHM; it is significantly heavier than the native Plasma plugin here.
  Its previous README estimate of "~105 MB RSS / ~90 MB PSS" was optimistic for
  1080p original speed; the measured figure is ~161 MB RSS / ~134 MB PSS.
- The Tauri/WebKit GUI is large (~332 MB PSS) but irrelevant when closed; the wallpaper player is the thing kept running.

Goals for the lean-RAM roadmap:
- Paused/hidden desktop: decoder terminated, 0% decoding CPU, last frame retained. (Done)
- GUI footprint: intentionally out of scope — the Tauri GUI is setup-only and excluded from wallpaper RAM.
- Lean decoder (Phase 3): avoid the external `ffmpeg` process and write directly into SHM. (`--backend av` cut PSS by ~2.5×; the ~20 MiB target was not achievable on CPU-only — see below.)

## Phase 3 (Linux, measured)

- Added optional ffmpeg hardware decode (`--hwaccel off|auto|vaapi|vulkan`, default `off`) for the legacy `--backend ffmpeg` path. On this CPU-only machine, `vaapi`/`auto` at 720p15 measured ~156–157 MB PSS / ~221 MB RSS — worse than software (~91.6 MB PSS / ~117.1 MB RSS). It is best-effort and falls back to software if unsupported.
- The gstreamer fallback now avoids `videorate` when `fps=0` (original speed), but on this machine GStreamer lacks an H.264 decoder plugin, so it cannot be used.
- **Default low-RAM backend (`--backend av`, feature `backend-av`):** in-process single-threaded libav decode (`ffmpeg-next` linked to system libavcodec/libavformat/libswscale). One `AVPacket`/`AVFrame` pair, native YUV, and `sws_scale` writes BGRA **directly into the mapped Wayland SHM buffer** — no pipe and no intermediate BGRA frame. This removes the external `ffmpeg` process entirely.

Measured player-only (GUI closed), same 1080p video, original speed (`fps=0`) unless noted:

| Backend / settings | RSS | PSS |
| --- | ---: | ---: |
| Legacy external ffmpeg, 1080p original (Phase 0 baseline) | 170.0 MB | 142.4 MB |
| Legacy external ffmpeg, 1080p original (same harness as `av` below) | 200.6 MB | 149.6 MB |
| Legacy external ffmpeg, 720p15 | 117.1 MB | 91.6 MB |
| In-process `av`, 1080p original | 83.4 MB | 58.9 MB |
| In-process `av`, 720p15 | 79.1 MB | 56.9 MB |
| In-process `av`, 480p15 | 77.3 MB | 56.0 MB |

At 1080p original speed the footprint is ~2.5× lower in PSS than the external-ffmpeg backend. Resolution/FPS scaling barely changes RAM now because the remaining cost is fixed: ~13 MB glibc heap + ~12 MB anonymous decoder frame buffers, ~13 MB mapped `libavcodec` code/tables, ~8 MB SHM frame (4 MB PSS, shared with the compositor), plus ~4 MB other libraries.

**About the ~20 MiB target:** not achieved and not credible for CPU-only 1080p video with general-purpose libavcodec. A single 1080p BGRA SHM frame is already ~7.9 MiB, the H.264 reference frame pool and demuxer/additional frame buffers add ~25 MB, and libavcodec's mapped code/tables add another ~13 MB. `LOW_DELAY` and glibc allocator tuning (`MALLOC_ARENA_MAX=1`, `mmap_threshold`, `trim_threshold`) were tested and gave no meaningful reduction. The only ways to approach 20 MiB would be a dedicated minimal codec/compositor path (or a GPU zero-copy DMABUF path, which does not exist in this codebase and was not available here). The measured ~59 MB PSS is the honest CPU-only floor for this architecture.

## Next steps (planned)

- **Option A (`--backend mpv`, feature `backend-mpv`):** libmpv render API skeleton exists in `Backend/src/platform/linux/mpv_backend.rs` but cannot be linked/tested here because `libmpv` is not installed (`-lmpv` missing). If `mpv` is installed, build with `--features backend-mpv` and benchmark on a GPU machine; the raw `wl_egl_window_create` surface pointer also needs validation.
- **Phase 3 (Windows):** Media Foundation / D3D11 zero-copy decode is the biggest potential win but riskiest (needs real Windows validation).
- **Phase 4 (evidence):** add before/after tables per release (software vs hwaccel).
