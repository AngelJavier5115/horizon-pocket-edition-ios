//! When the app began, for the start's log lines (iOS: the app notes it first thing in `main`,
//! [`begin`]; the loading screen logs the moments between it and the game's title,
//! [`milestone`]). A program that never noted it logs nothing here: the desktop's start has the
//! startup trace (`HORIZON_STARTUP_TRACE`) for its timeline.
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static BEGAN: OnceLock<Instant> = OnceLock::new();

/// Notes now as the start of the program. Only the first call counts.
pub fn begin() {
    let _ = BEGAN.set(Instant::now());
}

/// How long ago [`begin`] was called; none if it never was.
pub fn since_begin() -> Option<Duration> {
    BEGAN.get().map(Instant::elapsed)
}

/// The log line for a moment of the start: `what` happened `elapsed` after the app began.
fn line(what: &str, elapsed: Duration) -> String {
    format!(
        "Horizon: startup: {what} {} ms after the app began",
        elapsed.as_millis()
    )
}

/// Logs a moment of the start with the time since the app began; nothing where [`begin`] was
/// never called.
pub fn milestone(what: &str) {
    if let Some(elapsed) = since_begin() {
        log::info!("{}", line(what, elapsed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_milestone_line_says_what_happened_and_how_long_after_the_start() {
        assert_eq!(
            line("the window is open", Duration::from_millis(1234)),
            "Horizon: startup: the window is open 1234 ms after the app began"
        );
    }

    #[test]
    fn the_clock_runs_from_the_first_begin() {
        begin();
        let first = since_begin().expect("begin was called");
        // A second call does not move the start.
        begin();
        assert!(since_begin().expect("begin was called") >= first);
    }
}
