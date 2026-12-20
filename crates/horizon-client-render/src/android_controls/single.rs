//! Horizon PE: a button's Single mode, and the presses a finger makes by sliding onto a Swipe
//! button, which last only while the finger is over it.
//!
//! Single: a touch activates the button once, however long it is kept down. The finger is then
//! spent on it: it activates again only after the finger has left the button and come back onto
//! it (or in a new touch). A button's other modes are Hold, which holds while the finger is down,
//! and Toggle, which latches on and off (`layout::PressMode`).
//!
//! Swipe: a finger that slides onto a button with Swipe on presses it. A Hold button so pressed
//! is let go as soon as the finger is no longer over it (a press by touching it directly is held
//! until the finger lifts, as before); a Single or Toggle button so reached acts once on
//! arriving, and again when the finger has left it and come back.
use super::*;

/// What a finger spent its touch on.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spent {
    /// One of the game's own buttons.
    Control(Control),
    /// A custom button, by its place in the layout.
    Custom(usize),
}

/// A finger that activated a Single button (or reached a Toggle one by a swipe): the button, and
/// whether the finger has left it since, so that coming back activates it again.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Once {
    pub(super) on: Spent,
    pub(super) left: bool,
}

/// How far past a button's edge a finger must go to have left it, as a share of the screen:
/// a finger resting on the edge does not activate the button again with each tremor.
const LEAVE_MARGIN: f32 = 0.012;

fn grown(rect: [f32; 4], by: f32) -> [f32; 4] {
    [
        rect[0] - by,
        rect[1] - by,
        rect[2] + 2.0 * by,
        rect[3] + 2.0 * by,
    ]
}

impl TouchControls {
    /// Whether `point` is on custom button `index` as it is drawn now (not hidden, not another
    /// button's by being on top of it: the button itself).
    pub(super) fn over_custom(&self, index: usize, point: [f32; 2]) -> bool {
        self.custom_visible_for_state(index, self.in_menu)
            && layout::contains(self.custom_placement(index).rect(self.aspect()), point)
    }

    /// Whether a finger at `point` has left what it spent its touch on (past a small margin).
    fn left_spent(&self, on: Spent, point: [f32; 2]) -> bool {
        match on {
            Spent::Control(c) => !layout::contains(
                grown(self.placement(c).rect(self.aspect()), LEAVE_MARGIN),
                point,
            ),
            Spent::Custom(i) => {
                !self.custom_visible_for_state(i, self.in_menu)
                    || !layout::contains(
                        grown(self.custom_placement(i).rect(self.aspect()), LEAVE_MARGIN),
                        point,
                    )
            }
        }
    }

    /// Whether a finger at `point` is on what it spent its touch on.
    fn over_spent(&self, on: Spent, point: [f32; 2]) -> bool {
        match on {
            Spent::Control(c) => self.control_at(point) == Some(c),
            Spent::Custom(i) => self.over_custom(i, point),
        }
    }

    /// A finger moved: one that spent its touch on a Single button has left it once it is past
    /// its edge, and activates it again on coming back onto it. A new touch is no finger of
    /// before: the system gives a finger's number to the next one.
    pub(super) fn once_track(&mut self, id: u64, point: [f32; 2], started: bool, ended: bool) {
        if started {
            self.once.remove(&id);
            self.swiped.remove(&id);
        }
        if started || ended {
            return;
        }
        let Some(mut once) = self.once.get(&id).copied() else {
            return;
        };
        if once.left {
            if self.over_spent(once.on, point) {
                once.left = false;
                self.once.insert(id, once);
                self.once_activate(once.on);
            }
        } else if self.left_spent(once.on, point) {
            once.left = true;
            self.once.insert(id, once);
        }
    }

    /// What a Single button does each time it activates: the press the game gets, for as short
    /// as a tap.
    fn once_activate(&mut self, on: Spent) {
        self.clicked = true;
        match on {
            Spent::Control(c) => {
                if let Some(button) = Self::button(c) {
                    match button {
                        Button::LeftTrigger => self.pending.triggers[0] = 1.0,
                        Button::RightTrigger => self.pending.triggers[1] = 1.0,
                        other => self.pending.set(other, true),
                    }
                }
            }
            Spent::Custom(index) => {
                let Some(button) = self.settings.custom_buttons.get(index) else {
                    return;
                };
                let tokens = button.active_tokens();
                if self.custom_placement(index).toggleable {
                    if let Some((key, extras)) = tokens.split_first() {
                        self.flip_latch(key.clone(), extras.to_vec());
                    }
                } else {
                    self.pulse(&tokens);
                }
            }
        }
    }

