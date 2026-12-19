//! Raised's profiles, on screens drawn as the mod draws its own (`client/gui/screens` in
//! `yurisuika/Raised`): the list of profiles, the settings, and the small windows that make,
//! rename and delete one. A profile is a layout of the HUD kept by name, with the size and
//! showing of its overlays (`raised.rs` holds them). A tap on one takes it up at once, and what is
//! moved, sized or hidden afterwards is kept in the one in use; a new one starts with the default
//! layout. Move On Screen has the game open the drag editor over the world, where the layers are
//! dragged, and the overlays made bigger or smaller or hidden (`game/interface/raised_place.rs`).
//!
//! The sizes, the places, the textures and the look are the mod's, so the screens feel the same to
//! a player who knows them. A line or two of help stands under the window where the screen has
//! room for it.

use crate::{
    hud::{HudAtlas, HudBatch, rgba},
    raised::Config,
    text::Text,
    ui,
};

type Rect = [f32; 4];
type Image = (String, u32, u32, Vec<u8>);

/// The width of the window's frame, and the gap round a widget (`AbstractScreen`).
const PAD: f32 = 7.0;
const GAP: f32 = 2.0;
/// A widget's height, and a widget with the gap under it.
const ROW: f32 = 20.0;
const STEP: f32 = ROW + GAP;
/// A list entry: the widget in it, with a gap round it.
const ENTRY: f32 = ROW + 2.0 * GAP;
/// How far a wheel step or a finger's step scrolls a list.
const WHEEL: f32 = 18.0;
const BAR: f32 = 6.0;
const GRAY: u32 = 0xFFAA_AAAA;
/// The longest name a profile may have (the mod's box takes 32 characters).
pub const NAME_MAX: usize = 32;

/// The mod's textures, by their names under `raised:gui/sprites/`: its two windows, and the
/// hotbar's square selection indicator.
const SPRITES: &[(&str, &[u8])] = &[
    (
        "select/background",
        include_bytes!("../../horizon-client/assets/raised/select_background.png"),
    ),
    (
        "popup/background",
        include_bytes!("../../horizon-client/assets/raised/popup_background.png"),
    ),
    // The hotbar's square selection indicator, which Replace draws (a pack's own wins, as
    // `hud/hotbar_selection`: `raised::SQUARE_SPRITE_KEY`).
    (
        "hud/hotbar_selection_default",
        include_bytes!("../../horizon-client/assets/raised/hotbar_selection.png"),
    ),
];

/// A texture's name in the atlas.
fn key(name: &str) -> String {
    format!("raised:gui/sprites/{name}")
}

/// The mod's textures for the atlas, but those a resource pack already draws (a pack's
/// `raised:` textures win, as they do in the mod).
pub fn builtin_sprites(images: &[Image]) -> Vec<Image> {
    SPRITES
        .iter()
        .filter_map(|(name, png)| {
            let key = key(name);
            if images.iter().any(|(k, ..)| *k == key) {
                return None;
            }
            let (w, h, pixels) = crate::hud::decode_bytes(png).ok()?;
            Some((key, w, h, pixels))
        })
        .collect()
}

/// Which screen is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// The profiles.
    #[default]
    Select,
    /// The settings, and the windows that make a profile (`Add`: the New button), rename the one
    /// in use and delete it (`Remove`), over the profiles.
    Settings,
    Add,
    Rename,
    Remove,
}

/// What a press did, for the options screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Nothing,
    /// A button or a row: it clicks.
    Pressed,
    /// A button or a row that changed the config: it clicks, and the config is saved.
    Changed,
    /// Move On Screen: the options open Raised's editor over the game, where the layers are dragged.
    Place,
    /// The cross of the profiles' screen: the page closes.
    Done,
}

/// The profiles' screen and what is up over it.
#[derive(Default)]
pub struct RaisedScreen {
    view: View,
    profiles: ui::Scroll,
    /// Whether a world is open: the layers are dragged on its HUD.
    in_world: bool,
    /// The list brings the profile in use into view the next time it is drawn.
    reveal: bool,
    /// How much of the screen's bottom, in GUI pixels, the phone's keyboard covers: the name
    /// windows rise above it, so what is typed shows.
    keyboard: f32,
}

// The places of each screen, from the mod's sizes: a window centred on the screen, its panel
// `PAD` inside it, the rows `STEP` apart.

fn inside([x, y, w, h]: Rect, (px, py): (f32, f32)) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// A window of `w` by `h`, centred as `AbstractScreen.setSizes` centres it, never off the top or
/// the left.
fn window(size: (f32, f32), w: f32, h: f32) -> Rect {
    let (sw, sh) = (size.0.floor(), size.1.floor());
    let x = ((sw / 2.0).floor() - (w / 2.0).floor()).max(0.0);
    let y = ((sh / 2.0).floor() - (h / 2.0).floor()).max(0.0);
    [x, y, w, h]
}

pub(crate) struct Select {
    pub(crate) frame: Rect,
    pub(crate) panel: Rect,
    pub(crate) close: Rect,
    pub(crate) settings: Rect,
    pub(crate) list: Rect,
    /// Move On Screen, across the panel.
    pub(crate) place: Rect,
    /// The three under it: rename the profile in use, make a new one (New), and delete the one in
    /// use.
    pub(crate) rename: Rect,
    pub(crate) add: Rect,
    pub(crate) remove: Rect,
}

