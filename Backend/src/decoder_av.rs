//! In-process libav (FFmpeg libraries) decoder for Linux CPU-only systems.
//!
//! Avoids spawning an external `ffmpeg` process and scaling into a second frame:
//! libswscale writes BGRA directly into the caller's SHM buffer. This is the
//! lowest-RAM CPU decode path available without a GPU.

#![cfg(all(target_os = "linux", feature = "backend-av"))]

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ffmpeg_next as ffmpeg;

struct InputStream {
    ictx: ffmpeg::format::context::Input,
    dec: ffmpeg::decoder::Video,
    vidx: usize,
    time_base: f64,
    fallback_interval: Duration,
}

impl InputStream {
    fn open(path: &str) -> Result<Self, io::Error> {
        let ictx = ffmpeg::format::input(path)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("avformat: {e}")))?;
        let vs = ictx
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no video stream"))?;
        let codec_id = vs.parameters().id();
        let vidx = vs.index();
        let tb = vs.time_base();
        let time_base = tb.numerator() as f64 / tb.denominator().max(1) as f64;
        let rate = vs.avg_frame_rate();
        let fallback_interval = if rate.numerator() > 0 && rate.denominator() > 0 {
            Duration::from_nanos(
                (1_000_000_000 * rate.denominator() as u64 / rate.numerator() as u64).max(1),
            )
        } else {
            Duration::from_millis(33)
        };
        let mut cctx = ffmpeg::codec::Context::from_parameters(vs.parameters()).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("avcodec params: {e}"))
        })?;
        // Single-threaded decode avoids large per-thread reference-frame pools.
        cctx.set_threading(ffmpeg::threading::Config::count(1));
        let dec = cctx
            .decoder()
            .open_as(codec_id)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("avcodec open: {e}")))?
            .video()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not a video codec"))?;
        Ok(Self {
            ictx,
            dec,
            vidx,
            time_base,
            fallback_interval,
        })
    }
}

#[derive(Clone, Copy)]
struct EmitCfg {
    width: u32,
    height: u32,
    fps: u32,
    time_base: f64,
    fallback_interval: Duration,
}

struct Pace {
    start: Instant,
    base_pts: Option<i64>,
    next_slot: Instant,
    frames_seen: u64,
}

impl Pace {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            start: now,
            base_pts: None,
            next_slot: now,
            frames_seen: 0,
        }
    }

    /// Paces and scales one decoded frame into the caller's buffer.
    /// Returns true if a frame was written (i.e. not skipped by the FPS cap).
    fn emit(
        &mut self,
        cfg: EmitCfg,
        src: &ffmpeg::util::frame::Video,
        frame: &mut [u8],
        sws: &mut ffmpeg::software::scaling::Context,
        dst: &mut ffmpeg::util::frame::Video,
    ) -> io::Result<bool> {
        let now = Instant::now();
        // Pace by presentation timestamps (like ffmpeg -re), even when capping FPS,
        // so we never spin decoding far ahead of real time.
        let delta = src.pts().and_then(|pts| {
            let base = *self.base_pts.get_or_insert(pts);
            let secs = (pts - base) as f64 * cfg.time_base;
            if secs.is_finite() && secs >= 0.0 {
                Some(Duration::from_secs_f64(secs))
            } else {
                None
            }
        });
        let target = match delta {
            Some(d) => self.start + d,
            None => {
                self.start
                    + cfg
                        .fallback_interval
                        .saturating_mul(self.frames_seen.min(u32::MAX as u64) as u32)
            }
        };
        self.frames_seen += 1;

        let target = if cfg.fps > 0 {
            // Emit at most one frame per 1/fps slot; drop frames in between.
            if target < self.next_slot {
                return Ok(false);
            }
            let interval = Duration::from_nanos(1_000_000_000 / cfg.fps as u64);
            self.next_slot = target + interval;
            target
        } else {
            target
        };
        // Limit catch-up sleeps so Ctrl+C / policy pauses stay responsive.
        let sleep = target
            .saturating_duration_since(now)
            .min(Duration::from_millis(100));
        if sleep > Duration::ZERO {
            std::thread::sleep(sleep);
        }

        // Point the output AVFrame directly at the mapped SHM buffer (no extra frame).
        let row_bytes = cfg.width as usize * 4;
        dst.set_format(ffmpeg::format::Pixel::BGRA);
        dst.set_width(cfg.width);
        dst.set_height(cfg.height);
        unsafe {
            let p = dst.as_mut_ptr();
            (*p).data[0] = frame.as_mut_ptr();
            (*p).linesize[0] = row_bytes as i32;
            (*p).buf[0] = std::ptr::null_mut();
        }
        sws.run(src, dst)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("swscale run: {e}")))?;
        Ok(true)
    }
}

