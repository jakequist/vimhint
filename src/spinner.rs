//! A small animated spinner that pulses through a colour gradient while we
//! wait on the network. Draws to stderr so stdout stays pipe-clean.

use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// Cyan -> violet -> pink -> back. Gives the spinner a slow pulse.
const GRADIENT: [u8; 16] = [
    51, 45, 39, 33, 69, 105, 141, 177, 213, 177, 141, 105, 69, 33, 39, 45,
];

const TICK: Duration = Duration::from_millis(80);
const SHOW_ELAPSED_AFTER: Duration = Duration::from_millis(900);

const HIDE_CURSOR: &[u8] = b"\x1b[?25l";
const SHOW_CURSOR: &[u8] = b"\x1b[?25h";
const CLEAR_LINE: &str = "\r\x1b[2K";

/// Restore the cursor if the user hits Ctrl-C mid-spin. Async-signal-safe:
/// only `write(2)` and `_exit`.
extern "C" fn on_sigint(_sig: libc::c_int) {
    unsafe {
        let msg = b"\x1b[?25h\r\x1b[2K";
        libc::write(2, msg.as_ptr() as *const libc::c_void, msg.len());
        libc::_exit(130);
    }
}

pub struct Spinner {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Spinner {
    /// Start spinning. A disabled spinner is a no-op handle, so callers do not
    /// need to branch.
    pub fn start(label: impl Into<String>, enabled: bool) -> Spinner {
        let stop = Arc::new(AtomicBool::new(false));

        let active = enabled
            && std::io::stderr().is_terminal()
            && std::env::var_os("VIM_HINT_NO_SPINNER").is_none()
            && std::env::var_os("NO_COLOR").is_none()
            && std::env::var("TERM").map(|t| t != "dumb").unwrap_or(true);

        if !active {
            return Spinner { stop, handle: None };
        }

        unsafe {
            libc::signal(libc::SIGINT, on_sigint as *const () as libc::sighandler_t);
        }

        let label = label.into();
        let flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut err = std::io::stderr();
            let started = Instant::now();
            let _ = err.write_all(HIDE_CURSOR);

            for i in 0.. {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let frame = FRAMES[i % FRAMES.len()];
                let color = GRADIENT[i % GRADIENT.len()];
                let elapsed = started.elapsed();
                let timer = if elapsed >= SHOW_ELAPSED_AFTER {
                    format!(" \x1b[2m{:.1}s\x1b[0m", elapsed.as_secs_f32())
                } else {
                    String::new()
                };

                let _ = write!(
                    err,
                    "{CLEAR_LINE}\x1b[38;5;{color}m{frame}\x1b[0m \x1b[2m{label}\x1b[0m{timer}"
                );
                let _ = err.flush();
                std::thread::sleep(TICK);
            }

            let _ = err.write_all(CLEAR_LINE.as_bytes());
            let _ = err.write_all(SHOW_CURSOR);
            let _ = err.flush();
        });

        Spinner {
            stop,
            handle: Some(handle),
        }
    }

    /// Stop and wipe the spinner line. Safe to call more than once.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.stop();
    }
}
