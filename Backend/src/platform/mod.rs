#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
pub mod wayland;
#[cfg(target_os = "linux")]
pub use wayland::run;

#[cfg(target_os = "windows")]
#[path = "windows/mod.rs"]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::run;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn run(_: &crate::cli::Options) {
    eprintln!("RustPaper only supports Linux (Wayland) and Windows 10/11.");
    std::process::exit(1);
}