/// Drain all frames currently available from the decoder; returns true when one
/// was written into `frame`.
#[allow(clippy::too_many_arguments)]
fn drain_decoded(
    dec: &mut ffmpeg::decoder::Video,
    decoded: &mut ffmpeg::util::frame::Video,
    pace: &mut Pace,
    cfg: EmitCfg,
    frame: &mut [u8],
    sws: &mut ffmpeg::software::scaling::Context,
    dst: &mut ffmpeg::util::frame::Video,
) -> io::Result<bool> {
    loop {
        match dec.receive_frame(decoded) {
            Ok(()) => {
                // avcodec_receive_frame() unrefs the frame before filling it.
                if pace.emit(cfg, decoded, frame, sws, dst)? {
                    return Ok(true);
                }
            }
            Err(ffmpeg::Error::Eof)
            | Err(ffmpeg::Error::Other {
                errno: ffmpeg::error::EAGAIN,
            })
            | Err(_) => return Ok(false),
        }
    }
}

pub struct AvDecoder {
    video: String,
    cfg: EmitCfg,
    input: InputStream,
    sws: ffmpeg::software::scaling::Context,
    /// An AVFrame whose data pointer aliases the caller's SHM buffer.
    dst: ffmpeg::util::frame::Video,
    stopped: AtomicBool,
}

impl AvDecoder {
    pub fn spawn(video: &str, width: u32, height: u32, fps: u32) -> io::Result<Self> {
        ffmpeg::init()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("av init: {e}")))?;
        let input = InputStream::open(video)?;
        let sws = ffmpeg::software::scaling::Context::get(
            input.dec.format(),
            input.dec.width(),
            input.dec.height(),
            ffmpeg::format::Pixel::BGRA,
            width,
            height,
            ffmpeg::software::scaling::flag::Flags::FAST_BILINEAR,
        )
        .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("swscale: {e}")))?;
        // Empty AVFrame struct only; data pointers are filled per frame to point
        // directly at the caller's SHM buffer.
        let dst = ffmpeg::util::frame::Video::empty();
        Ok(Self {
            video: video.to_string(),
            cfg: EmitCfg {
                width,
                height,
                fps,
                time_base: input.time_base,
                fallback_interval: input.fallback_interval,
            },
            input,
            sws,
            dst,
            stopped: AtomicBool::new(false),
        })
    }

    /// Reads exactly one BGRA frame into `frame` (the mapped Wayland SHM buffer).
    pub fn read_frame(&mut self, frame: &mut [u8]) -> io::Result<()> {
        let row_bytes = self.cfg.width as usize * 4;
        if frame.len() < row_bytes * self.cfg.height as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "SHM buffer too small",
            ));
        }
        let mut pace = Pace::new();
        let mut decoded = ffmpeg::util::frame::Video::empty();
        loop {
            if self.stopped.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "stopped"));
            }
            let cfg = self.cfg;
            // Drain frames still buffered from the previous call first.
            if drain_decoded(
                &mut self.input.dec,
                &mut decoded,
                &mut pace,
                cfg,
                frame,
                &mut self.sws,
                &mut self.dst,
            )? {
                return Ok(());
            }
            for (stream, packet) in self.input.ictx.packets() {
                if stream.index() != self.input.vidx {
                    continue;
                }
                if self.input.dec.send_packet(&packet).is_err() {
                    continue;
                }
                if drain_decoded(
                    &mut self.input.dec,
                    &mut decoded,
                    &mut pace,
                    cfg,
                    frame,
                    &mut self.sws,
                    &mut self.dst,
                )? {
                    return Ok(());
                }
                if self.stopped.load(Ordering::Relaxed) {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "stopped"));
                }
            }
            // End of file: flush remaining frames, then loop back to the start.
            let _ = self.input.dec.send_eof();
            if drain_decoded(
                &mut self.input.dec,
                &mut decoded,
                &mut pace,
                cfg,
                frame,
                &mut self.sws,
                &mut self.dst,
            )? {
                return Ok(());
            }
            self.input = InputStream::open(&self.video)?;
            self.cfg.time_base = self.input.time_base;
            self.cfg.fallback_interval = self.input.fallback_interval;
            pace = Pace::new();
        }
    }

    pub fn finish(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl Drop for AvDecoder {
    fn drop(&mut self) {
        self.finish();
        // Ensure the AVFrame does not try to free the SHM buffer we aliased.
        unsafe {
            let p = self.dst.as_mut_ptr();
            (*p).data[0] = std::ptr::null_mut();
            (*p).buf[0] = std::ptr::null_mut();
        }
    }
}
