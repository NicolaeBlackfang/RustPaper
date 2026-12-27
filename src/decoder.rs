use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

/// Streams raw BGRA frames at the requested size from ffmpeg (or gst-launch on Linux).
pub struct Decoder {
    child: Child,
    reader: BufReader<ChildStdout>,
}

impl Decoder {
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    pub fn spawn(
        video: &str,
        width: u32,
        height: u32,
        fps: u32,
        mute: bool,
        ffmpeg: Option<&Path>,
        extra_dirs: &[PathBuf],
        hwaccel: Option<&str>,
    ) -> io::Result<Self> {
        let hw = hwaccel.map(str::trim).filter(|s| !s.is_empty());
        match Self::spawn_ffmpeg(video, width, height, fps, mute, ffmpeg, extra_dirs, hw) {
            Ok(d) => Ok(d),
            Err(e) if hw.is_some() => {
                eprintln!(
                    "ffmpeg hwaccel {:?} failed ({}); retrying without hwaccel",
                    hw.unwrap_or_default(),
                    e
                );
                Self::spawn_ffmpeg(video, width, height, fps, mute, ffmpeg, extra_dirs, None)
            }
            Err(e) => Err(e),
        }
    }

    fn spawn_ffmpeg(
        video: &str,
        width: u32,
        height: u32,
        fps: u32,
        mute: bool,
        ffmpeg: Option<&Path>,
        extra_dirs: &[PathBuf],
        hwaccel: Option<&str>,
    ) -> io::Result<Self> {
        let bin = find_ffmpeg(ffmpeg, extra_dirs);
        let vf = video_filter(width, height, fps);

        let mut cmd = Command::new(&bin);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-nostdin");
        // Optional hardware decode (e.g. "auto", "vaapi", "vulkan"). Output is
        // still downloaded to BGRA for the SHM/DIB path; this mainly reduces CPU
        // and can reduce decoder working-set on supported systems.
        if let Some(hw) = hwaccel.map(str::trim).filter(|s| !s.is_empty()) {
            cmd.arg("-hwaccel").arg(hw);
        }
        cmd
            // Single-threaded decoding + filtering avoids ffmpeg's large per-thread
            // reference-frame pools; at 1080p this cuts decoder RSS roughly in half
            // with no change in output quality.
            // Note: do NOT pass -fflags nobuffer with -re; on H.264 files with
            // B-frames it stalls the first frames for several seconds and shifts
            // the decoded output.
            .arg("-filter_threads")
            .arg("1")
            .arg("-threads")
            .arg("1")
            .arg("-stream_loop")
            .arg("-1")
            .arg("-re")
            .arg("-i")
            .arg(video)
            .arg("-map")
            .arg("0:v:0")
            .arg("-an")
            .arg("-vf")
            .arg(&vf)
            .arg("-threads")
            .arg("1")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("bgra")
            .arg("pipe:1");
        // glibc grows its mmap threshold when large frame buffers are freed, so
        // subsequent 8 MB BGRA frames get allocated from the heap and never
        // returned to the OS. Keep large allocations on mmap and limit arenas.
        #[cfg(target_os = "linux")]
        {
            cmd.env("MALLOC_ARENA_MAX", "1");
            cmd.env("GLIBC_TUNABLES", "glibc.malloc.mmap_threshold=131072");
        }
        no_window(&mut cmd);
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) if ffmpeg.is_some() => return Err(e),
            Err(_) => {
                #[cfg(target_os = "linux")]
                {
                    spawn_gstreamer(video, width, height, fps, mute)?
                }
                #[cfg(not(target_os = "linux"))]
                {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!(
                            "ffmpeg not found ({}). Reinstall RustPaper or pass --ffmpeg.",
                            bin.display()
                        ),
                    ));
                }
            }
        };

        let stdout = child.stdout.take().expect("ffmpeg stdout");
        Ok(Self {
            child,
            // Small buffer: read_exact then fills the caller's frame buffer directly,
            // avoiding a 2-frame (16+ MB at 1080p) heap allocation inside BufReader.
            reader: BufReader::with_capacity(64 * 1024, stdout),
        })
    }

    /// Reads exactly one BGRA frame, or returns `UnexpectedEof` when the stream ends.
    pub fn read_frame(&mut self, frame: &mut [u8]) -> io::Result<()> {
        self.reader.read_exact(frame)
    }

    pub fn finish(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn video_filter(width: u32, height: u32, fps: u32) -> String {
    let base = format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=black,format=bgra"
    );
    // fps == 0 means original video speed; -re paces by source timestamps.
    if fps == 0 {
        base
    } else {
        format!("fps={},{}", fps.max(1), base)
    }
}

/// Resolve the ffmpeg executable: explicit --ffmpeg, bundled resource, next to player, then PATH.
pub fn find_ffmpeg(explicit: Option<&Path>, extra_dirs: &[PathBuf]) -> PathBuf {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };

    if let Some(p) = explicit {
        return p.to_path_buf();
    }

    let mut candidates = Vec::new();
    for dir in extra_dirs {
        candidates.push(dir.join(name));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(name));
        }
    }
    for c in candidates.iter() {
        if c.is_file() {
            return c.clone();
        }
    }
    PathBuf::from(name)
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

#[cfg(target_os = "linux")]
fn spawn_gstreamer(file: &str, width: u32, height: u32, fps: u32, mute: bool) -> io::Result<Child> {
    // Fallback decoder for systems without ffmpeg.
    let audio_sink = if mute {
        "fakesink sync=false"
    } else {
        "autoaudiosink sync=false"
    };
    let fps_part = if fps == 0 {
        String::new()
    } else {
        format!(",framerate={}/1", fps.max(1))
    };
    // videorate is only useful when capping; for original speed it can add work.
    let rate_part = if fps == 0 { "" } else { " ! videorate" };
    let pipeline = format!(
        "filesrc location=\"{}\" ! decodebin name=d \
         d. ! queue max-size-buffers=1 leaky=downstream ! videoconvert ! videoscale add-borders=true{} ! \
         video/x-raw,format=BGRA,width={},height={},pixel-aspect-ratio=1/1{} ! \
         fdsink fd=1 sync=true \
         d. ! queue ! audioconvert ! audioresample ! {}",
        gstreamer_escape_path(file),
        rate_part,
        width, height, fps_part,
        audio_sink
    );
    let mut cmd = Command::new("gst-launch-1.0");
    cmd.arg("-q")
        .arg(pipeline)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null());
    no_window(&mut cmd);
    cmd.spawn()
}

#[cfg(target_os = "linux")]
fn gstreamer_escape_path(p: &str) -> String {
    p.replace('\\', "\\\\").replace('"', "\\\"")
}
