// Follows Raised (https://github.com/yurisuika/Raised), by Yurisuika, which is under the GNU Lesser
// General Public License v3.0 or later: its groups, layers, positions and selection indicator, how
// they add up, and its config file (`raised.json`), so a file made for the mod reads here as it is.
// This is Horizon PE's own Rust, written for what the mod does and the file it keeps; none of the
// mod's Java is in it (THIRD_PARTY_NOTICES.md).

//! Raised: move the HUD around, and mend the hotbar's selection indicator.
//!
//! The player makes **groups**. A group has an x and a y **offset**, in GUI pixels, and holds any
//! **layers** of the HUD (the hotbar with what is on it, the chat, the boss bars, ...). Each layer
//! in it has a **position**, the edge or corner it is anchored to: that is the way it moves for
//! the group's offset, in from that edge (the hotbar, anchored to the bottom, moves up for a
//! positive y). A layer in several groups moves the sum. The mod's own default, which this has
//! too, is one group, "Default", of 0 and 2 for the hotbar and the action bar: they stand a
//! little off the bottom of the screen, as in Bedrock.
//!
//! The player may keep several layouts by name, **profiles**, and take one up at a time. They are
//! Horizon's own, kept in `raised-profiles.json` beside the mod's file: the profile in use is
//! the groups themselves, so what is moved is in it with nothing to copy, and the others are
//! as they were when it was left.
//!
//! This is the data and its arithmetic; the game moves what each layer draws by [`Config::shift`]
//! (`game/interface/raised_hud.rs`), and the options page (`options_ui`) edits it.
use crate::hud_layout::GuiDraw;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// The config file's name, in the game's settings folder, as the mod's: Gson's pretty JSON.
pub const FILE: &str = "raised.json";

/// An offset slider's value as the mod's reads it: "OFF" at nothing, else the pixels and their
/// share of the slider's end, the screen's size (`options.raised.offset`).
pub fn offset_text(value: i32, most: i32) -> String {
    let (value, most) = (value.clamp(0, most.max(1)), most.max(1));
    if value == 0 {
        "OFF".to_owned()
    } else {
        // `Math.ceil(value / size * 100)`, as floats, so a hair over a whole percent counts up.
        let percent = (value as f32 / most as f32 * 100.0).ceil() as i32;
        format!("{value}px ({percent}%)")
    }
}

pub const HOTBAR: &str = "minecraft:hotbar";
pub const CHAT: &str = "minecraft:chat";
pub const CHAT_INPUT: &str = "minecraft:chat_input";
pub const ACTION_BAR: &str = "minecraft:action_bar";
pub const BOSSBAR: &str = "minecraft:bossbar";
pub const SCOREBOARD: &str = "minecraft:scoreboard";
pub const EFFECTS: &str = "minecraft:effects";
pub const PLAYER_LIST: &str = "minecraft:player_list";
pub const TITLES: &str = "minecraft:titles";
pub const CLOSED_CAPTIONS: &str = "minecraft:closed_captions";
pub const TOASTS: &str = "minecraft:toasts";
pub const UNKNOWN: &str = "minecraft:unknown";

/// Where a layer is anchored: the way it moves for an offset is in from there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    #[default]
    #[serde(rename = "NONE", alias = "none")]
    None,
    #[serde(rename = "LEFT", alias = "left")]
    Left,
    #[serde(rename = "RIGHT", alias = "right")]
    Right,
    #[serde(rename = "TOP", alias = "top")]
    Top,
    #[serde(rename = "BOTTOM", alias = "bottom")]
    Bottom,
    #[serde(rename = "TOP_LEFT", alias = "top_left")]
    TopLeft,
    #[serde(rename = "TOP_RIGHT", alias = "top_right")]
    TopRight,
    #[serde(rename = "BOTTOM_LEFT", alias = "bottom_left")]
    BottomLeft,
    #[serde(rename = "BOTTOM_RIGHT", alias = "bottom_right")]
    BottomRight,
}

impl Position {
    /// In the order the mod's cycle button goes through them.
    pub const ALL: [Position; 9] = [
        Position::None,
        Position::Left,
        Position::Right,
        Position::Top,
        Position::Bottom,
        Position::TopLeft,
        Position::TopRight,
        Position::BottomLeft,
        Position::BottomRight,
    ];
    /// The way an offset moves a layer with this position (x, y; y grows downwards): in from the
    /// edge or corner it is anchored to.
    pub fn vector(self) -> [i32; 2] {
        match self {
            Position::None => [0, 0],
            Position::Left => [1, 0],
            Position::Right => [-1, 0],
            Position::Top => [0, 1],
            Position::Bottom => [0, -1],
            Position::TopLeft => [1, 1],
            Position::TopRight => [-1, 1],
            Position::BottomLeft => [1, -1],
            Position::BottomRight => [-1, -1],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Position::None => "None",
            Position::Left => "Left",
            Position::Right => "Right",
            Position::Top => "Top",
            Position::Bottom => "Bottom",
            Position::TopLeft => "Top Left",
            Position::TopRight => "Top Right",
            Position::BottomLeft => "Bottom Left",
            Position::BottomRight => "Bottom Right",
        }
    }
    /// The position whose [`vector`](Position::vector) is the way given: where a layer is anchored
    /// to go that way.
    pub fn from_vector(vector: [i32; 2]) -> Position {
        match vector.map(i32::signum) {
            [0, 0] => Position::None,
            [1, 0] => Position::Left,
            [-1, 0] => Position::Right,
            [0, 1] => Position::Top,
            [0, -1] => Position::Bottom,
            [1, 1] => Position::TopLeft,
            [-1, 1] => Position::TopRight,
            [1, -1] => Position::BottomLeft,
            _ => Position::BottomRight,
        }
    }
    /// The next one in the cycle (the one before with `back`).
    pub fn cycle(self, back: bool) -> Position {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        let count = Self::ALL.len();
        Self::ALL[(at + if back { count - 1 } else { 1 }) % count]
    }
}

/// A layer the game has: its id in the config, its name for the player, and where the mod
/// anchors it until the player says otherwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub position: Position,
}

/// The layers of the mod's registry, in its order.
pub const LAYERS: [LayerInfo; 12] = [
    LayerInfo {
        id: HOTBAR,
        name: "Hotbar",
        position: Position::Bottom,
    },
    LayerInfo {
        id: CHAT,
        name: "Chat",
        position: Position::BottomLeft,
    },
    LayerInfo {
        id: CHAT_INPUT,
        name: "Chat Input",
        position: Position::BottomLeft,
    },
    LayerInfo {
        id: ACTION_BAR,
        name: "Action Bar",
        position: Position::Bottom,
    },
    LayerInfo {
        id: BOSSBAR,
        name: "Boss Bars",
        position: Position::Top,
    },
    LayerInfo {
        id: SCOREBOARD,
        name: "Scoreboard",
        position: Position::Right,
    },
    LayerInfo {
        id: EFFECTS,
        name: "Effects",
        position: Position::TopRight,
    },
    LayerInfo {
        id: PLAYER_LIST,
        name: "Player List",
        position: Position::Top,
    },
    LayerInfo {
        id: TITLES,
        name: "Titles",
        position: Position::None,
    },
    LayerInfo {
        id: CLOSED_CAPTIONS,
        name: "Subtitles",
        position: Position::BottomRight,
    },
    LayerInfo {
        id: TOASTS,
        name: "Toasts",
        position: Position::TopRight,
    },
    LayerInfo {
        id: UNKNOWN,
        name: "Mods' Layers",
        position: Position::None,
    },
];

impl LayerInfo {
    /// The namespace of its id: "minecraft" for the game's own layers, else a mod's.
    pub fn namespace(&self) -> &'static str {
        namespace_of(self.id)
    }
}

/// The namespace of a layer's id (`minecraft` when it has none).
pub fn namespace_of(id: &str) -> &str {
    id.split_once(':')
        .map_or("minecraft", |(namespace, _)| namespace)
}