    /// A press and its release for each of `tokens`, in the same frame: the game holds the
    /// release back to the next tick when both came in one (`android_custom_token_edge`).
    pub(super) fn pulse(&mut self, tokens: &[String]) {
        for token in tokens {
            self.custom_events.push((token.clone(), true));
        }
        for token in tokens {
            self.custom_events.push((token.clone(), false));
        }
    }

    /// A Toggle button was activated: its key, and the extra keys of the button, go on if the
    /// key was off, and off if it was on.
    pub(super) fn flip_latch(&mut self, key: String, extras: Vec<String>) {
        let now_on = !self.latched_custom.remove(&key);
        if now_on {
            self.latched_custom.insert(key.clone());
        }
        self.custom_events.push((key, now_on));
        for extra in extras {
            if now_on {
                self.latched_custom.insert(extra.clone());
            } else {
                self.latched_custom.remove(&extra);
            }
            self.custom_events.push((extra, now_on));
        }
    }

    /// The finger that just pressed one of the game's own buttons set to Single has pressed it
    /// (`pending`): it holds nothing now. A pass-through button still turns the camera under the
    /// finger.
    pub(super) fn spend_press(&mut self, id: u64, point: [f32; 2]) {
        if !self.once.contains_key(&id) {
            return;
        }
        let role = if self.passthrough_fingers.contains(&id) {
            Role::Look {
                start: point,
                since: Instant::now(),
                dragged: true,
                held_use: false,
                committed: false,
            }
        } else {
            Role::Ignore
        };
        self.fingers.insert(id, (role, point));
    }

    /// Whether a finger is on custom button `index`, set to Single, having just activated it:
    /// drawn as held (the button is not, for the game).
    pub fn once_pressed_custom(&self, index: usize) -> bool {
        self.once
            .values()
            .any(|once| once.on == Spent::Custom(index) && !once.left)
    }

    /// `state()` as the buttons are drawn: the Single buttons a finger has just activated look
    /// held while it stays on them, which `state()` itself, the game's, does not say.
    pub fn drawn_state(&self) -> PadState {
        let mut state = self.state();
        for once in self.once.values().filter(|once| !once.left) {
            if let Spent::Control(c) = once.on
                && let Some(button) = Self::button(c)
            {
                match button {
                    Button::LeftTrigger => state.triggers[0] = 1.0,
                    Button::RightTrigger => state.triggers[1] = 1.0,
                    other => state.set(other, true),
                }
            }
        }
        state
    }

