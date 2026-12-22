use std::sync::atomic::{AtomicI32, Ordering};

static STOP: AtomicI32 = AtomicI32::new(0);

extern "C" fn stop(signal: i32) {
    if STOP.swap(signal, Ordering::Relaxed) != 0 {
        reraise(signal);
    }
}

fn reraise(signal: i32) {
    // SAFETY: the installed terminal signal is valid. Both operations are async-signal-safe.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

pub(super) fn watch_signals() -> std::io::Result<()> {
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
        // SAFETY: offline tools set these process-wide handlers before launching workers.
        if unsafe { libc::signal(sig, stop as *const () as libc::sighandler_t) } == libc::SIG_ERR {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

pub fn pending() -> bool { STOP.load(Ordering::Relaxed) != 0 }

pub fn checkpoint() {
    if pending() {
        eprintln!("interrupted, saved work kept. Rerun to restart any unfinished block.");
        reraise(STOP.load(Ordering::Relaxed));
    }
}