/// The layers the mods of this game registered, by id, kept once at start: what the mod's registry
/// holds when other mods call `LayerRegistry.register`. Each is anchored to none until the player
/// says otherwise, as `register(String)` makes it.
static MOD_LAYERS: OnceLock<Vec<LayerInfo>> = OnceLock::new();

/// Keeps the HUD layers (`<mod id>:<path>`) the game's mods registered, once at start, so the page
/// lists each by its name and a group moves it on its own. The ids of the game's own layers and any
/// repeated are left out.
pub fn register_mod_layers<'a>(ids: impl IntoIterator<Item = &'a str>) {
    let _ = MOD_LAYERS.set(mod_layer_infos(ids));
}

/// The mod's entries for `ids`, in its order (`Identifier.toString`, sorted).
fn mod_layer_infos<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<LayerInfo> {
    let mut ids: Vec<&str> = ids
        .into_iter()
        .filter(|id| namespace_of(id) != "minecraft" && id.split_once(':').is_some())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .map(|id| {
            let path = id.split_once(':').map_or(id, |(_, path)| path);
            LayerInfo {
                id: keep(id),
                name: keep(&parse_path(path)),
                position: Position::None,
            }
        })
        .collect()
}

/// Text kept for the life of the game: the few names the mods' layers have, made once.
fn keep(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// The layers the mods registered (`register_mod_layers`).
pub fn mod_layers() -> &'static [LayerInfo] {
    MOD_LAYERS.get().map(Vec::as_slice).unwrap_or(&[])
}

/// A mod layer's path as the list names it: `armor_status/bar` is "Armor Status Bar".
fn parse_path(path: &str) -> String {
    path.split(['_', '/', '-', '.'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut letters = word.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A namespace as the page names it: `armor_status` is "Armor Status".
pub fn namespace_name(namespace: &str) -> String {
    parse_path(namespace)
}

/// The namespaces layers are listed under: the game's own, then each mod's, in order.
pub fn layer_namespaces() -> Vec<&'static str> {
    let mut namespaces = vec!["minecraft"];
    for layer in mod_layers() {
        let namespace = layer.namespace();
        if !namespaces.contains(&namespace) {
            namespaces.push(namespace);
        }
    }
    namespaces
}

/// The layer's entry in the registry, by its id: the game's own layers, then the mods'.
pub fn layer_info(id: &str) -> Option<&'static LayerInfo> {
    LAYERS
        .iter()
        .chain(mod_layers())
        .find(|layer| layer.id == id)
}

/// The name a layer is shown by: the registry's (a mod's with the mod after it), or a layer a
/// file names that this game has no name for.
pub fn layer_name(id: &str) -> String {
    match layer_info(id) {
        Some(layer) if layer.namespace() != "minecraft" => {
            format!("{} ({})", layer.name, layer.namespace())
        }
        Some(layer) => layer.name.to_owned(),
        None => id.strip_prefix("minecraft:").unwrap_or(id).to_owned(),
    }
}

/// The layer of Raised that a layer of this game's HUD (`GuiLayer`, as the mods name them) is
/// part of: what the mod moves with the one, the game moves with the other. The hotbar's layer
/// takes what stands on the hotbar with it (hearts, armour, food, air, the mount's hearts and
/// jump bar, the experience bar and level, the held item's name), as in the mod.
pub fn layer_of(gui_layer: &str) -> Option<&'static str> {
    Some(match gui_layer {
        "minecraft:hotbar"
        | "minecraft:player_health"
        | "minecraft:vehicle_health"
        | "minecraft:contextual_info_bar"
        | "minecraft:selected_item_name" => HOTBAR,
        "minecraft:effects" => EFFECTS,
        "minecraft:boss_overlay" => BOSSBAR,
        "minecraft:overlay_message" => ACTION_BAR,
        "minecraft:title" => TITLES,
        "minecraft:scoreboard_sidebar" => SCOREBOARD,
        "minecraft:subtitle_overlay" => CLOSED_CAPTIONS,
        "minecraft:chat" => CHAT,
        "minecraft:tab_list" => PLAYER_LIST,
        _ => return None,
    })
}

/// A layer in a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    #[serde(default)]
    pub position: Position,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offset {
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
}

/// An offset and the layers that move by it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    #[serde(default)]
    pub offset: Offset,
    #[serde(default)]
    pub layers: BTreeMap<String, Layer>,
}

/// What `Settings.SelectionIndicator` is in the mod: how the hotbar's selection indicator is
/// mended. Since 1.20.2 its texture is 23 pixels tall, a row short of the square the hotbar's
/// frame is; it shows once the hotbar stands off the bottom of the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionIndicator {
    /// A resource pack's square one (`raised:hud/hotbar_selection`) where one is loaded, else the
    /// vanilla one patched.
    #[serde(rename = "REPLACE", alias = "replace")]
    Replace,
    /// The vanilla one, with its top row drawn under it.
    #[serde(rename = "PATCH", alias = "patch")]
    Patch,
    /// A resource pack's if it brings one, else patched.
    #[default]
    #[serde(rename = "AUTO", alias = "auto")]
    Auto,
    /// As vanilla draws it.
    #[serde(rename = "NONE", alias = "none")]
    None,
}

impl SelectionIndicator {
    pub const ALL: [SelectionIndicator; 4] = [
        SelectionIndicator::Replace,
        SelectionIndicator::Patch,
        SelectionIndicator::Auto,
        SelectionIndicator::None,
    ];
    pub fn name(self) -> &'static str {
        match self {
            SelectionIndicator::Replace => "Replace",
            SelectionIndicator::Patch => "Patch",
            SelectionIndicator::Auto => "Auto",
            SelectionIndicator::None => "None",
        }
    }
    pub fn cycle(self, back: bool) -> SelectionIndicator {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        let count = Self::ALL.len();
        Self::ALL[(at + if back { count - 1 } else { 1 }) % count]
    }
    /// The mod's tooltip for the value (`options.raised.selection_indicator.<value>.tooltip`):
    /// its name, then what it does.
    pub fn tooltip(self) -> &'static str {
        match self {
            SelectionIndicator::Replace => {
                "Selection Indicator: Replace\nFixes the hotbar selection indicator by replacing \
                 the broken texture with the pre-1.20.2 texture."
            }
            SelectionIndicator::Patch => {
                "Selection Indicator: Patch\nFixes the hotbar selection indicator by mirroring \
                 the top of the texture over the missing bottom area."
            }
            SelectionIndicator::Auto => {
                "Selection Indicator: Auto\nSelects the method of fixing the hotbar selection \
                 indicator automatically, based on whether resource pack support is present or \
                 not."
            }
            SelectionIndicator::None => {
                "Selection Indicator: None\nThe hotbar selection indicator is not modified."
            }
        }
    }
    /// What the value does: the tooltip's second line.
    pub fn description(self) -> &'static str {
        self.tooltip().split_once('\n').map_or("", |(_, rest)| rest)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, rename = "selectionIndicator")]
    pub selection_indicator: SelectionIndicator,
}

/// `Options`: the groups by name, and the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_groups")]
    pub groups: BTreeMap<String, Group>,
    #[serde(default)]
    pub settings: Settings,
    /// The layouts the player saved by name, and the one in use. Horizon's own: they are in
    /// `raised-profiles.json`, and the mod's file (`raised.json`) has none of it.
    #[serde(skip)]
    pub profiles: Profiles,
}

/// The file the profiles are kept in, beside the mod's own `raised.json`.
pub const PROFILES_FILE: &str = "raised-profiles.json";

/// The name of the profile a fresh install has: the layout the mod starts with.
pub const FIRST_PROFILE: &str = "Default";

/// Layouts the player saved by name (`Config::groups` of each), and which one is in use.
///
/// The one in use is not kept here: it is `Config::groups`, which is what the game draws, so what
/// the player moves goes into it with nothing to copy. The others are as they were when it
/// was left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    /// The name of the profile in use.
    pub active: String,
    /// The other profiles, by name.
    pub others: BTreeMap<String, BTreeMap<String, Group>>,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            active: FIRST_PROFILE.to_owned(),
            others: BTreeMap::new(),
        }
    }
}

