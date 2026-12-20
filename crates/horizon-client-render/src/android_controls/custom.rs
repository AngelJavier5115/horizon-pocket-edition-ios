// Adapted from Horizon Android at fa548eb7abe91c194d3780e4580b9746323cd606 (MIT).
// Copyright (c) 2026 Ludovic Marie and the Horizon contributors.
// See THIRD_PARTY_NOTICES.md and LICENSE.
//! User-added keys share drawing/hit geometry and retain per-finger ownership.
use super::*;
use layout::Placement;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomButton {
    pub key: String,
    #[serde(default)]
    pub second_key: String,
    #[serde(default)]
    pub third_key: String,
    #[serde(default)]
    pub custom_label: String,
    #[serde(default)]
    pub always_visible: bool,
    pub layouts: [Placement; 3],
}
impl CustomButton {
    pub fn new(key: String, index: usize) -> Self {
        Self {
            key,
            second_key: String::new(),
            third_key: String::new(),
            custom_label: String::new(),
            always_visible: false,
            layouts: [Placement::new(
                0.68 + (index % 3) as f32 * 0.1,
                0.35 + (index / 3 % 3) as f32 * 0.12,
                0.105,
            ); 3],
        }
    }
    pub fn valid_token(token: &str) -> bool {
        token == "key.keyboard.unknown"
            || crate::keybinds::key_code(token).is_some()
            || crate::keybinds::mouse_button(token).is_some()
            || matches!(
                token,
                "mouse.scroll.up"
                    | "mouse.scroll.down"
                    | "mouse.virtual.toggle"
                    | "mouse.look"
                    | "mouse.keyboard"
            )
            || token
                .strip_prefix("action:")
                .is_some_and(|name| crate::keybinds::MAPPINGS.iter().any(|m| m.0 == name))
    }
    pub fn is_keyboard_binding(token: &str) -> bool {
        !token.is_empty()
            && token != "key.keyboard.unknown"
            && crate::keybinds::key_code(token).is_some()
    }
    pub fn is_mouse_binding(token: &str) -> bool {
        !token.is_empty()
            && token != "key.keyboard.unknown"
            && !Self::is_keyboard_binding(token)
            && Self::valid_token(token)
    }
    /// Sets a single exclusive binding (Keyboard OR Mouse), clearing any secondary/tertiary slots.
    pub fn set_exclusive_binding(&mut self, token: String) {
        self.key = token;
        self.second_key.clear();
        self.third_key.clear();
    }
    pub fn event_slot(&self, slot: usize) -> &str {
        match slot {
            0 => &self.key,
            1 => &self.second_key,
            _ => &self.third_key,
        }
    }
    pub fn set_event_slot(&mut self, slot: usize, token: String) {
        match slot {
            0 => {
                self.key = if token.is_empty() {
                    "key.keyboard.unknown".into()
                } else {
                    token
                };
            }
            1 => {
                if (self.key.is_empty() || self.key == "key.keyboard.unknown")
                    && !token.is_empty()
                    && token != "key.keyboard.unknown"
                {
                    self.key = token;
                } else {
                    self.second_key = token;
                }
            }
            _ => {
                if (self.key.is_empty() || self.key == "key.keyboard.unknown")
                    && !token.is_empty()
                    && token != "key.keyboard.unknown"
                {
                    self.key = token;
                } else {
                    self.third_key = token;
                }
            }
        }
    }
    pub fn active_tokens(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in [&self.key, &self.second_key, &self.third_key] {
            if !t.is_empty()
                && t != "key.keyboard.unknown"
                && Self::valid_token(t)
                && !out.contains(t)
            {
                out.push(t.clone());
            }
        }
        out
    }
    pub fn label(&self) -> String {
        if !self.custom_label.trim().is_empty() {
            return self.custom_label.trim().to_owned();
        }
        let tokens = self.active_tokens();
        if tokens.is_empty() {
            return "Button".into();
        }
        let parts: Vec<String> = tokens.iter().map(|t| friendly_token_name(t)).collect();
        parts.join("+")
    }
}

