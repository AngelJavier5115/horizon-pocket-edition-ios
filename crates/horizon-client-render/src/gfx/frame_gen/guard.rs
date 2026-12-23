//! Horizon PE: whether frame generation helps, on a phone. A made frame costs the GPU work of its
//! own, and every one takes a place on the screen a real one could have had: a phone whose GPU is
//! busy already, or whose game keeps up with the screen, only gets slower by it (issue 47: 60 real
//! frames a second fell to 8 to 17). So the game's own speed is measured first, frame generation
//! runs where there is room for it, and it rests where the screen would not get more frames.

use std::time::{Duration, Instant};

/// How long a speed is measured, and what is left out before it: the first frames after a change.
const MEASURE: Duration = Duration::from_millis(1500);
const SETTLE: Duration = Duration::from_millis(500);
/// Its shaders and pictures are made as it starts.
const START: Duration = Duration::from_millis(1500);
/// A longer time between two frames is no frame rate: a menu, a world loading, another app.
const GAP: Duration = Duration::from_millis(700);
/// The game keeps up with the screen from this share of the screen's rate on: no room.
const KEEPS_UP: f32 = 0.75;
/// Frames reaching the screen must be at least this many times the game's own.
const WORTH: f32 = 1.25;
/// Its real frames are as many as the screen has room for from this share of half its rate on.
const FULL: f32 = 0.95;
/// The rests, and the times between two looks at whether the game would keep up by itself.
const SHORT: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(300);

/// Why it isn't running, told to the player once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resting {
    /// The game shows as many frames as the screen can by itself.
    KeepsUp,
    /// It would make the game slower.
    Slower,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Off, the game's own speed being measured.
    Measuring,
    /// On, against that speed. `passed`: it was worth it at least once since it came on.
    Running { passed: bool },
    /// Off until then.
    Resting { until: Instant },
}

pub struct Guard {
    phase: Phase,
    /// When the speed may be measured from, the frame it is measured from (so that it is the time
    /// of whole frames), the last frame, and the frames since `first`.
    from: Option<Instant>,
    first: Option<Instant>,
    last: Option<Instant>,
    frames: u32,
    /// The game's own speed, in frames a second.
    own: f32,
    /// The next rest, and when to look at the game's own speed again, and after how long.
    rest: Duration,
    look: Option<Instant>,
    look_after: Duration,
    note: Option<Resting>,
    told: [bool; 2],
}

impl Guard {
    pub fn new() -> Self {
        Self {
            phase: Phase::Measuring,
            from: None,
            first: None,
            last: None,
            frames: 0,
            own: 0.0,
            rest: SHORT,
            look: None,
            look_after: SHORT,
            note: None,
            told: [false; 2],
        }
    }

    /// Whether frame generation runs this frame.
    pub fn runs(&self) -> bool {
        matches!(self.phase, Phase::Running { .. })
    }

    /// Why it rests, once each.
    pub fn note(&mut self) -> Option<Resting> {
        self.note.take()
    }

    fn tell(&mut self, why: Resting) {
        let told = &mut self.told[why as usize];
        if !*told {
            *told = true;
            self.note = Some(why);
        }
    }

    fn go(&mut self, phase: Phase, now: Instant) {
        self.phase = phase;
        self.measure(now);
    }

    /// Measures from a little after `now`.
    fn measure(&mut self, now: Instant) {
        let settle = match self.phase {
            Phase::Running { passed: false } => START,
            _ => SETTLE,
        };
        self.from = Some(now + settle);
        self.first = None;
        self.frames = 0;
    }

    /// A frame it can't run in (a menu over the world, a shader pack): no speed to measure.
    pub fn no_frame(&mut self) {
        self.last = None;
    }

    /// A real frame of the world was handed to the screen at `now`; `screen`: the screen's rate.
    pub fn frame(&mut self, now: Instant, screen: impl FnOnce() -> f32) {
        let steady = self.last.is_some_and(|last| now - last <= GAP);
        self.last = Some(now);
        if let Phase::Resting { until } = self.phase {
            if now >= until {
                self.go(Phase::Measuring, now);
            }
            return;
        }
        let Some(from) = self.from.filter(|_| steady) else {
            self.measure(now);
            return;
        };
        if now <= from {
            return;
        }
        let Some(first) = self.first else {
            self.first = Some(now);
            return;
        };
        self.frames += 1;
        let time = now - first;
        if time < MEASURE {
            return;
        }
        let rate = self.frames as f32 / time.as_secs_f32();
        let screen = screen();
        match self.phase {
            Phase::Measuring => {
                self.own = rate;
                if rate >= screen * KEEPS_UP {
                    self.tell(Resting::KeepsUp);
                    self.measure(now);
                } else {
                    self.go(Phase::Running { passed: false }, now);
                }
            }
            Phase::Running { passed } if rate * 2.0 < self.own * WORTH => {
                if passed {
                    // The world here may just be heavier: against the game's speed here.
                    self.look = None;
                    self.go(Phase::Measuring, now);
                } else {
                    self.tell(Resting::Slower);
                    let until = now + self.rest;
                    self.rest = (self.rest * 2).min(LONG);
                    self.go(Phase::Resting { until }, now);
                }
            }
            Phase::Running { .. } => {
                self.rest = SHORT;
                self.phase = Phase::Running { passed: true };
                // As many as fit: the game may keep up by itself by now, with twice the real
                // frames.
                let look = *self.look.get_or_insert(now + self.look_after);
                if now >= look && rate >= screen * 0.5 * FULL {
                    self.look = None;
                    self.look_after = (self.look_after * 2).min(LONG);
                    self.go(Phase::Measuring, now);
                } else {
                    self.measure(now);
                }
            }
            Phase::Resting { .. } => {}
        }
    }
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