/// What `raised-profiles.json` holds: every profile, the one in use too.
#[derive(Serialize, Deserialize)]
struct ProfilesFile {
    #[serde(default)]
    active: String,
    #[serde(default)]
    profiles: BTreeMap<String, BTreeMap<String, Group>>,
}

impl Profiles {
    /// The file's profiles, or the one a fresh install has for a file there is not or one that
    /// does not read (that one is kept beside, as `Config::load` keeps the mod's).
    fn load(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice::<ProfilesFile>(&bytes) {
            Ok(file) => {
                let active = file.active.trim();
                let active = if active.is_empty() {
                    FIRST_PROFILE
                } else {
                    active
                };
                let mut others = file.profiles;
                // The one in use is the layout in `raised.json`, whatever the file says of it.
                others.remove(active);
                others.retain(|name, _| !name.trim().is_empty());
                Self {
                    active: active.to_owned(),
                    others,
                }
            }
            Err(_) => {
                let _ = std::fs::write(path.with_extension("json.bad"), &bytes);
                Self::default()
            }
        }
    }

    /// The file's text: every profile, with `layout` as the one in use.
    fn to_json(&self, layout: &BTreeMap<String, Group>) -> String {
        let mut profiles = self.others.clone();
        profiles.insert(self.active.clone(), layout.clone());
        let file = ProfilesFile {
            active: self.active.clone(),
            profiles,
        };
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }
}

/// Writes `text` to `path` whole or not at all.
fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(temp, path)
}

/// The mod's own: one group, "Default", of 0 and 2, for the hotbar and the action bar, both
/// anchored to the bottom.
pub fn default_groups() -> BTreeMap<String, Group> {
    let bottom = Layer {
        position: Position::Bottom,
    };
    let mut layers = BTreeMap::new();
    layers.insert(HOTBAR.to_owned(), bottom);
    layers.insert(ACTION_BAR.to_owned(), bottom);
    BTreeMap::from([(
        "Default".to_owned(),
        Group {
            offset: Offset { x: 0, y: 2 },
            layers,
        },
    )])
}

impl Default for Config {
    fn default() -> Self {
        Self {
            groups: default_groups(),
            settings: Settings::default(),
            profiles: Profiles::default(),
        }
    }
}

impl Config {
    /// By how much layer `id` moves, in GUI pixels (x, y): the sum, over the groups it is in, of
    /// the group's offset times the layer's position (`Translate.getX` and `getY`).
    pub fn shift(&self, id: &str) -> [i32; 2] {
        let mut shift = [0i32; 2];
        for group in self.groups.values() {
            if let Some(layer) = group.layers.get(id) {
                let [vx, vy] = layer.position.vector();
                shift[0] = shift[0].saturating_add(group.offset.x.saturating_mul(vx));
                shift[1] = shift[1].saturating_add(group.offset.y.saturating_mul(vy));
            }
        }
        shift
    }

    /// The groups' names, in the order they are listed (the mod keeps them in a sorted map).
    pub fn names(&self) -> Vec<String> {
        self.groups.keys().cloned().collect()
    }

    /// The name of the group listed `index`th.
    pub fn name_at(&self, index: usize) -> Option<String> {
        self.groups.keys().nth(index).cloned()
    }

    /// The offset of the group listed `index`th.
    pub fn offset_at(&self, index: usize) -> Option<Offset> {
        self.groups.values().nth(index).map(|group| group.offset)
    }

    /// Sets the x and the y of the group listed `index`th (no less than nothing; the slider
    /// keeps them within the screen: the files hold what they hold).
    pub fn set_offset_at(&mut self, index: usize, x: Option<i32>, y: Option<i32>) {
        if let Some(name) = self.name_at(index) {
            self.set_offset(&name, x.map(|v| v.max(0)), y.map(|v| v.max(0)));
        }
    }

    /// A name for a group not made yet: "Group", then "Group 2", "Group 3", ...
    fn free_name(&self) -> String {
        let mut name = "Group".to_owned();
        let mut n = 1;
        while self.groups.contains_key(&name) {
            n += 1;
            name = format!("Group {n}");
        }
        name
    }

    /// A new group with no layers and no offset, named by [`Self::free_name`]; its name.
    pub fn add_group(&mut self) -> String {
        let name = self.free_name();
        self.groups.insert(name.clone(), Group::default());
        name
    }

    /// A new group with no layers and no offset, under `name`: false, and nothing made, for a
    /// blank name or one another group has.
    pub fn add_group_named(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.groups.contains_key(name) {
            return false;
        }
        self.groups.insert(name.to_owned(), Group::default());
        true
    }

    /// Takes a group away: its layers stand where they were before it moved them.
    pub fn remove_group(&mut self, name: &str) {
        self.groups.remove(name);
    }

    /// Renames a group. Nothing happens, and false is the answer, for an empty name, a name
    /// another group has, or a group there is not.
    pub fn rename_group(&mut self, from: &str, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || to == from || self.groups.contains_key(to) {
            return false;
        }
        match self.groups.remove(from) {
            Some(group) => {
                self.groups.insert(to.to_owned(), group);
                true
            }
            None => false,
        }
    }

    pub fn set_offset(&mut self, group: &str, x: Option<i32>, y: Option<i32>) {
        if let Some(group) = self.groups.get_mut(group) {
            if let Some(x) = x {
                group.offset.x = x;
            }
            if let Some(y) = y {
                group.offset.y = y;
            }
        }
    }

    /// Puts a layer in a group, at the position the registry gives it (a layer of a mod, which
    /// the registry does not have, at none).
    pub fn add_layer(&mut self, group: &str, id: &str) {
        let position = layer_info(id).map_or(Position::None, |layer| layer.position);
        if let Some(group) = self.groups.get_mut(group) {
            group
                .layers
                .entry(id.to_owned())
                .or_insert(Layer { position });
        }
    }

    pub fn remove_layer(&mut self, group: &str, id: &str) {
        if let Some(group) = self.groups.get_mut(group) {
            group.layers.remove(id);
        }
    }

    pub fn set_position(&mut self, group: &str, id: &str, position: Position) {
        if let Some(layer) = self
            .groups
            .get_mut(group)
            .and_then(|group| group.layers.get_mut(id))
        {
            layer.position = position;
        }
    }

    /// The next position (the one before, with `back`) of a layer of a group.
    pub fn cycle_position(&mut self, group: &str, id: &str, back: bool) {
        let Some(layer) = self
            .groups
            .get_mut(group)
            .and_then(|group| group.layers.get_mut(id))
        else {
            return;
        };
        layer.position = layer.position.cycle(back);
    }

