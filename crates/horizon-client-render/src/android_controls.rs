// Adapted from Horizon Android at fa548eb7abe91c194d3780e4580b9746323cd606 (MIT).
// Copyright (c) 2026 Ludovic Marie and the Horizon contributors.
// See THIRD_PARTY_NOTICES.md and LICENSE.
//! Multitouch input using the engine's existing controller actions.
use crate::gamepad::{Button, PadState};
use crate::hud::{HudAtlas, HudBatch, rgba};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};
const HOLD_DELAY: Duration = Duration::from_millis(350);
/// The zoom button let go sooner than this was tapped: the zoom stays on until the next tap.
/// Held longer, it zooms only for as long.
const ZOOM_TAP: Duration = Duration::from_millis(300);

static LAST_HUD_OPACITY_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000);

pub fn current_hud_opacity_scale() -> f32 {
    let v = f32::from_bits(LAST_HUD_OPACITY_BITS.load(Ordering::Relaxed));
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

pub fn set_current_hud_opacity_scale(scale: f32) {
    let clamped = if scale.is_finite() {
        scale.clamp(0.0, 1.0)
    } else {
        1.0
    };
    LAST_HUD_OPACITY_BITS.store(clamped.to_bits(), Ordering::Relaxed);
}

pub mod custom;
pub mod editor;
pub use custom::CustomButton;
pub use editor::{Editor, EditorDragKind, PickerStep};
pub mod layout;
/// Horizon PE: this port's own rules for the controls (pocket.rs).
pub mod pocket;
/// Horizon PE: reading a layout file, and why one can't be (read.rs).
pub mod read;
/// Horizon PE: a button's Single mode, and swipe presses that last while the finger is over the
/// button (single.rs).
mod single;
/// Horizon PE: "Hitbox size", the attack that just misses and still lands (wide_hits.rs).
pub mod wide_hits;
pub use layout::{
    Control, ControlStyle, JoystickMoveArea, JoystickStyle, Mode, Placement, PresetMeta, Settings,
};
/// Entity-placement items retain short-tap placement, like building blocks.
pub fn item_places_entity_on_tap(item: &str) -> bool {
    let Some(id) = item.strip_prefix("minecraft:") else {
        return false;
    };
    id.ends_with("_boat")
        || id.ends_with("_raft")
        || id.ends_with("_spawn_egg")
        || id == "minecart"
        || id.ends_with("_minecart")
        || matches!(
            id,
            "armor_stand" | "item_frame" | "glow_item_frame" | "painting" | "end_crystal"
        )
}

/// Surface-targeted actions should not wait for a long press.
pub fn item_uses_on_tap(item: &str) -> bool {
    item_places_entity_on_tap(item)
        || item
            .strip_prefix("minecraft:")
            .is_some_and(|id| id.ends_with("_bucket") && id != "milk_bucket")
        || matches!(
            item,
            "minecraft:bone_meal"
                | "minecraft:flint_and_steel"
                | "minecraft:fire_charge"
                | "minecraft:honeycomb"
                | "minecraft:glass_bottle"
                | "minecraft:bucket"
                | "minecraft:water_bucket"
                | "minecraft:lava_bucket"
                | "minecraft:powder_snow_bucket"
        )
}
pub fn projectile_crosshair(item: &str) -> bool {
    matches!(
        item,
        "minecraft:bow"
            | "minecraft:crossbow"
            | "minecraft:trident"
            | "minecraft:snowball"
            | "minecraft:egg"
            | "minecraft:ender_pearl"
            | "minecraft:experience_bottle"
            | "minecraft:splash_potion"
            | "minecraft:lingering_potion"
            | "minecraft:wind_charge"
            | "minecraft:fishing_rod"
    )
}
/// Equal physical drags turn equally on either axis, including portrait screens.
pub fn camera_delta(delta: [f32; 2], width: u32, height: u32, s: &Settings) -> [f32; 2] {
    let scale = width.max(height).max(1) as f32;
    [
        delta[0] * width as f32 / scale * 180.0 * s.sensitivity * s.sensitivity_horizontal,
        delta[1] * height as f32 / scale * 180.0 * s.sensitivity * s.sensitivity_vertical,
    ]
}

/// Touch camera turn scaled by the in-game mouse sensitivity slider, axis inversion,
/// and zoom turn scale, with a responsive mobile base multiplier.
#[allow(clippy::too_many_arguments)]
pub fn camera_delta_with_mouse(
    delta: [f32; 2],
    width: u32,
    height: u32,
    s: &Settings,
    mouse_sensitivity: f32,
    invert_x: bool,
    invert_y: bool,
    zoom_scale: f32,
) -> [f32; 2] {
    let base = camera_delta(delta, width, height, s);
    let m = if mouse_sensitivity.is_finite() {
        mouse_sensitivity.clamp(0.0, 1.0)
    } else {
        0.5
    };
    // Vanilla mouse sensitivity curve ((s * 0.6 + 0.2)^3 * 8.0), normalized to 1.0 at s = 0.5,
    // combined with a 1.75x mobile thumb-turn responsiveness boost.
    let ss = m * 0.6 + 0.2;
    let mouse_scale = (ss * ss * ss * 8.0).max(0.15) * 1.75;
    let zoom = if zoom_scale.is_finite() {
        zoom_scale.clamp(0.05, 1.0)
    } else {
        1.0
    };
    let ix = if invert_x { -1.0 } else { 1.0 };
    let iy = if invert_y || s.invert_y { -1.0 } else { 1.0 };
    [
        base[0] * mouse_scale * zoom * ix,
        base[1] * mouse_scale * zoom * iy,
    ]
}

/// In tap modes the crosshair is absent, so use Java's native hotbar gauge.
pub fn attack_indicator(setting: u8, crosshair: bool) -> u8 {
    if setting == 1 && !crosshair {
        2
    } else {
        setting
    }
}

/// A finger ray through the perspective projection, without rotating the view.
pub fn screen_direction(
    forward: [f64; 3],
    up: [f64; 3],
    point: [f32; 2],
    aspect: f64,
    fov: f64,
) -> [f64; 3] {
    let right = [
        forward[1] * up[2] - forward[2] * up[1],
        forward[2] * up[0] - forward[0] * up[2],
        forward[0] * up[1] - forward[1] * up[0],
    ];
    let t = (fov.to_radians() / 2.0).tan();
    let x = (f64::from(point[0]) * 2.0 - 1.0) * aspect * t;
    let y = (1.0 - f64::from(point[1]) * 2.0) * t;
    let ray = std::array::from_fn::<_, 3, _>(|i| forward[i] + right[i] * x + up[i] * y);
    let length = ray.iter().map(|v| v * v).sum::<f64>().sqrt();
    ray.map(|v| v / length)
}

pub fn hotbar_slot(width: f32, height: f32, point: [f32; 2]) -> Option<usize> {
    let x = point[0] - (width / 2.0 - 90.0);
    (point[1] >= height - 22.0 && point[1] < height && (0.0..180.0).contains(&x))
        .then(|| (x / 20.0) as usize)
}
#[derive(Clone, Copy)]
enum Role {
    Move([f32; 2]),
    Look {
        start: [f32; 2],
        since: Instant,
        dragged: bool,
        held_use: bool,
        committed: bool,
    },
    Ignore,
    Shield,
    Button(Button),
}

/// Horizon PE: where the player put the game's own "H" and "..." buttons (`Control::MenuButtons`):
/// what was drawn at the factory's place is scaled about a point (`about`, the centre of where
/// the buttons stand at the factory), moved by `shift` (GUI pixels) and faded by `alpha`; a touch
/// is asked of the buttons as it would have been where they were first drawn (`unmoved`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuXform {
    pub shift: [f32; 2],
    pub scale: [f32; 2],
    pub alpha: f32,
    /// Shown now: on a screen as the player set the buttons to show in menus, and in play as
    /// they set them for the game.
    pub shown: bool,
}

impl Default for MenuXform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl MenuXform {
    /// The buttons where the factory draws them, whole and shown.
    pub const IDENTITY: Self = Self {
        shift: [0.0; 2],
        scale: [1.0; 2],
        alpha: 1.0,
        shown: true,
    };

    /// What was drawn since `start`, carried to where the buttons are.
    pub fn apply(&self, b: &mut HudBatch, start: usize, about: [f32; 2]) {
        if self.scale != [1.0; 2] {
            b.scale_since(start, about[0], about[1], self.scale[0], self.scale[1]);
        }
        b.translate_since(start, self.shift[0], self.shift[1]);
        b.fade_since(start, self.alpha);
    }

    /// A point on the screen as it was before the buttons were moved: what a test of the
    /// buttons' own places asks of it.
    pub fn unmoved(&self, p: [f32; 2], about: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            let scale = if self.scale[axis] > 0.0 {
                self.scale[axis]
            } else {
                1.0
            };
            about[axis] + (p[axis] - self.shift[axis] - about[axis]) / scale
        })
    }

    /// The rectangle `r` (x, y, width, height) of one of the buttons, where it is now.
    pub fn moved_rect(&self, [x, y, w, h]: [f32; 4], about: [f32; 2]) -> [f32; 4] {
        let at = |v: f32, axis: usize| {
            about[axis] + (v - about[axis]) * self.scale[axis] + self.shift[axis]
        };
        [at(x, 0), at(y, 1), w * self.scale[0], h * self.scale[1]]
    }
}

/// The factory top row from left to right, each control with its place (a fraction of the
/// screen's width): the microphone, the five that were always there, and the two waypoint
/// buttons.
const TOP_ROW: [(Control, f32); 9] = [
    (Control::Voice, 0.38),
    (Control::Debug, 0.42),
    (Control::Chat, 0.46),
    (Control::Pause, 0.50),
    (Control::Settings, 0.54),
    (Control::Perspective, 0.58),
    (Control::Waypoints, 0.62),
    (Control::AddWaypoint, 0.66),
    // Horizon PE: the Bridge button, the row's last (`TouchControls::placement`).
    (Control::Bridge, 0.70),
];

pub struct TouchControls {
    pub settings: Settings,
    pub hud_opacity_scale: f32,
    pub force_crosshair: bool,
    pub projectile_crosshair: bool,
    pub shield_available: bool,
    /// Voice chat is on (a shared world's): its microphone button shows, red while muted.
    pub voice_available: bool,
    pub voice_muted: bool,
    /// A zoom mod is in this app and turned on: the zoom button shows. And a waypoint mod, for
    /// the two waypoint buttons (game/pocket/mod_keys.rs).
    pub zoom_available: bool,
    pub waypoints_available: bool,
    /// Horizon PE: what this app has of the controls not every app has: voice chat (the
    /// Shared Worlds editions), a zoom mod and a waypoint mod (game/pocket/mod_keys.rs). A
    /// control of what it lacks is neither shown nor listed in the editor (`in_app`).
    pub voice_in_app: bool,
    pub zoom_in_app: bool,
    pub waypoints_in_app: bool,
    /// Physical keypad profiles keep utility controls without a movement overlay.
    pub auxiliary_only: bool,
    /// Inventory utility buttons emit real modifier/mouse events, never movement.
    pub inventory_mode: bool,
    /// True when a menu (Main Title Menu, Inventory, Pause, Options) is open so `visible_in_menu` controls apply.
    pub in_menu: bool,
    /// True when an inventory or container screen (`Screen::Inventory | Screen::Creative`) is open.
    pub in_inventory: bool,
    /// True when `touch_ui::draw_goy_hud` renders GoyControl with `Ui::mobile` so `TouchControls::draw` skips duplicate boxy drawing.
    pub goy_rendered_by_ui: bool,
    pub inventory_shift: bool,
    pub editor: Option<editor::Editor>,
    fingers: BTreeMap<u64, (Role, [f32; 2])>,
    passthrough_fingers: BTreeSet<u64>,
    custom_fingers: BTreeMap<u64, String>,
    /// Horizon PE: the fingers whose custom button was pressed by sliding onto it (Hold mode), and
    /// which button: let go once the finger is off it. And the fingers that spent their touch on a
    /// Single button (single.rs).
    swiped: BTreeMap<u64, usize>,
    once: BTreeMap<u64, single::Once>,
    latched_custom: BTreeSet<String>,
    latched_controls: u32,
    custom_events: Vec<(String, bool)>,
    pending: PadState,
    pub aim: Option<[f32; 2]>,
    tap_aim: Option<[f32; 2]>,
    pending_tap: Option<bool>,
    aspect: f32,
    /// The camera cutout's strips as fractions of the surface: left, top, right, bottom.
    safe: [f32; 4],
    pub chat_requested: bool,
    pub settings_requested: bool,
    pub debug_requested: bool,
    pub perspective_requested: bool,
    /// The microphone button was tapped: on, or muted again.
    pub voice_requested: bool,
    /// A waypoint button was tapped: the list of waypoints, a new waypoint here.
    pub waypoints_requested: bool,
    pub add_waypoint_requested: bool,
    /// Horizon PE: the Bridge button was tapped: on, or off again (the game's `bridge_step`).
    pub bridge_requested: bool,
    /// Horizon PE: the game holds the view for bridging: the button shows it on, and a thumb
    /// steering from Use or Attack turns nothing (a swipe to look still does, and ends it).
    pub bridge_on: bool,
    /// The finger on the zoom button: zoomed in for as long as it stays down.
    zoom_finger: Option<(u64, Instant)>,
    /// Zoom left on by a tap of its button, until the next.
    zoom_latched: bool,
    pub clicked: bool,
    pub context_use: bool,
    pub vertical_movement: bool,
    pub swimming: bool,
    pub mounted: bool,
    pub sneaking: bool,
    /// Horizon PE: the player is sprinting, by the button's press or on their own (auto sprint):
    /// the Sprint button shows it, as the Sneak button shows a toggled crouch.
    pub sprinting: bool,
    pub toggle_crouch: bool,
    /// Horizon PE: the controller's own "toggle sneak" is on: a press of the sneak button flips
    /// sneaking by itself, as `toggle_crouch` does.
    pub pad_toggle_sneak: bool,
    /// Horizon PE: the hotbar's size, and where the Inventory button goes for it
    /// (`fit_big_hotbar`).
    pub hotbar_fit: pocket::HotbarFit,
    /// Horizon PE: where the game draws the "H" and "..." buttons at the factory (x, y, width,
    /// height as fractions of the screen), told by the game each frame; 0 until it has.
    pub menu_cluster: [f32; 4],
    /// Horizon PE: what the layout's entry for the menu buttons was set to, with the mode it was
    /// set for, while the editor shows them at the factory's place (`sync_menu_buttons`).
    menu_mirror: Option<(usize, layout::Placement)>,
    /// Snapshotted by a world gesture; drift cannot turn eating into mining.
    pub hold_uses_item: bool,
    pub holding_use: bool,
    pub holding: bool,
    pub break_progress: f32,
    last_marker: Option<([f32; 2], Instant)>,
    last_sneak_tap: Option<Instant>,
    sprint_latched: bool,
}

impl Default for TouchControls {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            hud_opacity_scale: 1.0,
            force_crosshair: false,
            projectile_crosshair: false,
            shield_available: false,
            voice_available: false,
            voice_muted: true,
            zoom_available: false,
            waypoints_available: false,
            voice_in_app: false,
            zoom_in_app: false,
            waypoints_in_app: false,
            auxiliary_only: false,
            inventory_mode: false,
            inventory_shift: false,
            in_menu: false,
            in_inventory: false,
            goy_rendered_by_ui: false,
            editor: None,
            fingers: BTreeMap::new(),
            passthrough_fingers: BTreeSet::new(),
            custom_fingers: BTreeMap::new(),
            swiped: BTreeMap::new(),
            once: BTreeMap::new(),
            latched_custom: BTreeSet::new(),
            latched_controls: 0,
            custom_events: Vec::new(),
            pending: PadState::default(),
            aim: None,
            tap_aim: None,
            pending_tap: None,
            aspect: 0.0,
            safe: [0.0; 4],
            chat_requested: false,
            settings_requested: false,
            debug_requested: false,
            perspective_requested: false,
            voice_requested: false,
            waypoints_requested: false,
            add_waypoint_requested: false,
            bridge_requested: false,
            bridge_on: false,
            zoom_finger: None,
            zoom_latched: false,
            clicked: false,
            context_use: false,
            vertical_movement: false,
            swimming: false,
            mounted: false,
            sneaking: false,
            sprinting: false,
            toggle_crouch: false,
            pad_toggle_sneak: false,
            hotbar_fit: pocket::HotbarFit::default(),
            menu_cluster: [0.0; 4],
            menu_mirror: None,
            hold_uses_item: false,
            holding_use: false,
            holding: false,
            break_progress: 0.0,
            last_marker: None,
            last_sneak_tap: None,
            sprint_latched: false,
        }
    }
}

impl TouchControls {
    /// Flight uses hold-to-descend, even with a saved toggleable layout.
    pub fn set_vertical_movement(&mut self, flying: bool) {
        if flying && !self.vertical_movement {
            self.latched_controls &= !(1 << (Control::Sneak as u32));
            self.last_sneak_tap = None;
        }
        self.vertical_movement = flying;
    }
    pub fn crosshair(&self) -> bool {
        self.force_crosshair || self.settings.crosshair()
    }

    pub fn update_visibility(&mut self, touch_active: bool, dt: f32) {
        let target = if touch_active || self.editor.is_some() {
            1.0
        } else {
            0.0
        };
        let step = if target > self.hud_opacity_scale {
            dt.clamp(0.001, 0.05) / 0.12
        } else {
            dt.clamp(0.001, 0.05) / 0.25
        };
        if (self.hud_opacity_scale - target).abs() <= step {
            self.hud_opacity_scale = target;
        } else if target > self.hud_opacity_scale {
            self.hud_opacity_scale = (self.hud_opacity_scale + step).clamp(0.0, 1.0);
        } else {
            self.hud_opacity_scale = (self.hud_opacity_scale - step).clamp(0.0, 1.0);
        }
        set_current_hud_opacity_scale(self.hud_opacity_scale);
        if self.hud_opacity_scale <= 0.001
            && (!self.fingers.is_empty()
                || !self.custom_fingers.is_empty()
                || !self.latched_custom.is_empty())
        {
            self.clear();
        }
    }

    pub fn move_anchor(&self) -> Option<[f32; 2]> {
        self.fingers.values().find_map(|(role, _)| match role {
            Role::Move(anchor) => Some(*anchor),
            _ => None,
        })
    }

    /// The surface size. The caller owns `settings`: the game and the launcher
    /// assign them from the player's saved layout, so this never touches disk.
    pub fn viewport(&mut self, width: u32, height: u32) {
        self.aspect = width.max(1) as f32 / height.max(1) as f32;
    }
    /// How far the camera cutout reaches into the `width` x `height` surface from each edge, in
    /// pixels (left, top, right, bottom): the controls keep out of it (#166). All 0 leaves
    /// every control where it was.
    pub fn safe_insets(&mut self, width: u32, height: u32, insets: [u32; 4]) {
        self.safe = layout::safe_area(width, height, insets);
    }
    pub fn aspect(&self) -> f32 {
        if self.aspect > 0.0 {
            self.aspect
        } else {
            16.0 / 9.0
        }
    }
    /// Where a dynamic joystick may appear. X is the fraction of the surface
    /// width measured inward from the movement edge; Y is the fraction of the
    /// height centred on the movement control. Touches outside it stay camera
    /// gestures.
    pub fn dynamic_area(&self) -> [f32; 4] {
        let move_control = self.placement(Control::Move);
        let left = move_control.center[0] < 0.5;
        let width = self.settings.dynamic_area_x.clamp(0.0, 1.0);
        let height = self.settings.dynamic_area_y.clamp(0.0, 1.0);
        let y = (move_control.center[1] - height / 2.0).clamp(0.0, 1.0 - height);
        [if left { 0.0 } else { 1.0 - width }, y, width, height]
    }
    fn auxiliary_control(c: Control) -> bool {
        matches!(
            c,
            Control::Debug
                | Control::Chat
                | Control::Pause
                | Control::Settings
                | Control::Perspective
                | Control::Voice
                | Control::Zoom
                | Control::Waypoints
                | Control::AddWaypoint
        )
    }
    pub fn auxiliary_at(&self, point: [f32; 2]) -> bool {
        self.custom_at(point).is_some()
            || Control::ALL.into_iter().any(|c| {
                Self::auxiliary_control(c)
                    && self.visible(c)
                    && layout::contains(self.placement(c).rect(self.aspect()), point)
            })
    }
    pub fn control_at(&self, point: [f32; 2]) -> Option<Control> {
        Control::ALL.into_iter().rev().find(|c| {
            let vis = if self.editor.is_some() || self.inventory_mode {
                self.visible(*c)
            } else {
                self.visible_for_state(*c, self.in_menu)
            };
            if !vis {
                return false;
            }
            if *c == Control::Move && self.dynamic_joystick() && self.editor.is_none() {
                let area = self.dynamic_area();
                return !self.inventory_mode
                    && area[2] > 0.0
                    && area[3] > 0.0
                    && !self
                        .fingers
                        .values()
                        .any(|(role, _)| matches!(role, Role::Move(_)))
                    && layout::contains(area, point);
            }
            layout::contains(self.placement(*c).rect(self.aspect()), point)
        })
    }
    fn dynamic_joystick(&self) -> bool {
        self.settings.dynamic_joystick
            && self.settings.mode != Mode::Dpad
            && self.settings.joystick_style.move_area != JoystickMoveArea::AbsoluteFixed
    }
    pub fn control_at_point(&self, point: [f32; 2]) -> bool {
        self.custom_at(point).is_some() || self.control_at(point).is_some()
    }
    /// Inventory overlays retain custom key holds, but never apply world gestures.
    pub fn clear_world_gesture(&mut self) {
        self.fingers
            .retain(|_, (role, _)| matches!(role, Role::Ignore));
        self.passthrough_fingers.clear();
        self.sprint_latched = false;
        self.pending = PadState::default();
        self.aim = None;
        self.tap_aim = None;
        self.pending_tap = None;
        self.last_marker = None;
        self.holding = false;
        self.holding_use = false;
    }
    pub fn owns_pointer(&self, id: u64) -> bool {
        self.fingers.contains_key(&id) || self.custom_fingers.contains_key(&id)
    }
    pub fn ignore(&mut self, id: u64) {
        self.fingers.insert(id, (Role::Ignore, [0.0; 2]));
    }
    pub fn consume_ignored(&mut self, id: u64, ended: bool) -> bool {
        if !self.custom_fingers.contains_key(&id)
            && self
                .fingers
                .get(&id)
                .is_some_and(|(role, _)| matches!(role, Role::Ignore))
        {
            if ended {
                self.fingers.remove(&id);
                self.zoom_release(id);
            }
            return true;
        }
        false
    }
    /// Horizon PE: a finger has ended: let go of whatever it held in the controls, whichever
    /// part of the game took its end event (a screen, the hub, a hotbar slide). An end the
    /// controls never heard left the Attack button, or the hold on the world that breaks blocks,
    /// down for good: on servers the character kept attacking and breaking until an inventory
    /// was opened and closed (which clears every finger). Nothing happens when the controls
    /// already let go of the finger, as they do for an end they hear.
    pub fn release_pointer(&mut self, id: u64) {
        if self.custom_fingers.contains_key(&id) {
            self.custom_update(id, [0.0; 2], false, true);
        }
        self.passthrough_fingers.remove(&id);
        self.zoom_release(id);
        self.fingers.remove(&id);
        self.once.remove(&id);
    }
    pub fn tap(&mut self, button: Button) {
        self.pending.set(button, true);
    }
    /// State-driven check for whether MCPE gameplay controls are currently visible on screen.
    /// Used by the virtual mouse visibility controller so that whenever MCPE controls are visible
    /// in gameplay, the virtual pointer is hidden, and whenever MCPE controls are hidden
    /// (menus/overlays open, HUD hidden via F1, non-touch input mode, or all MCPE controls hidden),
    /// the virtual pointer automatically appears if its authoritative toggle is enabled.
    pub fn mcpe_controls_visible(&self, in_menu: bool, hide_gui: bool, touch_active: bool) -> bool {
        if self.settings.control_style != ControlStyle::Mcpe {
            return false;
        }
        if self.editor.is_some() || hide_gui || !touch_active || in_menu {
            return false;
        }
        Control::ALL
            .into_iter()
            .any(|c| self.visible_for_state(c, false))
    }

