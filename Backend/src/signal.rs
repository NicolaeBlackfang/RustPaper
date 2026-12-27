use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);

pub fn should_stop() -> bool {
    STOP.load(Ordering::Relaxed)
}

pub fn install() {
    #[cfg(unix)]
    install_unix();

    #[cfg(windows)]
    install_windows();
}

#[cfg(unix)]
fn install_unix() {
    extern "C" fn handle_signal(_: i32) {
        STOP.store(true, Ordering::Relaxed);
    }
    unsafe {
        use nix::sys::signal::{sigaction, SaFlags, SigAction, SigHandler, SigSet, Signal};
        let action = SigAction::new(
            SigHandler::Handler(handle_signal),
            SaFlags::empty(),
            SigSet::empty(),
        );
        let _ = sigaction(Signal::SIGINT, &action);
        let _ = sigaction(Signal::SIGTERM, &action);
    }
}

#[cfg(windows)]
fn install_windows() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

    extern "system" fn handle_ctrl(_: u32) -> i32 {
        STOP.store(true, Ordering::Relaxed);
        1
    }
    unsafe {
        SetConsoleCtrlHandler(Some(handle_ctrl), 1);
    }
}