    /// The layers of the registry a group does not hold yet, in the registry's order: the game's
    /// own, then the mods'.
    pub fn available_layers(&self, group: &str) -> Vec<&'static LayerInfo> {
        let held = self.groups.get(group);
        LAYERS
            .iter()
            .chain(mod_layers())
            .filter(|layer| held.is_none_or(|group| !group.layers.contains_key(layer.id)))
            .collect()
    }

    /// The first group, by name, that holds layer `id`: the one that moves when the layer is dragged
    /// on the screen.
    pub fn holder(&self, id: &str) -> Option<&str> {
        self.groups
            .iter()
            .find(|(_, group)| group.layers.contains_key(id))
            .map(|(name, _)| name.as_str())
    }

    /// `base`, or `base 2`, `base 3`, ... : a name no group has.
    fn free_name_like(&self, base: &str) -> String {
        if !self.groups.contains_key(base) {
            return base.to_owned();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|name| !self.groups.contains_key(name))
            .unwrap_or_default()
    }

    /// The layers that go with layer `id` along `axis` (0 is x, 1 is y) when it is dragged: the
    /// ones of its group that stand the same way on it, itself too. A layer that no group holds
    /// goes alone. So does one that is taken out of a group to be moved, which is what one does
    /// that stands still on this axis in a group whose offset others use.
    pub fn moves_with(&self, id: &str, axis: usize) -> Vec<String> {
        let alone = vec![id.to_owned()];
        let Some(group) = self.holder(id).and_then(|name| self.groups.get(name)) else {
            return alone;
        };
        let way = |layer: &Layer| layer.position.vector()[axis];
        let own = way(&group.layers[id]);
        if own == 0 && self.shared_offset(id, axis) {
            return alone;
        }
        group
            .layers
            .iter()
            .filter(|(other, layer)| other.as_str() == id || way(layer) == own)
            .map(|(other, _)| other.clone())
            .collect()
    }

    /// Whether layer `id` stands still on `axis` in a group whose offset along it others use (even
    /// one that is nothing now): it cannot be moved there without moving them.
    fn shared_offset(&self, id: &str, axis: usize) -> bool {
        let Some(group) = self.holder(id).and_then(|name| self.groups.get(name)) else {
            return false;
        };
        group.layers[id].position.vector()[axis] == 0
            && group
                .layers
                .iter()
                .any(|(other, layer)| other != id && layer.position.vector()[axis] != 0)
    }

    /// This config with layer `id` moved `delta` more GUI pixels (x to the right, y down), as a
    /// finger dragging it on the screen moves it: its group's offset grows or shrinks, and where
    /// it has to go the other way from its edge the position of the layers that went its way
    /// turns (the offset is never below nothing: a layer anchored to the bottom goes up by a
    /// positive y, and down by crossing over to the top). A layer no group holds gets a group of
    /// its own, named for it. A layer that stands still on an axis in a group whose offset others
    /// use is taken out into a group of its own before it moves there. The layers of the group
    /// that go the same way go along ([`Config::moves_with`]).
    ///
    /// Taken from the config as it was when the finger landed, with how far it has gone since, so
    /// the finger can go back to where it was and the layers are back as they were.
    pub fn placed(&self, id: &str, delta: [i32; 2]) -> Config {
        let mut config = self.clone();
        if delta == [0, 0] {
            return config;
        }
        let mut name = match self.holder(id) {
            Some(name) => name.to_owned(),
            None => {
                let name = config.free_name_like(&layer_name(id));
                let layers = BTreeMap::from([(id.to_owned(), Layer::default())]);
                config.groups.insert(
                    name.clone(),
                    Group {
                        offset: Offset::default(),
                        layers,
                    },
                );
                name
            }
        };
        // Taken out of a group that others use along an axis it is to move on: it keeps where it
        // is, and has the group's offset on the axes it moves by.
        let split = [0usize, 1]
            .into_iter()
            .any(|axis| delta[axis] != 0 && config.shared_offset(id, axis));
        if split {
            let own_name = config.free_name_like(&layer_name(id));
            if let Some(group) = config.groups.get_mut(&name)
                && let Some(own) = group.layers.remove(id)
            {
                let way = own.position.vector();
                let keeps = |axis: usize, offset: i32| if way[axis] != 0 { offset } else { 0 };
                let offset = Offset {
                    x: keeps(0, group.offset.x),
                    y: keeps(1, group.offset.y),
                };
                config.groups.insert(
                    own_name.clone(),
                    Group {
                        offset,
                        layers: BTreeMap::from([(id.to_owned(), own)]),
                    },
                );
                name = own_name;
            }
        }
        if let Some(group) = config.groups.get_mut(&name)
            && let Some(own) = group.layers.get(id).copied()
        {
            let was = own.position.vector();
            let mut offset = [group.offset.x, group.offset.y];
            for axis in [0usize, 1] {
                if delta[axis] == 0 {
                    continue;
                }
                let want = offset[axis]
                    .saturating_mul(was[axis])
                    .saturating_add(delta[axis]);
                let way = want.signum();
                if way != 0 && way != was[axis] {
                    // It goes the other way from its edge now: so do the layers that went its way.
                    for layer in group.layers.values_mut() {
                        let mut vector = layer.position.vector();
                        if vector[axis] == was[axis] {
                            vector[axis] = way;
                            layer.position = Position::from_vector(vector);
                        }
                    }
                }
                offset[axis] = want.saturating_abs();
            }
            group.offset = Offset {
                x: offset[0],
                y: offset[1],
            };
        }
        config
    }

    /// Whether any group holds layer `id`.
    pub fn holds(&self, id: &str) -> bool {
        self.groups
            .values()
            .any(|group| group.layers.contains_key(id))
    }

    /// The config in the mod's file: Gson's pretty print, two spaces.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// `Config.load`, and the profiles beside it.
    pub fn load(path: &Path) -> Self {
        let mut config = Self::load_layout(path);
        config.profiles = Profiles::load(&path.with_file_name(PROFILES_FILE));
        config
    }

    /// The mod's file, or the mod's defaults for a file there is not or one that does not read
    /// (a file the player is mid-way through editing is not written over until the next change).
    fn load_layout(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice::<Config>(&bytes) {
            Ok(config) => config,
            Err(_) => {
                // A file this cannot read (a slip of the hand, a value of a later version) would be
                // written over by the defaults at the next change: it is kept beside, as it was.
                let _ = std::fs::write(path.with_extension("json.bad"), &bytes);
                Self::default()
            }
        }
    }

    /// `Config.save`, and the profiles beside it. The defaults write no file: there is nothing
    /// of the player's to keep.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let plain = self.groups == default_groups() && self.settings == Settings::default();
        if !plain || path.exists() {
            write_whole(path, &self.to_json())?;
        }
        let profiles = path.with_file_name(PROFILES_FILE);
        if self.profiles != Profiles::default() || profiles.exists() {
            write_whole(&profiles, &self.profiles.to_json(&self.groups))?;
        }
        Ok(())
    }

    /// The profiles' names, in the order they are listed.
    pub fn profile_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.profiles.others.keys().cloned().collect();
        names.push(self.profiles.active.clone());
        names.sort();
        names
    }

    /// The name of the profile in use.
    pub fn profile_active(&self) -> &str {
        &self.profiles.active
    }

    /// Whether a profile has `name`.
    pub fn profile_named(&self, name: &str) -> bool {
        name == self.profiles.active || self.profiles.others.contains_key(name)
    }

    /// Takes up profile `name`: what is on screen goes back into the one that was in use, and
    /// the HUD is as `name` left it. False, and nothing changes, for the one in use or one there
    /// is not.
    pub fn use_profile(&mut self, name: &str) -> bool {
        let Some(next) = self.profiles.others.remove(name) else {
            return false;
        };
        let left = std::mem::replace(&mut self.groups, next);
        let was = std::mem::replace(&mut self.profiles.active, name.to_owned());
        self.profiles.others.insert(was, left);
        true
    }

    /// Saves what is on screen as a new profile `name`, and the HUD goes on in it. The one that
    /// was in use is as it is now. False, and nothing changes, for a blank name or one a profile
    /// has.
    pub fn save_profile_as(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.profile_named(name) {
            return false;
        }
        let was = std::mem::replace(&mut self.profiles.active, name.to_owned());
        self.profiles.others.insert(was, self.groups.clone());
        true
    }

    /// Renames the profile in use. False, and nothing changes, for a blank name, its own or one
    /// another profile has.
    pub fn rename_profile(&mut self, to: &str) -> bool {
        let to = to.trim();
        if to.is_empty() || self.profile_named(to) {
            return false;
        }
        self.profiles.active = to.to_owned();
        true
    }

    /// Deletes the profile in use; the one listed after it (before it, for the last) is taken
    /// up. False, and nothing changes, when it is the only one.
    pub fn delete_profile(&mut self) -> bool {
        let names = self.profile_names();
        let Some(at) = names.iter().position(|name| *name == self.profiles.active) else {
            return false;
        };
        let next = names
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| names.get(before)));
        let Some(groups) = next.and_then(|next| self.profiles.others.remove(next)) else {
            return false;
        };
        self.profiles.active = next.cloned().unwrap_or_default();
        self.groups = groups;
        true
    }
}

/// The vanilla indicator's sprite in `hud_layout`.
const SELECTION: &str = "hud/hotbar_selection";