    pub fn visible_for_state(&self, c: Control, in_menu: bool) -> bool {
        if !self.visible(c) {
            return false;
        }
        if self.editor.is_some() || self.inventory_mode {
            return true;
        }
        let p = self.placement(c);
        if in_menu {
            if self.in_inventory
                && self.settings.control_style == ControlStyle::Mcpe
                && matches!(c, Control::Sneak | Control::Inventory)
            {
                return true;
            }
            p.visible_in_menu
        } else {
            p.visible_in_game
        }
    }
    /// Horizon PE: whether this app has what control `c` is for (`voice_in_app`): every app
    /// has the others. One it lacks is never shown, in the editor neither.
    pub fn in_app(&self, c: Control) -> bool {
        match c {
            Control::Voice => self.voice_in_app,
            Control::Zoom => self.zoom_in_app,
            Control::Waypoints | Control::AddWaypoint => self.waypoints_in_app,
            _ => true,
        }
    }
    pub fn visible(&self, c: Control) -> bool {
        if !self.in_app(c) {
            return false;
        }
        // Horizon PE: the menu buttons are drawn and touched by the game itself, never as a
        // control of these: the editor shows them to be placed.
        if c == Control::MenuButtons {
            return self.editor.is_some()
                && self.settings.control_style == ControlStyle::Mcpe
                && self.settings.button_visibility[c as usize] != 2;
        }
        if c == Control::Shield && !self.shield_available && self.editor.is_none() {
            return false;
        }
        // The microphone is there while voice chat is on (and always in the editor, to place).
        if c == Control::Voice && !self.voice_available && self.editor.is_none() {
            return false;
        }
        // A mod's buttons are there while the mod is in the app and on (and in the editor).
        if c == Control::Zoom && !self.zoom_available && self.editor.is_none() {
            return false;
        }
        if matches!(c, Control::Waypoints | Control::AddWaypoint)
            && !self.waypoints_available
            && self.editor.is_none()
        {
            return false;
        }
        if c == Control::Shield
            && self.force_crosshair
            && self.settings.button_visibility[Control::Use as usize] == 0
            && self.settings.button_visibility[c as usize] == 0
        {
            // A forced aim layout already provides the ordinary use/raise-shield button.
            return false;
        }
        if self.auxiliary_only && !Self::auxiliary_control(c) {
            return false;
        }
        if self.force_crosshair
            && self.hud_opacity_scale > 0.01
            && matches!(c, Control::Attack | Control::Use)
            && self.settings.button_visibility[c as usize] == 0
        {
            return true;
        }

        self.settings.visible(c)
            || (self.settings.button_visibility[c as usize] != 2
                && c == Control::Use
                && self.settings.contextual_interact
                && (self.context_use
                    || self
                        .fingers
                        .values()
                        .any(|(r, _)| matches!(r, Role::Button(Button::LeftTrigger)))))
    }
    pub fn opacity(&self, c: Control) -> f32 {
        let p = self.placement(c);
        if self.editor.is_some() {
            p.opacity.max(0.25)
        } else {
            (p.opacity * self.hud_opacity_scale.clamp(0.0, 1.0)).clamp(0.0, 1.0)
        }
    }
    pub fn placement(&self, c: Control) -> layout::Placement {
        if c == Control::MenuButtons {
            return self.menu_buttons_placement();
        }
        let mut p = self.settings.placement(c);
        let factory_swap = c == Control::Offhand
            && self.settings.layouts[self.settings.mode.index()][c as usize].center == [0.80, 0.96]
            && p.size == 0.075;
        // Keep factory top buttons separate on tall surfaces. Custom positions
        // and every landscape layout remain exactly as the player saved them.
        if self.aspect() < 1.0 && p.center[1] == 0.055 && p.size == 0.075 {
            // The row from left to right, each with its factory place: the five there always
            // were, and the ones that show only at times (the microphone, a mod's buttons, the
            // Bridge button).
            let row: Vec<(Control, f32)> = TOP_ROW
                .into_iter()
                .filter(|(control, _)| {
                    !matches!(
                        control,
                        Control::Voice
                            | Control::Waypoints
                            | Control::AddWaypoint
                            | Control::Bridge
                    ) || self.visible(*control)
                })
                .collect();
            if let Some(index) = row.iter().position(|(control, _)| *control == c) {
                let (old, count) = (row[index].1, row.len());
                // Five across, as ever; six from edge to edge; more share that width.
                let step = 0.825 / (count.max(2) - 1) as f32;
                let new = match count {
                    5 => [0.18, 0.34, 0.50, 0.66, 0.82][index],
                    6 => [0.085, 0.25, 0.415, 0.58, 0.745, 0.91][index],
                    _ => 0.085 + step * index as f32,
                };
                let old = if self.settings.left_handed {
                    1.0 - old
                } else {
                    old
                };
                if (p.center[0] - old).abs() < 0.0001 {
                    p.center[0] = if self.settings.left_handed {
                        1.0 - new
                    } else {
                        new
                    };
                    p.size = p.size.min(self.aspect() * 0.12);
                    if count > 6 {
                        // Seven or eight: each a little smaller, so none touches the next.
                        p.size = p.size.min(self.aspect() * step * 0.92);
                    }
                }
            }
        }
        // Horizon PE: the Bridge button at its factory place is the top row's last: next after
        // the last of the row shown (the microphone and a mod's two show only at times), with no
        // gap before it and none of them under it. Upright, the row above places it with the
        // rest. With none of the row shown it stays at its own place.
        if c == Control::Bridge && self.aspect() >= 1.0 && self.bridge_is_factory() {
            let last = TOP_ROW
                .iter()
                .filter(|(control, _)| *control != Control::Bridge && self.visible(*control))
                .map(|(_, place)| *place)
                .reduce(f32::max);
            if let Some(last) = last {
                let x = last + 0.04;
                p.center[0] = if self.settings.left_handed {
                    1.0 - x
                } else {
                    x
                };
            }
        }
        // On a screen nearer square than a phone's (an iPad) the factory top row's buttons are
        // wider than their places: the row spreads from its middle until they stand apart.
        // Phones, and every position the player chose, are left as they are.
        if self.aspect() >= 1.0
            && p.center[1] == 0.055
            && p.size == 0.075
            && TOP_ROW.iter().any(|(control, _)| *control == c)
        {
            let wide = p.size / self.aspect();
            let x = p.center[0];
            let factory = if self.settings.left_handed {
                1.0 - x
            } else {
                x
            };
            let placed = TOP_ROW
                .iter()
                .any(|(_, place)| (factory - place).abs() < 0.0001);
            if wide > 0.045 && placed {
                p.center[0] = 0.5 + (x - 0.5) * (wide * 1.05 / 0.04);
            }
        }
        // Horizon PE: the zoom button at its factory place stands under the hub's
        // button, which the camera cutout does not move. Moved out of the cutout's strip, it
        // stood under the hub with the phone one way up and beside it the other way (the
        // owner's report of 2026-11-27). It is fitted to the screen and left there: the corner
        // it stands in is clear of the housing, which is at the middle of the edge. One the
        // player placed keeps out of the strip like any control.
        let mut p = if c == Control::Zoom && self.zoom_is_factory() {
            self.fit_on_screen(p)
        } else {
            self.fit_placement(p)
        };
        // Horizon PE: the factory's Inventory button stands at the end of a hotbar that grew
        // over its place (`fit_big_hotbar`). One the player moved stays where they put it.
        if c == Control::Inventory
            && let Some(x) = self.hotbar_fit.inventory_x
            && self.inventory_is_factory()
        {
            p.center[0] = x;
        }
        // Horizon PE: the D-pad's middle button stands in the middle of the D-pad as it is shown.
        // Each control is fitted to the screen and moved out of the camera cutout's strip on its
        // own, so a D-pad that reached into the strip (every iPhone's landscape sides) moved over
        // and the button in its middle did not: it stood off the middle, over an arrow. One the
        // player placed somewhere else stays where they put it.
        if c != Control::Move && self.settings.in_dpad_middle(c) {
            p.center = self.placement(Control::Move).center;
        }
        if factory_swap {
            // Keep the factory Swap beside Inventory in physical button units,
            // including portrait displays and the left-handed layout.
            let inventory = self.placement(Control::Inventory);
            let direction = if self.settings.left_handed { -1.0 } else { 1.0 };
            p.center[0] = inventory.center[0]
                + direction * ((inventory.size + p.size) * 0.5 + 0.015) / self.aspect();
            let half = p.size / self.aspect() * 0.5;
            p.center[0] = p.center[0].clamp(half, 1.0 - half);
            p = self.keep_clear(p);
        }
        p
    }
    /// Horizon PE: the Zoom button is where the factory put it, under the hub's button.
    fn zoom_is_factory(&self) -> bool {
        let saved = self.settings.layouts[self.settings.mode.index()][Control::Zoom as usize];
        saved.center == [0.0225, 0.135] && saved.size == 0.075
    }
    /// Horizon PE: the Bridge button is where the factory put it, the top row's last.
    fn bridge_is_factory(&self) -> bool {
        let saved = self.settings.layouts[self.settings.mode.index()][Control::Bridge as usize];
        saved.center == [0.70, 0.055] && saved.size == 0.075
    }
    /// Horizon PE: the player has placed the menu buttons in this layout. Not so while the layout's
    /// entry is what the editor was shown (`sync_menu_buttons`), or the factory's mark.
    fn menu_buttons_placed_now(&self) -> bool {
        let mode = self.settings.mode.index();
        let raw = self.settings.layouts[mode][Control::MenuButtons as usize];
        if raw == layout::menu_buttons_default() {
            return false;
        }
        if self.settings.menu_buttons_placed[mode] {
            return true;
        }
        matches!(self.menu_mirror, Some((m, mirror)) if m == mode && !same_place(&raw, &mirror))
    }
    /// Horizon PE: the menu buttons stand where the game draws them, as the factory has it.
    pub fn menu_buttons_factory(&self) -> bool {
        !self.menu_buttons_placed_now()
    }
    /// Whether the game has told where it draws them.
    fn menu_cluster_known(&self) -> bool {
        self.menu_cluster[2] > 0.0 && self.menu_cluster[3] > 0.0
    }
    /// The menu buttons where the game draws them: the whole of the two as one box.
    fn menu_buttons_factory_placement(&self) -> layout::Placement {
        if !self.menu_cluster_known() {
            return layout::menu_buttons_default();
        }
        let [x, y, w, h] = self.menu_cluster;
        let mut p = layout::Placement::new(x + w / 2.0, y + h / 2.0, h);
        p.width_ratio = w * self.aspect() / h;
        p.opacity = 1.0;
        p.visible_in_game = true;
        p.visible_in_menu = true;
        p
    }
    /// Where the menu buttons are, as a placement (fractions of the screen): the factory's, or the
    /// player's, kept on the screen.
    fn menu_buttons_placement(&self) -> layout::Placement {
        if !self.menu_buttons_placed_now() {
            return self.menu_buttons_factory_placement();
        }
        let mut p = self.settings.placement(Control::MenuButtons);
        let aspect = self.aspect();
        let half = [
            p.size * p.width_ratio / aspect / 2.0,
            p.size * p.height_ratio / 2.0,
        ];
        p.center = std::array::from_fn(|axis| {
            p.center[axis].clamp(half[axis].min(0.5), (1.0 - half[axis]).max(0.5))
        });
        p
    }
    /// Horizon PE: every frame, before the menu buttons are drawn or touched. While the editor is
    /// open and they stand where the factory draws them, the layout's entry is set to that place
    /// (what the editor then changes starts from where the buttons are); when the entry has
    /// changed from it, the player placed them (`menu_buttons_placed`); when the editor is shut
    /// and nothing changed, the entry is the factory's mark again, as it is saved.
    pub fn sync_menu_buttons(&mut self) {
        let mode = self.settings.mode.index();
        let slot = Control::MenuButtons as usize;
        let raw = self.settings.layouts[mode][slot];
        let mark = layout::menu_buttons_default();
        if self.settings.menu_buttons_placed[mode] {
            if raw == mark {
                // "Reset" in the editor: the factory's again.
                self.settings.menu_buttons_placed[mode] = false;
            }
            self.menu_mirror = None;
            return;
        }
        if let Some((m, mirror)) = self.menu_mirror
            && m == mode
            && !same_place(&raw, &mirror)
            && raw != mark
        {
            self.settings.menu_buttons_placed[mode] = true;
            self.menu_mirror = None;
            return;
        }
        if self.editor.is_some()
            && self.settings.control_style == ControlStyle::Mcpe
            && self.menu_cluster_known()
        {
            let mut seed = self.menu_buttons_factory_placement();
            if self.settings.left_handed {
                seed.center[0] = 1.0 - seed.center[0];
            }
            self.settings.layouts[mode][slot] = seed;
            self.menu_mirror = Some((mode, seed));
            // Not a change of the player's: the editor's check for unsaved changes, and its
            // Cancel, start from it too.
            if let Some(e) = self.editor.as_mut() {
                e.original.layouts[mode][slot] = seed;
            }
        } else if let Some((m, mirror)) = self.menu_mirror.take()
            && m == mode
            && same_place(&raw, &mirror)
        {
            self.settings.layouts[mode][slot] = mark;
        }
    }
    /// Horizon PE: where the game's "H" and "..." buttons are drawn and touched this frame, from
    /// where the player put them: `gui` is the screen's size in GUI pixels.
    pub fn menu_buttons_xform(&self, gui: [f32; 2], in_menu: bool) -> MenuXform {
        if self.settings.control_style != ControlStyle::Mcpe {
            return MenuXform::IDENTITY;
        }
        let factory = self.menu_buttons_factory();
        let raw = self.settings.layouts[self.settings.mode.index()][Control::MenuButtons as usize];
        let (in_game_on, in_menu_on) = if factory {
            (true, true)
        } else {
            (raw.visible_in_game, raw.visible_in_menu)
        };
        let shown = if in_menu {
            in_menu_on
        } else {
            in_game_on && self.settings.button_visibility[Control::MenuButtons as usize] != 2
        };
        let [lx, ly, lw, lh] = self.menu_cluster;
        if factory || !self.menu_cluster_known() {
            return MenuXform {
                shown,
                ..MenuXform::IDENTITY
            };
        }
        let p = self.menu_buttons_placement();
        let aspect = self.aspect();
        MenuXform {
            shift: [
                (p.center[0] - (lx + lw / 2.0)) * gui[0],
                (p.center[1] - (ly + lh / 2.0)) * gui[1],
            ],
            scale: [
                (p.size * p.width_ratio / aspect / lw).clamp(0.25, 4.0),
                (p.size * p.height_ratio / lh).clamp(0.25, 4.0),
            ],
            alpha: p.opacity.clamp(0.0, 1.0),
            shown,
        }
    }
    /// Horizon PE: the Inventory button is where the factory put it, at the hotbar's right end
    /// (the left one for a left hand).
    fn inventory_is_factory(&self) -> bool {
        let saved = self.settings.layouts[self.settings.mode.index()][Control::Inventory as usize];
        saved.center == [0.73, 0.95] && saved.size == 0.075
    }
    /// Horizon PE: sizes the hotbar for a thumb (`pocket::fit_hotbar`) on a `surface` of pixels
    /// whose HUD is in `area` (x, y, width, height in pixels) at `gui` pixels to a GUI pixel.
    /// `px_per_mm` 0 (the size of a pixel is not known, or the bigger hotbar is off) leaves it.
    pub fn fit_big_hotbar(&mut self, surface: [f32; 2], area: [f32; 4], gui: f32, px_per_mm: f32) {
        // The buttons are asked where they are without a hotbar in their way.
        self.hotbar_fit = pocket::HotbarFit::default();
        if px_per_mm <= 0.0 || !self.settings.big_hotbar || self.editor.is_some() {
            return;
        }
        let aspect = self.aspect();
        let factory = self.inventory_is_factory() && self.visible(Control::Inventory);
        let swap = factory && self.visible(Control::Offhand);
        // What the hotbar keeps clear of is what is there in every control scheme, not only the
        // one in use: the hotbar is then as big in the D-pad scheme as in the joystick ones (the
        // Sneak button stands in the D-pad's middle in one and beside the hotbar in the others,
        // and a hotbar that grew in one scheme alone made "Hotbar size" mean two things).
        let mut obstacles = Vec::new();
        let in_use = self.settings.mode;
        for mode in [Mode::Crosshair, Mode::Tap, Mode::Dpad] {
            self.settings.mode = mode;
            self.hotbar_obstacles(&mut obstacles);
        }
        self.settings.mode = in_use;
        let own = self.placement(Control::Inventory).rect(aspect);
        let mut block = own;
        if swap {
            let other = self.placement(Control::Offhand).rect(aspect);
            let left = own[0].min(other[0]);
            block[2] = (own[0] + own[2]).max(other[0] + other[2]) - left;
            block[0] = left;
        }
        self.hotbar_fit = pocket::fit_hotbar(&pocket::HotbarRoom {
            surface,
            area,
            gui,
            px_per_mm,
            slot_mm: self.settings.hotbar_mm,
            obstacles: &obstacles,
            inventory: factory.then_some(block),
            inventory_own: own[2] / block[2].max(f32::EPSILON),
            left_handed: self.settings.left_handed,
        });
    }
    /// Horizon PE: the rectangles (x, y, width, height as fractions of the surface) of the buttons
    /// shown in the control scheme in use that the hotbar keeps clear of.
    fn hotbar_obstacles(&self, obstacles: &mut Vec<[f32; 4]>) {
        let aspect = self.aspect();
        let factory = self.inventory_is_factory() && self.visible(Control::Inventory);
        let swap = factory && self.visible(Control::Offhand);
        for c in Control::ALL {
            let beside = c == Control::Inventory || (c == Control::Offhand && swap);
            // A joystick that appears under the thumb has no place of its own to keep clear.
            let roaming = c == Control::Move && self.dynamic_joystick();
            if self.visible(c) && !(factory && beside) && !roaming {
                obstacles.push(self.placement(c).rect(aspect));
            }
        }
        for index in 0..self.settings.custom_buttons.len() {
            // An invisible button (0% opacity) is no obstacle: the hotbar does not give way to it.
            let p = self.custom_placement(index);
            if self.custom_visible_for_state(index, false) && p.opacity > 0.0 {
                obstacles.push(p.rect(aspect));
            }
        }
    }
    /// Horizon PE: a finger landing at `point` on the hotbar's strip is the hotbar's: no button
    /// is there, or only the room a joystick may appear in (the hotbar is not that room).
    pub fn hotbar_takes(&self, point: [f32; 2]) -> bool {
        self.custom_at(point).is_none()
            && self
                .control_at(point)
                .is_none_or(|c| c == Control::Move && self.dynamic_joystick())
    }
    fn button(c: Control) -> Option<Button> {
        Some(match c {
            Control::Sprint => Button::LeftStick,
            Control::Jump => Button::South,
            Control::Sneak => Button::RightStick,
            Control::Attack => Button::RightTrigger,
            Control::Use | Control::Shield => Button::LeftTrigger,
            Control::Pause => Button::Start,
            Control::Inventory => Button::North,
            _ => return None,
        })
    }
    /// Whether the Sprint button shows the player sprinting, by its own press or on its own.
    fn sprint_lit(&self, control: Control) -> bool {
        control == Control::Sprint && self.sprinting && !(self.inventory_mode || self.in_inventory)
    }
    pub fn draw(&self, b: &mut HudBatch, a: &HudAtlas) {
        set_current_hud_opacity_scale(if self.editor.is_some() {
            1.0
        } else {
            self.hud_opacity_scale
        });
        if self.hud_opacity_scale <= 0.001 && self.editor.is_none() {
            return;
        }
        let (w, h) = (b.width, b.height);
        if self.editor.is_some() {
            self.draw_editor_toolbar(b, a);
        }
        let state = self.drawn_state();
        for control in Control::ALL {
            if !self.visible_for_state(control, self.in_menu) {
                continue;
            }
            let p = self.placement(control);
            let opacity = self.opacity(control);
            if opacity <= 0.001 {
                continue;
            }
            if matches!(
                control,
                Control::Pause | Control::Inventory | Control::Settings
            ) {
                let [nx, ny, nw, nh] = p.rect(self.aspect());
                if starling_utility(
                    b,
                    a,
                    control,
                    [nx * w, ny * h, nw * w, nh * h],
                    Self::button(control).is_some_and(|bt| state.held(bt)),
                    opacity,
                ) {
                    continue;
                }
            }
            if (self.settings.control_style == ControlStyle::GoyControl || p.use_goy_style)
                && control != Control::Move
            {
                if self.goy_rendered_by_ui && self.editor.is_none() {
                    continue;
                }
                let [nx, ny, nw, nh] = p.rect(self.aspect());
                let rect = [nx * w, ny * h, nw * w, nh * h];
                let held = Self::button(control).is_some_and(|bt| state.held(bt));
                let toggled = (self.latched_controls & (1 << (control as u32))) != 0;
                draw_goy_static_button(b, a, rect, &p, control.name(), held, toggled, opacity);
                continue;
            }
            if control == Control::Move
                && (self.settings.control_style == ControlStyle::GoyControl || p.use_goy_style)
            {
                if self.goy_rendered_by_ui && self.editor.is_none() {
                    continue;
                }
                let size = p.size * h;
                let center = if self.settings.mode != Mode::Dpad {
                    self.move_anchor().unwrap_or(p.center)
                } else {
                    p.center
                };
                let (x, y) = (center[0] * w - size / 2.0, center[1] * h - size / 2.0);
                let mut js = self.settings.joystick_style;
                js.base_opacity *= self.hud_opacity_scale.clamp(0.0, 1.0);
                js.stick_opacity *= self.hud_opacity_scale.clamp(0.0, 1.0);
                draw_goy_joystick(b, a, [x, y, size, size], &js, state.left);
                continue;
            }
            let p = self.placement(control);
            let size = p.size * h;
            let (x, y) = (p.center[0] * w - size / 2.0, p.center[1] * h - size / 2.0);
            let color = rgba(255, 255, 255, (opacity * 255.0).round() as u8);
            let held = (self.inventory_mode
                && Self::inventory_token(control)
                    .is_some_and(|token| self.held_custom_tokens().any(|held| held == token)))
                || (control == Control::Sneak
                    && if self.inventory_mode || self.in_inventory {
                        self.inventory_shift
                            || self
                                .held_custom_tokens()
                                .any(|held| held == "key.keyboard.left.shift")
                    } else {
                        self.sneaking
                    })
                || self.sprint_lit(control)
                || Self::button(control).is_some_and(|bt| {
                    state.held(bt)
                        || (bt == Button::LeftTrigger && state.triggers[0] > 0.0)
                        || (bt == Button::RightTrigger && state.triggers[1] > 0.0)
                });
            if control == Control::Move {
                // When in analog/joystick mode, center the base at the active touch-origin anchor
                // and return to p.center when released.
                let anchor = self.move_anchor();
                let (x, y) = match anchor {
                    Some(anchor) if self.settings.mode != Mode::Dpad => {
                        (anchor[0] * w - size / 2.0, anchor[1] * h - size / 2.0)
                    }
                    _ => (p.center[0] * w - size / 2.0, p.center[1] * h - size / 2.0),
                };
                if self.settings.mode == Mode::Dpad {
                    let cell = size / 3.0;
                    for (dx, dy, name) in [
                        (0, -1, "up"),
                        (-1, 0, "left"),
                        (1, 0, "right"),
                        (0, 1, "down"),
                    ] {
                        let pressed = match (dx, dy) {
                            (0, -1) => state.left[1] > 0.2,
                            (0, 1) => state.left[1] < -0.2,
                            (-1, 0) => state.left[0] < -0.2,
                            _ => state.left[0] > 0.2,
                        };
                        fitted_sprite(
                            b,
                            a,
                            &format!("controls/{name}{}", if pressed { "_pressed" } else { "" }),
                            [
                                x + cell * (dx + 1) as f32,
                                y + cell * (dy + 1) as f32,
                                cell,
                                cell,
                            ],
                            color,
                        );
                    }
                    // Vanilla shows the diagonal keys while their adjoining arrow is held.
                    if state.left[1].abs() > 0.2 {
                        let (dy, prefix) = if state.left[1] > 0.0 {
                            (0, "up")
                        } else {
                            (2, "down")
                        };
                        for (dx, suffix) in [(0, "left"), (2, "right")] {
                            let pressed = if dx == 0 {
                                state.left[0] < -0.2
                            } else {
                                state.left[0] > 0.2
                            };
                            sprite(
                                b,
                                a,
                                &format!(
                                    "controls/{prefix}_{suffix}{}",
                                    if pressed { "_pressed" } else { "" }
                                ),
                                [x + cell * dx as f32, y + cell * dy as f32, cell, cell],
                                color,
                            );
                        }
                    }
                } else {
                    sprite(b, a, "ui/joystick_frame", [x, y, size, size], color);
                    sprite(
                        b,
                        a,
                        "ui/joystick_knob",
                        [
                            x + size * (0.33 + state.left[0] * 0.25),
                            y + size * (0.33 - state.left[1] * 0.25),
                            size * 0.34,
                            size * 0.34,
                        ],
                        color,
                    );
                }
            } else {
                let pressed = held
                    || self
                        .fingers
                        .values()
                        .any(|(_, point)| layout::contains(p.rect(self.aspect()), *point));
                let themed = match control {
                    Control::Chat => Some("chat"),
                    Control::Pause => Some("pause"),
                    Control::Settings => Some("settings"),
                    Control::Debug => Some("debug"),
                    Control::Perspective => Some("perspective"),
                    Control::Voice if self.voice_muted => Some("mic_muted"),
                    Control::Voice => Some("mic"),
                    _ => None,
                };
                if themed.is_some_and(|name| {
                    theme_button(b, a, name, [x, y, size, size], pressed, color, false)
                }) {
                    continue;
                }
                let name = match control {
                    Control::Sprint => "ui/sprint",
                    Control::Attack => "ui/attack",
                    Control::Use => "ui/interact",
                    Control::Jump if self.swimming => "controls/waterascend",
                    Control::Sneak if self.swimming => "controls/waterdescend",
                    Control::Jump if self.vertical_movement => "controls/flyingascend",
                    Control::Sneak if self.vertical_movement => "controls/flyingdescend",
                    Control::Sneak if self.mounted => "controls/dismount",
                    Control::Jump if self.settings.mode == Mode::Dpad => "controls/jump_dpad",
                    Control::Sneak if self.settings.mode == Mode::Dpad => "controls/sneak_dpad",
                    Control::Jump => "ui/jump",
                    Control::Sneak => "ui/sneak",
                    Control::Pause => "ui/pause_icon",
                    Control::Chat
                    | Control::Debug
                    | Control::Perspective
                    | Control::Voice
                    | Control::Zoom
                    | Control::Waypoints
                    | Control::AddWaypoint
                    | Control::Bridge
                    | Control::MenuButtons => "gui",
                    Control::Inventory => "ui/more-dots",
                    Control::Settings => "ui/gear",
                    Control::Offhand | Control::Shield => "ui/joystick_knob",
                    _ => continue,
                };
                let bounds = [x, y, size, size];
                match control {
                    Control::Chat => region(b, a, "gui", [200.0, 82.0, 18.0, 18.0], bounds, color),
                    Control::Debug => region(b, a, "gui", [236.0, 82.0, 18.0, 18.0], bounds, color),
                    Control::Perspective => {
                        region(b, a, "gui", [236.0, 46.0, 18.0, 18.0], bounds, color)
                    }
                    Control::Voice => mic_button(b, a, bounds, self.voice_muted, color),
                    Control::Zoom => {
                        let on = self.zoom_held() && self.editor.is_none();
                        zoom_button(b, a, bounds, on, color);
                    }
                    Control::Waypoints => waypoint_button(b, a, bounds, false, color),
                    Control::AddWaypoint => waypoint_button(b, a, bounds, true, color),
                    Control::Bridge => {
                        let on = (pressed || self.bridge_on) && self.editor.is_none();
                        bridge_button(b, a, bounds, on, color);
                    }
                    Control::MenuButtons => {
                        let [nx, ny, nw, nh] = p.rect(self.aspect());
                        menu_buttons_box(b, a, [nx * w, ny * h, nw * w, nh * h], color);
                    }
                    Control::Offhand | Control::Shield => {
                        let label = if control == Control::Offhand {
                            "Swap"
                        } else {
                            "Shield"
                        };
                        text_button(b, a, bounds, label, pressed, color, false);
                    }
                    // Over an inventory, Sneak is Shift (quick move): the Shift key's arrow,
                    // filled while Shift is down.
                    Control::Sneak if self.in_inventory => {
                        menu_frame(b, a, bounds, color);
                        shift_glyph(
                            b,
                            a,
                            [x + size * 0.22, y + size * 0.22, size * 0.56, size * 0.56],
                            held,
                            color,
                        );
                    }
                    Control::Inventory => {
                        sprite(b, a, "ui/joystick_knob", bounds, color);
                        fitted_sprite(
                            b,
                            a,
                            name,
                            [x + size * 0.2, y + size * 0.2, size * 0.6, size * 0.6],
                            color,
                        );
                    }
                    Control::Pause | Control::Settings => {
                        // The same square frame as Chat, sampled without its speech glyph.
                        menu_frame(b, a, bounds, color);
                        fitted_sprite(
                            b,
                            a,
                            name,
                            [x + size * 0.23, y + size * 0.23, size * 0.54, size * 0.54],
                            color,
                        );
                    }
                    _ => sprite(
                        b,
                        a,
                        &format!("{name}{}", if held { "_pressed" } else { "" }),
                        bounds,
                        color,
                    ),
                }
            }
            if let Some(e) = &self.editor
                && e.selected == Some(control)
            {
                let green = rgba(255, 255, 255, 255);
                for (p, q) in [
                    ([x - 1.0, y - 1.0], [x + size + 1.0, y - 1.0]),
                    ([x - 1.0, y + size + 1.0], [x + size + 1.0, y + size + 1.0]),
                    ([x - 1.0, y - 1.0], [x - 1.0, y + size + 1.0]),
                    ([x + size + 1.0, y - 1.0], [x + size + 1.0, y + size + 1.0]),
                ] {
                    line(b, a, p, q, green);
                }
            }
        }
        self.draw_custom(b, a);
        if self.editor.is_some() {
            self.draw_editor(b, a);
        } else if let Some(point) = self.pointer() {
            let center = [point[0] * w, point[1] * h];
            let radius = self.settings.circle_size / 2.0;
            ring(b, a, center, radius + 0.7, rgba(0, 0, 0, 110));
            ring(b, a, center, radius, rgba(255, 255, 255, 210));
            // A complete inner circle expands towards the stationary outer rim.
            // Progress changes its radius, never its angular coverage.
            let inner = mining_radius(radius, self.break_progress);
            if inner > 0.0
                && let Some(white) = a.sprites.get("horizon/white")
            {
                let uv = [[(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0]; 4];
                for segment in circle_points().windows(2) {
                    let points = [segment[0], segment[1]]
                        .map(|p| [center[0] + inner * p[0], center[1] + inner * p[1]]);
                    b.quad(
                        [center, points[0], points[1], center],
                        uv,
                        rgba(255, 255, 255, 90),
                    );
                }
                ring(b, a, center, inner, rgba(255, 255, 255, 220));
            }
        }
    }
    /// Horizon PE: whether a finger holds the Attack button itself (not a hold on the world, nor
    /// a custom button): the game decides what such a hold does (`attack_hold_step`).
    pub fn attack_button_held(&self) -> bool {
        self.fingers
            .values()
            .any(|(role, _)| matches!(role, Role::Button(Button::RightTrigger)))
    }
    pub fn shield_held(&self) -> bool {
        self.settings.shield_button
            && self.shield_available
            && self
                .fingers
                .values()
                .any(|(role, _)| matches!(role, Role::Shield))
    }
    pub fn pointer(&self) -> Option<[f32; 2]> {
        if self.crosshair() {
            return None;
        }
        self.fingers
            .values()
            .find_map(|(r, point)| matches!(r, Role::Look { .. }).then_some(*point))
            .or_else(|| {
                self.last_marker
                    .filter(|(_, t)| t.elapsed() < Duration::from_millis(180))
                    .map(|(p, _)| p)
            })
    }
    /// Coordinates are fractions of the drawable surface. Returns a look delta.
    pub fn update(&mut self, id: u64, point: [f32; 2], started: bool, ended: bool) -> [f32; 2] {
        if self.custom_update(id, point, started, ended) {
            return [0.0; 2];
        }
        if ended {
            self.passthrough_fingers.remove(&id);
            self.once.remove(&id);
            self.zoom_release(id);
            if let Some((
                Role::Look {
                    start,
                    since,
                    dragged,
                    held_use,
                    ..
                },
                _,
            )) = self.fingers.remove(&id)
                && (!self.crosshair() || self.settings.crosshair_gestures)
                && !dragged
                && since.elapsed() < HOLD_DELAY
            {
                self.tap_aim = Some(if self.settings.crosshair() || self.projectile_crosshair {
                    [0.5, 0.5]
                } else {
                    start
                });
                self.last_marker = Some((start, Instant::now()));
                self.pending_tap = Some(held_use);
            }
            return [0.0; 2];
        }
        if started {
            // A new finger is never the one that was on the zoom button: the system gives a
            // finger's number to the next one, and an end that wasn't heard would leave the
            // zoom on under a finger that walks or looks.
            if self.zoom_finger.is_some_and(|(finger, _)| finger == id) {
                self.zoom_finger = None;
            }
            let mut control = self.control_at(point);
            let has_move = self
                .fingers
                .values()
                .any(|(r, _)| matches!(r, Role::Move(_)));
            let joy_zone_supported = self.settings.control_style == ControlStyle::GoyControl
                || self.settings.mode != Mode::Dpad;
            if control.is_none() && !has_move && joy_zone_supported && self.visible(Control::Move) {
                let zone_x = if self.settings.left_handed {
                    1.0 - point[0]
                } else {
                    point[0]
                };
                match self.settings.joystick_style.move_area {
                    JoystickMoveArea::MidBottomLeft if zone_x < 0.45 && point[1] > 0.35 => {
                        control = Some(Control::Move);
                    }
                    JoystickMoveArea::RightSideAnywhere if zone_x >= 0.50 => {
                        control = Some(Control::Move);
                    }
                    JoystickMoveArea::FollowFinger
                        if (!self.dynamic_joystick()
                            || self.settings.control_style == ControlStyle::GoyControl)
                            && zone_x < 0.48
                            && point[1] > 0.25 =>
                    {
                        control = Some(Control::Move);
                    }
                    _ => {}
                }
            }
            let role = match control {
                Some(Control::Move)
                    if !self
                        .fingers
                        .values()
                        .any(|(r, _)| matches!(r, Role::Move(_))) =>
                {
                    let anchor = if self.settings.mode != Mode::Dpad
                        && (self.dynamic_joystick()
                            || (joy_zone_supported
                                && self.settings.joystick_style.move_area
                                    != JoystickMoveArea::AbsoluteFixed))
                    {
                        [point[0].clamp(0.02, 0.98), point[1].clamp(0.02, 0.98)]
                    } else {
                        self.placement(Control::Move).center
                    };
                    Role::Move(anchor)
                }
                Some(Control::Shield) => {
                    if self.placement(Control::Shield).passthrough {
                        self.passthrough_fingers.insert(id);
                    }
                    self.clicked = true;
                    self.pending.triggers[0] = 1.0;
                    Role::Shield
                }
                Some(Control::Offhand) => {
                    self.clicked = true;
                    self.custom_events
                        .push(("action:key.swapOffhand".into(), true));
                    self.custom_events
                        .push(("action:key.swapOffhand".into(), false));
                    Role::Ignore
                }
                Some(Control::Chat) => {
                    self.chat_requested = true;
                    Role::Ignore
                }
                Some(Control::Settings) => {
                    self.settings_requested = true;
                    Role::Ignore
                }
                Some(Control::Debug) => {
                    self.debug_requested = true;
                    Role::Ignore
                }
                Some(Control::Perspective) => {
                    self.perspective_requested = true;
                    Role::Ignore
                }
                Some(Control::Voice) => {
                    self.voice_requested = true;
                    Role::Ignore
                }
                Some(Control::Zoom) => {
                    if self.zoom_latched {
                        // Left on by a tap: this one turns it off.
                        self.zoom_latched = false;
                    } else {
                        self.zoom_finger = Some((id, Instant::now()));
                    }
                    Role::Ignore
                }
                Some(Control::Waypoints) => {
                    self.waypoints_requested = true;
                    Role::Ignore
                }
                Some(Control::AddWaypoint) => {
                    self.add_waypoint_requested = true;
                    Role::Ignore
                }
                Some(Control::Bridge) => {
                    self.bridge_requested = true;
                    Role::Ignore
                }
                Some(Control::Sneak)
                    if self.settings.mode == Mode::Dpad
                        && self.toggle_crouch
                        && !self.vertical_movement
                        && !self.swimming
                        && !self.mounted =>
                {
                    // The classic D-pad toggles crouching on a double tap.
                    let now = Instant::now();
                    if self
                        .last_sneak_tap
                        .take()
                        .is_some_and(|t| now.duration_since(t) < Duration::from_millis(300))
                    {
                        Role::Button(Button::RightStick)
                    } else {
                        self.last_sneak_tap = Some(now);
                        Role::Ignore
                    }
                }
                // Horizon PE: a Sprint button set to Single presses once, whatever "Toggle Sprint" says.
                Some(Control::Sprint)
                    if !self.placement(Control::Sprint).is_single()
                        && (self.settings.sprint_toggle
                            || self.placement(Control::Sprint).toggleable) =>
                {
                    self.sprint_latched = !self.sprint_latched;
                    Role::Ignore
                }
                Some(Control::Sneak) if self.vertical_movement => Role::Button(Button::RightStick),
                // Horizon PE: not Sneak where the game's own Sneak option is Toggle: the key
                // toggles there already, and a latch on top of it would take two taps.
                Some(c)
                    if self.placement(c).toggleable
                        && !(c == Control::Sneak
                            && (self.toggle_crouch || self.pad_toggle_sneak)) =>
                {
                    self.latched_controls ^= 1 << (c as u32);
                    Role::Ignore
                }
                Some(c) => {
                    if self.placement(c).passthrough {
                        self.passthrough_fingers.insert(id);
                    }
                    // Horizon PE: Single presses once and holds nothing (`spend_press`).
                    if self.placement(c).is_single() && Self::button(c).is_some() {
                        self.once.insert(
                            id,
                            single::Once {
                                on: single::Spent::Control(c),
                                left: false,
                            },
                        );
                    }
                    Self::button(c).map_or(Role::Ignore, Role::Button)
                }
                None => Role::Look {
                    start: point,
                    since: Instant::now(),
                    dragged: false,
                    held_use: self.hold_uses_item,
                    committed: false,
                },
            };
            self.fingers.insert(id, (role, point));
            if let Role::Button(button) = role {
                match button {
                    Button::LeftTrigger => self.pending.triggers[0] = 1.0,
                    Button::RightTrigger => self.pending.triggers[1] = 1.0,
                    _ => self.pending.set(button, true),
                }
                self.spend_press(id, point);
            }
            return [0.0; 2];
        }
        let aspect = self.aspect();
        let passthrough_at_point = self.passthrough_fingers.contains(&id)
            || self
                .control_at(point)
                .is_some_and(|c| self.placement(c).passthrough);
        let attack_look =
            self.settings.attack_button_look && self.crosshair() && !self.inventory_mode;
        let view_held = self.bridge_on;
        if let Some((role, previous)) = self.fingers.get_mut(&id) {
            let delta = if let Role::Look {
                start,
                dragged,
                since,
                committed,
                ..
            } = role
            {
                *dragged |= ((point[0] - start[0]) * aspect).hypot(point[1] - start[1]) > 0.010;
                if !*dragged && since.elapsed() >= HOLD_DELAY {
                    *committed = true;
                }
                if *dragged {
                    let d = [point[0] - previous[0], point[1] - previous[1]];
                    *previous = point;
                    d
                } else {
                    [0.0; 2]
                }
            } else if (matches!(role, Role::Button(_) | Role::Shield)
                && passthrough_at_point
                && (!matches!(
                    role,
                    Role::Button(Button::RightTrigger | Button::LeftTrigger) | Role::Shield
                ) || self.settings.attack_button_look))
                || (attack_look
                    && matches!(
                        role,
                        Role::Button(Button::RightTrigger | Button::LeftTrigger) | Role::Shield
                    ))
            {
                let d = [point[0] - previous[0], point[1] - previous[1]];
                *previous = point;
                // Horizon PE: the Bridge button holds the view: a thumb steering from Use or
                // Attack turns nothing while it is on.
                if view_held { [0.0; 2] } else { d }
            } else {
                *previous = point;
                [0.0; 2]
            };
            return delta;
        }
        [0.0; 2]
    }
    pub fn clear(&mut self) {
        self.cancel_editor_gesture();
        self.inventory_shift = false;
        self.clear_custom();
        self.once.clear();
        self.fingers.clear();
        self.passthrough_fingers.clear();
        self.latched_controls = 0;
        self.last_sneak_tap = None;
        self.sprint_latched = false;
        self.pending = PadState::default();
        self.aim = None;
        self.tap_aim = None;
        self.pending_tap = None;
        self.last_marker = None;
        self.holding_use = false;
        self.holding = false;
        self.chat_requested = false;
        self.settings_requested = false;
        self.debug_requested = false;
        self.perspective_requested = false;
        self.voice_requested = false;
        self.waypoints_requested = false;
        self.add_waypoint_requested = false;
        self.bridge_requested = false;
        self.zoom_finger = None;
        self.zoom_latched = false;
    }
    /// Finger `id` came up: if it was the one on the zoom button, a tap leaves the zoom on
    /// (the next tap turns it off) and a longer hold ends it.
    fn zoom_release(&mut self, id: u64) {
        if let Some((finger, since)) = self.zoom_finger
            && finger == id
        {
            self.zoom_finger = None;
            self.zoom_latched = since.elapsed() < ZOOM_TAP;
        }
    }
    /// Zoomed by the button: left on by a tap, or a finger still on it. The zoom mods' keys
    /// are down for as long.
    pub fn zoom_held(&self) -> bool {
        self.zoom_latched
            || self
                .zoom_finger
                .is_some_and(|(finger, _)| self.fingers.contains_key(&finger))
    }
    /// A short world tap never holds a mouse button into the next tick.
    /// Its item-use intent is resolved against the current entity target.
    pub fn take_tap(&mut self) -> Option<bool> {
        self.pending_tap.take()
    }
    pub fn poll_state(&mut self) -> PadState {
        let mut state = self.state().merge(&std::mem::take(&mut self.pending));
        self.aim = self.tap_aim.take();
        self.holding_use = false;
        self.holding = false;
        if !self.crosshair() || self.settings.crosshair_gestures {
            for (role, point) in self.fingers.values_mut() {
                if let Role::Look {
                    start: _,
                    since,
                    dragged,
                    held_use,
                    committed,
                } = role
                {
                    if !*dragged && since.elapsed() >= HOLD_DELAY {
                        *committed = true;
                    }
                    if !*dragged || *committed {
                        self.aim =
                            Some(if self.settings.crosshair() || self.projectile_crosshair {
                                [0.5, 0.5]
                            } else {
                                *point
                            });
                        if *committed {
                            self.holding = true;
                            self.holding_use = *held_use;
                            state.triggers[if *held_use { 0 } else { 1 }] = 1.0;
                            break;
                        }
                    }
                }
            }
        }
        state
    }
    /// Keep a contextual hold as use even after feeding consumed its last item.
    pub fn latch_use(&mut self) {
        for (role, _) in self.fingers.values_mut() {
            if let Role::Look {
                held_use,
                committed: true,
                ..
            } = role
            {
                *held_use = true;
                break;
            }
        }
        self.holding_use = true;
    }
    pub fn state(&self) -> PadState {
        let mut state = PadState::default();
        if (self.settings.sprint_toggle || self.placement(Control::Sprint).toggleable)
            && self.settings.sprint_button
            && self.sprint_latched
        {
            state.set(Button::LeftStick, true);
        }
        if self.latched_controls != 0 {
            for c in Control::ALL {
                if (self.latched_controls & (1 << (c as u32))) != 0
                    && let Some(bt) = Self::button(c)
                {
                    match bt {
                        Button::LeftTrigger => state.triggers[0] = 1.0,
                        Button::RightTrigger => state.triggers[1] = 1.0,
                        other => state.set(other, true),
                    }
                }
            }
        }
        for (role, point) in self.fingers.values() {
            match role {
                Role::Move(anchor) => {
                    let radius = self.placement(Control::Move).size / 2.0;
                    state.left = [
                        (point[0] - anchor[0]) * self.aspect() / radius,
                        (anchor[1] - point[1]) / radius,
                    ];
                    if self.settings.mode == Mode::Dpad {
                        state.left = state
                            .left
                            .map(|v| if v.abs() < 1.0 / 3.0 { 0.0 } else { v.signum() });
                    }
                    // Bedrock starts auto sprint beyond the joystick background,
                    // and stops it as soon as the finger returns inside it.
                    let sprint = state.left[1] > 1.0;
                    let length = state.left[0].hypot(state.left[1]).max(1.0);
                    state.left = state.left.map(|v| v / length);
                    if self.settings.mode != Mode::Dpad
                        && self.settings.sprint_with_joystick
                        && sprint
                    {
                        state.set(Button::LeftStick, true);
                    }
                }
                Role::Button(Button::LeftTrigger) | Role::Shield => state.triggers[0] = 1.0,
                Role::Button(Button::RightTrigger) => state.triggers[1] = 1.0,
                Role::Button(b) => state.set(*b, true),
                _ => {}
            }
        }
        if !self.inventory_mode && !self.in_menu {
            for token in self.held_custom_tokens() {
                match token {
                    "key.keyboard.space" | "action:key.jump" => {
                        state.set(Button::South, true);
                    }
                    "key.keyboard.w" | "action:key.forward" => {
                        state.left[1] = state.left[1].max(1.0);
                    }
                    "key.keyboard.s" | "action:key.back" => {
                        state.left[1] = state.left[1].min(-1.0);
                    }
                    "key.keyboard.a" | "action:key.left" => {
                        state.left[0] = state.left[0].min(-1.0);
                    }
                    "key.keyboard.d" | "action:key.right" => {
                        state.left[0] = state.left[0].max(1.0);
                    }
                    _ => {}
                }
            }
        }
        state
    }
}

/// Original optional resource-pack artwork. Missing states keep the default UI.
#[allow(clippy::too_many_arguments)]
pub fn theme_button(
    b: &mut HudBatch,
    a: &HudAtlas,
    name: &str,
    bounds: [f32; 4],
    pressed: bool,
    color: u32,
    frame: bool,
) -> bool {
    let (base, active) = match name {
        "chat" => (
            "gui/horizon/touch/chat_normal",
            "gui/horizon/touch/chat_pressed",
        ),
        "pause" => (
            "gui/horizon/touch/pause_normal",
            "gui/horizon/touch/pause_pressed",
        ),
        "settings" => (
            "gui/horizon/touch/settings_normal",
            "gui/horizon/touch/settings_pressed",
        ),
        "debug" => (
            "gui/horizon/touch/debug_normal",
            "gui/horizon/touch/debug_pressed",
        ),
        "perspective" => (
            "gui/horizon/touch/perspective_normal",
            "gui/horizon/touch/perspective_pressed",
        ),
        "button" => (
            "gui/horizon/touch/button_normal",
            "gui/horizon/touch/button_pressed",
        ),
        _ => return false,
    };
    let key = if pressed && a.sprites.contains_key(active) {
        active
    } else {
        base
    };
    let Some(rect) = a.sprites.get(key).copied() else {
        return false;
    };
    let [x, y, w, h] = bounds;
    if frame {
        crate::ui::nine_slice(b, a, key, x, y, w, h, color);
    } else {
        control_quad(b, a, x, y, w, h, rect, color);
    }
    true
}

/// Renders an MCPE-styled custom button with stone bevel border and centered label.
pub fn draw_mcpe_custom_button(
    b: &mut HudBatch,
    a: &HudAtlas,
    bounds: [f32; 4],
    label: &str,
    pressed: bool,
    color: u32,
) {
    text_button(b, a, bounds, label, pressed, color, true);
}

/// Shared text controls: keep the raised frame at rest, visibly depress it while held.
fn text_button(
    b: &mut HudBatch,
    a: &HudAtlas,
    bounds: [f32; 4],
    label: &str,
    pressed: bool,
    color: u32,
    themed: bool,
) {
    let custom_art = themed && theme_button(b, a, "button", bounds, pressed, color, true);
    if !custom_art {
        let [r, g, blue, alpha] = color.to_le_bytes();
        let tint = if pressed {
            rgba(r / 2, g / 2, blue / 2, alpha)
        } else {
            color
        };
        menu_frame(b, a, bounds, tint);
    }
    let [x, y, w, h] = bounds;
    let offset = if pressed { (h / 18.0).min(2.0) } else { 0.0 };
    let width = HudBatch::text_width(a, label);
    let start = b.vertices.len();
    let label_color = if custom_art {
        rgba(25, 25, 25, color.to_le_bytes()[3])
    } else {
        color
    };
    b.text(
        a,
        label,
        x + (w - width) / 2.0,
        y + (h - 8.0) / 2.0 + offset,
        label_color,
        false,
    );
    let scale = ((w - 6.0).max(1.0) / width.max(1.0)).min(((h - 6.0).max(1.0) / 8.0).min(1.0));
    b.scale_since(start, x + w / 2.0, y + h / 2.0 + offset, scale, scale);
}

fn draw_mcpe_bevel_button(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], color: u32) {
    let Some(white) = a.sprites.get("horizon/white") else {
        return;
    };
    let uv = [[(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0]; 4];
    let border = 2.0;
    let [r, g, bl, a] = color.to_le_bytes();
    let top = rgba(
        r.saturating_add(40),
        g.saturating_add(40),
        bl.saturating_add(40),
        a,
    );
    let bottom = rgba(
        r.saturating_sub(40),
        g.saturating_sub(40),
        bl.saturating_sub(40),
        a,
    );
    b.quad(
        [
            [x, y],
            [x + w, y],
            [x + w - border, y + border],
            [x + border, y + border],
        ],
        uv,
        top,
    );
    b.quad(
        [
            [x, y + h],
            [x + border, y + h - border],
            [x + w - border, y + h - border],
            [x + w, y + h],
        ],
        uv,
        bottom,
    );
    b.quad(
        [
            [x, y],
            [x + border, y + border],
            [x + border, y + h - border],
            [x, y + h],
        ],
        uv,
        top,
    );
    b.quad(
        [
            [x + w, y],
            [x + w, y + h],
            [x + w - border, y + h - border],
            [x + w - border, y + border],
        ],
        uv,
        bottom,
    );
    b.quad(
        [
            [x + border, y + border],
            [x + w - border, y + border],
            [x + w - border, y + h - border],
            [x + border, y + h - border],
        ],
        uv,
        color,
    );
}

/// The keyboard's Shift key arrow in pixel cells: outlined, or filled while Shift is down.
fn shift_glyph(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], down: bool, color: u32) {
    const OUTLINE: [&str; 10] = [
        "....##....",
        "...#..#...",
        "..#....#..",
        ".#......#.",
        "###....###",
        "..#....#..",
        "..#....#..",
        "..#....#..",
        "..#....#..",
        "..######..",
    ];
    const FILLED: [&str; 10] = [
        "....##....",
        "...####...",
        "..######..",
        ".########.",
        "##########",
        "..######..",
        "..######..",
        "..######..",
        "..######..",
        "..######..",
    ];
    let cell = w.min(h) / 10.0;
    let (left, top) = (x + (w - cell * 10.0) / 2.0, y + (h - cell * 10.0) / 2.0);
    for (row, line) in (if down { FILLED } else { OUTLINE }).iter().enumerate() {
        // Each run of cells in a row as one quad.
        let cells = line.as_bytes();
        let mut col = 0;
        while col < cells.len() {
            if cells[col] != b'#' {
                col += 1;
                continue;
            }
            let start = col;
            while col < cells.len() && cells[col] == b'#' {
                col += 1;
            }
            b.fill(
                a,
                left + start as f32 * cell,
                top + row as f32 * cell,
                (col - start) as f32 * cell,
                cell,
                color,
            );
        }
    }
}