pub(crate) fn select(size: (f32, f32)) -> Select {
    let frame = window(size, 164.0, 240.0);
    let (x, y) = (frame[0] + PAD, frame[1] + PAD);
    let (w, h) = (frame[2] - 2.0 * PAD, frame[3] - 2.0 * PAD);
    let bottom = y + h - ROW;
    // The three buttons of the bottom row share it; the last takes what the others leave.
    let third = ((w - 2.0 * GAP) / 3.0).floor();
    let last = x + 2.0 * (third + GAP);
    Select {
        frame,
        panel: [x, y, w, h],
        close: [x, y, ROW, ROW],
        settings: [x + w - ROW, y, ROW, ROW],
        list: [x + 1.0, y + STEP + 1.0, w - 2.0, h - 2.0 - 3.0 * STEP],
        place: [x, bottom - STEP, w, ROW],
        rename: [x, bottom, third, ROW],
        add: [x + third + GAP, bottom, third, ROW],
        remove: [last, bottom, x + w - last, ROW],
    }
}

pub(crate) struct Popup {
    pub(crate) frame: Rect,
    pub(crate) panel: Rect,
    pub(crate) close: Rect,
    /// The box a name goes in (New, Rename).
    pub(crate) input: Rect,
    /// The button that does it: Confirm, or the selection indicator's cycle button.
    pub(crate) main: Rect,
}

/// Room left between a window and the phone's keyboard above which it sits: its help's two lines
/// and the gap above them.
const KEYBOARD_GAP: f32 = 24.0;

/// A popup window of the mod, centred. `keyboard` is what the phone's keyboard covers of the
/// screen's bottom (the mod's computer has none): a window it would hide rises above it, never
/// off the top.
pub(crate) fn popup(size: (f32, f32), view: View, keyboard: f32) -> Popup {
    let width = if view == View::Remove { 114.0 } else { 164.0 };
    let mut frame = window(size, width, 56.0);
    let above = size.1.floor() - keyboard - KEYBOARD_GAP;
    if keyboard > 0.0 && frame[1] + frame[3] > above {
        frame[1] = (above - frame[3]).max(0.0);
    }
    let (x, y) = (frame[0] + PAD, frame[1] + PAD);
    let w = width - 2.0 * PAD;
    let named = matches!(view, View::Add | View::Rename);
    let input = 100.0;
    Popup {
        frame,
        panel: [x, y, w, frame[3] - 2.0 * PAD],
        close: [x, y, ROW, ROW],
        input: [x, y + STEP, input, ROW],
        main: if named {
            [x + input + GAP, y + STEP, w - input - GAP, ROW]
        } else {
            [x, y + STEP, w, ROW]
        },
    }
}

/// A list's entries are as wide as it is, less a scrollbar's width when it scrolls.
fn entry_width(list: Rect, content: f32) -> f32 {
    list[2] - if content > list[3] { BAR } else { 0.0 }
}

fn t(text: impl Into<String>) -> Text {
    Text::literal(text)
}

/// A button, drawn as the game's own: whether the pointer is on it.
fn button(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    rect: Rect,
    label: &str,
    active: bool,
    cursor: (f32, f32),
) -> bool {
    let hover = ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]);
    ui::button(
        batch,
        atlas,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        &t(label),
        active,
        hover,
    );
    hover
}

/// A window's background: the sprite's seven-pixel frame at its size, its edges and middle
/// stretched over the rest (the mod's sprites are drawn at their own size, which makes it exact).
fn frame(batch: &mut HudBatch, atlas: &HudAtlas, name: &str, [x, y, w, h]: Rect) {
    let key = key(name);
    let Some(sprite) = atlas.sprites.get(&key) else {
        return;
    };
    let (sw, sh) = (sprite.w as f32, sprite.h as f32);
    let src_x = [0.0, PAD, sw - PAD];
    let src_w = [PAD, sw - 2.0 * PAD, PAD];
    let dst_x = [x, x + PAD, x + w - PAD];
    let dst_w = [PAD, (w - 2.0 * PAD).max(0.0), PAD];
    let src_y = [0.0, PAD, sh - PAD];
    let src_h = [PAD, sh - 2.0 * PAD, PAD];
    let dst_y = [y, y + PAD, y + h - PAD];
    let dst_h = [PAD, (h - 2.0 * PAD).max(0.0), PAD];
    for row in 0..3 {
        for column in 0..3 {
            ui::blit_sprite_region(
                batch,
                atlas,
                &key,
                [src_x[column], src_y[row], src_w[column], src_h[row]],
                dst_x[column],
                dst_y[row],
                dst_w[column],
                dst_h[row],
                u32::MAX,
            );
        }
    }
}

/// A picked entry's box: a white outline round black (`AbstractSelectionList.extractSelection`).
fn picked_box(batch: &mut HudBatch, atlas: &HudAtlas, [x, y, w, h]: Rect) {
    batch.fill(atlas, x, y, w, h, u32::MAX);
    batch.fill(
        atlas,
        x + 1.0,
        y + 1.0,
        w - 2.0,
        h - 2.0,
        rgba(0, 0, 0, 255),
    );
}