/// Mends the selection indicator in the hotbar's `draws` (`HudMixin.patchHotbarSelector` and
/// `replaceHotbarSelector*`). Replace always draws the mod's square sprite in the vanilla one's
/// place, wherever the hotbar is; Auto does when a resource `pack` brought its own
/// (`raised:hud/hotbar_selection`), and patches otherwise: once the hotbar is `lifted` (the row it
/// lacks was under the screen's edge before), the sprite's top row is drawn once more under it,
/// which is what the missing 24th row is. The sprite is the pack's when it has one, the mod's own
/// (bundled) when not.
pub fn mend_selection(draws: &mut Vec<GuiDraw>, how: SelectionIndicator, pack: bool, lifted: bool) {
    if how == SelectionIndicator::None {
        return;
    }
    let Some(at) = draws.iter().position(
        |d| matches!(d, GuiDraw::Sprite { sprite, region: None, .. } if sprite == SELECTION),
    ) else {
        return;
    };
    let GuiDraw::Sprite {
        x,
        y,
        w,
        h,
        color,
        blend,
        ..
    } = draws[at].clone()
    else {
        return;
    };
    let wants_square = match how {
        SelectionIndicator::Replace => true,
        SelectionIndicator::Auto => pack,
        SelectionIndicator::Patch | SelectionIndicator::None => false,
    };
    if wants_square {
        // A namespace's own sprite: it is drawn from the atlas by its key.
        let texture = if pack {
            SQUARE_SPRITE_KEY
        } else {
            SQUARE_DEFAULT_KEY
        };
        draws[at] = GuiDraw::Blit {
            texture: texture.into(),
            blend,
            x,
            y,
            w,
            h: 24,
            uv: [0.0, 0.0],
            src: [24, 24],
            tex: [24, 24],
            color,
        };
        return;
    }
    // The row under the sprite: its top row, as the mod's `innerBlit` of the topmost pixels,
    // vertically mirrored (one row is the same flipped). Where the hotbar is, that row is off the
    // screen, as the mod draws it; here the screen has a margin there, so it is left out.
    if !lifted {
        return;
    }
    draws.insert(
        at + 1,
        GuiDraw::Sprite {
            sprite: SELECTION.into(),
            x,
            y: y + h,
            w,
            h: 1,
            region: Some([w, h, 0, 0]),
            color,
            blend,
        },
    );
}

/// The atlas's name for a pack's square indicator (`raised:hud/hotbar_selection`): the pack has
/// one when the atlas has a sprite by it.
pub const SQUARE_SPRITE_KEY: &str = "raised:gui/sprites/hud/hotbar_selection";

/// The mod's own square indicator, bundled (`raised_screen::SPRITES`): what Replace draws when no
/// pack has brought one.
pub const SQUARE_DEFAULT_KEY: &str = "raised:gui/sprites/hud/hotbar_selection_default";

/// A box on the screen, in GUI pixels: x, y, width, height.
pub type Rect = [f32; 4];

/// The layers of the game that can be put where the player wants them by dragging them on the
/// screen (not the mods' layers, which have no size the game knows).
pub const PLACEABLE: [&str; 11] = [
    HOTBAR,
    ACTION_BAR,
    CHAT,
    CHAT_INPUT,
    BOSSBAR,
    SCOREBOARD,
    EFFECTS,
    PLAYER_LIST,
    TITLES,
    CLOSED_CAPTIONS,
    TOASTS,
];