pub fn friendly_token_name(token: &str) -> String {
    match token {
        "" | "key.keyboard.unknown" => "Unassigned".into(),
        "key.mouse.left" => "LMB (Attack)".into(),
        "key.mouse.right" => "RMB (Use)".into(),
        "key.mouse.middle" => "MMB (Pick)".into(),
        "key.mouse.4" => "Mouse 4".into(),
        "key.mouse.5" => "Mouse 5".into(),
        "mouse.scroll.up" => "Wheel Up".into(),
        "mouse.scroll.down" => "Wheel Down".into(),
        "mouse.virtual.toggle" => "Virtual Mouse".into(),
        "mouse.look" => "Mouse Look".into(),
        "mouse.keyboard" => "Keyboard".into(),
        _ => {
            if let Some(name) = token.strip_prefix("action:") {
                let tr = crate::text::Text::translate(name, &[]).plain();
                if tr == name || tr.starts_with("key.") {
                    match name {
                        "key.attack" => "Attack / Mine".into(),
                        "key.use" => "Use / Place".into(),
                        "key.forward" => "Walk Forward".into(),
                        "key.left" => "Strafe Left".into(),
                        "key.back" => "Walk Back".into(),
                        "key.right" => "Strafe Right".into(),
                        "key.jump" => "Jump".into(),
                        "key.sneak" => "Sneak".into(),
                        "key.sprint" => "Sprint".into(),
                        "key.drop" => "Drop Item".into(),
                        "key.inventory" => "Inventory".into(),
                        "key.chat" => "Open Chat".into(),
                        "key.playerlist" => "Player List".into(),
                        "key.pickItem" => "Pick Block".into(),
                        "key.command" => "Command /".into(),
                        "key.toggleGui" => "Hide HUD (F1)".into(),
                        "key.screenshot" => "Screenshot (F2)".into(),
                        "key.togglePerspective" => "Perspective (F5)".into(),
                        "key.swapOffhand" => "Swap Hands (F)".into(),
                        "key.advancements" => "Advancements (L)".into(),
                        "key.debug.overlay" => "Debug Info (F3)".into(),
                        other => other.trim_start_matches("key.").into(),
                    }
                } else {
                    tr
                }
            } else {
                let d = crate::keybinds::display_name(token).plain();
                if d.starts_with("key.keyboard.") {
                    token.trim_start_matches("key.keyboard.").to_uppercase()
                } else {
                    d
                }
            }
        }
    }
}