    /// A finger slid onto custom button `index` with Swipe on, whose keys `target` names
    /// (`swipe_target`): what it does as its mode says. Hold presses it for as long as the
    /// finger is over it; Single and Toggle act once.
    pub(super) fn swipe_press(
        &mut self,
        id: u64,
        index: usize,
        (key, extras): (String, Vec<String>),
    ) {
        self.clicked = true;
        self.once.remove(&id);
        let placement = self.custom_placement(index);
        if placement.is_single() {
            let tokens: Vec<String> = std::iter::once(key).chain(extras).collect();
            self.pulse(&tokens);
            self.once.insert(
                id,
                Once {
                    on: Spent::Custom(index),
                    left: false,
                },
            );
        } else if placement.toggleable {
            self.flip_latch(key, extras);
            self.once.insert(
                id,
                Once {
                    on: Spent::Custom(index),
                    left: false,
                },
            );
        } else {
            self.custom_fingers.insert(id, key.clone());
            self.swiped.insert(id, index);
            self.custom_events.push((key, true));
            self.custom_events
                .extend(extras.into_iter().map(|extra| (extra, true)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use layout::PressMode;

    fn press(key: &str) -> (String, bool) {
        (key.into(), true)
    }
    fn release(key: &str) -> (String, bool) {
        (key.into(), false)
    }

    /// Two buttons side by side, `z` (with `c` as its extra key) and `x`, both set to `mode`.
    fn row(mode: PressMode, swipe: bool) -> TouchControls {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        for (i, key) in ["key.keyboard.z", "key.keyboard.x"].into_iter().enumerate() {
            let mut btn = CustomButton::new(key.into(), i);
            if i == 0 {
                btn.set_event_slot(1, "key.keyboard.c".into());
            }
            for layout in &mut btn.layouts {
                layout.set_press_mode(mode);
                layout.swipeable = swipe;
            }
            t.settings.custom_buttons.push(btn);
        }
        t
    }

    fn centre(t: &TouchControls, index: usize) -> [f32; 2] {
        t.custom_placement(index).center
    }

    /// A point well clear of both buttons of `row` and of the game's own.
    const AWAY: [f32; 2] = [0.5, 0.5];

    #[test]
    fn a_placement_has_one_mode_and_old_files_have_hold() {
        let mut p = Placement::new(0.5, 0.5, 0.1);
        assert_eq!(p.press_mode(), PressMode::Hold);
        let order: Vec<_> = (0..4)
            .map(|_| {
                let mode = p.press_mode();
                p.cycle_press_mode();
                mode
            })
            .collect();
        assert_eq!(
            order,
            [
                PressMode::Hold,
                PressMode::Toggle,
                PressMode::Single,
                PressMode::Hold
            ]
        );
        p.set_press_mode(PressMode::Single);
        assert!(p.single && !p.toggleable && p.is_single());
        p.set_press_mode(PressMode::Toggle);
        assert!(!p.single && p.toggleable && !p.is_single());
        // A file from before Single has no such field; one with both says Toggle.
        let mut old = serde_json::to_value(Placement::new(0.5, 0.5, 0.1)).unwrap();
        old.as_object_mut().unwrap().remove("single");
        let loaded: Placement = serde_json::from_value(old).unwrap();
        assert_eq!(loaded.press_mode(), PressMode::Hold);
        let mut both = Placement::new(0.5, 0.5, 0.1);
        both.single = true;
        both.toggleable = true;
        assert_eq!(both.press_mode(), PressMode::Toggle);
        assert!(!both.is_single());
        let saved = serde_json::to_value(Placement::new(0.5, 0.5, 0.1)).unwrap();
        assert_eq!(saved["single"], false);
        assert_eq!(PressMode::Single.label(), "Mode: Single");
        assert_eq!(PressMode::Toggle.name(), "Toggle");
    }

    #[test]
    fn a_single_button_activates_once_however_long_it_is_held() {
        let mut t = row(PressMode::Single, false);
        let z = centre(&t, 0);
        t.update(1, z, true, false);
        // The key and its extra, pressed and let go in the one frame.
        assert_eq!(
            t.key_events(),
            [
                press("key.keyboard.z"),
                press("key.keyboard.c"),
                release("key.keyboard.z"),
                release("key.keyboard.c")
            ]
        );
        // Nothing is held for the game, and the button is drawn pressed.
        assert_eq!(t.held_custom_tokens().count(), 0);
        assert!(t.once_pressed_custom(0));
        // Held, and moved about on the button: nothing more.
        for dx in [0.0, 0.002, -0.002, 0.004] {
            t.update(1, [z[0] + dx, z[1]], false, false);
        }
        assert!(t.key_events().is_empty());
        // Let go: nothing, either.
        t.update(1, z, false, true);
        assert!(t.key_events().is_empty());
        assert!(!t.once_pressed_custom(0));
        // A new touch is a new activation.
        t.update(1, z, true, false);
        assert_eq!(t.key_events().len(), 4);
    }

    #[test]
    fn a_single_button_activates_again_when_the_finger_leaves_and_comes_back() {
        let mut t = row(PressMode::Single, false);
        let z = centre(&t, 0);
        t.update(1, z, true, false);
        t.key_events();
        // Off the button: nothing, and it is not drawn pressed.
        t.update(1, AWAY, false, false);
        assert!(t.key_events().is_empty());
        assert!(!t.once_pressed_custom(0));
        // Back on it: once more, and not again while it stays.
        t.update(1, z, false, false);
        assert_eq!(t.key_events().len(), 4);
        assert!(t.once_pressed_custom(0));
        t.update(1, [z[0] + 0.001, z[1]], false, false);
        assert!(t.key_events().is_empty());
        t.update(1, z, false, true);
        assert!(t.key_events().is_empty());
    }

    #[test]
    fn a_finger_on_the_edge_of_a_single_button_does_not_repeat_it() {
        let mut t = row(PressMode::Single, false);
        let rect = t.custom_placement(0).rect(t.aspect());
        let inside = [rect[0] + 0.001, rect[1] + rect[3] / 2.0];
        t.update(1, inside, true, false);
        t.key_events();
        // A tremor across the edge, within the margin.
        for _ in 0..4 {
            t.update(1, [rect[0] - 0.003, inside[1]], false, false);
            t.update(1, inside, false, false);
        }
        assert!(t.key_events().is_empty());
    }

    #[test]
    fn two_fingers_each_activate_a_single_button() {
        let mut t = row(PressMode::Single, false);
        let z = centre(&t, 0);
        t.update(1, z, true, false);
        t.update(2, z, true, false);
        assert_eq!(t.key_events().len(), 8);
        t.update(1, z, false, true);
        assert!(t.once_pressed_custom(0), "the other finger is still on it");
        t.update(2, z, false, true);
        assert!(!t.once_pressed_custom(0));
    }

    #[test]
    fn a_hold_button_is_as_before() {
        let mut t = row(PressMode::Hold, false);
        let z = centre(&t, 0);
        t.update(1, z, true, false);
        assert_eq!(
            t.key_events(),
            [press("key.keyboard.z"), press("key.keyboard.c")]
        );
        t.update(1, AWAY, false, false);
        assert!(t.key_events().is_empty(), "held until the finger lifts");
        t.update(1, AWAY, false, true);
        assert_eq!(
            t.key_events(),
            [release("key.keyboard.z"), release("key.keyboard.c")]
        );
    }

    #[test]
    fn a_single_game_button_presses_once_and_holds_nothing() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        assert!(t.visible(Control::Jump));
        let jump = t.placement(Control::Jump).center;
        let slot = t.settings.slot(Control::Jump);
        t.settings.layouts[t.settings.mode.index()][slot].set_press_mode(PressMode::Single);
        t.update(1, jump, true, false);
        // The press is the game's for one poll only; the finger holds nothing.
        assert!(t.poll_state().held(Button::South));
        assert!(!t.poll_state().held(Button::South));
        assert!(!t.state().held(Button::South));
        // But it is drawn pressed while the finger is on it.
        assert!(t.drawn_state().held(Button::South));
        t.update(1, [jump[0] + 0.001, jump[1]], false, false);
        assert!(!t.poll_state().held(Button::South));
        // Off and back on: pressed again.
        t.update(1, AWAY, false, false);
        assert!(!t.drawn_state().held(Button::South));
        t.update(1, jump, false, false);
        assert!(t.poll_state().held(Button::South));
        assert!(!t.poll_state().held(Button::South));
        // Lifted: a new touch presses it again.
        t.update(1, jump, false, true);
        assert!(!t.drawn_state().held(Button::South));
        t.update(1, jump, true, false);
        assert!(t.poll_state().held(Button::South));
        t.update(1, jump, false, true);
        // Another game button is held as before.
        let attack = t.placement(Control::Attack).center;
        t.update(2, attack, true, false);
        assert!(t.poll_state().triggers[1] > 0.0);
        assert!(t.poll_state().triggers[1] > 0.0);
        t.update(2, attack, false, true);
        assert_eq!(t.poll_state().triggers[1], 0.0);
    }

    #[test]
    fn a_hold_pressed_by_a_swipe_lasts_only_while_the_finger_is_over_it() {
        let mut t = row(PressMode::Hold, true);
        let (a, b) = (centre(&t, 0), centre(&t, 1));
        t.update(1, a, true, false);
        t.key_events();
        // Onto the second: the first is let go, the second pressed.
        t.update(1, b, false, false);
        assert_eq!(
            t.key_events(),
            [
                release("key.keyboard.z"),
                release("key.keyboard.c"),
                press("key.keyboard.x")
            ]
        );
        // Moving about on it holds it.
        t.update(1, [b[0] + 0.002, b[1]], false, false);
        assert!(t.key_events().is_empty());
        // Off it, onto nothing: it is let go, though the finger is still down.
        t.update(1, AWAY, false, false);
        assert_eq!(t.key_events(), [release("key.keyboard.x")]);
        assert_eq!(t.held_custom_tokens().count(), 0);
        // Further off, nothing; back onto it, pressed again; the lift lets it go.
        t.update(1, [AWAY[0] + 0.02, AWAY[1]], false, false);
        assert!(t.key_events().is_empty());
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [press("key.keyboard.x")]);
        t.update(1, b, false, true);
        assert_eq!(t.key_events(), [release("key.keyboard.x")]);
    }

    #[test]
    fn a_finger_holding_a_game_button_presses_a_swipe_button_only_while_over_it() {
        let mut t = row(PressMode::Hold, true);
        let b = centre(&t, 1);
        // Attack is held by the finger that goes on to slide over the swipe button.
        let attack = t.placement(Control::Attack).center;
        t.update(1, attack, true, false);
        assert!(t.poll_state().triggers[1] > 0.0);
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [press("key.keyboard.x")]);
        t.update(1, AWAY, false, false);
        assert_eq!(t.key_events(), [release("key.keyboard.x")]);
        // The game button is still held.
        assert!(t.poll_state().triggers[1] > 0.0);
        t.update(1, AWAY, false, true);
        assert!(t.key_events().is_empty());
        assert_eq!(t.poll_state().triggers[1], 0.0);
    }

    #[test]
    fn a_swipe_onto_the_next_button_hands_the_finger_over_in_one_step() {
        let mut t = row(PressMode::Hold, true);
        let (a, b) = (centre(&t, 0), centre(&t, 1));
        t.update(1, AWAY, true, false);
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [press("key.keyboard.x")]);
        t.update(1, a, false, false);
        assert_eq!(
            t.key_events(),
            [
                release("key.keyboard.x"),
                press("key.keyboard.z"),
                press("key.keyboard.c")
            ]
        );
    }

