//! Raised's screens, as the mod draws them (`client/gui/screens` in `yurisuika/Raised`): the list
//! of groups, the editor of one group (its layers, where each one sits, the group's two offsets),
//! the settings, and the small windows that add, rename and remove a group. `raised.rs` holds
//! what they edit.
//!
//! The sizes, the places, the textures and the words are the mod's, so what its players know
//! works here. A finger needs two things the mod's mouse does not, and they are the only
//! differences: a tap on a layer moves it between the lists (a mouse has a hover to show the
//! arrow, a finger has none), and a line or two of help stands under the window where the screen
//! has room for them.

use crate::{
    hud::{HudAtlas, HudBatch, rgba},
    raised::{self, Config, Position},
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
/// The longest name a group may have (the mod's box takes 32 characters).
pub const NAME_MAX: usize = 32;

/// The mod's textures, by their names under `raised:gui/sprites/`: its three windows, the arrows
/// of its layer lists, the nine glyphs of the position button (one sheet, 16 pixels each) and
/// the icon of each layer of the game.
const SPRITES: &[(&str, &[u8])] = &[
    (
        "select/background",
        include_bytes!("../../horizon-client/assets/raised/select_background.png"),
    ),
    (
        "edit/background",
        include_bytes!("../../horizon-client/assets/raised/edit_background.png"),
    ),
    (
        "popup/background",
        include_bytes!("../../horizon-client/assets/raised/popup_background.png"),
    ),
    (
        "layer_list/select",
        include_bytes!("../../horizon-client/assets/raised/select.png"),
    ),
    (
        "layer_list/select_highlighted",
        include_bytes!("../../horizon-client/assets/raised/select_highlighted.png"),
    ),
    (
        "layer_list/unselect",
        include_bytes!("../../horizon-client/assets/raised/unselect.png"),
    ),
    (
        "layer_list/unselect_highlighted",
        include_bytes!("../../horizon-client/assets/raised/unselect_highlighted.png"),
    ),
    (
        "position",
        include_bytes!("../../horizon-client/assets/raised/position.png"),
    ),
    // The hotbar's square selection indicator, which Replace draws (a pack's own wins, as
    // `hud/hotbar_selection`: `raised::SQUARE_SPRITE_KEY`).
    (
        "hud/hotbar_selection_default",
        include_bytes!("../../horizon-client/assets/raised/hotbar_selection.png"),
    ),
    (
        "layer/default",
        include_bytes!("../../horizon-client/assets/raised/layer_default.png"),
    ),
    (
        "layer/minecraft/action_bar",
        include_bytes!("../../horizon-client/assets/raised/layer_action_bar.png"),
    ),
    (
        "layer/minecraft/bossbar",
        include_bytes!("../../horizon-client/assets/raised/layer_bossbar.png"),
    ),
    (
        "layer/minecraft/chat",
        include_bytes!("../../horizon-client/assets/raised/layer_chat.png"),
    ),
    (
        "layer/minecraft/chat_input",
        include_bytes!("../../horizon-client/assets/raised/layer_chat_input.png"),
    ),
    (
        "layer/minecraft/closed_captions",
        include_bytes!("../../horizon-client/assets/raised/layer_closed_captions.png"),
    ),
    (
        "layer/minecraft/effects",
        include_bytes!("../../horizon-client/assets/raised/layer_effects.png"),
    ),
    (
        "layer/minecraft/hotbar",
        include_bytes!("../../horizon-client/assets/raised/layer_hotbar.png"),
    ),
    (
        "layer/minecraft/player_list",
        include_bytes!("../../horizon-client/assets/raised/layer_player_list.png"),
    ),
    (
        "layer/minecraft/scoreboard",
        include_bytes!("../../horizon-client/assets/raised/layer_scoreboard.png"),
    ),
    (
        "layer/minecraft/titles",
        include_bytes!("../../horizon-client/assets/raised/layer_titles.png"),
    ),
    (
        "layer/minecraft/toasts",
        include_bytes!("../../horizon-client/assets/raised/layer_toasts.png"),
    ),
    (
        "layer/minecraft/unknown",
        include_bytes!("../../horizon-client/assets/raised/layer_unknown.png"),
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

/// Which screen of the mod is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// `SelectScreen`: the groups.
    #[default]
    Select,
    /// `EditScreen`: one group's layers and offsets.
    Edit,
    /// `SettingsScreen`, `AddScreen`, `RenameScreen` and `RemoveScreen`: small windows over the
    /// groups.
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
    /// A slider moved: the config is saved; the click sounds when the finger lifts.
    Dragged,
    /// The cross of the groups' screen: the page closes.
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    Groups,
    Selected,
    Available,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

/// Raised's screens and what is picked on them.
#[derive(Default)]
pub struct RaisedScreen {
    view: View,
    /// The group picked on the groups' screen, which Edit, Rename and Remove act on.
    group: Option<String>,
    /// The mod whose layers the editor's right list shows: its place in `layer_namespaces`.
    namespace: usize,
    groups: ui::Scroll,
    selected: ui::Scroll,
    available: ui::Scroll,
    /// The row picked in the selected layers' list (a press on it, its position button too): it stays
    /// lit, as a list's picked row.
    picked: Option<String>,
    /// The row picked in the available layers' list.
    picked_available: Option<String>,
    /// The offset slider a finger is on.
    slider: Option<Axis>,
    /// The groups' list brings the picked group into view the next time it is drawn.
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
    pub(crate) edit: Rect,
    pub(crate) rename: Rect,
    pub(crate) add: Rect,
    pub(crate) remove: Rect,
}

pub(crate) fn select(size: (f32, f32)) -> Select {
    let frame = window(size, 164.0, 240.0);
    let (x, y) = (frame[0] + PAD, frame[1] + PAD);
    let (w, h) = (frame[2] - 2.0 * PAD, frame[3] - 2.0 * PAD);
    let bottom = y + h - ROW;
    // Edit and Rename share what the two squares and the gaps leave.
    let wide = (w - (GAP + (GAP + ROW + GAP + ROW))) / 2.0;
    Select {
        frame,
        panel: [x, y, w, h],
        close: [x, y, ROW, ROW],
        settings: [x + w - ROW, y, ROW, ROW],
        list: [x + 1.0, y + STEP + 1.0, w - 2.0, h - 2.0 - 2.0 * STEP],
        edit: [x, bottom, wide, ROW],
        rename: [x + wide + GAP, bottom, wide, ROW],
        add: [x + w - ROW - GAP - ROW, bottom, ROW, ROW],
        remove: [x + w - ROW, bottom, ROW, ROW],
    }
}

pub(crate) struct Edit {
    pub(crate) frame: Rect,
    /// The two panels: the group's layers, and the mod's.
    pub(crate) left: Rect,
    pub(crate) right: Rect,
    pub(crate) back: Rect,
    pub(crate) previous: Rect,
    pub(crate) next: Rect,
    pub(crate) selected: Rect,
    pub(crate) available: Rect,
    pub(crate) x: Rect,
    pub(crate) y: Rect,
}

pub(crate) fn edit(size: (f32, f32)) -> Edit {
    let frame = window(size, 320.0, 240.0);
    let (left, top) = (frame[0] + PAD, frame[1] + PAD);
    let w = (frame[2] - (6.0 + 2.0 * PAD)) / 2.0;
    let h = frame[3] - 2.0 * PAD;
    let right = left + w + 6.0;
    let slider = top + h - ROW;
    let list = |x: f32| [x + 1.0, top + STEP + 1.0, w - 2.0, h - 2.0 - 2.0 * STEP];
    Edit {
        frame,
        left: [left, top, w, h],
        right: [right, top, w, h],
        back: [left, top, ROW, ROW],
        previous: [right, top, ROW, ROW],
        next: [right + w - ROW, top, ROW, ROW],
        selected: list(left),
        available: list(right),
        x: [left, slider, w, ROW],
        y: [right, slider, w, ROW],
    }
}

pub(crate) struct Popup {
    pub(crate) frame: Rect,
    pub(crate) panel: Rect,
    pub(crate) close: Rect,
    /// The box a name goes in (Add, Rename).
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

/// The most an offset goes to: the screen's width or height in GUI pixels.
fn most(size: (f32, f32), axis: Axis) -> i32 {
    let side = match axis {
        Axis::X => size.0,
        Axis::Y => size.1,
    };
    (side.ceil() as i32).max(1)
}

/// `Parse.parsePath`: dashes and underscores read as spaces, and each word starts with a capital.
fn title(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut start = true;
    for c in path.chars() {
        let c = if matches!(c, '_' | '-') { ' ' } else { c };
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = c.is_whitespace();
    }
    out
}

fn path_of(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, path)| path)
}

/// The layers a group holds that this game has, by id (`EditScreen.listSelectedLayers`).
fn selected_layers(config: &Config, group: &str) -> Vec<String> {
    config
        .groups
        .get(group)
        .map(|group| {
            group
                .layers
                .keys()
                .filter(|id| raised::layer_info(id).is_some())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The layers of one mod that a group does not hold, by id (`EditScreen.listAvailableLayers`).
fn available_layers(config: &Config, group: &str, namespace: &str) -> Vec<&'static str> {
    let held = config.groups.get(group);
    let mut ids: Vec<&'static str> = raised::LAYERS
        .iter()
        .chain(raised::mod_layers())
        .filter(|layer| layer.namespace() == namespace)
        .filter(|layer| held.is_none_or(|group| !group.layers.contains_key(layer.id)))
        .map(|layer| layer.id)
        .collect();
    ids.sort_unstable();
    ids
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

/// The glyph a position button wears: one of the sheet's nine, drawn as text is, with its shadow.
fn glyph(batch: &mut HudBatch, atlas: &HudAtlas, at: Position, [x, y, ..]: Rect) {
    let key = key("position");
    let n = Position::ALL.iter().position(|p| *p == at).unwrap_or(0) as f32;
    let src = [n * 16.0, 0.0, 16.0, 16.0];
    let shadow = rgba(63, 63, 63, 255);
    ui::blit_sprite_region(
        batch,
        atlas,
        &key,
        src,
        x + 3.0,
        y + 3.0,
        16.0,
        16.0,
        shadow,
    );
    ui::blit_sprite_region(
        batch,
        atlas,
        &key,
        src,
        x + 2.0,
        y + 2.0,
        16.0,
        16.0,
        u32::MAX,
    );
}

/// A layer's icon: the mod's for the game's layers, the plain one for any other.
fn icon_key(atlas: &HudAtlas, id: &str) -> String {
    let own = key(&format!(
        "layer/{}/{}",
        raised::namespace_of(id),
        path_of(id)
    ));
    if atlas.sprites.contains_key(&own) {
        own
    } else {
        key("layer/default")
    }
}

/// A label the way a widget draws its own: between `left` and `right`, sliding when it is wider.
fn label(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, [left, right]: [f32; 2], rect: Rect) {
    let centre = left + ((right - left) / 2.0).floor();
    label_around(batch, atlas, text, centre, [left, right], rect);
}

/// [`label`] around the middle `centre` the mod gives it (`acceptScrolling`'s `centerX`), which is
/// not always that of the room between `left` and `right`: beside an icon it still sits on the
/// middle of the whole row.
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

/// What an empty list says, grey, in the middle of its panel.
fn empty(batch: &mut HudBatch, atlas: &HudAtlas, text: &str, panel: Rect, list: Rect) {
    let y = list[1] + (list[3] / 2.0).floor() - 4.0;
    ui::centered_text(batch, atlas, &t(text), panel[0], y, panel[2], GRAY);
}

impl RaisedScreen {
    /// The page opened: the groups' screen, nothing picked.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// What the phone's keyboard covers of the screen's bottom now, in GUI pixels (0 without one).
    pub fn set_keyboard(&mut self, covered: f32) {
        self.keyboard = covered.max(0.0);
    }

    /// The group picked, if it is still there.
    fn picked(&self, config: &Config) -> Option<&str> {
        self.group
            .as_deref()
            .filter(|name| config.groups.contains_key(*name))
    }

    /// A group taken away by some other means (the file) is not picked any more, and the screens
    /// that act on one go back to the groups.
    fn forget(&mut self, config: &Config) {
        if self.picked(config).is_none() {
            self.group = None;
            if matches!(self.view, View::Edit | View::Rename | View::Remove) {
                self.view = View::Select;
            }
        }
    }

    fn namespace(&self) -> &'static str {
        let all = raised::layer_namespaces();
        all[self.namespace.min(all.len() - 1)]
    }

    fn lists(&self, size: (f32, f32)) -> Vec<(List, Rect)> {
        match self.view {
            View::Select => vec![(List::Groups, select(size).list)],
            View::Edit => {
                let edit = edit(size);
                vec![
                    (List::Selected, edit.selected),
                    (List::Available, edit.available),
                ]
            }
            _ => Vec::new(),
        }
    }

    fn count(&self, config: &Config, list: List) -> usize {
        let group = self.group.as_deref().unwrap_or_default();
        match list {
            List::Groups => config.groups.len(),
            List::Selected => selected_layers(config, group).len(),
            List::Available => available_layers(config, group, self.namespace()).len(),
        }
    }

    fn scroll_mut(&mut self, list: List) -> &mut ui::Scroll {
        match list {
            List::Groups => &mut self.groups,
            List::Selected => &mut self.selected,
            List::Available => &mut self.available,
        }
    }

    /// A step back: a window over the groups closes, the editor goes back to the groups. False on
    /// the groups' screen, which the page's Back leaves.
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

    /// The finger lifted: no slider or scrollbar is held. Whether a slider was.
    pub fn release(&mut self) -> bool {
        self.groups.release();
        self.selected.release();
        self.available.release();
        self.slider.take().is_some()
    }

    /// The mouse wheel, or a finger's drag, over the list under `cursor`.
    pub fn scroll(&mut self, config: &Config, size: (f32, f32), cursor: (f32, f32), amount: f32) {
        for (list, rect) in self.lists(size) {
            if !inside(rect, cursor) {
                continue;
            }
            let content = self.count(config, list) as f32 * ENTRY;
            self.scroll_mut(list)
                .wheel(amount, WHEEL, rect[1], rect[1] + rect[3], content);
        }
    }

    /// Whether `cursor` is on a button or a row of a list, which a finger moving from it
    /// scrolls past rather than presses (`OptionsUi::list_button_at`).
    pub fn button_at(&self, config: &Config, size: (f32, f32), cursor: (f32, f32)) -> bool {
        let on_rect = |rects: &[Rect]| rects.iter().any(|rect| inside(*rect, cursor));
        match self.view {
            View::Select => {
                let g = select(size);
                on_rect(&[g.close, g.settings, g.edit, g.rename, g.add, g.remove])
                    || self.on_row(config, size, cursor)
            }
            View::Edit => {
                let g = edit(size);
                on_rect(&[g.back, g.previous, g.next]) || self.on_row(config, size, cursor)
            }
            _ => false,
        }
    }

    fn on_row(&self, config: &Config, size: (f32, f32), cursor: (f32, f32)) -> bool {
        self.lists(size).into_iter().any(|(list, rect)| {
            let content = self.count(config, list) as f32 * ENTRY;
            inside(rect, cursor) && cursor.0 < rect[0] + entry_width(rect, content)
        })
    }

    /// Whether `cursor` is on one of the editor's sliders (`OptionsUi::list_slider_at`).
    pub fn slider_at(&self, size: (f32, f32), cursor: (f32, f32)) -> bool {
        self.view == View::Edit && {
            let g = edit(size);
            inside(g.x, cursor) || inside(g.y, cursor)
        }
    }

    /// The row of a list under a press, after a press on a scrollbar has held it.
    fn press_lists(
        &mut self,
        config: &Config,
        at: (f32, f32),
        size: (f32, f32),
    ) -> Option<(List, usize, Rect)> {
        let mut hit = None;
        for (list, rect) in self.lists(size) {
            let count = self.count(config, list);
            let content = count as f32 * ENTRY;
            let (top, bottom) = (rect[1], rect[1] + rect[3]);
            let scroll = self.scroll_mut(list);
            if scroll.press(at, rect[0] + rect[2] - BAR, top, bottom, content) {
                return None;
            }
            let wide = entry_width(rect, content);
            if hit.is_none() && inside(rect, at) && at.0 < rect[0] + wide {
                let row = ((at.1 - top + scroll.amount) / ENTRY).floor();
                if row >= 0.0 && (row as usize) < count {
                    let y = top + row * ENTRY - scroll.amount;
                    hit = Some((list, row as usize, [rect[0], y, wide, ENTRY]));
                }
            }
        }
        hit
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
        self.forget(config);
        if drag {
            return self.drag(config, at, size);
        }
        match self.view {
            View::Select => self.press_select(config, field, at, size),
            View::Edit => self.press_edit(config, at, size),
            _ => self.press_window(config, atlas, field, at, size),
        }
    }

    fn drag(&mut self, config: &mut Config, at: (f32, f32), size: (f32, f32)) -> Click {
        if let Some(axis) = self.slider {
            let g = edit(size);
            let rect = if axis == Axis::X { g.x } else { g.y };
            return self.set_offset(config, axis, rect, at.0, size);
        }
        for (list, rect) in self.lists(size) {
            let content = self.count(config, list) as f32 * ENTRY;
            let scroll = self.scroll_mut(list);
            if scroll.held() {
                scroll.drag(at.1, rect[1], rect[1] + rect[3], content);
            }
        }
        Click::Nothing
    }

    fn set_offset(
        &mut self,
        config: &mut Config,
        axis: Axis,
        rect: Rect,
        x: f32,
        size: (f32, f32),
    ) -> Click {
        let Some(group) = self.group.clone() else {
            return Click::Nothing;
        };
        let most = most(size, axis);
        let value = (ui::slider_value(rect[0], rect[2], x) * most as f32).round() as i32;
        let value = value.clamp(0, most);
        let now = config.groups.get(&group).map_or(0, |group| match axis {
            Axis::X => group.offset.x,
            Axis::Y => group.offset.y,
        });
        if value == now {
            return Click::Nothing;
        }
        match axis {
            Axis::X => config.set_offset(&group, Some(value), None),
            Axis::Y => config.set_offset(&group, None, Some(value)),
        }
        Click::Dragged
    }

    fn press_select(
        &mut self,
        config: &mut Config,
        field: &mut ui::EditBox,
        at: (f32, f32),
        size: (f32, f32),
    ) -> Click {
        if let Some((List::Groups, row, _)) = self.press_lists(config, at, size) {
            if let Some(name) = config.name_at(row) {
                self.group = Some(name);
            }
            return Click::Pressed;
        }
        let g = select(size);
        let has = self.picked(config).is_some();
        if inside(g.close, at) {
            return Click::Done;
        }
        if inside(g.settings, at) {
            self.view = View::Settings;
            return Click::Pressed;
        }
        if inside(g.add, at) {
            self.open_input(field, View::Add, "");
            return Click::Pressed;
        }
        if has && inside(g.edit, at) {
            self.view = View::Edit;
            self.namespace = 0;
            self.top_of_lists();
            self.picked = None;
            self.picked_available = None;
            return Click::Pressed;
        }
        if has && inside(g.rename, at) {
            let name = self.group.clone().unwrap_or_default();
            self.open_input(field, View::Rename, &name);
            return Click::Pressed;
        }
        if has && inside(g.remove, at) {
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

    fn press_edit(&mut self, config: &mut Config, at: (f32, f32), size: (f32, f32)) -> Click {
        let Some(group) = self.group.clone() else {
            return Click::Nothing;
        };
        if let Some((list, row, rect)) = self.press_lists(config, at, size) {
            match list {
                // As the mod's rows take a press: its left square moves the layer to the other
                // list, the position button of a layer cycles its edge, and the rest of the row
                // only picks it.
                List::Selected => {
                    let Some(id) = selected_layers(config, &group).get(row).cloned() else {
                        return Click::Nothing;
                    };
                    let position = [rect[0] + rect[2] - GAP - ROW, rect[1] + GAP, ROW, ROW];
                    if inside(position, at) {
                        config.cycle_position(&group, &id, false);
                        self.picked = Some(id);
                        return Click::Changed;
                    }
                    if at.0 < rect[0] + ENTRY {
                        config.remove_layer(&group, &id);
                        self.picked = None;
                        self.top_of_lists();
                        return Click::Changed;
                    }
                    self.picked = Some(id);
                    return Click::Pressed;
                }
                List::Available => {
                    let ids = available_layers(config, &group, self.namespace());
                    let Some(id) = ids.get(row) else {
                        return Click::Nothing;
                    };
                    if at.0 < rect[0] + ENTRY {
                        config.add_layer(&group, id);
                        self.picked_available = None;
                        self.top_of_lists();
                        return Click::Changed;
                    }
                    self.picked_available = Some((*id).to_owned());
                    return Click::Pressed;
                }
                List::Groups => {}
            }
        }
        let g = edit(size);
        for (axis, rect) in [(Axis::X, g.x), (Axis::Y, g.y)] {
            if inside(rect, at) {
                self.slider = Some(axis);
                return self.set_offset(config, axis, rect, at.0, size);
            }
        }
        if inside(g.back, at) {
            self.view = View::Select;
            return Click::Pressed;
        }
        let several = raised::layer_namespaces().len() > 1;
        for (rect, next) in [(g.previous, false), (g.next, true)] {
            if several && inside(rect, at) {
                let count = raised::layer_namespaces().len();
                let now = self.namespace.min(count - 1);
                self.namespace = if next {
                    (now + 1) % count
                } else {
                    (now + count - 1) % count
                };
                self.available.amount = 0.0;
                self.picked_available = None;
                return Click::Pressed;
            }
        }
        Click::Nothing
    }

    /// Both lists of the editor back at their top, as the mod's lists are after a layer moves.
    fn top_of_lists(&mut self) {
        self.selected.amount = 0.0;
        self.available.amount = 0.0;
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

    /// Whether a name can be given to a group: not blank, and not another group's.
    fn name_ok(&self, config: &Config, name: &str) -> bool {
        !name.is_empty() && !config.groups.contains_key(name)
    }

    /// What the window's button does (Confirm, or the indicator's cycle button): also what Enter
    /// does in the name box.
    pub fn confirm(&mut self, config: &mut Config, field: &mut ui::EditBox) -> Click {
        let name = field.value.trim().to_owned();
        match self.view {
            View::Add if self.name_ok(config, &name) => {
                config.add_group_named(&name);
                self.group = Some(name);
                self.back(field);
                self.reveal = true;
                Click::Changed
            }
            View::Rename if self.name_ok(config, &name) => {
                let from = self.group.clone().unwrap_or_default();
                if config.rename_group(&from, &name) {
                    self.group = Some(name);
                }
                self.back(field);
                self.reveal = true;
                Click::Changed
            }
            View::Remove => {
                if let Some(name) = self.group.take() {
                    config.remove_group(&name);
                }
                self.back(field);
                Click::Changed
            }
            View::Settings => {
                let how = &mut config.settings.selection_indicator;
                *how = how.cycle(false);
                Click::Changed
            }
            _ => Click::Nothing,
        }
    }

    /// The lines of help under the window: what to do here, in plain words.
    fn help(&self, config: &Config, typed: &str) -> Vec<String> {
        // What the mod's tooltip on a greyed Confirm says, where there is no pointer to rest on it:
        // a name another group has. A rename's own name is not one that is wrong, only unchanged.
        let own = self.view == View::Rename && self.group.as_deref() == Some(typed);
        if matches!(self.view, View::Add | View::Rename)
            && config.groups.contains_key(typed)
            && !own
        {
            return vec![format!("A group already exists under the name '{typed}'.")];
        }
        let lines: &[&str] = match self.view {
            View::Select if self.picked(config).is_some() => {
                &["Tap Edit to choose what this group moves."]
            }
            View::Select => &["Tap a group to pick it, or + to make a new one."],
            View::Edit => &[
                "Tap a layer's picture to move it to the other list.",
                "Arrow: the edge it sits at. Sliders: how far it moves.",
            ],
            View::Add => &["Tap the box, type a name for the new group, then tap Confirm."],
            View::Rename => &["Tap the box, type the new name, then tap Confirm."],
            View::Remove => &["Tap Confirm to remove this group. Its layers go back."],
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
        self.forget(config);
        let (tip, window) = match self.view {
            View::Select => (self.draw_select(config, batch, atlas, cursor), None),
            View::Edit => (self.draw_edit(config, batch, atlas, cursor), None),
            view => {
                // The groups stay up behind a window, dimmed, and take no pointer.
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
        let frame = window.unwrap_or(match self.view {
            View::Edit => edit(size).frame,
            _ => select(size).frame,
        });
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

    /// `SelectScreen`.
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
        let has = self.picked(config).is_some();
        button(batch, atlas, g.close, "\u{D7}", true, cursor);
        if button(batch, atlas, g.settings, "...", true, cursor) {
            tip = Some(vec![t("Configure settings.")]);
        }
        let [x, y, w, _] = g.panel;
        label(
            batch,
            atlas,
            "Raised Options",
            [x + ROW + GAP, x + w - ROW - GAP],
            [x, y, w, ROW],
        );
        for (rect, text, active, says) in [
            (g.edit, "Edit", has, "Edit the selected group."),
            (g.rename, "Rename", has, "Rename the selected group."),
            (g.add, "+", true, "Add a new group."),
            (g.remove, "-", has, "Remove the selected group."),
        ] {
            if button(batch, atlas, rect, text, active, cursor) {
                tip = Some(vec![t(says)]);
            }
        }
        let names = config.names();
        let list = g.list;
        let content = names.len() as f32 * ENTRY;
        if std::mem::take(&mut self.reveal)
            && let Some(at) = names
                .iter()
                .position(|name| self.picked(config) == Some(name.as_str()))
        {
            let top = at as f32 * ENTRY;
            if top < self.groups.amount {
                self.groups.amount = top;
            } else if top + ENTRY > self.groups.amount + list[3] {
                self.groups.amount = top + ENTRY - list[3];
            }
        }
        self.groups.clamp(list[1], list[1] + list[3], content);
        if names.is_empty() {
            empty(batch, atlas, "No groups", g.panel, list);
        }
        let wide = entry_width(list, content);
        let start = batch.vertices.len();
        for (i, name) in names.iter().enumerate() {
            let top = list[1] + i as f32 * ENTRY - self.groups.amount;
            if top + ENTRY < list[1] || top > list[1] + list[3] {
                continue;
            }
            if self.picked(config) == Some(name.as_str()) {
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
            self.groups.amount,
        );
        tip
    }

    /// `EditScreen`.
    fn draw_edit(
        &mut self,
        config: &Config,
        batch: &mut HudBatch,
        atlas: &HudAtlas,
        cursor: (f32, f32),
    ) -> Option<Vec<Text>> {
        let size = batch_size(batch);
        let g = edit(size);
        let group = self.group.clone().unwrap_or_default();
        let mut tip = None;
        frame(batch, atlas, "edit/background", g.frame);
        button(batch, atlas, g.back, "\u{2190}", true, cursor);
        let several = raised::layer_namespaces().len() > 1;
        button(batch, atlas, g.previous, "<", several, cursor);
        button(batch, atlas, g.next, ">", several, cursor);
        label_around(
            batch,
            atlas,
            &group,
            g.left[0] + (g.left[2] / 2.0).floor(),
            [g.left[0] + ROW + GAP, g.left[0] + g.left[2]],
            [g.left[0], g.left[1], g.left[2], ROW],
        );
        let namespace = raised::namespace_name(self.namespace());
        label(
            batch,
            atlas,
            &namespace,
            [g.right[0] + ROW + GAP, g.right[0] + g.right[2] - ROW - GAP],
            [g.right[0], g.right[1], g.right[2], ROW],
        );

        // The two lists.
        let selected = selected_layers(config, &group);
        let available = available_layers(config, &group, self.namespace());
        let selected_content = selected.len() as f32 * ENTRY;
        let available_content = available.len() as f32 * ENTRY;
        self.selected.clamp(
            g.selected[1],
            g.selected[1] + g.selected[3],
            selected_content,
        );
        self.available.clamp(
            g.available[1],
            g.available[1] + g.available[3],
            available_content,
        );
        if selected.is_empty() {
            empty(batch, atlas, "No selected layers", g.left, g.selected);
        }
        if available.is_empty() {
            empty(batch, atlas, "No available layers", g.right, g.available);
        }
        let start = batch.vertices.len();
        let wide = entry_width(g.selected, selected_content);
        for (i, id) in selected.iter().enumerate() {
            let top = g.selected[1] + i as f32 * ENTRY - self.selected.amount;
            if top + ENTRY < g.selected[1] || top > g.selected[1] + g.selected[3] {
                continue;
            }
            let row = [g.selected[0], top, wide, ENTRY];
            if self.picked.as_deref() == Some(id.as_str()) {
                picked_box(batch, atlas, row);
            }
            let on = inside(g.selected, cursor) && inside(row, cursor);
            ui::blit_sprite(
                batch,
                atlas,
                &icon_key(atlas, id),
                row[0] + GAP,
                top + GAP,
                ROW,
                ROW,
                u32::MAX,
            );
            let text = if on { id.clone() } else { title(path_of(id)) };
            label(
                batch,
                atlas,
                &text,
                [row[0] + GAP + ROW + GAP, row[0] + wide - GAP - ROW - GAP],
                row,
            );
            let at = config
                .groups
                .get(&group)
                .and_then(|group| group.layers.get(id))
                .map_or(Position::None, |layer| layer.position);
            let position = [row[0] + wide - GAP - ROW, top + GAP, ROW, ROW];
            let hover = inside(g.selected, cursor) && inside(position, cursor);
            ui::button(
                batch,
                atlas,
                position[0],
                position[1],
                ROW,
                ROW,
                &Text::empty(),
                true,
                hover,
            );
            glyph(batch, atlas, at, position);
            if on {
                let near = cursor.0 - row[0] < ENTRY;
                let arrow = if near {
                    "layer_list/unselect_highlighted"
                } else {
                    "layer_list/unselect"
                };
                ui::blit_sprite(
                    batch,
                    atlas,
                    &key(arrow),
                    row[0],
                    top,
                    ENTRY,
                    ENTRY,
                    u32::MAX,
                );
            }
            if hover {
                tip = Some(vec![t(format!("Position: {}", at.name()))]);
            }
        }
        batch.clip_since(
            start,
            g.selected[0],
            g.selected[1],
            g.selected[0] + g.selected[2],
            g.selected[1] + g.selected[3],
        );
        let start = batch.vertices.len();
        let wide = entry_width(g.available, available_content);
        for (i, id) in available.iter().enumerate() {
            let top = g.available[1] + i as f32 * ENTRY - self.available.amount;
            if top + ENTRY < g.available[1] || top > g.available[1] + g.available[3] {
                continue;
            }
            let row = [g.available[0], top, wide, ENTRY];
            if self.picked_available.as_deref() == Some(*id) {
                picked_box(batch, atlas, row);
            }
            let on = inside(g.available, cursor) && inside(row, cursor);
            ui::blit_sprite(
                batch,
                atlas,
                &icon_key(atlas, id),
                row[0] + GAP,
                top + GAP,
                ROW,
                ROW,
                u32::MAX,
            );
            let text = if on {
                (*id).to_owned()
            } else {
                title(path_of(id))
            };
            label_around(
                batch,
                atlas,
                &text,
                row[0] + (wide / 2.0).floor(),
                [row[0] + GAP + ROW + GAP, row[0] + wide - GAP],
                row,
            );
            if on {
                let near = cursor.0 - row[0] < ENTRY;
                let arrow = if near {
                    "layer_list/select_highlighted"
                } else {
                    "layer_list/select"
                };
                ui::blit_sprite(
                    batch,
                    atlas,
                    &key(arrow),
                    row[0],
                    top,
                    ENTRY,
                    ENTRY,
                    u32::MAX,
                );
            }
        }
        batch.clip_since(
            start,
            g.available[0],
            g.available[1],
            g.available[0] + g.available[2],
            g.available[1] + g.available[3],
        );
        for (list, content, amount) in [
            (g.selected, selected_content, self.selected.amount),
            (g.available, available_content, self.available.amount),
        ] {
            ui::scrollbar(
                batch,
                atlas,
                list[0] + list[2] - BAR,
                list[1],
                list[1] + list[3],
                content,
                amount,
            );
        }

        // The offsets: the group's, each as far as the screen goes.
        let offset = config
            .groups
            .get(&group)
            .map_or(raised::Offset::default(), |group| group.offset);
        for (axis, rect, name, says, side) in [
            (
                Axis::X,
                g.x,
                "Horizontal",
                "X-Axis Offset",
                "Limited to the scaled screen width.",
            ),
            (
                Axis::Y,
                g.y,
                "Vertical",
                "Y-Axis Offset",
                "Limited to the scaled screen height.",
            ),
        ] {
            let most = most(size, axis);
            let value = match axis {
                Axis::X => offset.x,
                Axis::Y => offset.y,
            }
            .clamp(0, most);
            let hover = ui::hovered(cursor, rect[0], rect[1], rect[2], rect[3]);
            ui::slider_ext(
                batch,
                atlas,
                rect[0],
                rect[1],
                rect[2],
                &t(format!("{name}: {}", raised::offset_text(value, most))),
                value as f32 / most as f32,
                hover,
                false,
                false,
                true,
                self.slider == Some(axis),
            );
            if hover {
                tip = Some(vec![t(format!("{says}: {value}px")), t(side)]);
            }
        }
        tip
    }

    /// `SettingsScreen`, `AddScreen`, `RenameScreen` and `RemoveScreen`: `AbstractPopupScreen`.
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
            View::Add => "Add Group",
            View::Rename => "Rename Group",
            View::Remove => "Remove Group",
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
                field.message = "Enter Group Name".into();
                field.suggestion = field.value.is_empty().then(|| "Enter Group Name".into());
                field.draw(batch, atlas, None);
                let name = field.value.trim();
                let exists = config.groups.contains_key(name);
                let ok = self.name_ok(config, name);
                if button(batch, atlas, p.main, "Confirm", ok, cursor) && exists {
                    tip = Some(vec![t(format!(
                        "A group already exists under the name '{name}'."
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
    use crate::raised::{ACTION_BAR, CHAT, HOTBAR, Position, SelectionIndicator};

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
        assert_eq!(g.list, [139.0, 30.0, 148.0, 180.0]);
        assert_eq!(g.edit, [138.0, 213.0, 52.0, 20.0]);
        assert_eq!(g.rename, [192.0, 213.0, 52.0, 20.0]);
        assert_eq!(g.add, [246.0, 213.0, 20.0, 20.0]);
        assert_eq!(g.remove, [268.0, 213.0, 20.0, 20.0]);
        assert_eq!(g.settings, [268.0, 7.0, 20.0, 20.0]);
        let g = edit((427.0, 240.0));
        assert_eq!(g.frame, [53.0, 0.0, 320.0, 240.0]);
        assert_eq!(g.left, [60.0, 7.0, 150.0, 226.0]);
        assert_eq!(g.right, [216.0, 7.0, 150.0, 226.0]);
        assert_eq!(g.selected, [61.0, 30.0, 148.0, 180.0]);
        assert_eq!(g.available, [217.0, 30.0, 148.0, 180.0]);
        assert_eq!(g.x, [60.0, 213.0, 150.0, 20.0]);
        assert_eq!(g.y, [216.0, 213.0, 150.0, 20.0]);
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
        assert_eq!(f.config.names(), ["Default", "Up"]);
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
        for layer in raised::LAYERS.iter() {
            let icon = icon_key(&atlas, layer.id);
            assert_ne!(icon, key("layer/default"), "{} has its own icon", layer.id);
        }
        assert_eq!(icon_key(&atlas, "compass:bar"), key("layer/default"));
    }

    #[test]
    fn names_are_the_mods_names() {
        assert_eq!(title("action_bar"), "Action Bar");
        assert_eq!(title("chat-input"), "Chat Input");
        assert_eq!(title("bossbar"), "Bossbar");
        assert_eq!(path_of("compass:bar"), "bar");
        assert_eq!(path_of("hotbar"), "hotbar");
    }

    /// The groups' screen: pick a group to open Edit, Rename and Remove, add one by name.
    #[test]
    fn the_groups_screen_adds_renames_and_removes_by_name() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        // Nothing is picked: the three buttons wait.
        for rect in [g.edit, g.rename, g.remove] {
            assert_eq!(f.press(rect), Click::Nothing);
            assert_eq!(f.screen.view(), View::Select);
        }
        // Add: the window, a name, Confirm.
        assert_eq!(f.press(g.add), Click::Pressed);
        assert_eq!(f.screen.view(), View::Add);
        let p = popup(SIZE, View::Add, 0.0);
        assert_eq!(f.press(p.main), Click::Nothing, "a blank name is refused");
        assert_eq!(f.press(p.input), Click::Nothing);
        assert!(f.field.focused);
        f.field.insert_text("Mine");
        assert_eq!(f.press(p.main), Click::Changed);
        assert_eq!(f.screen.view(), View::Select);
        assert_eq!(f.config.names(), ["Default", "Mine"]);
        assert!(!f.field.focused, "the box lets go when the window closes");
        // The new group is picked: Rename opens with its name in the box.
        let g = select(SIZE);
        assert_eq!(f.press(g.rename), Click::Pressed);
        assert_eq!(f.field.value, "Mine");
        let p = popup(SIZE, View::Rename, 0.0);
        assert_eq!(f.press(p.main), Click::Nothing, "its own name is taken");
        f.field.set_value("Default");
        assert_eq!(f.press(p.main), Click::Nothing, "another group's is taken");
        f.field.set_value("  ");
        assert_eq!(f.press(p.main), Click::Nothing, "blank is refused");
        f.field.set_value("Zed");
        assert_eq!(
            f.screen.confirm(&mut f.config, &mut f.field),
            Click::Changed
        );
        assert_eq!(f.config.names(), ["Default", "Zed"]);
        assert!(f.config.groups["Zed"].layers.is_empty());
        // Remove asks first, and a group taken away takes its layers' offsets with it.
        let g = select(SIZE);
        assert_eq!(f.press(g.remove), Click::Pressed);
        assert_eq!(f.screen.view(), View::Remove);
        assert!(f.screen.back(&mut f.field));
        assert_eq!(f.config.names(), ["Default", "Zed"], "closing keeps it");
        assert_eq!(f.press(g.remove), Click::Pressed);
        assert_eq!(f.press(popup(SIZE, View::Remove, 0.0).main), Click::Changed);
        assert_eq!(f.config.names(), ["Default"]);
        assert_eq!(f.press(g.edit), Click::Nothing, "nothing is picked now");
        // The cross leaves the page.
        assert_eq!(f.press(g.close), Click::Done);
    }

    /// The groups' list picks a group by a tap, and scrolls when there are more than it shows.
    #[test]
    fn the_groups_list_picks_and_scrolls() {
        let mut f = Fixture::new();
        for n in 0..12 {
            f.config.add_group_named(&format!("G{n:02}"));
        }
        let g = select(SIZE);
        let row = |n: usize, scroll: f32| {
            [
                g.list[0],
                g.list[1] + n as f32 * ENTRY - scroll,
                g.list[2] - BAR,
                ENTRY,
            ]
        };
        // "Default" sorts first: the 13 groups are 312 pixels in a list of 180.
        assert_eq!(f.press(row(1, 0.0)), Click::Pressed);
        assert_eq!(f.screen.picked(&f.config), Some("G00"));
        f.screen.scroll(&f.config, SIZE, centre(g.list), -3.0);
        assert_eq!(f.screen.groups.amount, 54.0);
        f.screen.scroll(&f.config, SIZE, centre(g.list), -30.0);
        assert_eq!(
            f.screen.groups.amount,
            312.0 - 180.0,
            "to the end and no further"
        );
        let last = row(12, 132.0);
        assert_eq!(f.press(last), Click::Pressed);
        assert_eq!(f.screen.picked(&f.config), Some("G11"));
        // Draws with the list scrolled, a group picked and nothing over it.
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }

    /// The editor: layers move by a tap on their row, their position by the arrow button, the
    /// two offsets by their sliders, as far as the screen goes.
    #[test]
    fn the_editor_moves_layers_positions_and_offsets() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        f.press([g.list[0], g.list[1], g.list[2] - BAR, ENTRY]);
        assert_eq!(f.press(g.edit), Click::Pressed);
        assert_eq!(f.screen.view(), View::Edit);
        let g = edit(SIZE);
        let selected_row = |n: usize| {
            [
                g.selected[0],
                g.selected[1] + n as f32 * ENTRY,
                148.0,
                ENTRY,
            ]
        };
        // The default group holds the action bar and the hotbar, in the id's order.
        assert_eq!(selected_layers(&f.config, "Default"), [ACTION_BAR, HOTBAR]);
        // The game's own layers are the first mod's list; chat is free, the hotbar is not.
        assert_eq!(f.screen.namespace(), "minecraft");
        let free = available_layers(&f.config, "Default", "minecraft");
        assert!(free.contains(&CHAT) && !free.contains(&HOTBAR));
        assert_eq!(free[0], "minecraft:bossbar");
        // A tap on the rest of a layer's row only picks it, as in the mod. Its left square moves it
        // to the other list: a free layer goes in the group, at its position, a held one comes
        // out, and both lists are back at their top.
        let chat = free.iter().position(|id| *id == CHAT).unwrap();
        let row = [
            g.available[0],
            g.available[1] + chat as f32 * ENTRY,
            142.0,
            ENTRY,
        ];
        assert_eq!(f.press(row), Click::Pressed);
        assert_eq!(f.screen.picked_available.as_deref(), Some(CHAT));
        assert!(!f.config.groups["Default"].layers.contains_key(CHAT));
        f.screen.selected.amount = 7.0;
        f.screen.available.amount = 7.0;
        assert_eq!(f.press([row[0], row[1], ENTRY, ENTRY]), Click::Changed);
        assert_eq!(
            (f.screen.selected.amount, f.screen.available.amount),
            (0.0, 0.0)
        );
        assert_eq!(f.screen.picked_available, None);
        assert_eq!(
            f.config.groups["Default"].layers[CHAT].position,
            Position::BottomLeft
        );
        assert_eq!(
            selected_layers(&f.config, "Default"),
            [ACTION_BAR, CHAT, HOTBAR]
        );
        // The arrow button (the row's right end) cycles the hotbar's position, and the row lights.
        let hotbar = selected_row(2);
        let arrow = [hotbar[0] + hotbar[2] - GAP - ROW, hotbar[1] + GAP, ROW, ROW];
        assert_eq!(f.press(arrow), Click::Changed);
        assert_eq!(
            f.config.groups["Default"].layers[HOTBAR].position,
            Position::Bottom.cycle(false)
        );
        assert_eq!(f.screen.picked.as_deref(), Some(HOTBAR));
        f.config.set_position("Default", HOTBAR, Position::Bottom);
        // The rest of a held layer's row only picks it; its left square takes it out.
        assert_eq!(f.press(selected_row(1)), Click::Pressed);
        assert!(f.config.groups["Default"].layers.contains_key(CHAT));
        assert_eq!(f.screen.picked.as_deref(), Some(CHAT));
        let held = selected_row(1);
        assert_eq!(f.press([held[0], held[1], ENTRY, ENTRY]), Click::Changed);
        assert!(!f.config.groups["Default"].layers.contains_key(CHAT));
        assert_eq!(f.screen.picked, None);
        // The sliders go from nothing to the screen's width and height.
        let at = |rect: Rect, unit: f32| (rect[0] + 4.0 + unit * (rect[2] - 8.0), rect[1] + 10.0);
        let drag = |f: &mut Fixture, rect: Rect, unit: f32, down: bool| {
            f.screen.click(
                &mut f.config,
                &f.atlas,
                &mut f.field,
                at(rect, unit),
                SIZE,
                !down,
            )
        };
        assert_eq!(drag(&mut f, g.x, 0.5, true), Click::Dragged);
        assert_eq!(f.config.offset_at(0).unwrap().x, 300, "half of 600");
        assert_eq!(drag(&mut f, g.x, 1.0, false), Click::Dragged);
        assert_eq!(f.config.offset_at(0).unwrap().x, 600);
        assert_eq!(drag(&mut f, g.x, 1.0, false), Click::Nothing, "no change");
        assert_eq!(drag(&mut f, g.x, 0.0, false), Click::Dragged);
        assert_eq!(f.config.offset_at(0).unwrap().x, 0);
        assert!(f.screen.release(), "a slider was held");
        assert_eq!(drag(&mut f, g.y, 1.0, true), Click::Dragged);
        assert_eq!(f.config.offset_at(0).unwrap().y, 270);
        f.screen.release();
        // Back to the groups.
        assert_eq!(f.press(g.back), Click::Pressed);
        assert_eq!(f.screen.view(), View::Select);
        // And drawn, as the mod's labels have it.
        f.press(select(SIZE).edit);
        assert_eq!(f.screen.view(), View::Edit);
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }

    /// Previous and Next walk the mods that register layers, round in both directions.
    #[test]
    fn the_editor_lists_each_mods_layers_apart() {
        let mut f = Fixture::new();
        raised::register_mod_layers(["compass:bar", "compass:shadow", "armor_status:armor"]);
        let g = select(SIZE);
        f.press([g.list[0], g.list[1], g.list[2] - BAR, ENTRY]);
        f.press(g.edit);
        let g = edit(SIZE);
        assert_eq!(f.screen.namespace(), "minecraft");
        assert_eq!(f.press(g.next), Click::Pressed);
        assert_eq!(f.screen.namespace(), "armor_status");
        assert_eq!(
            available_layers(&f.config, "Default", "armor_status"),
            ["armor_status:armor"]
        );
        assert_eq!(f.press(g.next), Click::Pressed);
        assert_eq!(f.screen.namespace(), "compass");
        assert_eq!(f.press(g.next), Click::Pressed);
        assert_eq!(f.screen.namespace(), "minecraft", "round to the first");
        assert_eq!(f.press(g.previous), Click::Pressed);
        assert_eq!(f.screen.namespace(), "compass", "and back to the last");
        // A mod's layer goes in at none, as the mod's registry puts it.
        let square = [g.available[0], g.available[1], ENTRY, ENTRY];
        assert_eq!(f.press(square), Click::Changed);
        assert_eq!(
            f.config.groups["Default"].layers["compass:bar"].position,
            Position::None
        );
        assert!(f.config.holds("compass:bar"));
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
        // The editor opens on the game's own layers each time, as the mod's new screen does.
        assert_eq!(f.press(g.back), Click::Pressed);
        assert_eq!(f.press(select(SIZE).edit), Click::Pressed);
        assert_eq!(f.screen.namespace(), "minecraft");
    }

    /// The settings window cycles the selection indicator; the page's Back steps out of each
    /// window and screen before it leaves.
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
            "the groups' screen is left by the page"
        );
    }

    #[test]
    fn a_group_taken_from_under_the_screen_is_forgotten() {
        let mut f = Fixture::new();
        let g = select(SIZE);
        f.press([g.list[0], g.list[1], g.list[2] - BAR, ENTRY]);
        f.press(g.edit);
        f.config.groups.clear();
        let g = edit(SIZE);
        assert_eq!(f.press(g.x), Click::Nothing);
        assert_eq!(f.screen.view(), View::Select);
        assert!(!f.draw((-1.0, -1.0)).vertices.is_empty());
    }
}