pub fn choices(raw_keys: bool) -> Vec<(String, String)> {
    if raw_keys {
        crate::keybinds::keyboard_keys()
            .iter()
            .map(|name| ((*name).into(), friendly_token_name(name)))
            .collect()
    } else {
        crate::keybinds::MAPPINGS
            .iter()
            .filter(|m| m.1 != "key.keyboard.unknown")
            .map(|(name, _, _)| {
                let tok = format!("action:{name}");
                let lbl = friendly_token_name(&tok);
                (tok, lbl)
            })
            .collect()
    }
}
impl TouchControls {
    pub(super) fn inventory_token(control: Control) -> Option<&'static str> {
        match control {
            Control::Sneak => Some("key.keyboard.left.shift"),
            Control::Attack => Some("action:key.attack"),
            Control::Use => Some("action:key.use"),
            _ => None,
        }
    }
    pub fn inventory_update(
        &mut self,
        id: u64,
        point: [f32; 2],
        started: bool,
        ended: bool,
    ) -> bool {
        if self.custom_fingers.contains_key(&id)
            || self.once.contains_key(&id)
            || (started && self.custom_at(point).is_some())
        {
            return self.custom_update(id, point, started, ended);
        }
        if started
            && self.custom_at(point).is_none()
            && let Some(token) = self.control_at(point).and_then(Self::inventory_token)
        {
            let pressed = !self.custom_fingers.values().any(|v| v == token);
            self.custom_fingers.insert(id, token.into());
            self.fingers.insert(id, (Role::Ignore, point));
            if pressed {
                self.custom_events.push((token.into(), true));
            }
            return true;
        }
        false
    }
    /// Handles touch input for `visible_in_menu` GoyControl buttons & auxiliary controls while any
    /// menu (Main Title Menu, Inventory, Container, Pause, Options) is open.
    pub fn menu_update(&mut self, id: u64, point: [f32; 2], started: bool, ended: bool) -> bool {
        if self.custom_fingers.contains_key(&id)
            || self.once.contains_key(&id)
            || (started && self.custom_at(point).is_some())
        {
            self.custom_update(id, point, started, ended)
        } else {
            self.inventory_update(id, point, started, ended)
        }
    }
    pub fn fit_placement(&self, p: Placement) -> Placement {
        self.keep_clear(self.fit_on_screen(p))
    }
    /// `p` at the size the player's button scale gives it, and on the screen. (Horizon PE:
    /// apart from `keep_clear`, for the one button that is not moved for the camera cutout.)
    pub(super) fn fit_on_screen(&self, mut p: Placement) -> Placement {
        p.size = (p.size * self.settings.button_scale)
            .min(self.aspect())
            .min(1.0);
        let half = [p.size / self.aspect() / 2.0, p.size / 2.0];
        for (i, half) in half.into_iter().enumerate() {
            p.center[i] = p.center[i].clamp(half, 1.0 - half);
        }
        p
    }
    /// `p` moved out of the camera cutout's strip (#166) while the player keeps the controls
    /// clear of it. Only what reaches into the strip moves, and nothing on a screen without one;
    /// the saved layout stays as it is.
    pub(super) fn keep_clear(&self, mut p: Placement) -> Placement {
        if self.settings.avoid_cutout && self.safe != [0.0; 4] {
            let [dx, dy] = layout::safe_shift(p.rect(self.aspect()), self.safe);
            p.center[0] += dx;
            p.center[1] += dy;
        }
        p
    }
    pub fn custom_placement(&self, index: usize) -> Placement {
        let Some(btn) = self.settings.custom_buttons.get(index) else {
            return Placement::new(0.5, 0.5, 0.105);
        };
        let mut p = btn.layouts[self.settings.mode.index()];
        if self.settings.left_handed {
            p.center[0] = 1.0 - p.center[0];
        }
        self.fit_placement(p)
    }
    pub fn custom_visible_for_state(&self, index: usize, in_menu: bool) -> bool {
        if index >= self.settings.custom_buttons.len() {
            return false;
        }
        let p = self.custom_placement(index);
        // A button at 0% opacity is an invisible touch zone: it still takes touches and the
        // editor still picks it. Only the drawing skips it (`draw_custom`, `draw_goy_hud`).
        if self.editor.is_some() {
            return true;
        }
        if self.settings.custom_buttons[index].key == "mouse.virtual.toggle"
            && (!self.settings.virtual_mouse_enabled
                || in_menu && self.settings.control_style == super::ControlStyle::Mcpe)
        {
            return false;
        }
        if in_menu {
            p.visible_in_menu
        } else {
            p.visible_in_game
        }
    }
    pub fn custom_at(&self, point: [f32; 2]) -> Option<usize> {
        (0..self.settings.custom_buttons.len()).rev().find(|&i| {
            self.custom_visible_for_state(i, self.in_menu)
                && layout::contains(self.custom_placement(i).rect(self.aspect()), point)
        })
    }
    pub(super) fn custom_update(
        &mut self,
        id: u64,
        point: [f32; 2],
        started: bool,
        ended: bool,
    ) -> bool {
        self.once_track(id, point, started, ended);
        if let Some(key) = self.custom_fingers.get(&id).cloned() {
            if ended {
                self.custom_fingers.remove(&id);
                self.swiped.remove(&id);
                self.once.remove(&id);
                let was_passthrough = self
                    .fingers
                    .remove(&id)
                    .is_some_and(|(r, _)| matches!(r, Role::Look { .. }));
                self.release_custom_key(key);
                let _ = was_passthrough;
                return true;
            }
            // Horizon PE: a press made by sliding onto a button lasts while the finger is over
            // it: off it, the key is let go, though the finger is still down. A press made by
            // touching the button is held until the finger lifts.
            let off = !started
                && self
                    .swiped
                    .get(&id)
                    .is_some_and(|&index| !self.over_custom(index, point));
            if off {
                self.custom_fingers.remove(&id);
                self.swiped.remove(&id);
                self.release_custom_key(key);
            } else {
                // Horizon PE: a finger that holds a button and moves onto another with Swipe on
                // lets go of the first and presses the second, so a row of them plays as the
                // finger slides along it. A pass-through hold keeps looking and keeps its button.
                if !started
                    && let Some(index) = self.custom_at(point)
                    && let Some(target) = self.swipe_target(index)
                    && target.0 != key
                    && (self.in_menu || !self.custom_key_passes_through(&key))
                {
                    self.custom_fingers.remove(&id);
                    self.swiped.remove(&id);
                    self.release_custom_key(key);
                    self.swipe_press(id, index, target);
                }
                // If this custom button has Pass-through enabled in gameplay, let
                // TouchControls::update also compute camera look delta for this finger!
                if !self.in_menu
                    && self
                        .fingers
                        .get(&id)
                        .is_some_and(|(r, _)| matches!(r, Role::Look { .. }))
                {
                    return false;
                }
                // A finger that slid onto the button keeps being the stick, the Attack button or
                // the shield it was, as it moves over it.
                if self.swiped.contains_key(&id)
                    && self.fingers.get(&id).is_some_and(|(r, _)| {
                        matches!(r, Role::Move(_) | Role::Button(_) | Role::Shield)
                    })
                {
                    return false;
                }
                return true;
            }
        }
        // Horizon PE: a finger that activated a Single button (or reached a Toggle one by a
        // swipe) stays with it: it takes no other press on it, and moves on to a Swipe button.
        if let Some(single::Once {
            on: single::Spent::Custom(index),
            left,
        }) = self.once.get(&id).copied()
        {
            if ended {
                self.once.remove(&id);
                self.passthrough_fingers.remove(&id);
                self.fingers.remove(&id);
                return true;
            }
            if !started
                && let Some(next) = self.custom_at(point)
                && next != index
                && let Some(target) = self.swipe_target(next)
            {
                self.swipe_press(id, next, target);
                return false;
            }
            // Off its button the finger is free to do whatever else it was doing; on it, a finger
            // that is the stick, the Attack button, the shield or the view goes on being it.
            if left
                || (!self.in_menu
                    && self.fingers.get(&id).is_some_and(|(r, _)| {
                        matches!(
                            r,
                            Role::Look { .. } | Role::Move(_) | Role::Button(_) | Role::Shield
                        )
                    }))
            {
                return false;
            }
            return true;
        }
        // Swipeable custom buttons activate when a moving finger slides over them.
        if !started
            && !ended
            && let Some(index) = self.custom_at(point)
            && let Some(target) = self.swipe_target(index)
        {
            self.swipe_press(id, index, target);
        }
        if started
            && let Some(index) = self.custom_at(point)
            && let Some(btn) = self.settings.custom_buttons.get(index)
        {
            let active = btn.active_tokens();
            let Some(key) = active.first().cloned() else {
                return false;
            };
            let extras: Vec<String> = active.into_iter().skip(1).collect();
            let placement = self.custom_placement(index);
            self.clicked = true;
            if placement.toggleable && key != "mouse.virtual.toggle" {
                self.flip_latch(key, extras);
                if !placement.passthrough || self.in_menu {
                    self.fingers.insert(id, (Role::Ignore, point));
                    return true;
                }
                return false;
            }
            // Horizon PE: Single activates the button once and holds nothing: the finger is spent
            // on it until it has left the button and come back (single.rs).
            if placement.is_single() && key != "mouse.virtual.toggle" {
                self.pulse(&std::iter::once(key).chain(extras).collect::<Vec<_>>());
                self.once.insert(
                    id,
                    single::Once {
                        on: single::Spent::Custom(index),
                        left: false,
                    },
                );
                if placement.passthrough && !self.in_menu {
                    self.fingers.insert(
                        id,
                        (
                            Role::Look {
                                start: point,
                                since: Instant::now(),
                                dragged: true,
                                held_use: false,
                                committed: false,
                            },
                            point,
                        ),
                    );
                } else {
                    self.fingers.insert(id, (Role::Ignore, point));
                }
                return true;
            }
            let pressed = !self.custom_fingers.values().any(|k| *k == key)
                && !self.latched_custom.contains(&key);
            self.custom_fingers.insert(id, key.clone());
            if pressed {
                self.custom_events.push((key, true));
                for extra in extras {
                    self.custom_events.push((extra, true));
                }
            }
            if placement.passthrough && !self.in_menu {
                self.fingers.insert(
                    id,
                    (
                        Role::Look {
                            start: point,
                            since: Instant::now(),
                            dragged: true,
                            held_use: false,
                            committed: false,
                        },
                        point,
                    ),
                );
            } else {
                self.fingers.insert(id, (Role::Ignore, point));
            }
            return true;
        }
        false
    }
    /// Lets go of the custom button holding `key`: its key and the extra keys of the buttons that
    /// carry it, once no finger holds `key` and it is not latched on.
    fn release_custom_key(&mut self, key: String) {
        if self.custom_fingers.values().any(|k| *k == key) || self.latched_custom.contains(&key) {
            return;
        }
        let mut extra_tokens = Vec::new();
        for btn in &self.settings.custom_buttons {
            if btn.key == key {
                for extra in [&btn.second_key, &btn.third_key] {
                    if !extra.is_empty()
                        && CustomButton::valid_token(extra)
                        && extra != "key.keyboard.unknown"
                        && !self.latched_custom.contains(extra)
                        && !extra_tokens.contains(extra)
                    {
                        extra_tokens.push(extra.clone());
                    }
                }
            }
        }
        self.custom_events.push((key, false));
        for extra in extra_tokens {
            self.custom_events.push((extra, false));
        }
    }
    /// What a moving finger presses by sliding onto custom button `index`: its key and extra
    /// keys, when the button has Swipe on, a key, and no other finger or latch holds that key.
    fn swipe_target(&self, index: usize) -> Option<(String, Vec<String>)> {
        if !self.custom_placement(index).swipeable {
            return None;
        }
        let btn = self.settings.custom_buttons.get(index)?;
        // A key another finger holds, or a latch holds, is not pressed again by a Hold button;
        // a Toggle button flips it and a Single one presses it once, whatever holds it.
        let taken = self.custom_fingers.values().any(|k| *k == btn.key)
            || self.latched_custom.contains(&btn.key);
        if btn.key == "key.keyboard.unknown"
            || (taken && self.custom_placement(index).press_mode() == layout::PressMode::Hold)
        {
            return None;
        }
        let extras = [&btn.second_key, &btn.third_key]
            .into_iter()
            .filter(|extra| {
                !extra.is_empty()
                    && CustomButton::valid_token(extra)
                    && *extra != "key.keyboard.unknown"
            })
            .cloned()
            .collect();
        Some((btn.key.clone(), extras))
    }
    /// Whether a button carrying `key` has Pass-through on: a finger on it looks as well.
    fn custom_key_passes_through(&self, key: &str) -> bool {
        self.settings
            .custom_buttons
            .iter()
            .enumerate()
            .any(|(i, btn)| btn.key == key && self.custom_placement(i).passthrough)
    }
    pub fn held_custom_tokens(&self) -> impl Iterator<Item = &str> {
        let extra_tokens = self
            .settings
            .custom_buttons
            .iter()
            .filter(|btn| {
                !btn.key.is_empty()
                    && btn.key != "key.keyboard.unknown"
                    && (self.custom_fingers.values().any(|k| *k == btn.key)
                        || self.latched_custom.contains(&btn.key))
            })
            .flat_map(|btn| [btn.second_key.as_str(), btn.third_key.as_str()])
            .filter(|t| {
                !t.is_empty() && *t != "key.keyboard.unknown" && CustomButton::valid_token(t)
            });
        self.custom_fingers
            .values()
            .chain(self.latched_custom.iter())
            .map(String::as_str)
            .chain(extra_tokens)
    }
    pub fn has_pending_key_events(&self) -> bool {
        !self.custom_events.is_empty()
    }
    pub fn key_events(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.custom_events)
    }
    pub(super) fn clear_custom(&mut self) {
        self.swiped.clear();
        let mut keys: std::collections::BTreeSet<_> = std::mem::take(&mut self.custom_fingers)
            .into_values()
            .collect();
        keys.extend(std::mem::take(&mut self.latched_custom));
        let mut all_tokens = keys.clone();
        for btn in &self.settings.custom_buttons {
            if keys.contains(&btn.key)
                || (!btn.second_key.is_empty() && keys.contains(&btn.second_key))
                || (!btn.third_key.is_empty() && keys.contains(&btn.third_key))
            {
                for extra in [&btn.key, &btn.second_key, &btn.third_key] {
                    if !extra.is_empty()
                        && CustomButton::valid_token(extra)
                        && extra != "key.keyboard.unknown"
                    {
                        all_tokens.insert(extra.clone());
                    }
                }
            }
        }
        self.custom_events
            .extend(all_tokens.into_iter().map(|k| (k, false)));
    }
    pub(super) fn draw_custom(&self, b: &mut HudBatch, a: &HudAtlas) {
        let hud_scale = if self.editor.is_some() {
            1.0
        } else {
            self.hud_opacity_scale.clamp(0.0, 1.0)
        };
        if hud_scale <= 0.001 && self.editor.is_none() {
            return;
        }
        for (i, button) in self.settings.custom_buttons.iter().enumerate() {
            if self.editor.is_none() && !self.custom_visible_for_state(i, self.in_menu) {
                continue;
            }
            let p = self.custom_placement(i);
            let is_goy =
                self.settings.control_style == layout::ControlStyle::GoyControl || p.use_goy_style;
            if is_goy && self.goy_rendered_by_ui && self.editor.is_none() {
                continue;
            }
            let [nx, ny, nw, nh] = p.rect(self.aspect());
            let rect = [nx * b.width, ny * b.height, nw * b.width, nh * b.height];
            let held = self.custom_fingers.values().any(|key| *key == button.key)
                || self.once_pressed_custom(i);
            let toggled = self.latched_custom.contains(&button.key);
            let pressed = held || toggled;
            let base_opacity = if self.editor.is_some() {
                p.opacity.max(0.25)
            } else {
                p.opacity
            };
            let opacity = (base_opacity * hud_scale).clamp(0.0, 1.0);
            if opacity <= 0.001 {
                continue;
            }
            if is_goy {
                draw_goy_static_button(b, a, rect, &p, &button.label(), held, toggled, opacity);
            } else {
                text_button(
                    b,
                    a,
                    rect,
                    &button.label(),
                    pressed,
                    rgba(255, 255, 255, (opacity * 255.0).round() as u8),
                    true,
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inventory_modifier_and_mouse_hold_independently_and_cancel_cleanly() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        t.inventory_mode = true;
        t.settings.mode = Mode::Crosshair;
        for (id, control, token) in [
            (1, Control::Sneak, "key.keyboard.left.shift"),
            (2, Control::Attack, "action:key.attack"),
            (3, Control::Use, "action:key.use"),
        ] {
            assert!(t.visible(control));
            assert!(t.inventory_update(id, t.placement(control).center, true, false));
            assert_eq!(t.key_events(), [(token.into(), true)]);
        }
        t.clear_world_gesture();
        assert_eq!(t.held_custom_tokens().count(), 3);
        assert_eq!(t.poll_state(), PadState::default());
        assert!(t.inventory_update(2, [0.0, 0.0], false, true));
        assert_eq!(t.key_events(), [("action:key.attack".into(), false)]);
        t.clear();
        let released = t.key_events();
        assert!(released.contains(&("key.keyboard.left.shift".into(), false)));
        assert!(released.contains(&("action:key.use".into(), false)));
    }
    #[test]
    fn inventory_overlay_preserves_configured_visibility_and_placements() {
        let mut touch = TouchControls::default();
        for mode in Mode::ALL {
            touch.settings.mode = mode;
            touch.settings.button_visibility[Control::Attack as usize] = 2;
            let before: Vec<_> = Control::ALL
                .into_iter()
                .map(|c| (c, touch.visible(c), touch.placement(c).center))
                .collect();
            touch.inventory_mode = true;
            for (control, visible, center) in before {
                assert_eq!(touch.visible(control), visible);
                assert_eq!(touch.placement(control).center, center);
            }
            touch.inventory_mode = false;
        }
    }
    #[test]
    fn unassigned_button_emits_no_input() {
        let mut touch = TouchControls::default();
        touch.viewport(1920, 1080);
        touch
            .settings
            .custom_buttons
            .push(CustomButton::new("key.keyboard.unknown".into(), 0));
        let point = touch.custom_placement(0).center;
        touch.update(1, point, true, false);
        assert!(touch.key_events().is_empty());
    }
    #[test]
    fn custom_keys_hold_through_motion_and_shared_keys_release_only_after_last_finger() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        t.settings
            .custom_buttons
            .push(CustomButton::new("key.keyboard.z".into(), 0));
        let p = t.custom_placement(0).center;
        t.update(1, p, true, false);
        t.update(2, p, true, false);
        assert_eq!(t.key_events(), [("key.keyboard.z".into(), true)]);
        t.update(1, [0.99, 0.1], false, false);
        assert!(t.key_events().is_empty());
        t.update(1, p, false, true);
        assert!(t.key_events().is_empty());
        t.update(2, p, false, true);
        assert_eq!(t.key_events(), [("key.keyboard.z".into(), false)]);
    }
    #[test]
    fn cancellation_releases_all_custom_keys_and_scaling_preserves_saved_sizes() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        let mut btn = CustomButton::new("key.keyboard.z".into(), 0);
        btn.set_event_slot(1, "key.keyboard.x".into());
        btn.set_event_slot(2, "key.mouse.left".into());
        t.settings.custom_buttons.push(btn);
        let stored = t.settings.custom_buttons[0].layouts[0].size;
        t.settings.button_scale = 2.0;
        assert_eq!(t.custom_placement(0).size, stored * 2.0);
        t.update(1, t.custom_placement(0).center, true, false);
        let down = t.key_events();
        assert_eq!(down.len(), 3);
        t.clear();
        let up = t.key_events();
        assert!(up.contains(&("key.keyboard.z".into(), false)));
        assert!(up.contains(&("key.keyboard.x".into(), false)));
        assert!(up.contains(&("key.mouse.left".into(), false)));
        assert_eq!(t.settings.custom_buttons[0].layouts[0].size, stored);
    }
    fn press(key: &str) -> (String, bool) {
        (key.into(), true)
    }
    fn release(key: &str) -> (String, bool) {
        (key.into(), false)
    }
    /// Two buttons side by side, `z` (with `c` as its extra key) and `x`, both with Swipe on.
    fn swipe_row() -> TouchControls {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        for (i, key) in ["key.keyboard.z", "key.keyboard.x"].into_iter().enumerate() {
            let mut btn = CustomButton::new(key.into(), i);
            if i == 0 {
                btn.set_event_slot(1, "key.keyboard.c".into());
            }
            for layout in &mut btn.layouts {
                layout.swipeable = true;
            }
            t.settings.custom_buttons.push(btn);
        }
        t
    }
    #[test]
    fn a_layout_keeps_no_more_buttons_than_the_limit() {
        let mut settings = Settings::default();
        for i in 0..layout::MAX_CUSTOM_BUTTONS + 8 {
            settings
                .custom_buttons
                .push(CustomButton::new("key.keyboard.z".into(), i));
        }
        settings.sanitize();
        assert_eq!(settings.custom_buttons.len(), layout::MAX_CUSTOM_BUTTONS);
    }
    #[test]
    fn a_button_at_zero_opacity_still_takes_touches_and_is_picked() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        t.settings
            .custom_buttons
            .push(CustomButton::new("key.keyboard.z".into(), 0));
        for layout in &mut t.settings.custom_buttons[0].layouts {
            layout.opacity = 0.0;
        }
        assert!(t.custom_visible_for_state(0, false));
        let p = t.custom_placement(0).center;
        assert_eq!(t.custom_at(p), Some(0));
        t.update(1, p, true, false);
        assert_eq!(t.key_events(), [press("key.keyboard.z")]);
        // The editor picks it as well.
        t.update(1, p, false, true);
        t.key_events();
        t.open_editor();
        assert!(t.custom_visible_for_state(0, false));
    }
    #[test]
    fn an_invisible_button_is_no_obstacle_for_the_hotbar() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        let mut none = Vec::new();
        t.hotbar_obstacles(&mut none);
        t.settings
            .custom_buttons
            .push(CustomButton::new("key.keyboard.z".into(), 0));
        let mut shown = Vec::new();
        t.hotbar_obstacles(&mut shown);
        assert_eq!(shown.len(), none.len() + 1);
        for layout in &mut t.settings.custom_buttons[0].layouts {
            layout.opacity = 0.0;
        }
        let mut hidden = Vec::new();
        t.hotbar_obstacles(&mut hidden);
        assert_eq!(hidden.len(), none.len());
    }
    #[test]
    fn a_finger_holding_a_button_slides_onto_the_next_swipe_button() {
        let mut t = swipe_row();
        let (a, b) = (t.custom_placement(0).center, t.custom_placement(1).center);
        t.update(1, a, true, false);
        assert_eq!(
            t.key_events(),
            [press("key.keyboard.z"), press("key.keyboard.c")]
        );
        // Moving about the first changes nothing.
        t.update(1, [a[0] + 0.001, a[1]], false, false);
        assert!(t.key_events().is_empty());
        // Onto the second: the first, extra key included, is let go and the second pressed.
        t.update(1, b, false, false);
        assert_eq!(
            t.key_events(),
            [
                release("key.keyboard.z"),
                release("key.keyboard.c"),
                press("key.keyboard.x")
            ]
        );
        assert!(
            t.held_custom_tokens()
                .all(|token| token == "key.keyboard.x")
        );
        // And back.
        t.update(1, a, false, false);
        assert_eq!(
            t.key_events(),
            [
                release("key.keyboard.x"),
                press("key.keyboard.z"),
                press("key.keyboard.c")
            ]
        );
        t.update(1, a, false, true);
        assert_eq!(
            t.key_events(),
            [release("key.keyboard.z"), release("key.keyboard.c")]
        );
    }
    #[test]
    fn a_finger_does_not_slide_onto_a_button_without_swipe() {
        let mut t = swipe_row();
        for layout in &mut t.settings.custom_buttons[1].layouts {
            layout.swipeable = false;
        }
        let (a, b) = (t.custom_placement(0).center, t.custom_placement(1).center);
        t.update(1, a, true, false);
        t.key_events();
        t.update(1, b, false, false);
        assert!(t.key_events().is_empty());
        t.update(1, b, false, true);
        assert_eq!(
            t.key_events(),
            [release("key.keyboard.z"), release("key.keyboard.c")]
        );
    }
    #[test]
    fn a_pass_through_hold_keeps_its_button_when_it_moves_onto_another() {
        let mut t = swipe_row();
        for layout in &mut t.settings.custom_buttons[0].layouts {
            layout.passthrough = true;
        }
        let (a, b) = (t.custom_placement(0).center, t.custom_placement(1).center);
        t.update(1, a, true, false);
        t.key_events();
        t.update(1, b, false, false);
        assert!(t.key_events().is_empty());
        assert!(
            t.held_custom_tokens()
                .any(|token| token == "key.keyboard.z")
        );
    }
    #[test]
    fn sliding_off_a_button_another_finger_holds_keeps_it_down() {
        let mut t = swipe_row();
        let (a, b) = (t.custom_placement(0).center, t.custom_placement(1).center);
        t.update(1, a, true, false);
        t.update(2, a, true, false);
        t.key_events();
        t.update(1, b, false, false);
        assert_eq!(t.key_events(), [press("key.keyboard.x")]);
        t.update(2, a, false, true);
        assert_eq!(
            t.key_events(),
            [release("key.keyboard.z"), release("key.keyboard.c")]
        );
    }
}
