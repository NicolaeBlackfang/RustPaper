mod cli;
mod config;
mod decoder;
mod platform;
mod signal;

fn main() {
    signal::install();
    let opts = cli::Options::resolve();
    platform::run(&opts);
}
