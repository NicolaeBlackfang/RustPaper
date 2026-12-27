mod cli;
mod config;
mod decoder;
#[cfg(all(target_os = "linux", feature = "backend-av"))]
mod decoder_av;
mod platform;
mod policy;
mod signal;

fn main() {
    signal::install();
    let opts = cli::Options::resolve();
    platform::run(&opts);
}