/// Voice chat's microphone button: the plate of its neighbours (Chat's frame) with a
/// microphone on it. Muted, the plate and the microphone are red and a bar crosses it; live,
/// both are as the other buttons are.
fn mic_button(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], muted: bool, color: u32) {
    const MIC: [&str; 12] = [
        "....####....",
        "...######...",
        "...######...",
        "...######...",
        "...######...",
        ".#.######.#.",
        ".#.######.#.",
        ".#..####..#.",
        "..#......#..",
        "...######...",
        ".....##.....",
        "...######...",
    ];
    const BAR: [&str; 12] = [
        "##..........",
        ".##.........",
        "..##........",
        "...##.......",
        "....##......",
        ".....##.....",
        "......##....",
        ".......##...",
        "........##..",
        ".........##.",
        "..........##",
        "...........#",
    ];
    // The same opacity as the plate was asked for, in red when muted.
    let alpha = color & 0xFF00_0000;
    let red = (rgba(255, 70, 70, 255) & 0x00FF_FFFF) | alpha;
    menu_frame(b, a, [x, y, w, h], if muted { red } else { color });
    let inner = [x + w * 0.2, y + h * 0.2, w * 0.6, h * 0.6];
    pixel_glyph(b, a, inner, &MIC, if muted { red } else { color });
    if muted {
        pixel_glyph(b, a, inner, &BAR, color);
    }
}