/// Where layer `id` stands on a `width` by `height` GUI pixel screen before Raised moves it, as
/// near as the game lays it out when it has something to show: the box to drag while it shows
/// nothing, such as a chat without a message. The layers that are drawn have their own box, the
/// measure of what they drew.
pub fn stand_in(id: &str, width: f32, height: f32) -> Option<Rect> {
    let (w, h) = (width, height);
    let middle = |box_width: f32| ((w - box_width) / 2.0).floor();
    Some(match id {
        HOTBAR => [middle(182.0), h - 22.0, 182.0, 22.0],
        ACTION_BAR => [middle(120.0), h - 72.0, 120.0, 12.0],
        CHAT => [0.0, h - 40.0 - 63.0, 320.0, 63.0],
        CHAT_INPUT => [2.0, h - 14.0, w - 4.0, 12.0],
        BOSSBAR => [middle(182.0), 12.0, 182.0, 19.0],
        SCOREBOARD => [w - 3.0 - 90.0, (h / 2.0 - 40.0).floor(), 90.0, 70.0],
        EFFECTS => [w - 25.0, 1.0, 24.0, 24.0],
        PLAYER_LIST => [middle(200.0), 10.0, 200.0, 80.0],
        TITLES => [middle(160.0), (h / 2.0 - 38.0).floor(), 160.0, 40.0],
        CLOSED_CAPTIONS => [w - 120.0, h - 56.0, 118.0, 24.0],
        TOASTS => [w - 160.0, 0.0, 160.0, 32.0],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud_layout::Blend;

    fn sprite(sprite: &'static str, x: i32, y: i32, w: i32, h: i32) -> GuiDraw {
        GuiDraw::Sprite {
            sprite: sprite.into(),
            x,
            y,
            w,
            h,
            region: None,
            color: 0xffff_ffff,
            blend: Blend::Textured,
        }
    }

    #[test]
    fn the_defaults_are_the_mods_own() {
        let config = Config::default();
        assert_eq!(config.names(), ["Default"]);
        assert_eq!(config.shift(HOTBAR), [0, -2]);
        assert_eq!(config.shift(ACTION_BAR), [0, -2]);
        assert_eq!(config.shift(CHAT), [0, 0]);
        assert_eq!(
            config.settings.selection_indicator,
            SelectionIndicator::Auto
        );
    }

    #[test]
    fn a_layer_moves_in_from_the_edge_it_is_anchored_to() {
        let mut config = Config::default();
        config.groups.clear();
        let name = config.add_group();
        config.set_offset(&name, Some(10), Some(4));
        // Every position's way, for an offset of 10 and 4.
        let expect = [
            (Position::None, [0, 0]),
            (Position::Left, [10, 0]),
            (Position::Right, [-10, 0]),
            (Position::Top, [0, 4]),
            (Position::Bottom, [0, -4]),
            (Position::TopLeft, [10, 4]),
            (Position::TopRight, [-10, 4]),
            (Position::BottomLeft, [10, -4]),
            (Position::BottomRight, [-10, -4]),
        ];
        for (position, shift) in expect {
            config.add_layer(&name, CHAT);
            config.set_position(&name, CHAT, position);
            assert_eq!(config.shift(CHAT), shift, "{position:?}");
        }
    }

    #[test]
    fn a_layer_in_two_groups_moves_by_both() {
        let mut config = Config::default();
        let other = config.add_group();
        config.set_offset(&other, Some(3), Some(5));
        config.add_layer(&other, HOTBAR);
        // Bottom, from the registry: 0 and 5 up, on top of the Default group's 2.
        assert_eq!(config.shift(HOTBAR), [0, -7]);
        config.set_position(&other, HOTBAR, Position::BottomRight);
        assert_eq!(config.shift(HOTBAR), [-3, -7]);
        config.remove_group(&other);
        assert_eq!(config.shift(HOTBAR), [0, -2]);
    }

    #[test]
    fn a_layer_added_takes_its_place_from_the_registry() {
        let mut config = Config::default();
        config.add_layer("Default", BOSSBAR);
        config.add_layer("Default", "mymod:overlay");
        let group = &config.groups["Default"];
        assert_eq!(group.layers[BOSSBAR].position, Position::Top);
        assert_eq!(group.layers["mymod:overlay"].position, Position::None);
        // Adding one that is there leaves it as the player set it.
        config.set_position("Default", BOSSBAR, Position::Left);
        config.add_layer("Default", BOSSBAR);
        assert_eq!(
            config.groups["Default"].layers[BOSSBAR].position,
            Position::Left
        );
        assert!(
            !config
                .available_layers("Default")
                .iter()
                .any(|l| l.id == BOSSBAR)
        );
        config.remove_layer("Default", BOSSBAR);
        assert!(
            config
                .available_layers("Default")
                .iter()
                .any(|l| l.id == BOSSBAR)
        );
    }

    #[test]
    fn an_offset_reads_as_the_mods_slider_does() {
        assert_eq!(offset_text(0, 427), "OFF");
        assert_eq!(offset_text(-5, 240), "OFF");
        // Its share is rounded up, as `Math.ceil` does.
        assert_eq!(offset_text(2, 240), "2px (1%)");
        assert_eq!(offset_text(120, 240), "120px (50%)");
        assert_eq!(offset_text(240, 240), "240px (100%)");
        // Past the screen's size it reads as the end.
        assert_eq!(offset_text(900, 240), "240px (100%)");
    }

    #[test]
    fn a_mods_layers_are_named_and_listed_by_mod_in_the_mods_order() {
        let layers = mod_layer_infos([
            "compass:shadow",
            "armor_status:armor/bar",
            "minecraft:hotbar",
            "nonsense",
            "compass:bar",
            "compass:bar",
        ]);
        let ids: Vec<_> = layers.iter().map(|layer| layer.id).collect();
        assert_eq!(
            ids,
            ["armor_status:armor/bar", "compass:bar", "compass:shadow"]
        );
        let names: Vec<_> = layers.iter().map(|layer| layer.name).collect();
        assert_eq!(names, ["Armor Bar", "Bar", "Shadow"]);
        assert!(layers.iter().all(|layer| layer.position == Position::None));
        assert_eq!(layers[0].namespace(), "armor_status");
        assert_eq!(namespace_name("armor_status"), "Armor Status");
        assert_eq!(namespace_of("hotbar"), "minecraft");
        assert_eq!(namespace_of("compass:bar"), "compass");
        // The game's own layers keep their names.
        assert_eq!(layer_name(HOTBAR), "Hotbar");
        assert_eq!(layer_name("minecraft:made_up"), "made_up");
    }

    #[test]
    fn a_config_knows_which_layers_its_groups_hold() {
        let mut config = Config::default();
        assert!(config.holds(HOTBAR));
        assert!(!config.holds("compass:bar"));
        config.add_layer("Default", "compass:bar");
        assert!(config.holds("compass:bar"));
        config.remove_layer("Default", "compass:bar");
        assert!(!config.holds("compass:bar"));
    }

    #[test]
    fn groups_are_named_apart_and_renamed_only_to_a_free_name() {
        let mut config = Config::default();
        assert_eq!(config.add_group(), "Group");
        assert_eq!(config.add_group(), "Group 2");
        assert_eq!(config.add_group(), "Group 3");
        assert!(!config.rename_group("Group", "Default"), "taken");
        assert!(!config.rename_group("Group", "  "), "empty");
        assert!(!config.rename_group("Nobody", "Mine"), "not there");
        assert!(config.rename_group("Group 2", " Mine "));
        assert!(config.groups.contains_key("Mine"));
        assert!(!config.groups.contains_key("Group 2"));
        // The freed name is the next one made.
        assert_eq!(config.add_group(), "Group 2");
    }

    #[test]
    fn a_group_is_added_by_name_and_the_indicators_have_the_mods_words() {
        let mut config = Config::default();
        assert!(config.add_group_named(" Mine "));
        assert!(config.groups.contains_key("Mine"));
        assert!(config.groups["Mine"].layers.is_empty());
        assert_eq!(config.offset_at(1), Some(Offset::default()));
        assert!(!config.add_group_named("Mine"), "taken");
        assert!(!config.add_group_named("Default"), "taken");
        assert!(!config.add_group_named("   "), "blank");
        assert_eq!(config.names(), ["Default", "Mine"]);
        for how in SelectionIndicator::ALL {
            let first = format!("Selection Indicator: {}", how.name());
            assert!(how.tooltip().starts_with(&first), "{how:?}");
            assert!(!how.description().is_empty(), "{how:?}");
            assert!(!how.description().contains('\n'), "{how:?}");
        }
        assert_eq!(
            SelectionIndicator::None.description(),
            "The hotbar selection indicator is not modified."
        );
    }

    #[test]
    fn the_file_is_the_mods_and_the_mods_file_reads() {
        let json = Config::default().to_json();
        assert!(json.contains("\"selectionIndicator\": \"AUTO\""), "{json}");
        assert!(json.contains("\"minecraft:hotbar\""), "{json}");
        assert!(json.contains("\"position\": \"BOTTOM\""), "{json}");
        let back: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(back, Config::default());
        // As Gson writes it.
        let gson = r#"{
          "groups": {
            "Default": {
              "offset": { "x": 0, "y": 2 },
              "layers": {
                "minecraft:hotbar": { "position": "BOTTOM" },
                "minecraft:action_bar": { "position": "BOTTOM" }
              }
            },
            "Chat": {
              "offset": { "x": 6, "y": 12 },
              "layers": { "minecraft:chat": { "position": "BOTTOM_LEFT" } }
            }
          },
          "settings": { "selectionIndicator": "PATCH" }
        }"#;
        let read: Config = serde_json::from_str(gson).unwrap();
        assert_eq!(read.names(), ["Chat", "Default"]);
        assert_eq!(read.shift(CHAT), [6, -12]);
        assert_eq!(read.settings.selection_indicator, SelectionIndicator::Patch);
        // Lower case and missing parts read too.
        let lax: Config = serde_json::from_str(
            r#"{"groups":{"A":{"layers":{"minecraft:chat":{"position":"top"}}}}}"#,
        )
        .unwrap();
        assert_eq!(lax.shift(CHAT), [0, 0]);
        let none: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(none, Config::default());
    }

    #[test]
    fn a_file_is_saved_when_it_is_the_players_and_not_for_the_defaults() {
        let dir = std::env::temp_dir().join(format!("horizon-raised-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let _ = std::fs::remove_file(&path);
        // Nothing the player made: no file.
        Config::default().save(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(Config::load(&path), Config::default());
        let mut config = Config::default();
        config.set_offset("Default", None, Some(9));
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), config);
        // Put back to the defaults once a file is there: it is written, so it is not left behind.
        Config::default().save(&path).unwrap();
        assert_eq!(Config::load(&path), Config::default());
        // A file that does not read gives the defaults and is left alone.
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        // And it is kept beside, for the next change writes the defaults over it.
        let kept = path.with_extension("json.bad");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{ not json");
        let _ = std::fs::remove_file(&kept);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A profile is a layout saved by name: taking one up changes the HUD at once, and what the
    /// player moves afterwards is kept in the one in use.
    #[test]
    fn a_profile_is_a_layout_saved_by_name_and_taking_it_up_changes_the_hud() {
        let mut config = Config::default();
        assert_eq!(config.profile_names(), ["Default"]);
        assert_eq!(config.profile_active(), "Default");
        // Nothing to switch to, and the only one is not deleted.
        assert!(!config.use_profile("Default"));
        assert!(!config.use_profile("Nowhere"));
        assert!(!config.delete_profile());
        // A new profile is what is on screen; the HUD goes on in it.
        assert!(config.save_profile_as("  Wide  "));
        assert_eq!(config.profile_names(), ["Default", "Wide"]);
        assert_eq!(config.profile_active(), "Wide");
        assert_eq!(config.shift(HOTBAR), [0, -2]);
        // What is moved now is in "Wide", and "Default" is as it was.
        config = config.placed(HOTBAR, [0, -30]);
        assert_eq!(config.shift(HOTBAR), [0, -32]);
        assert!(config.use_profile("Default"));
        assert_eq!(config.profile_active(), "Default");
        assert_eq!(config.shift(HOTBAR), [0, -2]);
        assert!(config.use_profile("Wide"));
        assert_eq!(config.shift(HOTBAR), [0, -32]);
        // A name that is blank or taken (its own too) makes and renames nothing.
        for name in ["", "   ", "Default", "Wide"] {
            assert!(!config.save_profile_as(name), "{name:?}");
            assert!(!config.rename_profile(name), "{name:?}");
        }
        assert_eq!(config.profile_names(), ["Default", "Wide"]);
        assert!(config.rename_profile(" Tall "));
        assert_eq!(config.profile_names(), ["Default", "Tall"]);
        assert_eq!(config.profile_active(), "Tall");
        assert_eq!(config.shift(HOTBAR), [0, -32], "only its name changed");
        // Deleting the one in use takes up the next one listed, the one before it for the last.
        assert!(config.delete_profile());
        assert_eq!(config.profile_names(), ["Default"]);
        assert_eq!(config.profile_active(), "Default");
        assert_eq!(config.shift(HOTBAR), [0, -2]);
        for name in ["Gamma", "Alpha"] {
            assert!(config.save_profile_as(name));
        }
        assert_eq!(config.profile_names(), ["Alpha", "Default", "Gamma"]);
        assert!(config.use_profile("Default"));
        assert!(config.delete_profile());
        assert_eq!(config.profile_active(), "Gamma");
        assert!(config.delete_profile());
        assert_eq!(config.profile_active(), "Alpha", "the last one steps back");
        assert_eq!(config.profile_names(), ["Alpha"]);
        // Settings are the player's whole, not a profile's.
        let mut config = Config::default();
        config.save_profile_as("Other");
        config.settings.selection_indicator = SelectionIndicator::None;
        assert!(config.use_profile("Default"));
        assert_eq!(
            config.settings.selection_indicator,
            SelectionIndicator::None
        );
    }

    /// The mod's own file is as the mod has it; the profiles are Horizon's, in a file beside it.
    #[test]
    fn profiles_are_kept_beside_the_mods_file_and_it_stays_the_mods() {
        let dir =
            std::env::temp_dir().join(format!("horizon-raised-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let profiles = dir.join(PROFILES_FILE);
        // The mod's file has no profiles in it.
        assert!(!Config::default().to_json().contains("profiles"));
        // A player from before profiles has a layout and none: it is the first profile.
        let mut config = Config::default();
        config.set_offset("Default", None, Some(9));
        config.save(&path).unwrap();
        assert!(!profiles.exists(), "nothing to keep that is not the layout");
        let old = Config::load(&path);
        assert_eq!(old, config);
        assert_eq!(old.profile_names(), ["Default"]);
        assert_eq!(old.shift(HOTBAR), [0, -9]);
        // Profiles come back as they were left, the one in use and the others.
        let mut config = Config::default();
        assert!(config.save_profile_as("Compact"));
        config = config.placed(HOTBAR, [0, -9]);
        config.save(&path).unwrap();
        assert!(profiles.exists());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("Compact"));
        let mut loaded = Config::load(&path);
        assert_eq!(loaded, config);
        assert_eq!(loaded.profile_active(), "Compact");
        assert_eq!(loaded.shift(HOTBAR), [0, -11]);
        assert!(loaded.use_profile("Default"));
        assert_eq!(loaded.shift(HOTBAR), [0, -2]);
        // The default layout with a profile saved is still kept, with no layout file to write.
        let _ = std::fs::remove_file(&path);
        let mut spare = Config::default();
        assert!(spare.save_profile_as("Spare"));
        spare.save(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(Config::load(&path), spare);
        // The file's word for the one in use is not the layout's: the mod's file is.
        std::fs::write(
            &profiles,
            r#"{ "active": "A", "profiles": { "A": {}, "B": {}, " ": {} } }"#,
        )
        .unwrap();
        let read = Config::load(&path);
        assert_eq!(read.profile_names(), ["A", "B"]);
        assert_eq!(read.profile_active(), "A");
        assert_eq!(read.groups, default_groups());
        // A file that does not read gives the first profile, and is kept beside.
        std::fs::write(&profiles, "{ not json").unwrap();
        assert_eq!(Config::load(&path).profiles, Profiles::default());
        let kept = profiles.with_extension("json.bad");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{ not json");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_cycles_go_round() {
        let mut position = Position::None;
        for _ in 0..Position::ALL.len() {
            position = position.cycle(false);
        }
        assert_eq!(position, Position::None);
        assert_eq!(Position::None.cycle(true), Position::BottomRight);
        assert_eq!(Position::Left.cycle(false), Position::Right);
        let mut how = SelectionIndicator::Auto;
        for _ in 0..SelectionIndicator::ALL.len() {
            how = how.cycle(true);
        }
        assert_eq!(how, SelectionIndicator::Auto);
    }

    #[test]
    fn what_the_game_draws_is_part_of_the_layer_the_mod_moves_it_with() {
        for gui in [
            "minecraft:hotbar",
            "minecraft:player_health",
            "minecraft:vehicle_health",
            "minecraft:contextual_info_bar",
            "minecraft:selected_item_name",
        ] {
            assert_eq!(layer_of(gui), Some(HOTBAR), "{gui}");
        }
        assert_eq!(layer_of("minecraft:boss_overlay"), Some(BOSSBAR));
        assert_eq!(layer_of("minecraft:overlay_message"), Some(ACTION_BAR));
        assert_eq!(
            layer_of("minecraft:subtitle_overlay"),
            Some(CLOSED_CAPTIONS)
        );
        assert_eq!(layer_of("minecraft:crosshair"), None);
        assert_eq!(layer_of("minecraft:sleep_overlay"), None);
        for layer in LAYERS {
            assert_eq!(layer_info(layer.id), Some(&layer));
        }
    }

    #[test]
    fn the_selection_indicator_is_mended_under_the_sprite() {
        let hotbar = || {
            vec![
                sprite("hud/hotbar", 100, 218, 182, 22),
                sprite("hud/hotbar_selection", 99, 217, 24, 23),
            ]
        };
        // As vanilla has it.
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::None, true, true);
        assert_eq!(draws, hotbar());
        // Patched: the top row once more, in the row below the sprite.
        for how in [SelectionIndicator::Patch, SelectionIndicator::Auto] {
            let mut draws = hotbar();
            mend_selection(&mut draws, how, false, true);
            assert_eq!(draws.len(), 3, "{how:?}");
            let GuiDraw::Sprite {
                sprite,
                x,
                y,
                w,
                h,
                region,
                ..
            } = &draws[2]
            else {
                panic!("a sprite");
            };
            assert_eq!(
                (&**sprite, *x, *y, *w, *h, *region),
                ("hud/hotbar_selection", 99, 240, 24, 1, Some([24, 23, 0, 0])),
                "{how:?}"
            );
        }
        // A pack's square one takes the vanilla one's place, a row taller; Patch ignores it.
        for how in [SelectionIndicator::Replace, SelectionIndicator::Auto] {
            let mut draws = hotbar();
            mend_selection(&mut draws, how, true, true);
            assert_eq!(draws.len(), 2, "{how:?}");
            let GuiDraw::Blit {
                texture,
                x,
                y,
                w,
                h,
                ..
            } = &draws[1]
            else {
                panic!("a blit");
            };
            assert_eq!(
                (&**texture, *x, *y, *w, *h),
                (SQUARE_SPRITE_KEY, 99, 217, 24, 24),
                "{how:?}"
            );
        }
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Patch, true, true);
        assert_eq!(draws.len(), 3);
        // Replace with no pack's square one draws the mod's own, and Auto patches.
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Replace, false, true);
        assert_eq!(draws.len(), 2);
        let GuiDraw::Blit { texture, h, .. } = &draws[1] else {
            panic!("a blit");
        };
        assert_eq!((&**texture, *h), (SQUARE_DEFAULT_KEY, 24));
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Auto, false, true);
        assert_eq!(draws.len(), 3);
        // A hotbar without a selection (a spectator's) is left as it is.
        let mut draws = vec![sprite("hud/hotbar", 100, 218, 182, 22)];
        mend_selection(&mut draws, SelectionIndicator::Patch, false, true);
        assert_eq!(draws.len(), 1);
    }

    #[test]
    fn a_packs_square_indicator_is_used_where_the_hotbar_is_too() {
        let hotbar = || {
            vec![
                sprite("hud/hotbar", 100, 218, 182, 22),
                sprite("hud/hotbar_selection", 99, 217, 24, 23),
            ]
        };
        // Not lifted: the square one still takes the sprite's place, as the mod's does.
        for how in [SelectionIndicator::Replace, SelectionIndicator::Auto] {
            let mut draws = hotbar();
            mend_selection(&mut draws, how, true, false);
            assert_eq!(draws.len(), 2, "{how:?}");
            let GuiDraw::Blit { texture, h, .. } = &draws[1] else {
                panic!("a blit");
            };
            assert_eq!((&**texture, *h), (SQUARE_SPRITE_KEY, 24), "{how:?}");
        }
        // Not lifted, the row the sprite lacks is under the screen's edge: nothing to mend.
        for how in [SelectionIndicator::Patch, SelectionIndicator::Auto] {
            let mut draws = hotbar();
            mend_selection(&mut draws, how, false, false);
            assert_eq!(draws, hotbar(), "{how:?}");
        }
        // Patch ignores the pack's sprite, lifted or not.
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Patch, true, false);
        assert_eq!(draws, hotbar());
        // Replace draws the mod's own where the hotbar is, as the mod's does.
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Replace, false, false);
        let GuiDraw::Blit { texture, h, .. } = &draws[1] else {
            panic!("a blit");
        };
        assert_eq!((&**texture, *h), (SQUARE_DEFAULT_KEY, 24));
    }
    /// A config of one group, "Mix", that holds the hotbar standing still along x and the chat
    /// going in from the left, by one offset.
    fn mixed() -> Config {
        let layers = BTreeMap::from([
            (
                HOTBAR.to_owned(),
                Layer {
                    position: Position::Bottom,
                },
            ),
            (
                CHAT.to_owned(),
                Layer {
                    position: Position::BottomLeft,
                },
            ),
        ]);
        Config {
            groups: BTreeMap::from([(
                "Mix".to_owned(),
                Group {
                    offset: Offset { x: 5, y: 3 },
                    layers,
                },
            )]),
            settings: Settings::default(),
            profiles: Profiles::default(),
        }
    }

    #[test]
    fn a_position_is_made_from_the_way_it_moves() {
        for position in Position::ALL {
            assert_eq!(Position::from_vector(position.vector()), position);
        }
    }

    #[test]
    fn a_layer_dragged_goes_as_far_as_the_finger_and_takes_its_group_along() {
        let start = Config::default();
        let moved = start.placed(HOTBAR, [10, -5]);
        assert_eq!(moved.shift(HOTBAR), [10, -7]);
        assert_eq!(moved.shift(ACTION_BAR), [10, -7], "it is in the group");
        let group = &moved.groups["Default"];
        assert_eq!(group.offset, Offset { x: 10, y: 7 });
        assert_eq!(group.layers[HOTBAR].position, Position::BottomLeft);
        assert_eq!(group.layers[ACTION_BAR].position, Position::BottomLeft);
        // The finger goes back: the layers are where they were.
        let back = moved.placed(HOTBAR, [-10, 5]);
        assert_eq!(back.shift(HOTBAR), [0, -2]);
        assert_eq!(back.shift(ACTION_BAR), [0, -2]);
        // No move is no change.
        assert_eq!(start.placed(HOTBAR, [0, 0]), start);
    }

    #[test]
    fn dragging_across_the_edge_turns_the_position() {
        let start = Config::default();
        // Down past where it stands, a hotbar that was lifted two pixels: it hangs from the top.
        let down = start.placed(HOTBAR, [0, 5]);
        assert_eq!(down.shift(HOTBAR), [0, 3]);
        assert_eq!(
            down.groups["Default"].layers[HOTBAR].position,
            Position::Top
        );
        assert_eq!(
            down.groups["Default"].layers[ACTION_BAR].position,
            Position::Top
        );
        // To the left: it goes in from the right edge.
        let left = start.placed(HOTBAR, [-20, 0]);
        assert_eq!(left.shift(HOTBAR), [-20, -2]);
        assert_eq!(
            left.groups["Default"].layers[ACTION_BAR].position,
            Position::BottomRight
        );
    }

    #[test]
    fn a_layer_no_group_holds_gets_one_named_for_it() {
        let start = Config::default();
        let moved = start.placed(CHAT, [12, -8]);
        assert_eq!(moved.shift(CHAT), [12, -8]);
        assert_eq!(moved.shift(HOTBAR), [0, -2], "the others stand");
        let group = &moved.groups["Chat"];
        assert_eq!(group.layers.keys().collect::<Vec<_>>(), [CHAT]);
        assert_eq!(group.layers[CHAT].position, Position::BottomLeft);
        // The name is the layer's, or the next one free.
        let mut taken = Config::default();
        assert!(taken.add_group_named("Chat"));
        let moved = taken.placed(CHAT, [1, 0]);
        assert!(moved.groups["Chat 2"].layers.contains_key(CHAT));
        assert_eq!(moved.shift(CHAT), [1, 0]);
    }

    #[test]
    fn a_layer_standing_still_where_the_others_go_leaves_their_group_to_move() {
        let start = mixed();
        assert_eq!(start.moves_with(HOTBAR, 0), [HOTBAR]);
        assert_eq!(start.moves_with(HOTBAR, 1), [CHAT, HOTBAR]);
        let moved = start.placed(HOTBAR, [4, 0]);
        assert_eq!(moved.shift(HOTBAR), [4, -3]);
        assert_eq!(moved.shift(CHAT), [5, -3], "the chat did not move");
        assert_eq!(moved.groups["Mix"].layers.len(), 1);
        assert!(moved.groups["Hotbar"].layers.contains_key(HOTBAR));
        // Up and down it goes with the chat: the group's y is theirs both.
        let up = start.placed(HOTBAR, [0, -2]);
        assert_eq!(up.shift(HOTBAR), [0, -5]);
        assert_eq!(up.shift(CHAT), [5, -5]);
        assert_eq!(up.groups.len(), 1);
    }

    #[test]
    fn a_drag_moves_a_layer_by_the_finger_and_its_group_by_as_much() {
        let none = Config {
            groups: BTreeMap::new(),
            settings: Settings::default(),
            profiles: Profiles::default(),
        };
        // A group whose offset is nothing across, with layers that go that way.
        let mut quiet = mixed();
        quiet.groups.get_mut("Mix").unwrap().offset = Offset { x: 0, y: 3 };
        for config in [Config::default(), mixed(), quiet, none] {
            for id in PLACEABLE {
                for delta in [[5, 0], [0, -7], [-9, 4], [30, 30], [-1, -1], [-60, 80]] {
                    let moved = config.placed(id, delta);
                    let [x, y] = config.shift(id);
                    assert_eq!(
                        moved.shift(id),
                        [x + delta[0], y + delta[1]],
                        "{id} {delta:?}"
                    );
                    // What goes with it along an axis goes as far, and nothing else moves there.
                    for axis in 0..2 {
                        let with = config.moves_with(id, axis);
                        for other in PLACEABLE {
                            let was = config.shift(other)[axis];
                            let now = moved.shift(other)[axis];
                            if with.iter().any(|go| go == other) {
                                assert_eq!(
                                    now,
                                    was + delta[axis],
                                    "{other} goes with {id} on {axis}"
                                );
                            } else {
                                assert_eq!(now, was, "{other} stays when {id} goes on {axis}");
                            }
                        }
                    }
                    // Dragged on, from where it is now, it is as far again.
                    let again = moved.placed(id, delta);
                    assert_eq!(
                        again.shift(id),
                        [x + 2 * delta[0], y + 2 * delta[1]],
                        "{id} {delta:?} twice"
                    );
                }
            }
        }
    }

    #[test]
    fn every_layer_has_a_stand_in_on_the_screen() {
        for (w, h) in [(427.0, 240.0), (320.0, 180.0), (569.0, 262.0)] {
            for id in PLACEABLE {
                let [x, y, bw, bh] = stand_in(id, w, h).expect(id);
                assert!(bw > 0.0 && bh > 0.0, "{id}");
                assert!(
                    x >= 0.0 && y >= 0.0 && x + bw <= w + 0.5 && y + bh <= h + 0.5,
                    "{id} on {w}x{h}"
                );
            }
        }
        assert_eq!(stand_in(UNKNOWN, 400.0, 225.0), None);
    }
}