    #[test]
    fn a_swipe_onto_a_single_button_acts_once_on_arriving() {
        let mut t = row(PressMode::Single, true);
        let b = centre(&t, 1);
        t.update(1, AWAY, true, false);
        t.update(1, b, false, false);
        assert_eq!(
            t.key_events(),
            [press("key.keyboard.x"), release("key.keyboard.x")]
        );
        // Staying on it, nothing more; away and back, once more.
        t.update(1, [b[0] + 0.001, b[1]], false, false);
        assert!(t.key_events().is_empty());
        t.update(1, AWAY, false, false);
        assert!(t.key_events().is_empty());
        t.update(1, b, false, false);
        assert_eq!(t.key_events().len(), 2);
        t.update(1, b, false, true);
        assert!(t.key_events().is_empty());
    }

    #[test]
    fn a_swipe_onto_a_toggle_button_flips_it_and_flips_it_back_on_returning() {
        let mut t = row(PressMode::Toggle, true);
        let b = centre(&t, 1);
        t.update(1, AWAY, true, false);
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [press("key.keyboard.x")]);
        assert!(
            t.held_custom_tokens()
                .any(|token| token == "key.keyboard.x")
        );
        t.update(1, AWAY, false, false);
        assert!(t.key_events().is_empty(), "a latch stays on when left");
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [release("key.keyboard.x")]);
    }

    #[test]
    fn a_single_button_keeps_pass_through_looking() {
        let mut t = row(PressMode::Single, false);
        for layout in &mut t.settings.custom_buttons[0].layouts {
            layout.passthrough = true;
        }
        let z = centre(&t, 0);
        t.update(1, z, true, false);
        t.key_events();
        let look = t.update(1, [z[0] + 0.01, z[1]], false, false);
        assert!(
            look != [0.0; 2],
            "a finger on a pass-through button turns the view"
        );
        assert!(t.key_events().is_empty());
    }

    #[test]
    fn clearing_forgets_every_spent_finger() {
        let mut t = row(PressMode::Single, false);
        t.update(1, centre(&t, 0), true, false);
        t.key_events();
        t.clear();
        assert!(!t.once_pressed_custom(0));
        t.update(1, AWAY, false, false);
        t.update(1, centre(&t, 0), false, false);
        assert!(t.key_events().is_empty());
    }
}