/// The zoom button: the plate of its neighbours with a magnifying glass on it, gold
/// while it zooms. A tap turns the zoom on until the next tap; held, it zooms for as long.
fn zoom_button(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], on: bool, color: u32) {
    const GLASS: [&str; 12] = [
        "...####.....",
        "..#....#....",
        ".#......#...",
        ".#......#...",
        ".#......#...",
        ".#......#...",
        "..#....#....",
        "...####.#...",
        "........##..",
        ".........##.",
        "..........##",
        "...........#",
    ];
    // The same opacity as the plate was asked for; the glass in gold while zoomed.
    let alpha = color & 0xFF00_0000;
    let gold = (rgba(255, 208, 64, 255) & 0x00FF_FFFF) | alpha;
    menu_frame(b, a, [x, y, w, h], color);
    let inner = [x + w * 0.2, y + h * 0.2, w * 0.6, h * 0.6];
    pixel_glyph(b, a, inner, &GLASS, if on { gold } else { color });
}

/// Horizon PE: the Bridge button: the plate of its neighbours in the top row with a row of
/// blocks and an arrow the way it grows on it, gold while bridging (as the zoom's glass while
/// zoomed).
fn bridge_button(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], on: bool, color: u32) {
    const BRIDGE: [&str; 12] = [
        "............",
        "............",
        ".......#....",
        ".......##...",
        "##########..",
        ".......##...",
        ".......#....",
        "............",
        "###.###.###.",
        "###.###.###.",
        "###.###.###.",
        "............",
    ];
    // The same opacity as the plate was asked for; the glyph in gold while bridging.
    let alpha = color & 0xFF00_0000;
    let gold = (rgba(255, 208, 64, 255) & 0x00FF_FFFF) | alpha;
    menu_frame(b, a, [x, y, w, h], color);
    let inner = [x + w * 0.2, y + h * 0.2, w * 0.6, h * 0.6];
    pixel_glyph(b, a, inner, &BRIDGE, if on { gold } else { color });
}

/// The two waypoint buttons: the plate of their neighbours with a map pin on it, and a mark in
/// its lower right corner that tells them apart. The list of waypoints has three short lines,
/// fainter than the pin; a new waypoint has a plus.
fn waypoint_button(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], add: bool, color: u32) {
    const PIN: [&str; 12] = [
        "....####....",
        "...######...",
        "..###..###..",
        "..##....##..",
        "..##....##..",
        "..###..###..",
        "...######...",
        "...######...",
        "....####....",
        "....####....",
        ".....##.....",
        ".....##.....",
    ];
    const LINES: [&str; 5] = ["#####", ".....", "#####", ".....", "#####"];
    const PLUS: [&str; 5] = ["..#..", "..#..", "#####", "..#..", "..#.."];
    menu_frame(b, a, [x, y, w, h], color);
    // The pin a little left of the middle, the mark beside its point.
    let pin = [x + w * 0.14, y + h * 0.2, w * 0.56, h * 0.56];
    pixel_glyph(b, a, pin, &PIN, color);
    let mark = [x + w * 0.60, y + h * 0.52, w * 0.24, h * 0.24];
    if add {
        pixel_glyph(b, a, mark, &PLUS, color);
    } else {
        // Two thirds of the plate's own opacity: there, without drawing the eye.
        let alpha = (color >> 24) * 2 / 3;
        pixel_glyph(b, a, mark, &LINES, (color & 0x00FF_FFFF) | (alpha << 24));
    }
}

/// A glyph drawn from rows of cells (`#` filled), each run of cells in a row as one quad,
/// square and centred in the rectangle.
fn pixel_glyph(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], rows: &[&str], color: u32) {
    let size = rows.len().max(1) as f32;
    let cell = w.min(h) / size;
    let (left, top) = (x + (w - cell * size) / 2.0, y + (h - cell * size) / 2.0);
    for (row, line) in rows.iter().enumerate() {
        let cells = line.as_bytes();
        let mut col = 0;
        while col < cells.len() {
            if cells[col] != b'#' {
                col += 1;
                continue;
            }
            let start = col;
            while col < cells.len() && cells[col] == b'#' {
                col += 1;
            }
            b.fill(
                a,
                left + start as f32 * cell,
                top + row as f32 * cell,
                (col - start) as f32 * cell,
                cell,
                color,
            );
        }
    }
}

/// Reuse Chat's complete 18x18 border, including its bottommost pixel row.
fn menu_frame(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], color: u32) {
    if !a.sprites.contains_key("gui/bedrock/gui") {
        draw_mcpe_bevel_button(b, a, [x, y, w, h], color);
        return;
    }
    let border = (w / 18.0 * 2.0).min(h / 2.0);
    let xs = [200.0, 202.0, 216.0, 218.0];
    let ys = [82.0, 84.0, 96.0, 100.0];
    let dx = [x, x + border, x + w - border, x + w];
    let dy = [y, y + border, y + h - border * 2.0, y + h];
    for row in 0..3 {
        for col in 0..3 {
            let source = if row == 1 && col == 1 {
                [202.0, 84.0, 1.0, 1.0]
            } else {
                [
                    xs[col],
                    ys[row],
                    xs[col + 1] - xs[col],
                    ys[row + 1] - ys[row],
                ]
            };
            region(
                b,
                a,
                "gui",
                source,
                [
                    dx[col],
                    dy[row],
                    dx[col + 1] - dx[col],
                    dy[row + 1] - dy[row],
                ],
                color,
            );
        }
    }
}

fn nine(
    b: &mut HudBatch,
    a: &HudAtlas,
    name: &str,
    border: f32,
    [x, y, w, h]: [f32; 4],
    color: u32,
) {
    if let Some(r) = a.sprites.get(&format!("gui/bedrock/{name}")).copied() {
        let xs = [0.0, border, r.w as f32 - border, r.w as f32];
        let ys = [0.0, border, r.h as f32 - border, r.h as f32];
        let dx = [x, x + border, x + w - border, x + w];
        let dy = [y, y + border, y + h - border, y + h];
        for row in 0..3 {
            for col in 0..3 {
                let mut cell = r;
                cell.u0 = r.u0 + (r.u1 - r.u0) * xs[col] / r.w as f32;
                cell.u1 = r.u0 + (r.u1 - r.u0) * xs[col + 1] / r.w as f32;
                cell.v0 = r.v0 + (r.v1 - r.v0) * ys[row] / r.h as f32;
                cell.v1 = r.v0 + (r.v1 - r.v0) * ys[row + 1] / r.h as f32;
                control_quad(
                    b,
                    a,
                    dx[col],
                    dy[row],
                    dx[col + 1] - dx[col],
                    dy[row + 1] - dy[row],
                    cell,
                    color,
                );
            }
        }
    }
}

fn sprite(b: &mut HudBatch, a: &HudAtlas, name: &str, [x, y, w, h]: [f32; 4], color: u32) {
    fitted_sprite(b, a, name, [x, y, w, h], color);
}
fn mining_radius(radius: f32, progress: f32) -> f32 {
    if progress.is_finite() {
        (radius - 1.5).max(0.0) * progress.clamp(0.0, 1.0)
    } else {
        0.0
    }
}
fn circle_points() -> &'static [[f32; 2]; 65] {
    static POINTS: std::sync::OnceLock<[[f32; 2]; 65]> = std::sync::OnceLock::new();
    POINTS.get_or_init(|| {
        std::array::from_fn(|i| {
            let angle = i as f32 / 64.0 * std::f32::consts::TAU;
            [angle.cos(), angle.sin()]
        })
    })
}
// One non-overlapping quad per segment, rather than many blended pixel squares.
fn ring(b: &mut HudBatch, a: &HudAtlas, center: [f32; 2], radius: f32, color: u32) {
    let Some(white) = a.sprites.get("horizon/white") else {
        return;
    };
    let uv = [[(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0]; 4];
    for segment in circle_points().windows(2) {
        let point = |p: [f32; 2], r: f32| [center[0] + p[0] * r, center[1] + p[1] * r];
        b.quad(
            [
                point(segment[0], radius + 0.7),
                point(segment[1], radius + 0.7),
                point(segment[1], (radius - 0.7).max(0.0)),
                point(segment[0], (radius - 0.7).max(0.0)),
            ],
            uv,
            color,
        );
    }
}
/// Glyphs such as the inventory ellipsis are deliberately wide and short.
/// Fit their original pixels inside the hit target without stretching them.
/// Renders a single MCPE control using bedrock sprites when loaded or authentic
/// MCPE pixel-art bevel buttons + pixel icons when in the Launcher editor.
pub fn draw_single_mcpe_control(
    tc: &TouchControls,
    b: &mut HudBatch,
    a: &HudAtlas,
    control: Control,
    [x, y, w, h]: [f32; 4],
    color: u32,
    pressed: bool,
) {
    if starling_utility(
        b,
        a,
        control,
        [x, y, w, h],
        pressed,
        (color >> 24) as f32 / 255.,
    ) {
        return;
    }
    let size = w.min(h);
    let cx = x + (w - size) * 0.5;
    let cy = y + (h - size) * 0.5;
    if control == Control::Move {
        if tc.settings.mode == Mode::Dpad {
            let cell = size / 3.0;
            for (dx, dy, name) in [
                (0, -1, "up"),
                (-1, 0, "left"),
                (1, 0, "right"),
                (0, 1, "down"),
            ] {
                fitted_sprite(
                    b,
                    a,
                    &format!("controls/{name}"),
                    [
                        cx + cell * (dx + 1) as f32,
                        cy + cell * (dy + 1) as f32,
                        cell,
                        cell,
                    ],
                    color,
                );
            }
        } else {
            sprite(b, a, "ui/joystick_frame", [cx, cy, size, size], color);
            sprite(
                b,
                a,
                "ui/joystick_knob",
                [cx + size * 0.33, cy + size * 0.33, size * 0.34, size * 0.34],
                color,
            );
        }
        return;
    }
    let bounds = [cx, cy, size, size];
    let themed = match control {
        Control::Chat => Some("chat"),
        Control::Pause => Some("pause"),
        Control::Settings => Some("settings"),
        Control::Debug => Some("debug"),
        Control::Perspective => Some("perspective"),
        _ => None,
    };
    if themed.is_some_and(|name| theme_button(b, a, name, bounds, pressed, color, false)) {
        return;
    }
    let name = match control {
        Control::Sprint => "ui/sprint",
        Control::Attack => "ui/attack",
        Control::Use => "ui/interact",
        Control::Jump if tc.swimming => "controls/waterascend",
        Control::Sneak if tc.swimming => "controls/waterdescend",
        Control::Jump if tc.vertical_movement => "controls/flyingascend",
        Control::Sneak if tc.vertical_movement => "controls/flyingdescend",
        Control::Sneak if tc.mounted => "controls/dismount",
        Control::Jump if tc.settings.mode == Mode::Dpad => "controls/jump_dpad",
        Control::Sneak if tc.settings.mode == Mode::Dpad => "controls/sneak_dpad",
        Control::Jump => "ui/jump",
        Control::Sneak => "ui/sneak",
        Control::Pause => "ui/pause_icon",
        Control::Chat => "ui/chat_icon",
        Control::Debug => "ui/debug_icon",
        Control::Perspective => "ui/perspective_icon",
        Control::Inventory => "ui/more-dots",
        Control::Settings => "ui/gear",
        Control::Offhand => "ui/offhand_icon",
        Control::Shield => "ui/shield_icon",
        Control::Move => "ui/joystick_frame",
        Control::Voice => "ui/mic_icon",
        Control::Zoom => "ui/zoom_icon",
        Control::Waypoints => "ui/waypoints_icon",
        Control::AddWaypoint => "ui/add_waypoint_icon",
        Control::Bridge => "ui/bridge_icon",
        Control::MenuButtons => "ui/more-dots",
    };
    match control {
        Control::Chat if a.sprites.contains_key("gui/bedrock/gui") => {
            region(b, a, "gui", [200.0, 82.0, 18.0, 18.0], bounds, color)
        }
        Control::Debug if a.sprites.contains_key("gui/bedrock/gui") => {
            region(b, a, "gui", [236.0, 82.0, 18.0, 18.0], bounds, color)
        }
        Control::Perspective if a.sprites.contains_key("gui/bedrock/gui") => {
            region(b, a, "gui", [236.0, 46.0, 18.0, 18.0], bounds, color)
        }
        Control::Voice => mic_button(b, a, bounds, tc.voice_muted, color),
        Control::Zoom => zoom_button(b, a, bounds, false, color),
        Control::Waypoints => waypoint_button(b, a, bounds, false, color),
        Control::AddWaypoint => waypoint_button(b, a, bounds, true, color),
        Control::Bridge => bridge_button(b, a, bounds, pressed, color),
        Control::MenuButtons => menu_buttons_box(b, a, [x, y, w, h], color),
        Control::Offhand | Control::Shield => {
            let label = if control == Control::Offhand {
                "Swap"
            } else {
                "Shield"
            };
            text_button(b, a, bounds, label, pressed, color, false);
        }
        Control::Inventory if a.sprites.contains_key("gui/bedrock/ui/joystick_knob") => {
            sprite(b, a, "ui/joystick_knob", bounds, color);
            fitted_sprite(
                b,
                a,
                name,
                [cx + size * 0.2, cy + size * 0.2, size * 0.6, size * 0.6],
                color,
            );
        }
        Control::Pause | Control::Settings => {
            menu_frame(b, a, bounds, color);
            fitted_sprite(
                b,
                a,
                name,
                [cx + size * 0.23, cy + size * 0.23, size * 0.54, size * 0.54],
                color,
            );
        }
        _ => fitted_sprite(
            b,
            a,
            &format!("{name}{}", if pressed { "_pressed" } else { "" }),
            bounds,
            color,
        ),
    }
}

fn scale_alpha(c: u32, opacity: f32) -> u32 {
    let a = ((c >> 24) as f32 * opacity.clamp(0.0, 1.0)).round() as u32;
    (c & 0x00FF_FFFF) | (a << 24)
}

/// Renders a GoyControl Static Button in-game using HudBatch primitives.
#[allow(clippy::too_many_arguments)]
pub fn draw_goy_static_button(
    b: &mut HudBatch,
    a: &HudAtlas,
    [x, y, w, h]: [f32; 4],
    p: &Placement,
    label: &str,
    held: bool,
    toggled: bool,
    opacity: f32,
) {
    let fill_c = if held {
        scale_alpha(p.on_click_color, opacity)
    } else if toggled {
        scale_alpha(p.on_toggle_color, opacity)
    } else {
        scale_alpha(p.button_color, opacity)
    };
    let stroke_c = if held {
        scale_alpha(p.on_click_stroke_color, opacity)
    } else if toggled {
        scale_alpha(p.on_toggle_stroke_color, opacity)
    } else {
        scale_alpha(p.stroke_color, opacity)
    };
    // Flat 2D GoyControl button: no 3D drop shadow pass
    b.fill(a, x, y, w, h, fill_c);
    if p.stroke_size > 0.1 {
        let sm = p.stroke_margin;
        let sx = x - sm;
        let sy = y - sm;
        let sw = (w + sm * 2.0).max(2.0);
        let sh = (h + sm * 2.0).max(2.0);
        let t = (p.stroke_size * 0.75).clamp(1.0, 5.0);
        b.fill(a, sx, sy, sw, t, stroke_c);
        b.fill(a, sx, sy + sh - t, sw, t, stroke_c);
        b.fill(a, sx, sy, t, sh, stroke_c);
        b.fill(a, sx + sw - t, sy, t, sh, stroke_c);
    }
    if !label.is_empty() && a.sprites.contains_key("font/ascii") {
        let width = HudBatch::text_width(a, label);
        let start = b.vertices.len();
        b.text(
            a,
            label,
            x + (w - width) / 2.0,
            y + (h - 8.0) / 2.0,
            rgba(245, 243, 255, (opacity.clamp(0.2, 1.0) * 255.0) as u8),
            true,
        );
        let scale = ((w - 6.0).max(1.0) / width.max(1.0)).min(((h - 6.0).max(1.0) / 8.0).min(1.0));
        b.scale_since(start, x + w / 2.0, y + h / 2.0, scale, scale);
    }
}

fn disc(b: &mut HudBatch, a: &HudAtlas, center: [f32; 2], radius: f32, color: u32) {
    if radius <= 0.5 || (color >> 24) == 0 {
        return;
    }
    let Some(white) = a.sprites.get("horizon/white") else {
        return;
    };
    let uv = [[(white.u0 + white.u1) / 2.0, (white.v0 + white.v1) / 2.0]; 4];
    for segment in circle_points().windows(2) {
        let p0 = [
            center[0] + segment[0][0] * radius,
            center[1] + segment[0][1] * radius,
        ];
        let p1 = [
            center[0] + segment[1][0] * radius,
            center[1] + segment[1][1] * radius,
        ];
        b.quad([center, p0, p1, center], uv, color);
    }
}

/// Renders the GoyControl customizable Joystick (Base analog area + Stick knob) using smooth circular geometry.
pub fn draw_goy_joystick(
    b: &mut HudBatch,
    a: &HudAtlas,
    [x, y, w, h]: [f32; 4],
    js: &JoystickStyle,
    stick_vec: [f32; 2],
) {
    let base_fill = scale_alpha(js.base_color, js.base_opacity);
    let base_stroke = scale_alpha(js.base_stroke_color, js.base_opacity);
    let center = [x + w * 0.5, y + h * 0.5];
    let radius = w.min(h) * 0.5;
    disc(b, a, center, radius, base_fill);
    if js.base_stroke > 0.1 {
        ring(b, a, center, radius, base_stroke);
    }
    let kr = (w.min(h) * js.stick_size.clamp(0.20, 0.85)) * 0.5;
    let kcenter = [
        center[0] + stick_vec[0] * (w * 0.25),
        center[1] - stick_vec[1] * (h * 0.25),
    ];
    let stick_fill = scale_alpha(js.stick_color, js.stick_opacity);
    let stick_stroke = scale_alpha(js.stick_stroke_color, js.stick_opacity);
    disc(b, a, kcenter, kr, stick_fill);
    if js.stick_stroke > 0.1 {
        ring(b, a, kcenter, kr, stick_stroke);
    }
}

fn fitted_sprite(b: &mut HudBatch, a: &HudAtlas, name: &str, [x, y, w, h]: [f32; 4], color: u32) {
    if let Some(rect) = a.sprites.get(&format!("gui/bedrock/{name}")).copied() {
        let scale = (w / rect.w as f32).min(h / rect.h as f32);
        let (width, height) = (rect.w as f32 * scale, rect.h as f32 * scale);
        control_quad(
            b,
            a,
            x + (w - width) / 2.0,
            y + (h - height) / 2.0,
            width,
            height,
            rect,
            color,
        );
    } else {
        // Authentic MCPE classic double-bevel stone plate + pixel-art icon when bedrock atlas is unloaded.
        let alpha = (color >> 24) as u8;
        let bg = rgba(58, 58, 62, (u16::from(alpha) * 185 / 255) as u8);
        let hi = rgba(215, 215, 222, (u16::from(alpha) * 210 / 255) as u8);
        let lo = rgba(28, 28, 32, (u16::from(alpha) * 220 / 255) as u8);
        let fg = rgba(242, 242, 246, alpha);
        let bw = (w.min(h) * 0.065).clamp(1.2, 3.0);
        b.fill(a, x, y, w, h, lo);
        b.fill(
            a,
            x + bw,
            y + bw,
            (w - bw * 2.0).max(1.0),
            (h - bw * 2.0).max(1.0),
            bg,
        );
        b.fill(a, x + bw, y + bw, (w - bw * 2.0).max(1.0), bw, hi);
        b.fill(a, x + bw, y + bw, bw, (h - bw * 2.0).max(1.0), hi);
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let u = w.min(h) * 0.08;
        if name.contains("up") || name.contains("jump") || name.contains("ascend") {
            // Pixel-art upward chevron / arrow
            b.fill(a, cx - u, cy - u * 2.5, u * 2.0, u, fg);
            b.fill(a, cx - u * 2.0, cy - u * 1.5, u * 4.0, u, fg);
            b.fill(a, cx - u * 3.0, cy - u * 0.5, u * 6.0, u, fg);
            b.fill(a, cx - u, cy + u * 0.5, u * 2.0, u * 2.2, fg);
        } else if name.contains("down") || name.contains("descend") {
            b.fill(a, cx - u, cy - u * 2.5, u * 2.0, u * 2.2, fg);
            b.fill(a, cx - u * 3.0, cy - u * 0.3, u * 6.0, u, fg);
            b.fill(a, cx - u * 2.0, cy + u * 0.7, u * 4.0, u, fg);
            b.fill(a, cx - u, cy + u * 1.7, u * 2.0, u, fg);
        } else if name.contains("left") {
            b.fill(a, cx - u * 2.5, cy - u, u, u * 2.0, fg);
            b.fill(a, cx - u * 1.5, cy - u * 2.0, u, u * 4.0, fg);
            b.fill(a, cx - u * 0.5, cy - u * 3.0, u, u * 6.0, fg);
            b.fill(a, cx + u * 0.5, cy - u, u * 2.2, u * 2.0, fg);
        } else if name.contains("right") {
            b.fill(a, cx - u * 2.7, cy - u, u * 2.2, u * 2.0, fg);
            b.fill(a, cx - u * 0.5, cy - u * 3.0, u, u * 6.0, fg);
            b.fill(a, cx + u * 0.5, cy - u * 2.0, u, u * 4.0, fg);
            b.fill(a, cx + u * 1.5, cy - u, u, u * 2.0, fg);
        } else if name.contains("sneak") {
            // MCPE center diamond / sneak icon
            b.fill(a, cx - u, cy - u * 2.2, u * 2.0, u * 4.4, fg);
            b.fill(a, cx - u * 2.2, cy - u, u * 4.4, u * 2.0, fg);
            b.fill(a, cx - u * 0.8, cy - u * 0.8, u * 1.6, u * 1.6, bg);
        } else if name.contains("attack") {
            // MCPE diagonal sword icon
            for step in -2..=2 {
                let sf = step as f32 * u;
                b.fill(
                    a,
                    cx + sf - u * 0.6,
                    cy - sf - u * 0.6,
                    u * 1.3,
                    u * 1.3,
                    fg,
                );
            }
            b.fill(a, cx - u * 2.4, cy + u * 0.4, u * 2.6, u * 0.9, fg);
        } else if name.contains("interact") {
            // MCPE split-crosshair / use icon
            b.fill(a, cx - u * 2.8, cy - u * 0.45, u * 5.6, u * 0.9, fg);
            b.fill(a, cx - u * 0.45, cy - u * 2.8, u * 0.9, u * 5.6, fg);
        } else if name.contains("sprint") {
            // Double forward chevrons
            b.fill(a, cx - u * 2.2, cy - u * 2.0, u * 1.4, u * 4.0, fg);
            b.fill(a, cx + u * 0.4, cy - u * 2.0, u * 1.4, u * 4.0, fg);
        } else if name.contains("more-dots") {
            // 3 inventory ellipsis dots
            for dx in [-2.2, 0.0, 2.2] {
                b.fill(a, cx + dx * u - u * 0.6, cy - u * 0.6, u * 1.2, u * 1.2, fg);
            }
        } else if name.contains("pause") {
            b.fill(a, cx - u * 1.8, cy - u * 2.2, u * 1.2, u * 4.4, fg);
            b.fill(a, cx + u * 0.6, cy - u * 2.2, u * 1.2, u * 4.4, fg);
        } else {
            b.fill(a, cx - u * 1.6, cy - u * 1.6, u * 3.2, u * 3.2, fg);
        }
    }
}
fn region(
    b: &mut HudBatch,
    a: &HudAtlas,
    name: &str,
    [sx, sy, sw, sh]: [f32; 4],
    [x, y, w, h]: [f32; 4],
    color: u32,
) {
    if let Some(mut r) = a.sprites.get(&format!("gui/bedrock/{name}")).copied() {
        let (u, v) = (r.u0, r.v0);
        let (du, dv) = ((r.u1 - u) / r.w as f32, (r.v1 - v) / r.h as f32);
        r.u0 = u + sx * du;
        r.u1 = u + (sx + sw) * du;
        r.v0 = v + sy * dv;
        r.v1 = v + (sy + sh) * dv;
        control_quad(b, a, x, y, w, h, r, color);
    }
}

/// Atlas-wide clamp cannot protect an individual button from adjacent texels.
/// Keep UVs at texel centres and snap both screen edges to physical pixels.
#[allow(clippy::too_many_arguments)]
fn control_quad(
    b: &mut HudBatch,
    a: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mut r: crate::hud::Rect,
    color: u32,
) {
    let half = [0.5 / a.width.max(1) as f32, 0.5 / a.height.max(1) as f32];
    r.u0 += half[0];
    r.u1 -= half[0];
    r.v0 += half[1];
    r.v1 -= half[1];
    let snap = |v: f32| (v * b.scale).round() / b.scale;
    let (left, top, right, bottom) = (snap(x), snap(y), snap(x + w), snap(y + h));
    b.rect_uv(left, top, right - left, bottom - top, r, color);
}

fn line(
    b: &mut crate::hud::HudBatch,
    a: &crate::hud::HudAtlas,
    p: [f32; 2],
    q: [f32; 2],
    color: u32,
) {
    let steps = (q[0] - p[0]).abs().max((q[1] - p[1]).abs()).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        b.fill(
            a,
            p[0] + (q[0] - p[0]) * t - 0.7,
            p[1] + (q[1] - p[1]) * t - 0.7,
            1.4,
            1.4,
            color,
        );
    }
}
/// Starling utility plates, with monochrome glyphs matching the other controls.
/// Horizon PE: two entries of the layout for the menu buttons are the same place to the player:
/// the editor writes back what it read, rounded a little in its own way.
fn same_place(a: &layout::Placement, b: &layout::Placement) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() < 1e-4;
    near(a.center[0], b.center[0])
        && near(a.center[1], b.center[1])
        && near(a.size, b.size)
        && near(a.opacity, b.opacity)
        && near(a.width_ratio, b.width_ratio)
        && near(a.height_ratio, b.height_ratio)
        && a.visible_in_game == b.visible_in_game
        && a.visible_in_menu == b.visible_in_menu
}

