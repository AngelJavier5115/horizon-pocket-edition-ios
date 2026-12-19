//! The sprint commands sent to a server that it has not answered yet.
//!
//! The server echoes the player's own shared-flags byte (sprint bit 0x08) back in an entity-data
//! packet. On a laggy link that echo can be older than the player's latest start or stop: applying
//! it would undo the newer command, the client would send the opposite command again, and sprint
//! would flicker on and off. Each command sent is remembered here, and an echo that disagrees
//! with the newest one still unanswered is not applied.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// How long a command waits for its echo: a server that never answers one (the flag did not
/// change there) must not hold the player's own sprint back.
const KEEP: Duration = Duration::from_secs(2);

/// The sprint commands sent and not answered yet, oldest first: the sprint bit each set, and when.
#[derive(Default)]
pub(super) struct SprintEcho {
    sent: VecDeque<(bool, Instant)>,
}

impl SprintEcho {
    /// Forgets the commands that waited longer than [`KEEP`].
    fn expire(&mut self, now: Instant) {
        while let Some(&(_, at)) = self.sent.front()
            && now.saturating_duration_since(at) >= KEEP
        {
            self.sent.pop_front();
        }
    }

    /// A start (`true`) or stop (`false`) command was sent at `now`.
    pub(super) fn sent(&mut self, sprinting: bool, now: Instant) {
        self.expire(now);
        self.sent.push_back((sprinting, now));
    }

    /// The server's flags byte says the player sprints (`echoed`) or does not: whether the client
    /// applies it. With no command waiting for an answer it always does. Otherwise the oldest
    /// command that set the same bit is answered, with every command before it (the server took
    /// them in order), and the echo is applied only when no newer command disagrees with it.
    pub(super) fn accept(&mut self, echoed: bool, now: Instant) -> bool {
        self.expire(now);
        let Some(&(newest, _)) = self.sent.back() else {
            return true;
        };
        if let Some(answered) = self.sent.iter().position(|&(bit, _)| bit == echoed) {
            self.sent.drain(..=answered);
        }
        echoed == newest
    }

    /// Forgets every command: a new player or a new world has none waiting.
    pub(super) fn clear(&mut self) {
        self.sent.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn an_echo_with_nothing_sent_is_applied() {
        let now = Instant::now();
        let mut echo = SprintEcho::default();
        assert!(echo.accept(true, now));
        assert!(echo.accept(false, now));
    }

    #[test]
    fn a_stop_start_pair_ignores_the_late_stop_echo() {
        // The player was sprinting, stopped (command 1) and started again (command 2) inside one
        // round trip: the server answers the stop first, and that must not end the sprint.
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(false, t);
        echo.sent(true, t + 100 * MS);
        assert!(!echo.accept(false, t + 300 * MS));
        // The answer to the start takes the sprint, and nothing waits any more.
        assert!(echo.accept(true, t + 350 * MS));
        assert!(echo.accept(false, t + 400 * MS));
    }

    #[test]
    fn the_echo_of_the_newest_command_is_applied() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        assert!(echo.accept(true, t + 100 * MS));
        // That echo answered it: a later change by the server is the server's own.
        assert!(echo.accept(false, t + 200 * MS));
    }

    #[test]
    fn a_matching_echo_answers_the_commands_before_it_too() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(false, t);
        echo.sent(true, t + 50 * MS);
        // The server took both in one tick and reports the net result: sprinting.
        assert!(echo.accept(true, t + 200 * MS));
        // Nothing waits any more: the server's next change is its own.
        assert!(echo.accept(false, t + 250 * MS));
    }

    #[test]
    fn echoes_arriving_in_order_each_answer_one_command() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        echo.sent(false, t + 50 * MS);
        echo.sent(true, t + 100 * MS);
        assert!(echo.accept(true, t + 200 * MS));
        // The stop's echo comes before the last start's: ignored.
        assert!(!echo.accept(false, t + 250 * MS));
        assert!(echo.accept(true, t + 300 * MS));
        assert!(echo.accept(false, t + 350 * MS));
    }

    #[test]
    fn an_echo_that_no_command_set_is_ignored_while_one_waits() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        // The server's bit predates the start: ignored, and the start still waits for its echo.
        assert!(!echo.accept(false, t + 100 * MS));
        assert!(!echo.accept(false, t + 150 * MS));
        assert!(echo.accept(true, t + 200 * MS));
    }

    #[test]
    fn an_unanswered_command_times_out() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        assert!(!echo.accept(false, t + 1900 * MS));
        // The server never took the start: its own state is the truth again.
        assert!(echo.accept(false, t + 2100 * MS));
    }

    #[test]
    fn an_old_command_expires_when_a_new_one_is_sent() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        echo.sent(false, t + 3000 * MS);
        // Only the stop is left: a start echo is stale.
        assert!(!echo.accept(true, t + 3100 * MS));
        assert!(echo.accept(false, t + 3200 * MS));
    }

    #[test]
    fn clearing_forgets_what_was_sent() {
        let t = Instant::now();
        let mut echo = SprintEcho::default();
        echo.sent(true, t);
        echo.sent(false, t + 10 * MS);
        echo.clear();
        assert!(echo.accept(true, t + 20 * MS));
        assert!(echo.accept(false, t + 30 * MS));
    }
}