/// A label the way a widget draws its own: between `left` and `right`, sliding when it is wider.
fn label(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, [left, right]: [f32; 2], rect: Rect) {
    let centre = left + ((right - left) / 2.0).floor();
    label_around(batch, atlas, text, centre, [left, right], rect);
}

/// [`label`] around the middle `centre` the mod gives it (`acceptScrolling`'s `centerX`), which is
/// not always that of the room between `left` and `right`.
fn label_around(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    text: &str,
    centre: f32,
    [left, right]: [f32; 2],
    rect: Rect,
) {
    let (top, bottom) = (rect[1], rect[1] + rect[3]);
    ui::scrolling_text_around_at(
        batch,
        atlas,
        &t(text),
        centre,
        left,
        right,
        top,
        bottom,
        ((top + bottom - 9.0) / 2.0).floor() + 1.0,
        crate::hud_overlays::now_ms(),
        u32::MAX,
    );
}

impl RaisedScreen {
    /// The page opened: the profiles, the one in use in view.
    pub fn reset(&mut self) {
        *self = Self {
            reveal: true,
            ..Self::default()
        };
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// What the phone's keyboard covers of the screen's bottom now, in GUI pixels (0 without one).
    pub fn set_keyboard(&mut self, covered: f32) {
        self.keyboard = covered.max(0.0);
    }

    /// A step back: a window over the profiles closes. False on the profiles' screen, which the
    /// page's Back leaves.
    pub fn back(&mut self, field: &mut ui::EditBox) -> bool {
        field.focused = false;
        match self.view {
            View::Select => false,
            _ => {
                self.view = View::Select;
                true
            }
        }
    }

    /// The finger lifted: no scrollbar is held.
    pub fn release(&mut self) {
        self.profiles.release();
    }

    /// Whether a world is open, where the layers can be dragged on the HUD.
    pub fn set_world(&mut self, in_world: bool) {
        self.in_world = in_world;
    }

    /// The list's place, on the screen that has it.
    fn list(&self, size: (f32, f32)) -> Option<Rect> {
        (self.view == View::Select).then(|| select(size).list)
    }

    /// The mouse wheel, or a finger's drag, over the list under `cursor`.
    pub fn scroll(&mut self, config: &Config, size: (f32, f32), cursor: (f32, f32), amount: f32) {
        if let Some(rect) = self.list(size).filter(|rect| inside(*rect, cursor)) {
            let content = config.profile_names().len() as f32 * ENTRY;
            self.profiles
                .wheel(amount, WHEEL, rect[1], rect[1] + rect[3], content);
        }
    }

    /// Whether `cursor` is on a button or a row of the list, which a finger moving from it
    /// scrolls past rather than presses (`OptionsUi::list_button_at`).
    pub fn button_at(&self, config: &Config, size: (f32, f32), cursor: (f32, f32)) -> bool {
        if self.view != View::Select {
            return false;
        }
        let g = select(size);
        let on_button = [g.close, g.settings, g.place, g.rename, g.add, g.remove]
            .iter()
            .any(|rect| inside(*rect, cursor));
        let content = config.profile_names().len() as f32 * ENTRY;
        on_button || (inside(g.list, cursor) && cursor.0 < g.list[0] + entry_width(g.list, content))
    }

    /// The row of the list under a press, after a press on its scrollbar has held it.
    fn press_list(&mut self, config: &Config, at: (f32, f32), size: (f32, f32)) -> Option<usize> {
        let rect = self.list(size)?;
        let count = config.profile_names().len();
        let content = count as f32 * ENTRY;
        let (top, bottom) = (rect[1], rect[1] + rect[3]);
        if self
            .profiles
            .press(at, rect[0] + rect[2] - BAR, top, bottom, content)
        {
            return None;
        }
        if !inside(rect, at) || at.0 >= rect[0] + entry_width(rect, content) {
            return None;
        }
        let row = ((at.1 - top + self.profiles.amount) / ENTRY).floor();
        (row >= 0.0 && (row as usize) < count).then_some(row as usize)
    }

    /// A press at `at`, or a finger moving on (`drag`), on the screen of `size`.
    pub fn click(
        &mut self,
        config: &mut Config,
        atlas: &HudAtlas,
        field: &mut ui::EditBox,
        at: (f32, f32),
        size: (f32, f32),
        drag: bool,
    ) -> Click {
        if drag {
            return self.drag(config, at, size);
        }
        match self.view {
            View::Select => self.press_select(config, field, at, size),
            _ => self.press_window(config, atlas, field, at, size),
        }
    }

    fn drag(&mut self, config: &Config, at: (f32, f32), size: (f32, f32)) -> Click {
        if let Some(rect) = self.list(size)
            && self.profiles.held()
        {
            let content = config.profile_names().len() as f32 * ENTRY;
            self.profiles
                .drag(at.1, rect[1], rect[1] + rect[3], content);
        }
        Click::Nothing
    }

    fn press_select(
        &mut self,
        config: &mut Config,
        field: &mut ui::EditBox,
        at: (f32, f32),
        size: (f32, f32),
    ) -> Click {
        if let Some(row) = self.press_list(config, at, size) {
            // A tap on a profile takes it up: the HUD is as it left it, at once.
            let Some(name) = config.profile_names().get(row).cloned() else {
                return Click::Nothing;
            };
            return if config.use_profile(&name) {
                Click::Changed
            } else {
                Click::Pressed
            };
        }
        let g = select(size);
        if inside(g.close, at) {
            return Click::Done;
        }
        if inside(g.settings, at) {
            self.view = View::Settings;
            return Click::Pressed;
        }
        if inside(g.place, at) {
            return if self.in_world {
                Click::Place
            } else {
                Click::Nothing
            };
        }
        if inside(g.add, at) {
            self.open_input(field, View::Add, "");
            return Click::Pressed;
        }
        if inside(g.rename, at) {
            let name = config.profile_active().to_owned();
            self.open_input(field, View::Rename, &name);
            return Click::Pressed;
        }
        if inside(g.remove, at) && config.profile_names().len() > 1 {
            self.view = View::Remove;
            return Click::Pressed;
        }
        Click::Nothing
    }

    fn open_input(&mut self, field: &mut ui::EditBox, view: View, value: &str) {
        self.view = view;
        field.max_length = NAME_MAX;
        field.set_value(value);
        field.focused = false;
    }

    fn press_window(
        &mut self,
        config: &mut Config,
        atlas: &HudAtlas,
        field: &mut ui::EditBox,
        at: (f32, f32),
        size: (f32, f32),
    ) -> Click {
        let p = popup(size, self.view, self.keyboard);
        if inside(p.close, at) {
            self.back(field);
            return Click::Pressed;
        }
        if matches!(self.view, View::Add | View::Rename) {
            if inside(p.input, at) {
                if !field.focused {
                    field.reset_blink();
                }
                field.focused = true;
                field.click(atlas, at.0, false, false);
                return Click::Nothing;
            }
            // A press anywhere else leaves the box.
            field.focused = false;
        }
        if inside(p.main, at) {
            return self.confirm(config, field);
        }
        Click::Nothing
    }

    /// Whether a name can be given to a profile: not blank, and not one a profile has.
    fn name_ok(&self, config: &Config, name: &str) -> bool {
        !name.is_empty() && !config.profile_named(name)
    }

    /// What the window's button does (Confirm, or the indicator's cycle button): also what Enter
    /// does in the name box.
    pub fn confirm(&mut self, config: &mut Config, field: &mut ui::EditBox) -> Click {
        let name = field.value.trim().to_owned();
        match self.view {
            View::Add if self.name_ok(config, &name) => {
                config.new_profile(&name);
                self.back(field);
                self.reveal = true;
                Click::Changed
            }
            View::Rename if self.name_ok(config, &name) => {
                config.rename_profile(&name);
                self.back(field);
                self.reveal = true;
                Click::Changed
            }
            View::Remove => {
                let done = config.delete_profile();
                self.back(field);
                self.reveal = true;
                if done { Click::Changed } else { Click::Pressed }
            }
            View::Settings => {
                let how = &mut config.settings.selection_indicator;
                *how = how.cycle(false);
                Click::Changed
            }
            _ => Click::Nothing,
        }
    }

    /// The lines of help under the window: what to do here, in plain words. The first is the one
    /// a short screen has room for.
    fn help(&self, config: &Config, typed: &str) -> Vec<String> {
        // What the mod's tooltip on a greyed Confirm says, where there is no pointer to rest on it:
        // a name another profile has. A rename's own name is not one that is wrong, only unchanged.
        let own = self.view == View::Rename && config.profile_active() == typed;
        if matches!(self.view, View::Add | View::Rename) && config.profile_named(typed) && !own {
            return vec![format!(
                "A profile already exists under the name '{typed}'."
            )];
        }
        let lines: &[&str] = match self.view {
            View::Select if self.in_world => &[
                "Tap a profile to use it. Changes are kept in it.",
                "Move On Screen: move, resize and hide the HUD.",
            ],
            View::Select => &[
                "Tap a profile to use it. Changes are kept in it.",
                "Move On Screen needs a world.",
            ],
            View::Add => &[
                "Tap the box, type a name, then tap Confirm.",
                "It starts with the default layout.",
            ],
            View::Rename => &["Tap the box, type the new name, then tap Confirm."],
            View::Remove => &["Tap Confirm to delete this profile. The next one is used."],
            View::Settings => {
                return vec![config.settings.selection_indicator.description().to_owned()];
            }
        };
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// Draws the screen; what a tooltip would say, where the pointer rests on something that
    /// has one.
    pub fn draw(
        &mut self,
        config: &Config,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        field: &mut ui::EditBox,
        cursor: (f32, f32),
    ) -> Option<Vec<Text>> {
        let size = (batch.width, batch.height);
        let (tip, window) = match self.view {
            View::Select => (self.draw_select(config, batch, atlas, cursor), None),
            view => {
                // The profiles stay up behind a window, dimmed, and take no pointer.
                self.draw_select(config, batch, atlas, (-1.0, -1.0));
                batch.fill(
                    atlas,
                    0.0,
                    0.0,
                    batch.width,
                    batch.height,
                    rgba(16, 16, 16, 200),
                );
                (
                    self.draw_window(config, batch, atlas, field, cursor),
                    Some(popup(size, view, self.keyboard).frame),
                )
            }
        };
        let frame = window.unwrap_or(select(size).frame);
        let typed = if matches!(self.view, View::Add | View::Rename) {
            field.value.trim()
        } else {
            ""
        };
        self.draw_help(config, batch, atlas, frame, typed);
        tip
    }

    /// The help, under the window if the screen has the room for each line.
    fn draw_help(
        &self,
        config: &Config,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        frame: Rect,
        typed: &str,
    ) {
        let width = (batch.width - 16.0).clamp(100.0, 400.0);
        let lines: Vec<Text> = self
            .help(config, typed)
            .iter()
            .flat_map(|line| atlas.font.split(&t(line.as_str()), width))
            .collect();
        // Above the phone's keyboard, where one is up.
        let room = batch.height - self.keyboard - (frame[1] + frame[3]) - 4.0;
        let fit = (room / 10.0).floor().max(0.0) as usize;
        for (i, line) in lines.iter().take(fit).enumerate() {
            let y = frame[1] + frame[3] + 4.0 + i as f32 * 10.0;
            ui::centered_text(batch, atlas, line, 0.0, y, batch.width, GRAY);
        }
    }

    /// The profiles' screen: the list, and the buttons under it.
    fn draw_select(
        &mut self,
        config: &Config,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        cursor: (f32, f32),
    ) -> Option<Vec<Text>> {
        let g = select(batch_size(batch));
        let mut tip = None;
        frame(batch, atlas, "select/background", g.frame);
        button(batch, atlas, g.close, "\u{D7}", true, cursor);
        if button(batch, atlas, g.settings, "...", true, cursor) {
            tip = Some(vec![t("Configure settings.")]);
        }
        let [x, y, w, _] = g.panel;
        label(
            batch,
            atlas,
            "Profiles",
            [x + ROW + GAP, x + w - ROW - GAP],
            [x, y, w, ROW],
        );
        let names = config.profile_names();
        let several = names.len() > 1;
        for (rect, text, active, says) in [
            (
                g.place,
                "Move On Screen",
                self.in_world,
                if self.in_world {
                    "Drag the HUD to where you want it. Resize or hide some parts."
                } else {
                    "Needs a world: open one to drag the HUD."
                },
            ),
            (g.rename, "Rename", true, "Rename the profile in use."),
            (
                g.add,
                "New",
                true,
                "Start a new profile with the default layout.",
            ),
            (
                g.remove,
                "Delete",
                several,
                if several {
                    "Delete the profile in use."
                } else {
                    "The only profile is not deleted."
                },
            ),
        ] {
            if button(batch, atlas, rect, text, active, cursor) {
                tip = Some(vec![t(says)]);
            }
        }
        let list = g.list;
        let content = names.len() as f32 * ENTRY;
        let active = config.profile_active();
        if std::mem::take(&mut self.reveal)
            && let Some(at) = names.iter().position(|name| name == active)
        {
            let top = at as f32 * ENTRY;
            if top < self.profiles.amount {
                self.profiles.amount = top;
            } else if top + ENTRY > self.profiles.amount + list[3] {
                self.profiles.amount = top + ENTRY - list[3];
            }
        }
        self.profiles.clamp(list[1], list[1] + list[3], content);
        let wide = entry_width(list, content);
        let start = batch.vertices.len();
        for (i, name) in names.iter().enumerate() {
            let top = list[1] + i as f32 * ENTRY - self.profiles.amount;
            if top + ENTRY < list[1] || top > list[1] + list[3] {
                continue;
            }
            if name == active {
                picked_box(batch, atlas, [list[0], top, wide, ENTRY]);
            }
            label(
                batch,
                atlas,
                name,
                [list[0] + GAP, list[0] + wide - GAP],
                [list[0], top, wide, ENTRY],
            );
        }
        batch.clip_since(
            start,
            list[0],
            list[1],
            list[0] + list[2],
            list[1] + list[3],
        );
        ui::scrollbar(
            batch,
            atlas,
            list[0] + list[2] - BAR,
            list[1],
            list[1] + list[3],
            content,
            self.profiles.amount,
        );
        tip
    }

    /// The settings, and the windows that save, rename and delete a profile: `AbstractPopupScreen`.
    fn draw_window(
        &mut self,
        config: &Config,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        field: &mut ui::EditBox,
        cursor: (f32, f32),
    ) -> Option<Vec<Text>> {
        let p = popup(batch_size(batch), self.view, self.keyboard);
        let mut tip = None;
        frame(batch, atlas, "popup/background", p.frame);
        button(batch, atlas, p.close, "\u{D7}", true, cursor);
        let heading = match self.view {
            View::Add => "New Profile",
            View::Rename => "Rename Profile",
            View::Remove => "Delete Profile",
            _ => "Settings",
        };
        let [x, y, w, _] = p.panel;
        label_around(
            batch,
            atlas,
            heading,
            x + (w / 2.0).floor(),
            [x + ROW + GAP, x + w],
            [x, y, w, ROW],
        );
        match self.view {
            View::Settings => {
                let how = config.settings.selection_indicator;
                let text = format!("Selection Indicator: {}", how.name());
                if button(batch, atlas, p.main, &text, true, cursor) {
                    tip = Some(how.tooltip().lines().map(t).collect());
                }
            }
            View::Remove => {
                button(batch, atlas, p.main, "Confirm", true, cursor);
            }
            _ => {
                field.x = p.input[0];
                field.y = p.input[1];
                field.width = p.input[2];
                field.height = p.input[3];
                field.message = "Enter Profile Name".into();
                field.suggestion = field.value.is_empty().then(|| "Enter Profile Name".into());
                field.draw(batch, atlas, None);
                let name = field.value.trim();
                let exists = config.profile_named(name);
                let ok = self.name_ok(config, name);
                if button(batch, atlas, p.main, "Confirm", ok, cursor) && exists {
                    tip = Some(vec![t(format!(
                        "A profile already exists under the name '{name}'."
                    ))]);
                }
            }
        }
        tip
    }
}

fn batch_size(batch: &HudBatch) -> (f32, f32) {
    (batch.width, batch.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raised::{HOTBAR, SelectionIndicator};

    /// A phone's screen in landscape at a GUI scale of 4: 2400 by 1080 pixels.
    const WINDOW: [u32; 2] = [2400, 1080];
    const SIZE: (f32, f32) = (600.0, 270.0);

    fn atlas() -> HudAtlas {
        HudAtlas::build(&horizon_assets::resource_source::ResourceSource::directory(
            (std::path::Path::new("/nonexistent/horizon-test-assets")).to_owned(),
        ))
        .unwrap()
    }

    fn centre(rect: Rect) -> (f32, f32) {
        (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
    }

    struct Fixture {
        screen: RaisedScreen,
        config: Config,
        field: ui::EditBox,
        atlas: HudAtlas,
    }

    impl Fixture {
        fn new() -> Self {
            let mut field = ui::EditBox::new(0.0, 0.0, 100.0, 20.0);
            field.focused = false;
            Self {
                screen: RaisedScreen::default(),
                config: Config::default(),
                field,
                atlas: atlas(),
            }
        }

        fn press(&mut self, rect: Rect) -> Click {
            let release = self.screen.click(
                &mut self.config,
                &self.atlas,
                &mut self.field,
                centre(rect),
                SIZE,
                false,
            );
            self.screen.release();
            release
        }

        /// The row `n` of the profiles' list, as it is drawn with the list `scroll` pixels down.
        fn row(n: usize, scroll: f32) -> Rect {
            let list = select(SIZE).list;
            [
                list[0],
                list[1] + n as f32 * ENTRY - scroll,
                list[2] - BAR,
                ENTRY,
            ]
        }

        fn draw(&mut self, cursor: (f32, f32)) -> HudBatch {
            let mut batch = HudBatch::scratch(WINDOW);
            self.screen.draw(
                &self.config,
                &mut batch,
                &self.atlas,
                &mut self.field,
                cursor,
            );
            batch
        }
    }

    #[test]
    fn the_windows_are_the_mods_sizes_in_the_mods_places() {
        let g = select((427.0, 240.0));
        // Centred: 427 / 2 = 213, less half of 164.
        assert_eq!(g.frame, [131.0, 0.0, 164.0, 240.0]);
        assert_eq!(g.panel, [138.0, 7.0, 150.0, 226.0]);
        assert_eq!(g.list, [139.0, 30.0, 148.0, 158.0]);
        assert_eq!(g.place, [138.0, 191.0, 150.0, 20.0]);
        assert_eq!(g.rename, [138.0, 213.0, 48.0, 20.0]);
        assert_eq!(g.add, [188.0, 213.0, 48.0, 20.0]);
        assert_eq!(g.remove, [238.0, 213.0, 50.0, 20.0]);
        assert_eq!(g.settings, [268.0, 7.0, 20.0, 20.0]);
        let g = popup((427.0, 240.0), View::Add, 0.0);
        assert_eq!(g.input, [138.0, 121.0, 100.0, 20.0]);
        assert_eq!(g.main, [240.0, 121.0, 48.0, 20.0]);
        assert_eq!(popup((427.0, 240.0), View::Remove, 0.0).frame[2], 114.0);
    }

    #[test]
    fn a_tap_on_the_raised_name_box_is_where_the_keyboard_left_it() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        assert_eq!(f.press(g.add), Click::Pressed);
        // The keyboard comes up over the lower part: the box is drawn and read higher.
        f.screen.set_keyboard(130.0);
        let old = popup(SIZE, View::Add, 0.0);
        let new = popup(SIZE, View::Add, 130.0);
        assert!(new.input[1] < old.input[1]);
        assert_eq!(f.press(old.input), Click::Nothing);
        assert!(!f.field.focused, "its old place is not the box any more");
        assert_eq!(f.press(new.input), Click::Nothing);
        assert!(f.field.focused);
        // And it is drawn there: the box is laid where a tap reads it, above the keyboard.
        let batch = f.draw((0.0, 0.0));
        assert!(!batch.vertices.is_empty());
        assert_eq!((f.field.x, f.field.y), (new.input[0], new.input[1]));
        f.field.insert_text("Up");
        assert_eq!(f.press(new.main), Click::Changed);
        assert_eq!(f.config.profile_names(), ["Default", "Up"]);
    }

    #[test]
    fn the_name_window_rises_above_the_phones_keyboard() {
        let size = (427.0, 240.0);
        let plain = popup(size, View::Add, 0.0);
        // A keyboard over the lower half would hide the box: the window sits above it.
        let up = popup(size, View::Add, 120.0);
        assert!(up.frame[1] + up.frame[3] <= 240.0 - 120.0);
        assert!(up.input[1] + up.input[3] <= 240.0 - 120.0);
        assert_eq!(up.input[0], plain.input[0], "it only rises");
        assert_eq!(up.frame[2..], plain.frame[2..]);
        // One below the window moves nothing, and a tall one never takes it off the top.
        assert_eq!(popup(size, View::Add, 40.0).frame, plain.frame);
        assert_eq!(popup(size, View::Add, 500.0).frame[1], 0.0);
        assert_eq!(popup(size, View::Remove, 0.0).frame[1], plain.frame[1]);
    }

    #[test]
    fn the_textures_are_in_the_atlas() {
        let atlas = atlas();
        for (name, _) in SPRITES {
            assert!(atlas.sprites.contains_key(&key(name)), "{name}");
        }
    }

    /// A tap on a profile takes it up: the HUD is as it left it, at once, and the config is saved.
    #[test]
    fn a_tap_on_a_profile_takes_it_up_at_once() {
        let mut f = Fixture::new();
        assert!(f.config.new_profile("Wide"));
        f.config = f.config.placed(HOTBAR, [0, -30]);
        assert_eq!(f.config.shift(HOTBAR), [0, -32]);
        // "Default" is listed first, "Wide" is the one in use.
        assert_eq!(f.press(Fixture::row(0, 0.0)), Click::Changed);
        assert_eq!(f.config.profile_active(), "Default");
        assert_eq!(f.config.shift(HOTBAR), [0, -2]);
        // The one in use is not taken again.
        assert_eq!(f.press(Fixture::row(0, 0.0)), Click::Pressed);
        assert_eq!(f.press(Fixture::row(1, 0.0)), Click::Changed);
        assert_eq!(f.config.profile_active(), "Wide");
        assert_eq!(f.config.shift(HOTBAR), [0, -32]);
        // Under the last row there is nothing.
        assert_eq!(f.press(Fixture::row(2, 0.0)), Click::Nothing);
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }

    /// New makes a profile, Rename renames the one in use, and Delete asks first and takes the
    /// next one up.
    #[test]
    fn the_profiles_screen_saves_renames_and_deletes_by_name() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        // The only profile is not deleted.
        assert_eq!(f.press(g.remove), Click::Nothing);
        assert_eq!(f.screen.view(), View::Select);
        // New: the window, a name, Confirm.
        assert_eq!(f.press(g.add), Click::Pressed);
        assert_eq!(f.screen.view(), View::Add);
        let p = popup(SIZE, View::Add, 0.0);
        assert_eq!(f.press(p.main), Click::Nothing, "a blank name is refused");
        assert_eq!(f.press(p.input), Click::Nothing);
        assert!(f.field.focused);
        f.field.insert_text("Mine");
        assert_eq!(f.press(p.main), Click::Changed);
        assert_eq!(f.screen.view(), View::Select);
        assert_eq!(f.config.profile_names(), ["Default", "Mine"]);
        assert_eq!(f.config.profile_active(), "Mine");
        assert!(!f.field.focused, "the box lets go when the window closes");
        // Rename opens with the name of the one in use in the box.
        assert_eq!(f.press(g.rename), Click::Pressed);
        assert_eq!(f.field.value, "Mine");
        let p = popup(SIZE, View::Rename, 0.0);
        assert_eq!(f.press(p.main), Click::Nothing, "its own name is taken");
        f.field.set_value("Default");
        assert_eq!(
            f.press(p.main),
            Click::Nothing,
            "another profile's is taken"
        );
        f.field.set_value("  ");
        assert_eq!(f.press(p.main), Click::Nothing, "blank is refused");
        f.field.set_value("Zed");
        assert_eq!(
            f.screen.confirm(&mut f.config, &mut f.field),
            Click::Changed
        );
        assert_eq!(f.config.profile_names(), ["Default", "Zed"]);
        assert_eq!(f.config.profile_active(), "Zed");
        // Delete asks first: closing the window keeps the profile.
        assert_eq!(f.press(g.remove), Click::Pressed);
        assert_eq!(f.screen.view(), View::Remove);
        assert!(f.screen.back(&mut f.field));
        assert_eq!(
            f.config.profile_names(),
            ["Default", "Zed"],
            "closing keeps it"
        );
        assert_eq!(f.press(g.remove), Click::Pressed);
        assert_eq!(f.press(popup(SIZE, View::Remove, 0.0).main), Click::Changed);
        assert_eq!(f.config.profile_names(), ["Default"]);
        assert_eq!(f.config.profile_active(), "Default");
        assert_eq!(f.press(g.remove), Click::Nothing, "the only one is kept");
        // The cross leaves the page.
        assert_eq!(f.press(g.close), Click::Done);
    }

    /// New starts a profile with the default layout, whatever the one in use has moved, sized or
    /// hidden, and the HUD is the default at once; the profile it leaves is as it was.
    #[test]
    fn new_starts_the_default_layout_and_the_profile_left_is_as_it_was() {
        use crate::raised::{Look, SCOREBOARD, TOASTS};
        let mut f = Fixture::new();
        f.config = f.config.placed(HOTBAR, [0, -30]);
        assert!(f.config.set_scale(SCOREBOARD, 70));
        assert!(f.config.set_hidden(TOASTS, true));
        let g = select(SIZE);
        assert_eq!(f.press(g.add), Click::Pressed);
        assert_eq!(f.screen.view(), View::Add);
        // The window says what it makes, and nothing on the screen speaks of saving.
        let help = f.screen.help(&f.config, "").join(" ");
        assert!(help.contains("default layout"), "{help}");
        for view in [
            View::Select,
            View::Settings,
            View::Add,
            View::Rename,
            View::Remove,
        ] {
            f.screen.view = view;
            for in_world in [false, true] {
                f.screen.in_world = in_world;
                let lines = f.screen.help(&f.config, "").join(" ");
                assert!(!lines.contains("Save"), "{view:?}: {lines}");
            }
        }
        f.screen.view = View::Add;
        let p = popup(SIZE, View::Add, 0.0);
        assert_eq!(f.press(p.input), Click::Nothing);
        f.field.insert_text("Fresh");
        assert_eq!(f.press(p.main), Click::Changed);
        assert_eq!(f.config.profile_active(), "Fresh");
        assert_eq!(f.config.shift(HOTBAR), [0, -2], "the default layout");
        assert_eq!(f.config.look(SCOREBOARD), Look::default());
        assert_eq!(f.config.look(TOASTS), Look::default());
        // A tap on the one left brings its layout and its looks back.
        assert_eq!(f.press(Fixture::row(0, 0.0)), Click::Changed);
        assert_eq!(f.config.profile_active(), "Default");
        assert_eq!(f.config.shift(HOTBAR), [0, -32]);
        assert_eq!(f.config.look(SCOREBOARD).scale, 70);
        assert!(f.config.look(TOASTS).hidden);
        // A name another profile has still makes nothing.
        assert_eq!(f.press(g.add), Click::Pressed);
        f.field.set_value("Fresh");
        assert_eq!(f.press(p.main), Click::Nothing);
        assert_eq!(f.config.profile_names(), ["Default", "Fresh"]);
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }

    /// The list scrolls when there are more profiles than it shows, and a tap reads the row it is on.
    #[test]
    fn the_list_scrolls_and_a_tap_reads_the_row_it_is_on() {
        let mut f = Fixture::new();
        for n in 0..12 {
            assert!(f.config.new_profile(&format!("P{n:02}")));
        }
        let g = select(SIZE);
        // "Default" sorts first; "P11" is the one in use, last of 13 rows: 312 pixels in a list
        // of 158.
        assert_eq!(f.press(Fixture::row(1, 0.0)), Click::Changed);
        assert_eq!(f.config.profile_active(), "P00");
        f.screen.scroll(&f.config, SIZE, centre(g.list), -3.0);
        assert_eq!(f.screen.profiles.amount, 54.0);
        f.screen.scroll(&f.config, SIZE, centre(g.list), -30.0);
        assert_eq!(
            f.screen.profiles.amount,
            312.0 - 158.0,
            "to the end and no further"
        );
        assert_eq!(f.press(Fixture::row(12, 154.0)), Click::Changed);
        assert_eq!(f.config.profile_active(), "P11");
        // Opening the page brings the one in use into view.
        f.screen.reset();
        let _ = f.draw((-1.0, -1.0));
        assert_eq!(f.screen.profiles.amount, 312.0 - 158.0);
        // Fingers on the list scroll past the rows rather than press them.
        assert!(
            f.screen
                .button_at(&f.config, SIZE, centre(Fixture::row(0, 0.0)))
        );
        assert!(!f.screen.button_at(&f.config, SIZE, (0.0, 0.0)));
    }

    /// Move On Screen opens the drag editor over a world, and does nothing without one.
    #[test]
    fn move_on_screen_asks_for_the_drag_editor_only_with_a_world() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        assert_eq!(f.press(g.place), Click::Nothing, "no world");
        f.screen.set_world(true);
        assert_eq!(f.press(g.place), Click::Place);
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }

    /// The settings window cycles the selection indicator; the page's Back steps out of each
    /// window before it leaves.
    #[test]
    fn the_settings_window_cycles_and_back_steps_out() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        assert_eq!(f.press(g.settings), Click::Pressed);
        assert_eq!(f.screen.view(), View::Settings);
        let was = f.config.settings.selection_indicator;
        assert_eq!(was, SelectionIndicator::Auto);
        assert_eq!(
            f.press(popup(SIZE, View::Settings, 0.0).main),
            Click::Changed
        );
        assert_eq!(f.config.settings.selection_indicator, was.cycle(false));
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
        assert!(f.screen.back(&mut f.field));
        assert_eq!(f.screen.view(), View::Select);
        assert!(
            !f.screen.back(&mut f.field),
            "the profiles' screen is left by the page"
        );
    }

    /// Each window draws, over the profiles dimmed.
    #[test]
    fn every_window_draws() {
        let mut f = Fixture::new();
        assert!(f.config.new_profile("Other"));
        let g = select(SIZE);
        let profiles = f.draw((-1.0, -1.0)).vertices.len();
        assert!(profiles > 0);
        for rect in [g.settings, g.add, g.rename, g.remove] {
            assert_eq!(f.press(rect), Click::Pressed);
            assert_ne!(f.screen.view(), View::Select);
            assert!(
                f.draw((-1.0, -1.0)).vertices.len() > profiles,
                "{:?}",
                f.screen.view()
            );
            assert!(f.screen.back(&mut f.field));
        }
    }
}