/// Horizon PE: the menu buttons in the editor: the "H" and the "..." as the game draws them, side
/// by side in the box they stand in (the game's own two, 33 and 33 GUI pixels with 3 between).
fn menu_buttons_box(b: &mut HudBatch, a: &HudAtlas, [x, y, w, h]: [f32; 4], color: u32) {
    let each = w * 33.0 / 69.0;
    text_button(b, a, [x, y, each, h], "H", false, color, false);
    text_button(b, a, [x + w - each, y, each, h], "...", false, color, false);
}

fn starling_utility(
    b: &mut HudBatch,
    a: &HudAtlas,
    c: Control,
    rect: [f32; 4],
    pressed: bool,
    opacity: f32,
) -> bool {
    let name = match c {
        Control::Pause => "pause",
        Control::Inventory => "inventory",
        Control::Settings => "settings",
        _ => return false,
    };
    let suffix = if pressed { "_pressed" } else { "" };
    let key = format!("starling:android-controls/{name}{suffix}");
    if !a.sprites.contains_key(&key) {
        return false;
    }
    crate::ui::sprite_sized(
        b,
        a,
        &key,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        rgba(255, 255, 255, (opacity.clamp(0., 1.) * 255.) as u8),
    );
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn joystick_active_zones_mirror_with_left_handed_layouts() {
        for (area, start) in [
            (JoystickMoveArea::MidBottomLeft, [0.25, 0.42]),
            (JoystickMoveArea::RightSideAnywhere, [0.70, 0.20]),
            (JoystickMoveArea::FollowFinger, [0.25, 0.42]),
        ] {
            for left_handed in [false, true] {
                let mut touch = TouchControls::default();
                touch.viewport(1920, 1080);
                touch.settings.control_style = ControlStyle::GoyControl;
                touch.settings.mode = Mode::Crosshair;
                touch.settings.left_handed = left_handed;
                touch.settings.joystick_style.move_area = area;
                let x = if left_handed {
                    1.0 - start[0]
                } else {
                    start[0]
                };
                touch.update(1, [x, start[1]], true, false);
                touch.update(1, [x + 0.05, start[1]], false, false);
                assert!(
                    touch.poll_state().left[0] > 0.0,
                    "{area:?}, left_handed={left_handed}"
                );
                touch.update(1, [x + 0.05, start[1]], false, true);
                assert_eq!(touch.poll_state().left, [0.0; 2]);
            }
        }
    }

    #[test]
    fn factory_swap_stays_beside_inventory_without_covering_action_buttons() {
        for (w, h) in [(2560, 1600), (2400, 1080), (1080, 2400), (240, 320)] {
            for left_handed in [false, true] {
                for mode in Mode::ALL {
                    let mut touch = TouchControls::default();
                    touch.viewport(w, h);
                    touch.settings.left_handed = left_handed;
                    touch.settings.mode = mode;
                    let swap = touch.placement(Control::Offhand).rect(touch.aspect());
                    for control in [
                        Control::Inventory,
                        Control::Sprint,
                        Control::Sneak,
                        Control::Jump,
                    ] {
                        let other = touch.placement(control).rect(touch.aspect());
                        let overlaps = swap[0] < other[0] + other[2]
                            && other[0] < swap[0] + swap[2]
                            && swap[1] < other[1] + other[3]
                            && other[1] < swap[1] + swap[3];
                        assert!(!overlaps, "{w}x{h}, {left_handed}, {mode:?}: {control:?}");
                    }
                    touch.settings.layouts[mode.index()][Control::Offhand as usize].center =
                        [0.55, 0.43];
                    let custom = touch.placement(Control::Offhand).center;
                    assert!((custom[0] - if left_handed { 0.45 } else { 0.55 }).abs() < 0.0001);
                    assert_eq!(custom[1], 0.43);
                }
            }
        }
    }
    #[test]
    fn dynamic_area_follows_the_configured_width_and_height() {
        let mut t = TouchControls::default();
        t.settings.dynamic_area_x = 0.25;
        t.settings.dynamic_area_y = 0.5;
        let area = t.dynamic_area();
        assert_eq!([area[0], area[2], area[3]], [0.0, 0.25, 0.5]);
        let move_y = t.placement(Control::Move).center[1];
        let expected_y = (move_y - 0.25).clamp(0.0, 0.5);
        assert!((area[1] - expected_y).abs() < 1e-4);
        // The height is centred on the movement control, so a touch far above
        // it stays a camera gesture.
        t.settings.dynamic_joystick = true;
        t.update(1, [0.1, 0.05], true, false);
        assert!(matches!(t.fingers[&1].0, Role::Look { .. }));
        t.update(1, [0.1, 0.05], false, true);
        t.update(2, [0.1, move_y], true, false);
        assert!(matches!(t.fingers[&2].0, Role::Move(_)));
        // Y saturates at the surface edges instead of leaving the screen.
        t.settings.dynamic_area_y = 1.0;
        t.settings.left_handed = true;
        let area = t.dynamic_area();
        assert_eq!([area[0], area[1], area[3]], [0.75, 0.0, 1.0]);
    }

    #[test]
    fn dynamic_joystick_spawns_only_in_the_movement_strip_and_locks_its_frame() {
        let mut t = TouchControls::default();
        t.settings.dynamic_joystick = true;
        // Outside the movement-side quarter this stays a camera gesture.
        t.update(1, [0.5, 0.5], true, false);
        assert!(matches!(t.fingers[&1].0, Role::Look { .. }));
        t.update(1, [0.5, 0.5], false, true);
        // Inside it, the frame is where the finger first landed.
        t.update(2, [0.12, 0.6], true, false);
        assert!(
            matches!(t.fingers[&2].0, Role::Move(a) if (a[0] - 0.12).abs() < 1e-4 && (a[1] - 0.6).abs() < 1e-4)
        );
        t.update(2, [0.20, 0.6], false, false);
        assert!(matches!(t.fingers[&2].0, Role::Move(a) if (a[0] - 0.12).abs() < 1e-4));
        assert!(t.state().left[0] > 0.0);
        // Right-handed layouts use the same strip on the other side.
        t.settings.left_handed = true;
        t.settings.mode = Mode::Crosshair;
        t.update(2, [0.20, 0.6], false, true);
        t.update(3, [0.80, 0.6], true, false);
        assert!(matches!(t.fingers[&3].0, Role::Move(_)));
    }

    #[test]
    fn dynamic_joystick_respects_hidden_controls_and_has_no_fixed_hitbox() {
        let mut t = TouchControls::default();
        t.settings.dynamic_joystick = true;
        t.settings.dynamic_area_x = 0.05;
        let home = t.placement(Control::Move).center;
        t.update(1, home, true, false);
        assert!(matches!(t.fingers[&1].0, Role::Look { .. }));
        t.clear();

        // The edge strip participates in the same hit test as the other controls.
        let edge = [0.025, 0.5];
        assert_eq!(t.control_at(edge), Some(Control::Move));
        t.update(2, edge, true, false);
        assert!(matches!(t.fingers[&2].0, Role::Move(_)));
        // A second finger cannot steal the movement anchor.
        t.update(3, [0.03, 0.6], true, false);
        assert!(matches!(t.fingers[&3].0, Role::Look { .. }));
        t.update(2, [0.05, 0.5], false, false);
        assert!(t.state().left[0] > 0.0);
        t.update(2, [0.05, 0.5], false, true);
        assert_eq!(t.state().left, [0.0; 2]);
        t.clear();

        t.settings.button_visibility[Control::Move as usize] = 2;
        t.update(4, edge, true, false);
        assert!(matches!(t.fingers[&4].0, Role::Look { .. }));
        t.clear();
        t.settings.button_visibility[Control::Move as usize] = 0;
        t.settings.dynamic_area_x = 0.0;
        t.update(5, [0.0, 0.5], true, false);
        assert!(matches!(t.fingers[&5].0, Role::Look { .. }));
    }

    #[test]
    fn dynamic_joystick_keeps_fixed_and_dpad_controls_and_button_priority() {
        let mut t = TouchControls::default();
        t.settings.dynamic_joystick = false;
        t.settings.joystick_style.move_area = JoystickMoveArea::AbsoluteFixed;
        let home = t.placement(Control::Move).center;
        let start = [home[0] + 0.01, home[1]];
        t.update(1, start, true, false);
        assert!(matches!(t.fingers[&1].0, Role::Move(anchor) if anchor == home));
        t.clear();

        t.settings.dynamic_joystick = true;
        t.settings.joystick_style.move_area = JoystickMoveArea::FollowFinger;
        t.settings.mode = Mode::Dpad;
        let home = t.placement(Control::Move).center;
        let up = [home[0], home[1] - t.placement(Control::Move).size / 3.0];
        t.update(2, up, true, false);
        assert!(matches!(t.fingers[&2].0, Role::Move(anchor) if anchor == home));
        t.clear();

        t.settings.mode = Mode::Crosshair;
        t.settings.dynamic_area_x = 1.0;
        let jump = t.placement(Control::Jump).center;
        t.update(3, jump, true, false);
        assert!(t.state().held(Button::South));
        assert!(
            !t.fingers
                .values()
                .any(|(role, _)| matches!(role, Role::Move(_)))
        );
    }

    #[test]
    fn camera_calibration_uses_physical_distance_on_both_axes() {
        let mut settings = Settings::default();
        for (w, h) in [(2400, 1080), (1080, 2400)] {
            let turn = camera_delta([100.0 / w as f32, 100.0 / h as f32], w, h, &settings);
            assert!((turn[0] - turn[1]).abs() < 0.0001);
            settings.sensitivity_vertical = 0.5;
            let tuned = camera_delta([100.0 / w as f32, 100.0 / h as f32], w, h, &settings);
            assert!((tuned[0] - tuned[1] * 2.0).abs() < 0.0001);
            settings.sensitivity_vertical = 1.0;
        }
    }

    #[test]
    fn surface_tools_tap_but_projectiles_keep_hold_use_and_center_aim() {
        for id in [
            "bone_meal",
            "flint_and_steel",
            "fire_charge",
            "water_bucket",
            "honeycomb",
        ] {
            assert!(item_uses_on_tap(&format!("minecraft:{id}")));
        }
        for id in [
            "bow",
            "crossbow",
            "snowball",
            "egg",
            "wind_charge",
            "trident",
        ] {
            let id = format!("minecraft:{id}");
            assert!(!item_uses_on_tap(&id));
            assert!(projectile_crosshair(&id));
        }
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        assert!(!projectile_crosshair("minecraft:firework_rocket"));
        t.projectile_crosshair = true;
        t.hold_uses_item = true;
        t.update(1, [0.6, 0.4], true, false);
        t.update(1, [0.6, 0.4], false, true);
        t.poll_state();
        assert_eq!(t.aim, Some([0.5, 0.5]));
        assert_eq!(t.take_tap(), Some(true));
    }

    #[test]
    fn new_buttons_preserve_old_layouts_and_release_shield() {
        let settings = Settings::default();
        let mut old = serde_json::to_value(&settings).unwrap();
        for row in old["layouts"].as_array_mut().unwrap() {
            row.as_array_mut().unwrap().truncate(12);
        }
        old["button_visibility"]
            .as_array_mut()
            .unwrap()
            .truncate(12);
        old["layouts"][0][0]["center"] = serde_json::json!([0.2, 0.7]);
        let restored: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(restored.layouts[0][0].center, [0.2, 0.7]);
        assert!(!restored.offhand_button);
        // Horizon PE: a file from before the hotbar magnifier's switch: it stays on.
        assert!(restored.hotbar_magnifier);
        let mut t = TouchControls::default();
        assert!(!t.visible(Control::Offhand));
        t.settings.offhand_button = true;
        let p = t.placement(Control::Offhand).center;
        t.update(1, p, true, false);
        assert_eq!(
            t.key_events(),
            [
                ("action:key.swapOffhand".into(), true),
                ("action:key.swapOffhand".into(), false)
            ]
        );
        t.clear();
        t.settings.mode = Mode::Tap;
        t.settings.shield_button = true;
        t.shield_available = true;
        let p = t.placement(Control::Shield).center;
        t.update(2, p, true, false);
        assert!(t.shield_held());
        t.update(2, [0.5, 0.4], false, false);
        assert!(t.shield_held());
        assert!(t.poll_state().triggers[0] > 0.0);
        t.update(2, [0.5, 0.4], false, true);
        assert!(!t.shield_held());
        assert_eq!(t.poll_state().triggers[0], 0.0);
    }

    #[test]
    fn shield_uses_the_existing_use_button_in_aim_layouts() {
        let mut t = TouchControls {
            shield_available: true,
            ..Default::default()
        };
        assert!(!t.visible(Control::Shield));
        let p = t.placement(Control::Use).center;
        t.update(1, p, true, false);
        assert!(t.poll_state().triggers[0] > 0.0);
        t.update(1, p, false, true);
        assert_eq!(t.poll_state().triggers[0], 0.0);

        for mode in [Mode::Tap, Mode::Dpad] {
            t.clear();
            t.settings.mode = mode;
            assert!(t.visible(Control::Shield));
            let p = t.placement(Control::Shield).center;
            t.update(2, p, true, false);
            assert!(t.shield_held());
            assert!(t.poll_state().triggers[0] > 0.0);
            t.update(2, p, false, true);
            assert!(!t.shield_held());

            t.force_crosshair = true;
            assert!(!t.visible(Control::Shield));
            t.force_crosshair = false;
            t.settings.shield_button = false;
            assert!(!t.visible(Control::Shield));
            t.settings.shield_button = true;
        }
        // A player hiding the normal use button can retain the dedicated shield button.
        t.settings.mode = Mode::Crosshair;
        t.settings.button_visibility[Control::Use as usize] = 2;
        assert!(t.visible(Control::Shield));
    }

    #[test]
    fn entity_placement_taps_do_not_change_consumption_and_throwing_holds() {
        for id in [
            "oak_boat",
            "oak_chest_boat",
            "bamboo_raft",
            "bamboo_chest_raft",
            "villager_spawn_egg",
            "minecart",
            "chest_minecart",
            "armor_stand",
            "item_frame",
            "painting",
            "end_crystal",
        ] {
            assert!(
                item_places_entity_on_tap(&format!("minecraft:{id}")),
                "{id}"
            );
        }
        for id in [
            "egg",
            "snowball",
            "wind_charge",
            "firework_rocket",
            "fishing_rod",
            "apple",
            "wheat_seeds",
            "diamond_helmet",
            "bow",
        ] {
            assert!(
                !item_places_entity_on_tap(&format!("minecraft:{id}")),
                "{id}"
            );
        }
        assert!(!item_places_entity_on_tap("example:spell_boat"));
    }

    #[test]
    fn world_taps_never_press_attack_or_use_and_remember_the_original_item() {
        for (mode, split) in [
            (Mode::Tap, false),
            (Mode::Dpad, false),
            (Mode::Crosshair, false),
            (Mode::Dpad, true),
        ] {
            for held_use in [false, true] {
                let mut t = TouchControls::default();
                t.settings.mode = mode;
                t.settings.split_controls = split;
                t.settings.crosshair_gestures = true;
                t.hold_uses_item = held_use;
                t.update(1, [0.6, 0.4], true, false);
                t.hold_uses_item = !held_use;
                t.update(1, [0.6, 0.4], false, true);
                assert_eq!(t.poll_state().triggers, [0.0; 2]);
                assert_eq!(t.take_tap(), Some(held_use));
                assert_eq!(t.take_tap(), None);
                t.update(2, [0.6, 0.4], true, false);
                t.update(2, [0.6, 0.4], false, true);
                t.clear();
                assert_eq!(t.take_tap(), None);
            }
        }
    }
    #[test]
    fn sprint_toggle_survives_finger_release_and_clears_on_focus_loss() {
        let mut t = TouchControls {
            aspect: 16.0 / 9.0,
            ..Default::default()
        };
        t.settings.sprint_toggle = true;
        let point = t.placement(Control::Sprint).center;
        t.update(1, point, true, false);
        t.update(1, point, false, true);
        assert!(t.poll_state().held(Button::LeftStick));
        t.update(2, point, true, false);
        t.update(2, point, false, true);
        assert!(!t.poll_state().held(Button::LeftStick));
        t.update(3, point, true, false);
        t.clear();
        assert!(!t.poll_state().held(Button::LeftStick));
        t.settings.sprint_toggle = false;
        t.update(4, point, true, false);
        assert!(t.poll_state().held(Button::LeftStick));
        t.update(4, point, false, true);
        assert!(!t.poll_state().held(Button::LeftStick));
    }
    /// Horizon PE: a finger that ended where the controls did not hear it (a screen, the hub, a
    /// hotbar slide took the end) is let go of all the same: the Attack button it held and the
    /// hold on the world it made, which breaks blocks, stop; another finger's stay as they are.
    #[test]
    fn a_finger_that_ended_elsewhere_is_let_go_of() {
        let mut touch = TouchControls::default();
        touch.settings.mode = Mode::Tap;
        touch.settings.split_controls = false;
        let long_ago = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
        let on_world = [0.88, 0.2];
        touch
            .fingers
            .insert(1, (Role::Button(Button::RightTrigger), [0.9, 0.8]));
        touch.fingers.insert(
            2,
            (
                Role::Look {
                    start: on_world,
                    since: long_ago,
                    dragged: false,
                    held_use: false,
                    committed: false,
                },
                on_world,
            ),
        );
        assert!(touch.attack_button_held());
        assert_eq!(touch.poll_state().triggers[1], 1.0);
        // The Attack finger's end goes to something else: the button is let go of, and the
        // other finger's hold on the world goes on.
        touch.release_pointer(1);
        assert!(!touch.attack_button_held());
        assert_eq!(touch.poll_state().triggers[1], 1.0, "the hold on the world");
        // Then that finger's: nothing is held.
        touch.release_pointer(2);
        assert_eq!(touch.poll_state().triggers, [0.0; 2]);
        assert!(!touch.holding && touch.fingers.is_empty());
        // A finger the controls never had, or already let go of: nothing to do.
        touch.release_pointer(2);
        touch.release_pointer(9);
        assert!(touch.fingers.is_empty());
    }

    #[test]
    fn global_button_scale_changes_hit_geometry_without_rewriting_saved_layouts() {
        let mut touch = TouchControls::default();
        touch.viewport(1920, 1080);
        let before = touch.placement(Control::Jump);
        let stored = touch.settings.placement(Control::Jump).size;
        touch.settings.button_scale = 1.5;
        let after = touch.placement(Control::Jump);
        assert!((after.size - before.size * 1.5).abs() < 0.00001);
        assert_eq!(touch.settings.placement(Control::Jump).size, stored);
        touch.settings.button_scale = f32::NAN;
        touch.settings.sanitize();
        assert_eq!(touch.settings.button_scale, 1.0);
    }

    #[test]
    fn controls_keep_out_of_the_camera_cutout_and_stay_put_without_one() {
        let mut touch = TouchControls::default();
        touch.viewport(2400, 1080);
        let rects = |t: &TouchControls| -> Vec<[f32; 4]> {
            Control::ALL
                .iter()
                .map(|c| t.placement(*c).rect(t.aspect()))
                .collect()
        };
        let before = rects(&touch);
        // No cutout: every control where it was.
        touch.safe_insets(2400, 1080, [0; 4]);
        assert_eq!(rects(&touch), before);
        // A 200 pixel strip on the left: the joystick moves out to its edge, Jump stays.
        let strip = 200.0 / 2400.0;
        touch.safe_insets(2400, 1080, [200, 0, 0, 0]);
        let joystick = touch.placement(Control::Move).rect(touch.aspect());
        assert!((joystick[0] - strip).abs() < 1e-5, "{joystick:?}");
        assert_eq!(
            touch.placement(Control::Jump).rect(touch.aspect()),
            before[Control::Jump as usize]
        );
        // The player's own buttons too.
        let mut button = CustomButton::new("key.keyboard.unknown".into(), 0);
        button.layouts = [layout::Placement::new(0.02, 0.5, 0.105); 3];
        touch.settings.custom_buttons.push(button);
        let custom = touch.custom_placement(0).rect(touch.aspect());
        assert!((custom[0] - strip).abs() < 1e-5, "{custom:?}");
        // The phone turned over, the strip on the right: Jump moves in, the joystick goes back.
        touch.safe_insets(2400, 1080, [0, 0, 200, 0]);
        let jump = touch.placement(Control::Jump).rect(touch.aspect());
        assert!((jump[0] + jump[2] - (1.0 - strip)).abs() < 1e-5, "{jump:?}");
        assert_eq!(
            touch.placement(Control::Move).rect(touch.aspect()),
            before[Control::Move as usize]
        );
        // With the setting off nothing moves.
        touch.settings.avoid_cutout = false;
        touch.settings.custom_buttons.clear();
        assert_eq!(rects(&touch), before);
    }

    #[test]
    fn oversized_controls_can_be_dragged_on_narrow_portrait_surfaces() {
        let mut touch = TouchControls {
            aspect: 0.4,
            ..Default::default()
        };
        touch.settings.layouts[0][Control::Move as usize].size = 0.45;
        touch.open_editor();
        let center = touch.placement(Control::Move).center;
        touch.edit_touch(77, center, true, false);
        assert_eq!(touch.editor.as_ref().unwrap().selected, Some(Control::Move));
        touch.edit_touch(77, [0.95, 0.95], false, false);
        let [x, y, w, h] = touch.placement(Control::Move).rect(touch.aspect());
        assert!(x >= 0.0 && y >= 0.0 && x + w <= 1.0001 && y + h <= 1.0001);
        touch.cancel_editor();
    }
    #[test]
    fn portrait_factory_shortcuts_do_not_overlap_and_margins_do_not_move_controls() {
        let mut touch = TouchControls::default();
        touch.viewport(480, 854);
        let controls = [
            Control::Debug,
            Control::Chat,
            Control::Pause,
            Control::Settings,
            Control::Perspective,
        ];
        let rects: Vec<_> = controls
            .iter()
            .map(|c| touch.placement(*c).rect(touch.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0]);
        }
        touch.settings.horizontal_margin = 0.12;
        touch.settings.vertical_margin = 0.12;
        assert_eq!(
            rects,
            controls
                .iter()
                .map(|c| touch.placement(*c).rect(touch.aspect()))
                .collect::<Vec<_>>()
        );
        touch.settings.layouts[0][Control::Chat as usize].center = [0.25, 0.2];
        assert_eq!(touch.placement(Control::Chat).center, [0.25, 0.2]);
    }

    use super::*;
    #[test]
    fn editor_add_row_creates_a_button_without_closing_the_editor() {
        let mut touch = TouchControls::default();
        touch.viewport(1920, 1080);
        touch.open_editor();
        assert!(!touch.edit_touch(1, [0.15, 0.165], true, true));
        assert!(!touch.edit_touch(2, [0.5, 0.875], true, true));
        assert!(touch.editor.is_some());
        assert_eq!(touch.settings.custom_buttons.len(), 1);
        assert_eq!(touch.settings.custom_buttons[0].key, "key.keyboard.unknown");
        touch.cancel_editor();
        assert!(touch.settings.custom_buttons.is_empty());
    }

    #[test]
    fn keypad_utility_overlay_keeps_buttons_without_movement_targets() {
        let mut t = TouchControls::default();
        t.viewport(1920, 1080);
        t.auxiliary_only = true;
        assert!(!t.visible(Control::Move));
        assert!(!t.visible(Control::Jump));
        assert!(t.visible(Control::Debug));
        let at = t.placement(Control::Debug).center;
        assert!(t.auxiliary_at(at));
        t.update(77, at, true, false);
        assert!(t.debug_requested);
        t.update(77, at, false, true);
        assert!(!t.owns_pointer(77));
    }
    #[test]
    fn attack_gauge_survives_tap_modes_and_respects_off() {
        assert_eq!(attack_indicator(0, false), 0);
        assert_eq!(attack_indicator(1, false), 2);
        assert_eq!(attack_indicator(1, true), 1);
        assert_eq!(attack_indicator(2, false), 2);
    }
    #[test]
    fn shortcuts_consume_their_finger_and_preserve_movement() {
        let mut touch = TouchControls::default();
        touch.update(1, [0.13, 0.76], true, false);
        touch.update(1, [0.13, 0.68], false, false);
        let moving = touch.poll_state().left;
        assert_ne!(moving, [0.0; 2]);
        for (id, control) in [(2, Control::Debug), (3, Control::Perspective)] {
            let point = touch.settings.placement(control).center;
            touch.update(id, point, true, false);
            assert!(matches!(touch.fingers[&id].0, Role::Ignore));
            assert_eq!(touch.poll_state().left, moving);
            assert_eq!(touch.poll_state().triggers, [0.0; 2]);
            touch.update(id, point, false, true);
        }
        assert!(touch.debug_requested && touch.perspective_requested);
        touch.clear();
        assert!(!touch.debug_requested && !touch.perspective_requested);
    }
    /// Horizon PE: the Bridge button: hidden until "Bridge button" is on, then the top row's
    /// last (out of the way of a thumb looking around) and clear of every other button, a tap
    /// asks for it and is nothing else's, a thumb steering from Use turns nothing while bridging
    /// (a swipe to look still does), and layouts saved before it load whole, with it hidden at
    /// its place; one saved at its first place moves to the top row.
    #[test]
    fn the_bridge_button_is_hidden_until_wanted_and_holds_the_view_while_on() {
        let mut touch = TouchControls::default();
        touch.viewport(2532, 1170);
        assert!(!touch.visible(Control::Bridge));
        let point = touch.placement(Control::Bridge).center;
        touch.update(1, point, true, false);
        touch.update(1, point, false, true);
        assert!(!touch.bridge_requested, "a hidden button takes no tap");
        touch.clear();
        touch.settings.bridge_button = true;
        assert!(touch.visible(Control::Bridge));
        // On a phone, an iPad and a phone held upright, either hand, with and without the
        // buttons that show only at times (the microphone, a zoom and a waypoint mod's), in each
        // mode: in the top strip, the row's last, and clear of every other button shown.
        for (width, height) in [(2532, 1170), (2048, 1536), (1170, 2532)] {
            touch.viewport(width, height);
            for left_handed in [false, true] {
                touch.settings.left_handed = left_handed;
                for extras in [false, true] {
                    touch.voice_in_app = extras;
                    touch.voice_available = extras;
                    touch.zoom_in_app = extras;
                    touch.zoom_available = extras;
                    touch.waypoints_in_app = extras;
                    touch.waypoints_available = extras;
                    for mode in [Mode::Crosshair, Mode::Tap, Mode::Dpad] {
                        touch.settings.mode = mode;
                        let what = format!(
                            "{width}x{height}, left-handed {left_handed}, extras {extras}, {mode:?}"
                        );
                        let bridge = touch.placement(Control::Bridge).rect(touch.aspect());
                        assert!(
                            bridge[0] >= 0.0
                                && bridge[0] + bridge[2] <= 1.0
                                && bridge[1] >= 0.0
                                && bridge[1] + bridge[3] <= 0.1,
                            "{what}: {bridge:?}"
                        );
                        for c in Control::ALL {
                            if c == Control::Bridge || c == Control::Move || !touch.visible(c) {
                                continue;
                            }
                            let r = touch.placement(c).rect(touch.aspect());
                            let apart = bridge[0] + bridge[2] <= r[0]
                                || r[0] + r[2] <= bridge[0]
                                || bridge[1] + bridge[3] <= r[1]
                                || r[1] + r[3] <= bridge[1];
                            assert!(apart, "{what}: {c:?} {r:?} and the Bridge {bridge:?}");
                            if TOP_ROW.iter().any(|(row, _)| *row == c) {
                                let last = if left_handed {
                                    bridge[0] + bridge[2] <= r[0]
                                } else {
                                    r[0] + r[2] <= bridge[0]
                                };
                                assert!(last, "{what}: {c:?} {r:?} after the Bridge {bridge:?}");
                            }
                        }
                    }
                    touch.settings.mode = Mode::Crosshair;
                    // On a phone, the row's own step from the last button shown before it.
                    if (width, height) == (2532, 1170) {
                        let before = if extras {
                            Control::AddWaypoint
                        } else {
                            Control::Perspective
                        };
                        let gap = touch.placement(Control::Bridge).center[0]
                            - touch.placement(before).center[0];
                        let step = if left_handed { -0.04 } else { 0.04 };
                        assert!((gap - step).abs() < 1e-5, "{width}x{height}: {gap}");
                    }
                }
            }
        }
        touch.viewport(2532, 1170);
        touch.settings.left_handed = false;
        (touch.voice_in_app, touch.voice_available) = (false, false);
        (touch.zoom_in_app, touch.zoom_available) = (false, false);
        (touch.waypoints_in_app, touch.waypoints_available) = (false, false);
        // A place the player gave it is kept.
        touch.settings.layouts[0][Control::Bridge as usize].center = [0.3, 0.3];
        assert_eq!(touch.placement(Control::Bridge).center, [0.3, 0.3]);
        touch.settings.layouts[0][Control::Bridge as usize].center = [0.70, 0.055];
        let point = touch.placement(Control::Bridge).center;
        assert_eq!(point[1], 0.055);
        // A tap asks for it and is nothing else's.
        touch.update(1, point, true, false);
        assert!(matches!(touch.fingers[&1].0, Role::Ignore));
        touch.update(1, point, false, true);
        assert!(touch.bridge_requested);
        assert_eq!(touch.poll_state().triggers, [0.0; 2]);
        touch.clear();
        assert!(!touch.bridge_requested);
        // Bridging: a thumb sliding on Use turns nothing; a swipe to look turns as ever.
        touch.settings.attack_button_look = true;
        let use_at = touch.placement(Control::Use).center;
        let look_at = [0.55, 0.4];
        for bridging in [false, true] {
            touch.bridge_on = bridging;
            touch.update(2, use_at, true, false);
            let slid = touch.update(2, [use_at[0] - 0.05, use_at[1]], false, false);
            assert_eq!(slid == [0.0; 2], bridging, "{bridging}: {slid:?}");
            touch.update(2, [use_at[0] - 0.05, use_at[1]], false, true);
            touch.update(3, look_at, true, false);
            let swiped = touch.update(3, [look_at[0] + 0.05, look_at[1]], false, false);
            assert_ne!(swiped, [0.0; 2], "{bridging}");
            touch.update(3, [look_at[0] + 0.05, look_at[1]], false, true);
            touch.clear();
        }
        // A file saved with the eighteen before it: all kept, it hidden at its own place.
        let settings = Settings::default();
        let mut old = serde_json::to_value(&settings).unwrap();
        for row in old["layouts"].as_array_mut().unwrap() {
            row.as_array_mut().unwrap().truncate(18);
        }
        old["button_visibility"]
            .as_array_mut()
            .unwrap()
            .truncate(18);
        old.as_object_mut().unwrap().remove("bridge_button");
        let restored: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(restored.layouts, settings.layouts);
        assert!(!restored.bridge_button);
        assert!(!restored.visible(Control::Bridge));
        // A file from 1.1.3's first test apps, the Bridge button at its first place over the
        // Attack button: it moves to the top row, the rest of it as saved; one the player
        // placed elsewhere stays.
        let mut first = Settings::default();
        for row in &mut first.layouts {
            row[Control::Bridge as usize].center = [0.80, 0.45];
            row[Control::Bridge as usize].size = 0.105;
            row[Control::Bridge as usize].opacity = 0.4;
        }
        first.layouts[1][Control::Bridge as usize].center = [0.33, 0.5];
        let restored: Settings =
            serde_json::from_value(serde_json::to_value(&first).unwrap()).unwrap();
        for row in [0, 2] {
            let bridge = restored.layouts[row][Control::Bridge as usize];
            assert_eq!(bridge.center, [0.70, 0.055]);
            assert_eq!(bridge.size, 0.075);
            assert_eq!(bridge.opacity, 0.4);
        }
        assert_eq!(
            restored.layouts[1][Control::Bridge as usize].center,
            [0.33, 0.5]
        );
    }
    /// Voice chat's microphone: the leftmost of the top row, there only while voice chat is on
    /// (and in the editor), a tap asks for the microphone, and layouts saved before it load
    /// whole with it at its place.
    #[test]
    fn the_microphone_button_is_leftmost_shown_with_voice_chat_and_added_to_old_layouts() {
        let mut touch = TouchControls::default();
        // An app with voice chat (the Shared Worlds editions').
        touch.voice_in_app = true;
        touch.viewport(2532, 1170);
        let top = [
            Control::Voice,
            Control::Debug,
            Control::Chat,
            Control::Pause,
            Control::Settings,
            Control::Perspective,
        ];
        // Off: not there, and a tap where it would be isn't its.
        assert!(!touch.visible(Control::Voice) && touch.voice_muted);
        let point = touch.settings.placement(Control::Voice).center;
        touch.update(1, point, true, false);
        touch.update(1, point, false, true);
        assert!(!touch.voice_requested);
        touch.clear();
        // On: there, left of all the others of its row, the same size, and none overlap.
        touch.voice_available = true;
        assert!(touch.visible(Control::Voice));
        let rects: Vec<_> = top
            .iter()
            .map(|c| touch.placement(*c).rect(touch.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] <= pair[1][0] + 0.0001, "{rects:?}");
            assert_eq!(pair[0][1], pair[1][1]);
            assert_eq!(pair[0][3], pair[1][3]);
        }
        assert!(rects[0][0] >= 0.0);
        // A tap asks for the microphone and is nothing else's.
        touch.update(1, point, true, false);
        assert!(matches!(touch.fingers[&1].0, Role::Ignore));
        touch.update(1, point, false, true);
        assert!(touch.voice_requested);
        assert_eq!(touch.poll_state().triggers, [0.0; 2]);
        touch.clear();
        assert!(!touch.voice_requested);
        // Hidden by the player in the editor's list: hidden, voice chat or not.
        touch.settings.button_visibility[Control::Voice as usize] = 2;
        assert!(!touch.visible(Control::Voice));
        touch.settings.button_visibility[Control::Voice as usize] = 0;
        // With a keypad's profile it stays, as the other shortcuts do.
        touch.auxiliary_only = true;
        assert!(touch.visible(Control::Voice) && !touch.visible(Control::Jump));
        touch.auxiliary_only = false;
        // The editor shows it to be placed whether voice chat is on or not.
        touch.voice_available = false;
        touch.open_editor();
        assert!(touch.visible(Control::Voice));
        assert!(touch.palette().contains(&Control::Voice));
        // An app without voice chat has no microphone, in the editor neither: on or not.
        touch.voice_in_app = false;
        touch.voice_available = true;
        assert!(!touch.visible(Control::Voice));
        assert!(!touch.palette().contains(&Control::Voice));
        touch.cancel_editor();
        assert!(!touch.visible(Control::Voice));
        // A phone held upright: six across, none overlapping, all on the screen; without the
        // microphone the five are where they were.
        let mut tall = TouchControls::default();
        tall.voice_in_app = true;
        tall.viewport(480, 854);
        let five: Vec<_> = top[1..]
            .iter()
            .map(|c| tall.placement(*c).center[0])
            .collect();
        assert_eq!(five, [0.18, 0.34, 0.50, 0.66, 0.82]);
        tall.voice_available = true;
        let rects: Vec<_> = top
            .iter()
            .map(|c| tall.placement(*c).rect(tall.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0], "{rects:?}");
        }
        assert!(
            rects[0][0] >= 0.0 && rects[5][0] + rects[5][2] <= 1.0,
            "{rects:?}"
        );
        // An iPad, nearer square: the row spreads from its middle, apart and on the screen;
        // a 16:9 screen's row is where it always was.
        let mut pad = TouchControls::default();
        pad.voice_in_app = true;
        pad.viewport(2048, 1536);
        pad.voice_available = true;
        let rects: Vec<_> = top
            .iter()
            .map(|c| pad.placement(*c).rect(pad.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0], "{rects:?}");
        }
        assert!(
            rects[0][0] >= 0.0 && rects[5][0] + rects[5][2] <= 1.0,
            "{rects:?}"
        );
        assert_eq!(pad.placement(Control::Pause).center[0], 0.5);
        let mut wide = TouchControls::default();
        wide.viewport(1920, 1080);
        assert_eq!(wide.placement(Control::Debug).center[0], 0.42);
        assert_eq!(wide.placement(Control::Perspective).center[0], 0.58);
        // A layout saved with fourteen controls: every one of them kept, the microphone
        // added at its place, shown by default.
        let settings = Settings::default();
        let mut old = serde_json::to_value(&settings).unwrap();
        for row in old["layouts"].as_array_mut().unwrap() {
            assert_eq!(row.as_array().unwrap().len(), 20);
            row.as_array_mut().unwrap().truncate(14);
        }
        old["button_visibility"]
            .as_array_mut()
            .unwrap()
            .truncate(14);
        old["layouts"][0][Control::Chat as usize]["center"] = serde_json::json!([0.3, 0.4]);
        old["button_visibility"][Control::Debug as usize] = serde_json::json!(2);
        let restored: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(
            restored.layouts[0][Control::Chat as usize].center,
            [0.3, 0.4]
        );
        assert_eq!(restored.button_visibility[Control::Debug as usize], 2);
        for mode in 0..3 {
            assert_eq!(
                restored.layouts[mode][Control::Voice as usize],
                settings.layouts[mode][Control::Voice as usize]
            );
        }
        assert_eq!(restored.button_visibility[Control::Voice as usize], 0);
        assert_eq!(
            settings.layouts[0][Control::Voice as usize].center,
            [0.38, 0.055]
        );
        // And one saved now reads back as it is.
        let again: Settings =
            serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
        assert_eq!(again.layouts, settings.layouts);
        assert_eq!(Control::ALL.len(), 20);
        assert_eq!(Control::ALL[Control::Voice as usize], Control::Voice);
    }
    #[test]
    fn mining_indicator_grows_outwards_with_bounded_radius() {
        assert_eq!(mining_radius(16.0, 0.0), 0.0);
        assert_eq!(mining_radius(16.0, 0.5), 7.25);
        assert_eq!(mining_radius(16.0, 1.0), 14.5);
        assert_eq!(mining_radius(16.0, 2.0), 14.5);
        assert_eq!(mining_radius(16.0, -1.0), 0.0);
        assert_eq!(mining_radius(16.0, f32::NAN), 0.0);
    }
    #[test]
    fn contextual_button_is_opt_in_targeted_and_owned_until_release() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.context_use = true;
        assert!(!t.visible(Control::Use));
        t.settings.contextual_interact = true;
        assert!(t.visible(Control::Use));
        t.update(1, [0.92, 0.52], true, false);
        t.context_use = false;
        assert!(t.visible(Control::Use));
        assert_eq!(t.poll_state().triggers[0], 1.0);
        t.update(1, [0.92, 0.52], false, true);
        assert!(!t.visible(Control::Use));
        t.settings.mode = Mode::Crosshair;
        assert!(t.visible(Control::Use));
    }
    #[test]
    fn looking_with_food_does_not_start_eating_and_use_button_never_disappears() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.hold_uses_item = true;
        t.update(1, [0.6, 0.4], true, false);
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        t.update(1, [0.7, 0.4], false, false);
        if let Some((Role::Look { since, .. }, _)) = t.fingers.get_mut(&1) {
            *since = Instant::now() - Duration::from_secs(1);
        }
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        assert!(!t.visible(Control::Use));
        assert_eq!(t.pointer(), Some([0.7, 0.4]));
    }
    #[test]
    fn all_four_schemes_are_selectable_and_large_icons_remain_inside_the_surface() {
        let mut t = TouchControls::default();
        for (i, (mode, split, _)) in Mode::SCHEMES.into_iter().enumerate() {
            t.settings.mode = mode;
            t.settings.split_controls = split;
            assert_eq!(t.settings.mode, mode);
            assert_eq!(t.settings.split_controls, split);
            assert_eq!(t.settings.crosshair(), i == 0 || i == 3);
        }
        t.cancel_editor();
        t.settings.layouts[0][Control::Jump as usize].center = [0.99, 0.99];
        t.settings.layouts[0][Control::Jump as usize].size = 0.4;
        let r = t.placement(Control::Jump).rect(t.aspect());
        assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 1.00001 && r[1] + r[3] <= 1.00001);
    }
    #[test]
    fn optional_crosshair_gestures_target_center_for_both_movement_schemes() {
        for (mode, split) in [(Mode::Crosshair, false), (Mode::Dpad, true)] {
            let mut t = TouchControls::default();
            t.settings.mode = mode;
            t.settings.split_controls = split;
            t.settings.crosshair_gestures = true;
            t.update(1, [0.6, 0.4], true, false);
            t.update(1, [0.6, 0.4], false, true);
            assert_eq!(t.poll_state().triggers, [0.0; 2]);
            assert_eq!(t.take_tap(), Some(false));
            assert_eq!(t.aim, Some([0.5, 0.5]));
            t.inventory_mode = true;
            t.settings.button_visibility[Control::Attack as usize] = 2;
            assert!(!t.visible(Control::Attack));
        }
    }
    #[test]
    fn quick_tap_survives_one_poll_and_shared_buttons_release_independently() {
        let mut t = TouchControls::default();
        t.update(1, [0.92, 0.78], true, false);
        t.update(1, [0.92, 0.78], false, true);
        assert!(t.poll_state().held(Button::South));
        assert!(!t.poll_state().held(Button::South));
        t.update(2, [0.80, 0.64], true, false);
        t.update(3, [0.80, 0.64], true, false);
        t.update(2, [0.80, 0.64], false, true);
        assert_eq!(t.state().triggers[1], 1.0);
        t.update(3, [0.80, 0.64], false, true);
        assert_eq!(t.state().triggers[1], 0.0);
    }
    #[test]
    fn joystick_camera_and_jump_have_independent_owners() {
        let mut t = TouchControls::default();
        t.update(1, [0.13, 0.76], true, false);
        t.update(1, [0.20, 0.64], false, false);
        t.update(2, [0.6, 0.4], true, false);
        let d = t.update(2, [0.65, 0.45], false, false);
        assert!((d[0] - 0.05).abs() < 0.0001);
        t.update(3, [0.92, 0.78], true, false);
        assert!(t.state().held(Button::South));
        assert!(t.state().left[0] > 0.6);
        t.update(4, [0.09, 0.76], true, false);
        t.update(4, [0.02, 0.70], false, false);
        assert!(t.state().left[0] > 0.6);
        t.clear();
        assert_eq!(t.poll_state(), PadState::default());
    }
    #[test]
    fn auto_sprint_starts_outside_and_stops_inside_the_joystick() {
        let mut t = TouchControls::default();
        t.settings.sprint_with_joystick = true;
        t.update(1, [0.13, 0.76], true, false);
        t.update(1, [0.13, 0.62], false, false);
        assert!(!t.state().held(Button::LeftStick));
        t.update(1, [0.13, 0.58], false, false);
        assert!(t.state().held(Button::LeftStick));
        t.update(1, [0.13, 0.62], false, false);
        assert!(!t.state().held(Button::LeftStick));
    }
    #[test]
    fn tap_aim_and_camera_drag_are_distinct() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.update(1, [0.6, 0.4], true, false);
        t.update(1, [0.6, 0.4], false, true);
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        assert_eq!(t.take_tap(), Some(false));
        assert_eq!(t.aim, Some([0.6, 0.4]));
        assert_eq!(t.poll_state().triggers[0], 0.0);
        assert_eq!(t.aim, None);
        t.update(2, [0.6, 0.4], true, false);
        t.update(2, [0.7, 0.4], false, false);
        t.update(2, [0.7, 0.4], false, true);
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
    }

    #[test]
    fn interaction_button_look_covers_attack_use_and_shield_without_releasing() {
        for (control, trigger) in [(Control::Attack, 1), (Control::Use, 0)] {
            for enabled in [true, false] {
                let mut touch = TouchControls::default();
                touch.settings.mode = Mode::Crosshair;
                touch.shield_available = true;
                touch.settings.attack_button_look = enabled;
                let start = touch.placement(control).center;
                touch.update(1, start, true, false);
                assert_eq!(touch.poll_state().triggers[trigger], 1., "{control:?}");
                let end = [start[0] - 0.2, start[1] - 0.1];
                assert_eq!(
                    touch.update(1, end, false, false) != [0.; 2],
                    enabled,
                    "{control:?}"
                );
                assert_eq!(touch.poll_state().triggers[trigger], 1.);
                touch.update(1, end, false, true);
                assert_eq!(touch.poll_state().triggers[trigger], 0.);
            }
        }
    }

    #[test]
    fn long_hold_keeps_mining_while_the_camera_turns() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.update(1, [0.6, 0.4], true, false);
        if let Some((Role::Look { since, .. }, _)) = t.fingers.get_mut(&1) {
            *since = Instant::now() - Duration::from_millis(400);
        }
        assert_eq!(t.poll_state().triggers[1], 1.0);
        assert_eq!(t.aim, Some([0.6, 0.4]));
        assert_ne!(t.update(1, [0.7, 0.4], false, false), [0.0; 2]);
        assert_eq!(t.poll_state().triggers[1], 1.0);
        assert_eq!(t.aim, Some([0.7, 0.4]));
        t.update(1, [0.7, 0.4], false, true);
        assert_eq!(t.poll_state().triggers[1], 0.0);
    }
    #[test]
    fn held_food_survives_drift_and_releases_with_its_owner() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.hold_uses_item = true;
        t.update(1, [0.6, 0.4], true, false);
        if let Some((Role::Look { since, .. }, _)) = t.fingers.get_mut(&1) {
            *since = Instant::now() - Duration::from_millis(400);
        }
        assert_eq!(t.poll_state().triggers, [1.0, 0.0]);
        assert!(t.holding_use);
        assert_ne!(t.update(1, [0.66, 0.46], false, false), [0.0; 2]);
        t.hold_uses_item = false; // consuming the last item cannot become mining
        assert_eq!(t.poll_state().triggers, [1.0, 0.0]);
        assert_eq!(t.aim, Some([0.66, 0.46]));
        t.update(2, [0.4, 0.3], true, false);
        assert_ne!(t.update(2, [0.45, 0.3], false, false), [0.0; 2]);
        assert_eq!(t.poll_state().triggers, [1.0, 0.0]);
        t.update(1, [0.66, 0.46], false, true);
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        assert!(!t.holding_use);
    }
    #[test]
    fn contextual_hold_can_latch_use_without_turning_short_taps_into_holds() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.update(1, [0.6, 0.4], true, false);
        t.poll_state();
        assert!(!t.holding);
        if let Some((Role::Look { since, .. }, _)) = t.fingers.get_mut(&1) {
            *since = Instant::now() - Duration::from_millis(400);
        }
        assert_eq!(t.poll_state().triggers, [0.0, 1.0]);
        assert!(t.holding);
        t.latch_use();
        assert_eq!(t.poll_state().triggers, [1.0, 0.0]);
        assert_ne!(t.update(1, [0.66, 0.4], false, false), [0.0; 2]);
        t.update(1, [0.66, 0.4], false, true);
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        assert!(!t.holding);
        t.update(2, [0.6, 0.4], true, false);
        t.update(2, [0.6, 0.4], false, true);
        assert_eq!(t.poll_state().triggers, [0.0, 0.0]);
        assert_eq!(t.take_tap(), Some(false));
        assert!(!t.holding);
    }
    #[test]
    fn touch_marker_follows_camera_drag_without_starting_an_action() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        assert_eq!(t.pointer(), None);
        t.update(1, [0.6, 0.4], true, false);
        assert_eq!(t.pointer(), Some([0.6, 0.4]));
        assert_eq!(t.poll_state().triggers, [0.0; 2]);
        assert_eq!(t.aim, Some([0.6, 0.4]));
        t.update(1, [0.7, 0.4], false, false);
        t.poll_state();
        assert_eq!(t.pointer(), Some([0.7, 0.4]));
        assert_eq!(t.aim, None);
        t.clear();
        t.settings.mode = Mode::Crosshair;
        t.update(1, [0.6, 0.4], true, false);
        assert_eq!(t.pointer(), None);
    }
    #[test]
    fn cancel_layout_preserves_already_applied_touch_options() {
        let mut t = TouchControls::default();
        t.settings.mode = Mode::Tap;
        t.settings.left_handed = true;
        let original = t.settings.placement(Control::Move).center;
        t.open_editor();
        t.edit_touch(1, original, true, false);
        t.edit_touch(1, [0.7, 0.7], false, true);
        assert_ne!(t.settings.placement(Control::Move).center, original);
        t.cancel_editor();
        assert_eq!(t.settings.placement(Control::Move).center, original);
        assert_eq!(t.settings.mode, Mode::Tap);
        assert!(t.settings.left_handed);
    }
    #[test]
    fn hold_crouch_starts_on_first_touch_and_ends_on_release() {
        for mode in [Mode::Crosshair, Mode::Dpad] {
            let mut t = TouchControls::default();
            t.settings.mode = mode;
            t.toggle_crouch = false;
            // Horizon PE: Sneak is a switch from the factory; this is the hold a player sets.
            let slot = t.settings.slot(Control::Sneak);
            t.settings.layouts[mode.index()][slot].toggleable = false;
            let point = t.settings.placement(Control::Sneak).center;
            t.update(1, point, true, false);
            assert!(t.poll_state().held(Button::RightStick), "{mode:?}");
            t.update(1, point, false, true);
            assert!(!t.poll_state().held(Button::RightStick), "{mode:?}");
            t.update(2, point, true, false);
            assert!(
                t.poll_state().held(Button::RightStick),
                "second hold {mode:?}"
            );
            t.clear();
            assert!(!t.poll_state().held(Button::RightStick));
        }
    }
    /// Horizon PE: where the game flips sneaking on each press of its key (the controller's
    /// "toggle sneak", on from the factory, or the Sneak option set to Toggle), a tap is one
    /// press and nothing more. A latch of the button's own on top of that made every second
    /// tap do nothing.
    #[test]
    fn every_tap_on_sneak_is_one_press_where_the_game_toggles() {
        for (crouch, pad) in [(false, true), (true, false), (true, true)] {
            let mut t = TouchControls::default();
            t.toggle_crouch = crouch;
            t.pad_toggle_sneak = pad;
            // Even on a layout that marks the button as a switch.
            let slot = t.settings.slot(Control::Sneak);
            t.settings.layouts[t.settings.mode.index()][slot].toggleable = true;
            let point = t.settings.placement(Control::Sneak).center;
            for tap in 1..=4 {
                t.update(tap, point, true, false);
                assert!(t.poll_state().held(Button::RightStick), "tap {tap}: down");
                t.update(tap, point, false, true);
                assert!(!t.poll_state().held(Button::RightStick), "tap {tap}: up");
            }
        }
    }
    /// Horizon PE: with the factory layout on a small iPhone the hotbar grows, the Inventory
    /// button stands at its end, and nothing is under anything else.
    #[test]
    fn the_big_hotbar_fits_the_factory_layout_on_small_and_large_phones() {
        // (pixels, pixels to a GUI pixel, pixels to a point): iPhone SE, 15, 15 Pro Max.
        for (surface, gui, points) in [
            ([1334.0_f32, 750.0], 3.0, 2.0),
            ([2556.0, 1179.0], 4.0, 3.0),
            ([2796.0, 1290.0], 5.0, 3.0),
        ] {
            let mut t = TouchControls::default();
            t.viewport(surface[0] as u32, surface[1] as u32);
            let per_mm = 163.0 / 25.4 * points;
            t.fit_big_hotbar(surface, [0.0, 0.0, surface[0], surface[1]], gui, per_mm);
            let size = gui * t.hotbar_fit.zoom;
            assert!(t.hotbar_fit.zoom > 1.0, "{surface:?}: it grows");
            let whole = (size - size.round()).abs() < 0.001;
            assert!(whole, "{surface:?}: {size} is not whole pixels");
            let slot = 20.0 * size / per_mm;
            assert!(slot >= 6.0, "{surface:?}: a slot of {slot} mm");
            // The hotbar as fractions of the surface.
            let hot = [
                0.5 - 91.0 * size / surface[0],
                1.0 - 22.0 * size / surface[1],
                182.0 * size / surface[0],
                22.0 * size / surface[1],
            ];
            for c in Control::ALL {
                if !t.visible(c) || c == Control::Move {
                    continue;
                }
                let [x, y, w, h] = t.placement(c).rect(t.aspect());
                let apart = x >= hot[0] + hot[2] || x + w <= hot[0] || y + h <= hot[1];
                assert!(apart, "{surface:?}: {c:?} is under the hotbar");
            }
            assert!(t.hotbar_takes([0.5, 0.99]), "the strip is the hotbar's");
            // A layout the player made is never moved: the hotbar keeps to what is free.
            let saved = t.settings.mode.index();
            t.settings.layouts[saved][Control::Inventory as usize].center = [0.70, 0.95];
            t.fit_big_hotbar(surface, [0.0, 0.0, surface[0], surface[1]], gui, per_mm);
            assert_eq!(t.hotbar_fit.inventory_x, None);
            assert_eq!(t.placement(Control::Inventory).center[0], 0.70);
            // And the option turns it off.
            t.settings.big_hotbar = false;
            t.fit_big_hotbar(surface, [0.0, 0.0, surface[0], surface[1]], gui, per_mm);
            assert_eq!(t.hotbar_fit, pocket::HotbarFit::default());
        }
    }
    /// Horizon PE: "Hotbar size" means the same in the D-pad scheme as in the joystick ones: the
    /// hotbar grows as much in each (it kept clear of the buttons of the scheme in use alone, and
    /// on a big phone the D-pad scheme allowed a bigger one: its Sneak button is not beside it).
    #[test]
    fn the_hotbar_is_as_big_in_every_control_scheme() {
        for (surface, gui, points) in [
            ([1334.0_f32, 750.0], 3.0, 2.0),
            ([2556.0, 1179.0], 4.0, 3.0),
            ([2796.0, 1290.0], 5.0, 3.0),
        ] {
            let per_mm = 163.0 / 25.4 * points;
            for mm in [3.0, 5.0, 6.6, 8.0, 9.0, 10.0] {
                let mut fits = Vec::new();
                for mode in [Mode::Crosshair, Mode::Tap, Mode::Dpad] {
                    let mut t = TouchControls::default();
                    t.viewport(surface[0] as u32, surface[1] as u32);
                    t.settings.mode = mode;
                    t.settings.hotbar_mm = mm;
                    t.fit_big_hotbar(surface, [0.0, 0.0, surface[0], surface[1]], gui, per_mm);
                    assert_eq!(t.settings.mode, mode, "the scheme in use is left as it was");
                    fits.push((t.hotbar_fit.zoom, t.hotbar_fit.slot_mm));
                }
                assert!(
                    fits.windows(2).all(|pair| pair[0] == pair[1]),
                    "{surface:?} at {mm} mm: {fits:?}"
                );
            }
        }
    }
    #[test]
    fn flight_clears_ground_latch_and_descends_only_until_release() {
        let mut t = TouchControls::default();
        for mode in [Mode::Tap, Mode::Crosshair, Mode::Dpad] {
            t.settings.mode = mode;
            let mut placement = t.settings.placement(Control::Sneak);
            placement.toggleable = true;
            t.settings.layouts[mode.index()][t.settings.slot(Control::Sneak)] = placement;
            let point = placement.center;
            t.toggle_crouch = false;
            t.update(1, point, true, false);
            t.update(1, point, false, true);
            assert!(t.state().held(Button::RightStick));
            t.set_vertical_movement(true);
            assert!(!t.state().held(Button::RightStick));
            t.update(2, point, true, false);
            assert!(t.poll_state().held(Button::RightStick));
            t.update(2, point, false, true);
            assert!(!t.poll_state().held(Button::RightStick));
            t.set_vertical_movement(false);
            t.update(3, point, true, false);
            t.update(3, point, false, true);
            assert!(t.state().held(Button::RightStick));
            t.clear();
        }
    }
    #[test]
    fn dpad_can_slide_between_directions_and_mirror() {
        let mut t = TouchControls {
            toggle_crouch: true,
            ..Default::default()
        };
        t.settings.mode = Mode::Dpad;
        t.update(1, [0.13, 0.66], true, false);
        assert_eq!(t.state().left, [0.0, 1.0]);
        t.update(1, [0.20, 0.76], false, false);
        assert_eq!(t.state().left, [1.0, 0.0]);
        t.clear();
        t.update(10, [0.13, 0.76], true, false);
        assert!(!t.poll_state().held(Button::RightStick));
        t.update(10, [0.13, 0.76], false, true);
        t.update(12, [0.13, 0.76], true, false);
        assert!(t.poll_state().held(Button::RightStick));
        t.clear();
        t.settings.swap_jump_sneak = true;
        t.update(11, [0.13, 0.76], true, false);
        assert!(t.state().held(Button::South));
        t.clear();
        t.settings.left_handed = true;
        t.update(2, [0.87, 0.66], true, false);
        assert_eq!(t.state().left, [0.0, 1.0]);
    }
    /// Horizon PE: the button in the D-pad's middle stays in its middle when the D-pad is moved
    /// out of the camera cutout's strip (both sides of an iPhone held sideways): each control was
    /// moved out of it on its own, so the D-pad moved over and its middle button did not, and
    /// stood off the middle, over an arrow. The same with the two swapped and left-handed.
    #[test]
    fn the_dpads_middle_button_stays_in_the_dpads_middle() {
        for (w, h) in [(2532, 1170), (2556, 1179), (2796, 1290), (2360, 1640)] {
            for (left_handed, swap) in [(false, false), (true, false), (false, true), (true, true)]
            {
                let mut t = TouchControls::default();
                t.viewport(w, h);
                t.settings.mode = Mode::Dpad;
                t.settings.left_handed = left_handed;
                t.settings.swap_jump_sneak = swap;
                t.safe_insets(w, h, [177, 0, 177, 63]);
                let dpad = t.placement(Control::Move).center;
                let middle = if swap { Control::Jump } else { Control::Sneak };
                let at = format!("{w}x{h}, left {left_handed}, swap {swap}");
                assert_eq!(t.placement(middle).center, dpad, "{at}");
                // The strip did move the D-pad, so this is the case that went wrong.
                let saved = t.settings.placement(Control::Move).center;
                assert!((dpad[0] - saved[0]).abs() > 0.005, "{at}: {dpad:?}");
                // The other of the two is the round button at the other side, not in the middle.
                let other = if swap { Control::Sneak } else { Control::Jump };
                assert_ne!(t.placement(other).center, dpad, "{at}");
            }
        }
        // A middle button the player placed elsewhere stays where they put it.
        let mut t = TouchControls::default();
        t.viewport(2532, 1170);
        t.settings.mode = Mode::Dpad;
        t.settings.layouts[Mode::Dpad.index()][Control::Sneak as usize].center = [0.30, 0.50];
        assert_ne!(
            t.placement(Control::Sneak).center,
            t.placement(Control::Move).center
        );
        assert!((t.placement(Control::Sneak).center[0] - 0.30).abs() < 1e-5);
        // And none of this touches the joystick schemes.
        for mode in [Mode::Crosshair, Mode::Tap] {
            t.settings.mode = mode;
            assert!(!t.settings.in_dpad_middle(Control::Sneak));
        }
    }
    /// Horizon PE: dragging the D-pad in the editor takes the button in its middle along, while
    /// that button is still in the middle; one placed elsewhere is left.
    #[test]
    fn the_dpads_middle_button_goes_with_the_dpad_in_the_editor() {
        let mut s = Settings::default();
        let row = Mode::Dpad.index();
        let (dpad, middle) = (Control::Move as usize, Control::Sneak as usize);
        let before = s.layouts[row][dpad].center;
        assert_eq!(before, s.layouts[row][middle].center, "factory");
        s.layouts[row][dpad].center = [0.20, 0.60];
        s.follow_dpad(before);
        assert_eq!(s.layouts[row][middle].center, [0.20, 0.60]);
        // Moved off the middle by the player: it stays, and so does the D-pad's drag.
        s.layouts[row][middle].center = [0.50, 0.50];
        let before = s.layouts[row][dpad].center;
        s.layouts[row][dpad].center = [0.10, 0.70];
        s.follow_dpad(before);
        assert_eq!(s.layouts[row][middle].center, [0.50, 0.50]);
        // The joystick schemes' rows are not touched.
        assert_eq!(
            s.layouts[Mode::Crosshair.index()][Control::Sneak as usize].center,
            [0.81, 0.86]
        );
    }
    #[test]
    fn editing_owns_input_and_cancel_restores_layouts() {
        let mut t = TouchControls::default();
        t.open_editor();
        t.edit_touch(1, [0.13, 0.76], true, false);
        t.edit_touch(1, [0.18, 0.70], false, true);
        assert!((t.settings.placement(Control::Move).center[0] - 0.18).abs() < 0.001);
        assert_eq!(t.poll_state(), PadState::default());
        t.cancel_editor();
        assert_eq!(t.settings.placement(Control::Move).center, [0.13, 0.76]);
        t.settings.mode = Mode::Tap;
        t.open_editor();
        assert_eq!(t.settings.mode, Mode::Tap);
        t.edit_touch(3, [0.13, 0.76], true, true);
        t.edit_touch(4, [0.6, 0.82], true, true);
        t.edit_touch(5, [0.65, 0.73], true, true);
        assert!(t.settings.placement(Control::Move).size > 0.4);
        t.cancel_editor();
        assert_eq!(t.settings.mode, Mode::Tap);
    }
    #[test]
    fn editor_deselects_and_can_apply_opacity_to_the_current_mode() {
        let mut t = TouchControls::default();
        t.open_editor();
        t.edit_touch(1, [0.13, 0.76], true, true);
        t.edit_touch(2, [0.4, 0.82], true, true); // Opacity
        t.edit_touch(3, [0.5, 0.64], true, true); // Apply to all
        t.edit_touch(4, [0.5, 0.73], true, true);
        for p in t.settings.layouts[0] {
            assert!((p.opacity - 0.5).abs() < 0.001);
        }
        assert_eq!(t.settings.layouts[1][0].opacity, 0.65);
        t.edit_touch(5, [0.7, 0.4], true, true);
        assert!(t.editor.as_ref().unwrap().selected.is_none());
        t.cancel_editor();
        assert_eq!(t.settings.layouts[0][0].opacity, 0.65);
    }
    #[test]
    fn layouts_roundtrip_and_reject_invalid_sizes() {
        let mut s = Settings {
            mode: Mode::Dpad,
            ..Default::default()
        };
        s.layouts[2][2].center = [0.4, 0.5];
        let bytes = serde_json::to_vec(&s).unwrap();
        let mut r: Settings = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(r.mode, Mode::Dpad);
        assert_eq!(r.layouts[2][2].center, [0.4, 0.5]);
        r.layouts[2][2].size = f32::NAN;
        r.sensitivity = f32::INFINITY;
        r.sanitize();
        assert!(r.layouts[2][2].size.is_finite());
        assert_eq!(r.sensitivity, 1.0);
        let rect = r.placement(Control::Jump).rect(20.0 / 9.0);
        assert!((rect[2] * (20.0 / 9.0) - rect[3]).abs() < 0.0001);
    }
    #[test]
    fn projection_targets_screen_point_without_turning_camera() {
        let forward = [0.0, 0.0, 1.0];
        let up = [0.0, 1.0, 0.0];
        assert_eq!(
            screen_direction(forward, up, [0.5, 0.5], 2.0, 90.0),
            forward
        );
        let ray = screen_direction(forward, up, [0.75, 0.25], 2.0, 90.0);
        assert!(ray[0] < 0.0 && ray[1] > 0.0 && ray[2] > 0.0);
        assert!((ray.iter().map(|x| x * x).sum::<f64>() - 1.0).abs() < 1e-10);
    }
    #[test]
    fn hotbar_all_nine_slots() {
        for i in 0..9 {
            assert_eq!(
                hotbar_slot(427.0, 240.0, [133.5 + i as f32 * 20.0, 230.0]),
                Some(i)
            );
        }
        assert_eq!(hotbar_slot(427.0, 240.0, [320.0, 230.0]), None);
    }
    #[test]
    fn manual_input_selection_survives_profiles_and_ignores_other_device_activity() {
        use crate::android_controls::layout::InputSelection;
        use horizon_client_input::input_mode::InputMode;
        let settings = Settings {
            input_selection: InputSelection::Touch,
            ..Default::default()
        };
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        for input in [InputMode::Touch, InputMode::Pad, InputMode::KeyboardMouse] {
            assert_eq!(restored.input_selection.resolve(input), InputMode::Touch);
            assert_eq!(InputSelection::Auto.resolve(input), input);
        }
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.input_selection.resolve(InputMode::Pad), InputMode::Pad);
    }
    #[test]
    fn old_profiles_keep_custom_layouts_and_new_preferences_have_safe_defaults() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"mode":"tap","sensitivity":1.5}"#).unwrap();
        settings.sanitize();
        assert_eq!(settings.mode, Mode::Tap);
        assert_eq!(settings.sensitivity, 1.5);
        assert_eq!(settings.circle_size, 32.0);
        assert!(!settings.analog_movement);
        assert!(settings.sprint_button);
        assert!(settings.sprint_toggle && settings.toggle_sprint && settings.inventory_controls);
        // The rest is about holding sprint.
        settings.sprint_toggle = false;
        settings.toggle_sprint = false;
        settings.circle_size = f32::NAN;
        settings.sanitize();
        assert_eq!(settings.circle_size, 32.0);
        settings.sprint_button = false;
        let center = settings.placement(Control::Sprint).center;
        let mut touch = TouchControls {
            settings,
            ..Default::default()
        };
        touch.update(1, center, true, false);
        assert!(!touch.poll_state().held(Button::LeftStick));
        touch.update(1, center, false, true);
        touch.settings.sprint_button = true;
        touch.update(2, center, true, false);
        assert!(touch.poll_state().held(Button::LeftStick));
        touch.update(2, center, false, true);
        touch.poll_state(); // consume the queued tap
        assert!(!touch.poll_state().held(Button::LeftStick));
    }

    /// An iPad's screen is nearer square than a phone's: the factory top row spreads from its
    /// middle until its buttons stand apart, on the screen. A phone's row is where it always was.
    #[test]
    fn the_top_row_stands_apart_on_an_ipad_and_stays_put_on_a_phone() {
        let top = [
            Control::Debug,
            Control::Chat,
            Control::Pause,
            Control::Settings,
            Control::Perspective,
        ];
        let mut pad = TouchControls::default();
        pad.viewport(2048, 1536);
        let rects: Vec<_> = top
            .iter()
            .map(|c| pad.placement(*c).rect(pad.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0], "{rects:?}");
        }
        assert!(
            rects[0][0] >= 0.0 && rects[4][0] + rects[4][2] <= 1.0,
            "{rects:?}"
        );
        assert_eq!(pad.placement(Control::Pause).center[0], 0.5);
        let mut wide = TouchControls::default();
        wide.viewport(1920, 1080);
        assert_eq!(wide.placement(Control::Debug).center[0], 0.42);
        assert_eq!(wide.placement(Control::Perspective).center[0], 0.58);
    }

    /// A layout file written by an edition with more controls (they come after this one's)
    /// reads whole: every control this app has is where the player put it, nothing is reset.
    #[test]
    fn a_layout_with_more_controls_than_this_app_has_keeps_the_ones_it_has() {
        let settings = Settings::default();
        let mut newer = serde_json::to_value(&settings).unwrap();
        let extra = newer["layouts"][0][0].clone();
        for row in newer["layouts"].as_array_mut().unwrap() {
            for _ in 0..4 {
                row.as_array_mut().unwrap().push(extra.clone());
            }
        }
        for _ in 0..4 {
            newer["button_visibility"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!(2));
        }
        newer["layouts"][1][Control::Jump as usize]["center"] = serde_json::json!([0.6, 0.7]);
        newer["button_visibility"][Control::Chat as usize] = serde_json::json!(2);
        newer["virtual_mouse_sensitivity"] = serde_json::json!(1.5);
        let read: Settings = serde_json::from_value(newer).unwrap();
        assert_eq!(read.layouts[1][Control::Jump as usize].center, [0.6, 0.7]);
        assert_eq!(read.button_visibility[Control::Chat as usize], 2);
        assert_eq!(read.virtual_mouse_sensitivity, 1.5);
        assert_eq!(read.layouts[0], settings.layouts[0]);
    }

    /// The Zoom button stays under the hub's button whichever way up the phone is held: the
    /// camera cutout's strip, on the left one way and on the right the other, does not move it
    /// (it used to push it out from under the hub when the housing was on its side). Every
    /// other control at that edge still keeps out of the strip, and so does a Zoom button the
    /// player placed.
    #[test]
    fn the_zoom_button_stays_under_the_hub_whichever_way_the_phone_is_turned() {
        let mut touch = TouchControls::default();
        touch.viewport(2532, 1170);
        touch.zoom_in_app = true;
        touch.zoom_available = true;
        let place = |t: &TouchControls| t.placement(Control::Zoom).rect(t.aspect());
        let flat = place(&touch);
        assert!(flat[0] >= 0.0 && flat[0] < 0.01, "{flat:?}");
        // The housing on the left, then the phone turned over: on the right. The home bar's
        // strip is at the bottom either way.
        for insets in [[177, 0, 0, 63], [0, 0, 177, 63]] {
            touch.safe_insets(2532, 1170, insets);
            assert_eq!(place(&touch), flat, "{insets:?}");
        }
        let strip = 177.0 / 2532.0;
        touch.safe_insets(2532, 1170, [177, 0, 0, 63]);
        let joystick = touch.placement(Control::Move).rect(touch.aspect());
        assert!(joystick[0] >= strip - 1e-5, "{joystick:?}");
        let mode = touch.settings.mode.index();
        touch.settings.layouts[mode][Control::Zoom as usize].center = [0.03, 0.5];
        let moved = place(&touch);
        assert!(moved[0] >= strip - 1e-5, "{moved:?}");
    }

    /// The mods' buttons: Zoom's under the hub at the left edge, a tap for on and a tap for
    /// off (or held); the two waypoint buttons right of the top row, taps. Each is there only
    /// while a mod it is for is in the app and on (and in the editor while one is in the app),
    /// and a layout saved before them loads whole with them at their places.
    /// Horizon PE: the game's "H" and "..." buttons stand where it draws them until the player
    /// places them, whatever the screen: nothing moved, scaled or faded; the editor lists them
    /// but a play does not take them for controls.
    #[test]
    fn the_menu_buttons_stand_where_the_game_draws_them_until_placed() {
        let mut touch = TouchControls::default();
        touch.viewport(2400, 1080);
        // The game draws the two at (3, 3), 69 x 20 GUI pixels, on a 640 x 288 view.
        touch.menu_cluster = [3.0 / 640.0, 3.0 / 288.0, 69.0 / 640.0, 20.0 / 288.0];
        assert!(touch.menu_buttons_factory());
        let p = touch.placement(Control::MenuButtons);
        assert!((p.center[0] - 37.5 / 640.0).abs() < 1e-5, "{p:?}");
        assert!((p.center[1] - 13.0 / 288.0).abs() < 1e-5, "{p:?}");
        let [_, _, w, h] = p.rect(touch.aspect());
        assert!((w - 69.0 / 640.0).abs() < 1e-5 && (h - 20.0 / 288.0).abs() < 1e-5);
        let gui = [640.0, 288.0];
        assert_eq!(touch.menu_buttons_xform(gui, false), MenuXform::IDENTITY);
        assert!(!touch.visible(Control::MenuButtons), "the game draws them");
        // Hidden in the editor's list: not shown in play, still on a screen.
        touch.settings.button_visibility[Control::MenuButtons as usize] = 2;
        assert!(!touch.menu_buttons_xform(gui, false).shown);
        assert!(touch.menu_buttons_xform(gui, true).shown);
        // The game has not told yet where it draws them: the mark, and nothing moves.
        let mut early = TouchControls::default();
        early.viewport(2400, 1080);
        assert!(early.menu_buttons_factory());
        assert_eq!(early.menu_buttons_xform(gui, false), MenuXform::IDENTITY);
        assert_eq!(
            early.placement(Control::MenuButtons),
            layout::menu_buttons_default()
        );
    }

    /// Horizon PE: in the editor the menu buttons are a box to move, size and fade like the
    /// others; a tap on it places nothing, a drag does, and Reset gives the factory's back.
    #[test]
    fn the_menu_buttons_are_placed_in_the_editor() {
        let mut touch = TouchControls::default();
        touch.viewport(2400, 1080);
        touch.menu_cluster = [0.40, 0.30, 0.10, 0.07];
        let mode = touch.settings.mode.index();
        let slot = Control::MenuButtons as usize;
        let mark = layout::menu_buttons_default();
        touch.sync_menu_buttons();
        assert_eq!(touch.settings.layouts[mode][slot], mark);
        touch.open_editor();
        touch.sync_menu_buttons();
        assert!(touch.visible(Control::MenuButtons));
        // The editor is shown where they are, and that is no change of the player's.
        let seeded = touch.settings.layouts[mode][slot];
        assert_ne!(seeded, mark);
        assert_eq!(
            touch.editor.as_ref().unwrap().original.layouts[mode][slot],
            seeded
        );
        assert!(touch.menu_buttons_factory());
        let at = touch.placement(Control::MenuButtons).center;
        assert!(
            (at[0] - 0.45).abs() < 1e-5 && (at[1] - 0.335).abs() < 1e-5,
            "{at:?}"
        );
        // The editor writes a tap back as it read it, a hair off: that places nothing.
        touch.settings.layouts[mode][slot].center[0] += 0.00001;
        touch.sync_menu_buttons();
        assert!(touch.menu_buttons_factory());
        // A drag writes a place of the player's: that places them.
        touch.settings.layouts[mode][slot].center = [0.75, 0.25];
        touch.sync_menu_buttons();
        assert!(!touch.menu_buttons_factory());
        assert!(touch.settings.menu_buttons_placed[mode]);
        let p = touch.placement(Control::MenuButtons);
        assert!(
            (p.center[0] - 0.75).abs() < 1e-4 && (p.center[1] - 0.25).abs() < 1e-4,
            "{p:?}"
        );
        // The game draws them moved by that much, the same size, whole.
        let gui = [640.0, 288.0];
        let x = touch.menu_buttons_xform(gui, false);
        assert!((x.shift[0] - 0.30 * 640.0).abs() < 0.05, "{x:?}");
        assert!((x.shift[1] + 0.085 * 288.0).abs() < 0.05, "{x:?}");
        assert!(x.scale.iter().all(|s| (s - 1.0).abs() < 1e-3), "{x:?}");
        assert_eq!(x.alpha, 1.0);
        assert!(x.shown);
        // Kept as it was placed once the editor is shut, whatever the game's cluster is.
        touch.editor = None;
        touch.menu_cluster = [0.01, 0.02, 0.2, 0.1];
        touch.sync_menu_buttons();
        assert!(!touch.menu_buttons_factory());
        let again = touch.placement(Control::MenuButtons);
        assert!((again.center[0] - 0.75).abs() < 1e-4, "{again:?}");
        // Reset in the editor (the layout's entry back as the factory has it): not placed.
        touch.settings.layouts[mode][slot] = mark;
        touch.sync_menu_buttons();
        assert!(touch.menu_buttons_factory());
        assert!(!touch.settings.menu_buttons_placed[mode]);
    }

    /// Horizon PE: a screen the editor was shut on without a change leaves the layout's entry as
    /// the factory has it, so it is saved so; Cancel after a change does too.
    #[test]
    fn the_menu_buttons_entry_is_the_marks_again_when_the_editor_shuts_unchanged() {
        let mut touch = TouchControls::default();
        touch.viewport(2400, 1080);
        touch.menu_cluster = [0.40, 0.30, 0.10, 0.07];
        let mode = touch.settings.mode.index();
        let slot = Control::MenuButtons as usize;
        let mark = layout::menu_buttons_default();
        touch.open_editor();
        touch.sync_menu_buttons();
        assert_ne!(touch.settings.layouts[mode][slot], mark);
        touch.editor = None;
        touch.sync_menu_buttons();
        assert_eq!(touch.settings.layouts[mode][slot], mark);
        assert!(touch.menu_buttons_factory());
        // A change, then Cancel (the settings as the editor was opened on).
        touch.open_editor();
        touch.sync_menu_buttons();
        touch.settings.layouts[mode][slot].center = [0.6, 0.2];
        let original = touch.editor.as_ref().unwrap().original.clone();
        touch.settings = original;
        touch.editor = None;
        touch.sync_menu_buttons();
        assert_eq!(touch.settings.layouts[mode][slot], mark);
        assert!(touch.menu_buttons_factory());
        assert!(!touch.settings.menu_buttons_placed[mode]);
    }

    /// Horizon PE: the transform of the menu buttons moves a drawing, and a touch is asked of the
    /// place the drawing came from.
    #[test]
    fn a_menu_buttons_transform_and_its_touches_agree() {
        let x = MenuXform {
            shift: [100.0, -20.0],
            scale: [2.0, 1.5],
            alpha: 0.5,
            shown: true,
        };
        let about = [37.5, 13.0];
        for point in [[3.0, 3.0], [37.5, 13.0], [72.0, 23.0]] {
            let there = [
                about[0] + (point[0] - about[0]) * 2.0 + 100.0,
                about[1] + (point[1] - about[1]) * 1.5 - 20.0,
            ];
            let back = x.unmoved(there, about);
            assert!((back[0] - point[0]).abs() < 1e-4 && (back[1] - point[1]).abs() < 1e-4);
        }
        // The factory's "H" (3, 3, 33 x 20) is at the left end of the moved box.
        let [rx, ry, rw, rh] = x.moved_rect([3.0, 3.0, 33.0, 20.0], about);
        assert!((rx - (37.5 + (3.0 - 37.5) * 2.0 + 100.0)).abs() < 1e-4);
        assert!((ry - (13.0 + (3.0 - 13.0) * 1.5 - 20.0)).abs() < 1e-4);
        assert_eq!([rw, rh], [66.0, 30.0]);
        // Whole and unmoved: the point is the point.
        let same = MenuXform::IDENTITY;
        assert_eq!(same.unmoved([5.0, 6.0], about), [5.0, 6.0]);
    }

    #[test]
    fn the_zoom_and_waypoint_buttons_show_with_their_mods_and_join_old_layouts() {
        let mut touch = TouchControls::default();
        touch.viewport(2532, 1170);
        let mods = [Control::Zoom, Control::Waypoints, Control::AddWaypoint];
        // An app without the mods: none is there, nor in the editor, whatever else is said.
        touch.zoom_available = true;
        touch.waypoints_available = true;
        for control in mods {
            assert!(!touch.visible(control), "{control:?}");
        }
        touch.open_editor();
        for control in mods {
            assert!(!touch.visible(control), "{control:?}");
            assert!(!touch.palette().contains(&control), "{control:?}");
        }
        touch.cancel_editor();
        touch.zoom_available = false;
        touch.waypoints_available = false;
        // The mods in the app, turned off: none is there, and a touch where one would be isn't
        // its.
        touch.zoom_in_app = true;
        touch.waypoints_in_app = true;
        for control in mods {
            assert!(!touch.visible(control), "{control:?}");
        }
        let zoom = touch.settings.placement(Control::Zoom).center;
        touch.update(1, zoom, true, false);
        assert!(!touch.zoom_held());
        touch.update(1, zoom, false, true);
        touch.clear();
        // With them: there, the same size as the top row's, apart from each other and from it.
        touch.zoom_available = true;
        touch.waypoints_available = true;
        let row = [
            Control::Debug,
            Control::Chat,
            Control::Pause,
            Control::Settings,
            Control::Perspective,
            Control::Waypoints,
            Control::AddWaypoint,
        ];
        let rects: Vec<_> = row
            .iter()
            .map(|c| touch.placement(*c).rect(touch.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] <= pair[1][0] + 0.0001, "{rects:?}");
            assert_eq!(pair[0][1], pair[1][1]);
            assert_eq!(pair[0][3], pair[1][3]);
        }
        assert!(rects[6][0] + rects[6][2] <= 1.0);
        // The zoom button: at the left edge, close under the hub's button (which ends 0.09
        // down a phone's screen) and above where the Coordinates HUD starts (58 GUI pixels
        // down: 0.198 of a phone's height), on the screen, the row's size.
        let glass = touch.placement(Control::Zoom).rect(touch.aspect());
        assert!(glass[0] >= 0.0 && glass[0] < 0.01, "{glass:?}");
        assert!(
            glass[1] > 0.09 && glass[1] < 0.11 && glass[1] + glass[3] < 0.19,
            "{glass:?}"
        );
        assert_eq!(glass[3], rects[0][3]);
        // A tap: zoomed until the next tap, and nothing else pressed.
        touch.update(1, zoom, true, false);
        assert!(touch.zoom_held());
        assert!(matches!(touch.fingers[&1].0, Role::Ignore));
        assert_eq!(touch.poll_state().triggers, [0.0; 2]);
        touch.update(1, [zoom[0] + 0.01, zoom[1]], false, false);
        assert!(touch.zoom_held());
        touch.update(1, zoom, false, true);
        assert!(touch.zoom_held());
        // The next finger gets the same number: looking around with it isn't the button.
        touch.update(1, [0.5, 0.5], true, false);
        touch.update(1, [0.5, 0.5], false, true);
        touch.poll_state();
        assert!(touch.zoom_held());
        touch.update(2, zoom, true, false);
        assert!(!touch.zoom_held());
        touch.update(2, zoom, false, true);
        assert!(!touch.zoom_held());
        // Held longer than a tap: zoomed for as long as the finger is down.
        touch.update(3, zoom, true, false);
        let long_ago = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
        touch.zoom_finger = Some((3, long_ago));
        assert!(touch.zoom_held());
        touch.update(3, zoom, false, true);
        assert!(!touch.zoom_held());
        // And the finger that walks or looks next, with that number, doesn't zoom.
        touch.update(3, [0.5, 0.5], true, false);
        assert!(!touch.zoom_held());
        touch.update(3, [0.5, 0.5], false, true);
        touch.poll_state();
        // An end that was never heard: the number's next finger still isn't the button.
        touch.update(4, zoom, true, false);
        touch.fingers.remove(&4);
        touch.update(4, [0.5, 0.5], true, false);
        assert!(!touch.zoom_held());
        touch.update(4, [0.5, 0.5], false, true);
        touch.poll_state();
        assert!(!touch.zoom_held());
        // A finger left down when the controls are cleared (a screen opened) lets go.
        touch.update(2, zoom, true, false);
        assert!(touch.zoom_held());
        touch.clear();
        assert!(!touch.zoom_held());
        // Taps: the list, a new waypoint.
        for (control, list) in [(Control::Waypoints, true), (Control::AddWaypoint, false)] {
            let point = touch.settings.placement(control).center;
            touch.update(3, point, true, false);
            touch.update(3, point, false, true);
            assert_eq!(touch.waypoints_requested, list);
            assert_eq!(touch.add_waypoint_requested, !list);
            touch.clear();
            assert!(!touch.waypoints_requested && !touch.add_waypoint_requested);
        }
        // Hidden by the player in the editor's list: hidden, the mod or not.
        touch.settings.button_visibility[Control::Zoom as usize] = 2;
        assert!(!touch.visible(Control::Zoom));
        touch.settings.button_visibility[Control::Zoom as usize] = 0;
        // The editor shows all three to be placed, the mods on or not.
        touch.zoom_available = false;
        touch.waypoints_available = false;
        touch.open_editor();
        for control in mods {
            assert!(touch.visible(control), "{control:?}");
            assert!(touch.palette().contains(&control), "{control:?}");
        }
        // The editor's list: every control of this app, in order, each in a place of its own
        // on the screen (the nineteen of an app with all of them too).
        for voice in [false, true] {
            touch.voice_in_app = voice;
            let listed = touch.palette();
            assert_eq!(listed.len(), if voice { 20 } else { 19 });
            let places: Vec<_> = (0..listed.len()).map(editor::palette_rect).collect();
            for (i, a) in places.iter().enumerate() {
                assert!(
                    a[0] >= 0.0 && a[0] + a[2] <= 1.0 && a[1] + a[3] <= 1.0,
                    "{a:?}"
                );
                for b in &places[i + 1..] {
                    let apart = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0];
                    assert!(
                        apart || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1],
                        "{a:?} {b:?}"
                    );
                }
            }
        }
        touch.voice_in_app = false;
        // A phone held upright: the row's seven, and its eight with the microphone, none
        // touching the next, all on the screen; without the mods the five are where they were.
        let mut tall = TouchControls::default();
        (tall.voice_in_app, tall.waypoints_in_app) = (true, true);
        tall.viewport(480, 854);
        let five: Vec<_> = row[..5]
            .iter()
            .map(|c| tall.placement(*c).center[0])
            .collect();
        assert_eq!(five, [0.18, 0.34, 0.50, 0.66, 0.82]);
        tall.waypoints_available = true;
        for voice in [false, true] {
            tall.voice_available = voice;
            let shown: Vec<Control> = std::iter::once(Control::Voice)
                .filter(|_| voice)
                .chain(row)
                .collect();
            let rects: Vec<_> = shown
                .iter()
                .map(|c| tall.placement(*c).rect(tall.aspect()))
                .collect();
            for pair in rects.windows(2) {
                assert!(pair[0][0] + pair[0][2] < pair[1][0], "{voice} {rects:?}");
            }
            let last = rects[rects.len() - 1];
            assert!(
                rects[0][0] >= 0.0 && last[0] + last[2] <= 1.0,
                "{voice} {rects:?}"
            );
        }
        // An iPad: the row with every button stands apart, on the screen.
        let mut pad = TouchControls::default();
        (pad.voice_in_app, pad.waypoints_in_app) = (true, true);
        pad.viewport(2048, 1536);
        pad.voice_available = true;
        pad.waypoints_available = true;
        let rects: Vec<_> = std::iter::once(Control::Voice)
            .chain(row)
            .map(|c| pad.placement(c).rect(pad.aspect()))
            .collect();
        for pair in rects.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0], "{rects:?}");
        }
        assert!(
            rects[0][0] >= 0.0 && rects[7][0] + rects[7][2] <= 1.0,
            "{rects:?}"
        );
        // A layout saved with fifteen controls (Shared Worlds'): every one kept, the three
        // added at their places, shown by default.
        let settings = Settings::default();
        let mut old = serde_json::to_value(&settings).unwrap();
        for row in old["layouts"].as_array_mut().unwrap() {
            row.as_array_mut().unwrap().truncate(15);
        }
        old["button_visibility"]
            .as_array_mut()
            .unwrap()
            .truncate(15);
        old["layouts"][0][Control::Voice as usize]["center"] = serde_json::json!([0.3, 0.4]);
        let restored: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(
            restored.layouts[0][Control::Voice as usize].center,
            [0.3, 0.4]
        );
        for control in mods {
            for mode in 0..3 {
                assert_eq!(
                    restored.layouts[mode][control as usize],
                    settings.layouts[mode][control as usize]
                );
            }
            assert_eq!(restored.button_visibility[control as usize], 0);
        }
        assert_eq!(
            settings.layouts[0][Control::Waypoints as usize].center,
            [0.62, 0.055]
        );
        assert_eq!(
            settings.layouts[0][Control::AddWaypoint as usize].center,
            [0.66, 0.055]
        );
        assert_eq!(
            settings.layouts[0][Control::Zoom as usize].center,
            [0.0225, 0.135]
        );
        // A layout saved by an earlier 1.0.0, whose zoom button was a little lower under the
        // hub, or in the top row, and never moved: it takes its place. One the player placed
        // stays.
        let mut first = serde_json::to_value(&settings).unwrap();
        first["layouts"][0][Control::Zoom as usize]["center"] = serde_json::json!([0.035, 0.17]);
        first["layouts"][1][Control::Zoom as usize]["center"] = serde_json::json!([0.2, 0.3]);
        first["layouts"][2][Control::Zoom as usize]["center"] = serde_json::json!([0.34, 0.055]);
        let moved: Settings = serde_json::from_value(first).unwrap();
        assert_eq!(
            moved.layouts[0][Control::Zoom as usize].center,
            [0.0225, 0.135]
        );
        assert_eq!(moved.layouts[1][Control::Zoom as usize].center, [0.2, 0.3]);
        assert_eq!(
            moved.layouts[2][Control::Zoom as usize].center,
            [0.0225, 0.135]
        );
    }
    #[test]
    fn the_sprint_button_lights_while_the_player_sprints() {
        let mut t = TouchControls::default();
        assert!(!t.sprint_lit(Control::Sprint));
        t.sprinting = true;
        assert!(t.sprint_lit(Control::Sprint));
        assert!(!t.sprint_lit(Control::Sneak));
        // Over an inventory the buttons are its Shift, not the player's.
        t.in_inventory = true;
        assert!(!t.sprint_lit(Control::Sprint));
    }
}
