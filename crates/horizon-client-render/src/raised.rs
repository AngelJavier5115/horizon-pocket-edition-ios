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
//! as they were when it was left. A new profile starts with the mod's default layout.
//!
//! Horizon adds a **look** to the overlays that stand alone on the screen (the scoreboard, the
//! boss bars, the effects, the action bar, the titles, the subtitles, the toasts and the player
//! list): a size, from [`SCALE_MIN`] to [`SCALE_MAX`] percent, and whether it shows. A look is
//! part of a profile, as its groups are, and is kept in the same file; the mod's own file
//! (`raised.json`) has none of it. A layer is drawn smaller or bigger about the point of its box
//! it is anchored to, so one that stands at an edge stays there, and is then moved by its groups.
//!
//! This is the data and its arithmetic; the game moves what each layer draws by [`Config::shift`]
//! and sizes it by [`Config::look`] (`game/interface/raised_hud.rs`), and the options page
//! (`options_ui`) edits it.
use crate::hud::{Blend as DrawBlend, HudVertex};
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

/// The size an element has when the player has not changed it, in percent.
pub const SCALE_FULL: u8 = 100;
/// The smallest and the biggest an element may be made, in percent.
pub const SCALE_MIN: u8 = 30;
pub const SCALE_MAX: u8 = 150;
/// How far a step of the size buttons goes, in percent: sizes are kept to whole steps.
pub const SCALE_STEP: u8 = 10;

/// The layers that may be made bigger or smaller, or hidden: the overlays that stand alone on the
/// screen. Not the hotbar, the chat and its text field (they take touches, and have sizes of
/// their own), and not a mod's layers.
pub const SIZEABLE: [&str; 8] = [
    SCOREBOARD,
    BOSSBAR,
    EFFECTS,
    ACTION_BAR,
    TITLES,
    CLOSED_CAPTIONS,
    TOASTS,
    PLAYER_LIST,
];

/// Whether layer `id` may be made bigger or smaller, or hidden.
pub fn sizeable(id: &str) -> bool {
    SIZEABLE.contains(&id)
}

/// `percent` as a size an element may have: the nearest whole step, from [`SCALE_MIN`] to
/// [`SCALE_MAX`].
pub fn snap_scale(percent: i64) -> u8 {
    let step = i64::from(SCALE_STEP);
    let nearest = percent
        .saturating_add(step / 2)
        .div_euclid(step)
        .saturating_mul(step);
    nearest.clamp(i64::from(SCALE_MIN), i64::from(SCALE_MAX)) as u8
}

/// How an overlay is drawn: its size, in percent, and whether it shows. Kept per profile, for the
/// layers that are [`sizeable`]; an overlay the player has not changed has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Look {
    pub scale: u8,
    pub hidden: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            scale: SCALE_FULL,
            hidden: false,
        }
    }
}

impl Look {
    /// Whether this is how an overlay looks when the player has not changed it.
    pub fn is_default(self) -> bool {
        self == Self::default()
    }

    /// The size as the factor the overlay is drawn at.
    pub fn factor(self) -> f32 {
        f32::from(self.scale) / 100.0
    }
}

/// A look as the profiles' file has it. A size that is not a number is the full size, one off
/// the scale is brought onto it, and a showing that is not a boolean is shown: what the player
/// wrote by hand is made the best of. Nothing but an entry that is not an object is lost.
fn look_from_value(value: &serde_json::Value) -> Option<Look> {
    let entry = value.as_object()?;
    let scale = entry
        .get("scale")
        .and_then(serde_json::Value::as_f64)
        .filter(|scale| scale.is_finite())
        .map_or(SCALE_FULL, |scale| snap_scale(scale.round() as i64));
    let hidden = entry
        .get("hidden")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Some(Look { scale, hidden })
}

/// Every profile's looks (profile name, then layer id) from what the file holds under `looks`:
/// what is not a look of a layer that is [`sizeable`], or is the look every layer has, is left out,
/// and whatever is not an object makes none, so a bad section never costs the profiles.
fn looks_from_value(value: &serde_json::Value) -> BTreeMap<String, BTreeMap<String, Look>> {
    let mut out = BTreeMap::new();
    let Some(profiles) = value.as_object() else {
        return out;
    };
    for (profile, layers) in profiles {
        let Some(layers) = layers.as_object() else {
            continue;
        };
        let looks: BTreeMap<String, Look> = layers
            .iter()
            .filter(|(id, _)| sizeable(id))
            .filter_map(|(id, entry)| Some((id.clone(), look_from_value(entry)?)))
            .filter(|(_, look)| !look.is_default())
            .collect();
        if !looks.is_empty() {
            out.insert(profile.clone(), looks);
        }
    }
    out
}

/// The looks that are worth keeping: those of a layer that is [`sizeable`] that are not the
/// look it has anyway.
fn kept_looks(looks: &BTreeMap<String, Look>) -> BTreeMap<String, Look> {
    looks
        .iter()
        .filter(|(id, look)| sizeable(id) && !look.is_default())
        .map(|(id, look)| (id.clone(), *look))
        .collect()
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
    /// How the overlays of the profile in use look, by layer id: only those that are not as they
    /// are unless the player changes them. Part of the profile, as the groups are, so it is in
    /// `raised-profiles.json` too, and the mod's file has none of it.
    #[serde(skip)]
    pub looks: BTreeMap<String, Look>,
}

/// The file the profiles are kept in, beside the mod's own `raised.json`.
pub const PROFILES_FILE: &str = "raised-profiles.json";

/// The name of the profile a fresh install has: the layout the mod starts with.
pub const FIRST_PROFILE: &str = "Default";

/// A layout saved by name: where the groups put the HUD's layers, and how the overlays look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub groups: BTreeMap<String, Group>,
    pub looks: BTreeMap<String, Look>,
}

impl Layout {
    /// What a new profile starts with: the mod's own groups, and every overlay as it is.
    pub fn first() -> Self {
        Self {
            groups: default_groups(),
            looks: BTreeMap::new(),
        }
    }
}

/// Layouts the player saved by name (the groups and the looks of each), and which one is in use.
///
/// The one in use is not kept here: it is `Config::groups` and `Config::looks`, which is what the
/// game draws, so what the player moves or resizes goes into it with nothing to copy. The others
/// are as they were when it was left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    /// The name of the profile in use.
    pub active: String,
    /// The other profiles, by name.
    pub others: BTreeMap<String, Layout>,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            active: FIRST_PROFILE.to_owned(),
            others: BTreeMap::new(),
        }
    }
}

/// The looks in `raised-profiles.json`: profile name, then layer id. Read leniently, as
/// [`looks_from_value`] says, so what is wrong in them never fails the file; written only when
/// there are some, so a file of a player who has none stays as it was.
#[derive(Default, Serialize)]
#[serde(transparent)]
struct LooksFile(BTreeMap<String, BTreeMap<String, Look>>);

impl LooksFile {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> Deserialize<'de> for LooksFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        Ok(Self(looks_from_value(&value)))
    }
}

/// What `raised-profiles.json` holds: every profile, the one in use too, and their looks.
#[derive(Serialize, Deserialize)]
struct ProfilesFile {
    #[serde(default)]
    active: String,
    #[serde(default)]
    profiles: BTreeMap<String, BTreeMap<String, Group>>,
    #[serde(default, skip_serializing_if = "LooksFile::is_empty")]
    looks: LooksFile,
}

impl Profiles {
    /// The file's profiles, and the looks of the one in use, or the one a fresh install has for a
    /// file there is not or one that does not read (that one is kept beside, as `Config::load`
    /// keeps the mod's).
    fn load(path: &Path) -> (Self, BTreeMap<String, Look>) {
        let Ok(bytes) = std::fs::read(path) else {
            return (Self::default(), BTreeMap::new());
        };
        match serde_json::from_slice::<ProfilesFile>(&bytes) {
            Ok(file) => {
                let active = file.active.trim();
                let active = if active.is_empty() {
                    FIRST_PROFILE
                } else {
                    active
                };
                let mut groups = file.profiles;
                // The one in use is the layout in `raised.json`, whatever the file says of it.
                groups.remove(active);
                groups.retain(|name, _| !name.trim().is_empty());
                let mut looks = file.looks.0;
                let own = looks.remove(active).unwrap_or_default();
                let others = groups
                    .into_iter()
                    .map(|(name, groups)| {
                        let looks = looks.remove(&name).unwrap_or_default();
                        (name, Layout { groups, looks })
                    })
                    .collect();
                (
                    Self {
                        active: active.to_owned(),
                        others,
                    },
                    own,
                )
            }
            Err(_) => {
                let _ = std::fs::write(path.with_extension("json.bad"), &bytes);
                (Self::default(), BTreeMap::new())
            }
        }
    }

    /// The file's text: every profile, with `layout` and `looks` as the one in use.
    fn to_json(&self, layout: &BTreeMap<String, Group>, looks: &BTreeMap<String, Look>) -> String {
        let mut profiles = BTreeMap::new();
        let mut kept = BTreeMap::new();
        for (name, other) in &self.others {
            profiles.insert(name.clone(), other.groups.clone());
            let looks = kept_looks(&other.looks);
            if !looks.is_empty() {
                kept.insert(name.clone(), looks);
            }
        }
        profiles.insert(self.active.clone(), layout.clone());
        let own = kept_looks(looks);
        if !own.is_empty() {
            kept.insert(self.active.clone(), own);
        }
        let file = ProfilesFile {
            active: self.active.clone(),
            profiles,
            looks: LooksFile(kept),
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
            looks: BTreeMap::new(),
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
    ///
    /// A drag that goes along both axes is made one axis at a time, the one it may make with the
    /// layer still in its group first: a layer that is taken out of its group on one axis (it
    /// stands still there, in a group whose offset others use) still takes the layers that go its
    /// way on the other along, as [`Config::moves_with`] says, and not only when the finger went
    /// straight along that axis.
    pub fn placed(&self, id: &str, delta: [i32; 2]) -> Config {
        if delta[0] == 0 || delta[1] == 0 {
            return self.placed_along(id, delta);
        }
        let order = if self.shared_offset(id, 0) && !self.shared_offset(id, 1) {
            [1usize, 0]
        } else {
            [0, 1]
        };
        let mut config = self.clone();
        for axis in order {
            let mut part = [0, 0];
            part[axis] = delta[axis];
            config = config.placed_along(id, part);
        }
        config
    }

    /// [`Config::placed`] for a drag along one axis, or along both of them in one go.
    fn placed_along(&self, id: &str, delta: [i32; 2]) -> Config {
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

    /// `Config.load`, and the profiles beside it, with the looks of the one in use.
    pub fn load(path: &Path) -> Self {
        let mut config = Self::load_layout(path);
        let (profiles, looks) = Profiles::load(&path.with_file_name(PROFILES_FILE));
        config.profiles = profiles;
        config.looks = looks;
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
    /// of the player's to keep. The looks are in the profiles' file, never the mod's.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let plain = self.groups == default_groups() && self.settings == Settings::default();
        if !plain || path.exists() {
            write_whole(path, &self.to_json())?;
        }
        let profiles = path.with_file_name(PROFILES_FILE);
        if self.profiles != Profiles::default() || !self.looks.is_empty() || profiles.exists() {
            let text = self.profiles.to_json(&self.groups, &self.looks);
            write_whole(&profiles, &text)?;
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
    /// the HUD is as `name` left it, its overlays' looks too. False, and nothing changes, for the
    /// one in use or one there is not.
    pub fn use_profile(&mut self, name: &str) -> bool {
        let Some(next) = self.profiles.others.remove(name) else {
            return false;
        };
        let left = Layout {
            groups: std::mem::replace(&mut self.groups, next.groups),
            looks: std::mem::replace(&mut self.looks, next.looks),
        };
        let was = std::mem::replace(&mut self.profiles.active, name.to_owned());
        self.profiles.others.insert(was, left);
        true
    }

    /// Starts a new profile `name` with the mod's default layout and every overlay as it is, and
    /// the HUD goes on in it. The one that was in use is kept as it is now, its overlays' looks
    /// too. False, and nothing changes, for a blank name or one a profile has.
    pub fn new_profile(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.profile_named(name) {
            return false;
        }
        let fresh = Layout::first();
        let left = Layout {
            groups: std::mem::replace(&mut self.groups, fresh.groups),
            looks: std::mem::replace(&mut self.looks, fresh.looks),
        };
        let was = std::mem::replace(&mut self.profiles.active, name.to_owned());
        self.profiles.others.insert(was, left);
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

    /// Deletes the profile in use, its overlays' looks with it; the one listed after it (before
    /// it, for the last) is taken up. False, and nothing changes, when it is the only one.
    pub fn delete_profile(&mut self) -> bool {
        let names = self.profile_names();
        let Some(at) = names.iter().position(|name| *name == self.profiles.active) else {
            return false;
        };
        let next = names
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|before| names.get(before)));
        let Some(layout) = next.and_then(|next| self.profiles.others.remove(next)) else {
            return false;
        };
        self.profiles.active = next.cloned().unwrap_or_default();
        self.groups = layout.groups;
        self.looks = layout.looks;
        true
    }

    /// How overlay `id` of the profile in use looks: as it does unless the player changed it. A
    /// layer that is not [`sizeable`] always looks as it does.
    pub fn look(&self, id: &str) -> Look {
        if !sizeable(id) {
            return Look::default();
        }
        self.looks.get(id).copied().unwrap_or_default()
    }

    /// Keeps overlay `id`'s look as `look`, and nothing at all for the look every layer has.
    fn keep_look(&mut self, id: &str, look: Look) {
        if look.is_default() {
            self.looks.remove(id);
        } else {
            self.looks.insert(id.to_owned(), look);
        }
    }

    /// Makes overlay `id` `percent` of its size, to the nearest whole step within
    /// [`SCALE_MIN`] and [`SCALE_MAX`]. False, and nothing changes, for a layer that is not
    /// [`sizeable`].
    pub fn set_scale(&mut self, id: &str, percent: i32) -> bool {
        if !sizeable(id) {
            return false;
        }
        let look = Look {
            scale: snap_scale(i64::from(percent)),
            ..self.look(id)
        };
        self.keep_look(id, look);
        true
    }

    /// Makes overlay `id` one step bigger (smaller, for `up` false) than it is, no further than
    /// the ends of the scale. False, and nothing changes, for a layer that is not [`sizeable`].
    pub fn step_scale(&mut self, id: &str, up: bool) -> bool {
        let step = i32::from(SCALE_STEP);
        let now = i32::from(self.look(id).scale);
        self.set_scale(id, if up { now + step } else { now - step })
    }

    /// Shows overlay `id`, or hides it. False, and nothing changes, for a layer that is not
    /// [`sizeable`].
    pub fn set_hidden(&mut self, id: &str, hidden: bool) -> bool {
        if !sizeable(id) {
            return false;
        }
        let look = Look {
            hidden,
            ..self.look(id)
        };
        self.keep_look(id, look);
        true
    }

    /// Puts overlay `id` back as it is unless the player changes it: its full size, showing.
    pub fn reset_look(&mut self, id: &str) {
        self.looks.remove(id);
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

/// Where layer `id` is anchored in the registry: the edge or corner its box stays at when it is
/// made bigger or smaller.
pub fn anchor(id: &str) -> Position {
    layer_info(id).map_or(Position::None, |layer| layer.position)
}

/// The point of `rect` a layer anchored at `position` is drawn bigger or smaller about: a corner
/// for a corner, the middle of an edge for an edge, the middle for none. What stands at an edge of
/// the screen stays there.
pub fn pivot(position: Position, [x, y, w, h]: Rect) -> [f32; 2] {
    let (left, top, right, bottom) = (x, y, x + w, y + h);
    let (middle_x, middle_y) = (x + w / 2.0, y + h / 2.0);
    match position {
        Position::None => [middle_x, middle_y],
        Position::Left => [left, middle_y],
        Position::Right => [right, middle_y],
        Position::Top => [middle_x, top],
        Position::Bottom => [middle_x, bottom],
        Position::TopLeft => [left, top],
        Position::TopRight => [right, top],
        Position::BottomLeft => [left, bottom],
        Position::BottomRight => [right, bottom],
    }
}

/// `point` after everything is drawn `factor` times its size about `pivot`.
pub fn scale_point(point: [f32; 2], pivot: [f32; 2], factor: f32) -> [f32; 2] {
    [
        pivot[0] + (point[0] - pivot[0]) * factor,
        pivot[1] + (point[1] - pivot[1]) * factor,
    ]
}

/// `rect` after everything is drawn `factor` times its size about `pivot`.
pub fn scale_rect([x, y, w, h]: Rect, pivot: [f32; 2], factor: f32) -> Rect {
    let [x, y] = scale_point([x, y], pivot, factor);
    [x, y, w * factor, h * factor]
}

/// Where the box `rect` of overlay `id` stands once it has `look`: drawn bigger or smaller about the
/// point of it that the layer is anchored to (before the groups move it). The box as it is for a
/// layer that is not [`sizeable`] or one at its full size.
pub fn looked_rect(id: &str, look: Look, rect: Rect) -> Rect {
    if !sizeable(id) || look.scale == SCALE_FULL {
        return rect;
    }
    scale_rect(rect, pivot(anchor(id), rect), look.factor())
}

/// An item's scissor (x, y, width, height in device pixels) after everything is drawn `factor`
/// times its size about `pivot`, a point in device pixels. Its edges go outwards to whole pixels,
/// so no row of the item is cut, and none is left of the screen's corner.
pub fn scale_scissor(rect: [u32; 4], pivot: [f32; 2], factor: f32) -> [u32; 4] {
    let edges = |at: u32, len: u32, about: f32| {
        let (from, to) = (at as f32, at as f32 + len as f32);
        let from = (about + (from - about) * factor).floor().max(0.0);
        let to = (about + (to - about) * factor).ceil().max(0.0);
        // A scissor with no width or no height shows nothing, and keeps showing nothing.
        let len = if len == 0 {
            0
        } else {
            (to - from).max(0.0) as u32
        };
        (from as u32, len)
    };
    let (x, w) = edges(rect[0], rect[2], pivot[0]);
    let (y, h) = edges(rect[1], rect[3], pivot[1]);
    [x, y, w, h]
}

/// What is drawn bigger or smaller about `pivot` (GUI pixels): the vertices' places, and the
/// scissors of the items among them (`blends`, those of the same run), which are in pixels of
/// `gui_scale` to a GUI pixel. A `factor` of one changes nothing, and costs nothing.
pub fn resize_run(
    vertices: &mut [HudVertex],
    blends: &mut [(std::ops::Range<u32>, DrawBlend)],
    gui_scale: f32,
    pivot: [f32; 2],
    factor: f32,
) {
    if factor == 1.0 {
        return;
    }
    for vertex in vertices {
        vertex.pos = scale_point(vertex.pos, pivot, factor);
    }
    let pixels = pivot.map(|v| v * gui_scale);
    for (_, blend) in blends {
        if let DrawBlend::Depth(rect) | DrawBlend::DepthGlint(rect) = blend {
            *rect = scale_scissor(*rect, pixels, factor);
        }
    }
}

/// Takes away what was drawn since the vertex `first_vertex` and the run `first_blend`: the
/// vertices, and the runs of them, one that began before cut where the vertices now end.
pub fn discard_run(
    vertices: &mut Vec<HudVertex>,
    blends: &mut Vec<(std::ops::Range<u32>, DrawBlend)>,
    first_vertex: usize,
    first_blend: usize,
) {
    vertices.truncate(first_vertex);
    blends.truncate(first_blend);
    let end = vertices.len() as u32;
    // A run that goes on from before the layer into it was joined to the run before it.
    while let Some((range, _)) = blends.last_mut() {
        if range.start >= end {
            blends.pop();
        } else {
            range.end = range.end.min(end);
            break;
        }
    }
}

/// How much of its colour a hidden overlay keeps in Raised's editor, in percent: it shows there so
/// it can be picked and shown again, but is plainly not drawn for the game.
pub const HIDDEN_ALPHA: u32 = 35;

/// `color` (as `hud::rgba` packs it) with `percent` of its opacity.
pub fn dimmed(color: u32, percent: u32) -> u32 {
    let alpha = color >> 24;
    let alpha = (alpha * percent.min(100) + 50) / 100;
    (color & 0x00FF_FFFF) | (alpha << 24)
}

/// Every vertex of `vertices` with `percent` of its opacity.
pub fn dim_run(vertices: &mut [HudVertex], percent: u32) {
    for vertex in vertices {
        vertex.color = dimmed(vertex.color, percent);
    }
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

    /// A profile is a layout kept by name: taking one up changes the HUD at once, and what the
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
        // A new profile starts with the default layout; the HUD goes on in it.
        assert!(config.new_profile("  Wide  "));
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
            assert!(!config.new_profile(name), "{name:?}");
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
            assert!(config.new_profile(name));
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
        config.new_profile("Other");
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
        assert!(config.new_profile("Compact"));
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
        // The default layout with a profile made is still kept, with no layout file to write.
        let _ = std::fs::remove_file(&path);
        let mut spare = Config::default();
        assert!(spare.new_profile("Spare"));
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
            looks: BTreeMap::new(),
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
            looks: BTreeMap::new(),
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

    fn vertex(x: f32, y: f32, color: u32) -> HudVertex {
        HudVertex {
            pos: [x, y],
            uv: [0.0, 0.0],
            color,
            depth: 0.0,
            glint_uv: [0.0, 0.0],
            text: 0,
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn near_rect(a: Rect, b: Rect) -> bool {
        a.iter().zip(b).all(|(a, b)| near(*a, b))
    }

    /// A new profile starts with the default layout, and the one it leaves is kept as it was, the
    /// looks of its overlays with its groups.
    #[test]
    fn a_new_profile_starts_with_the_default_layout_and_the_one_it_leaves_is_kept() {
        let mut config = Config::default().placed(HOTBAR, [0, -30]);
        assert!(config.set_scale(SCOREBOARD, 80));
        assert!(config.set_hidden(TOASTS, true));
        let left = config.clone();
        assert!(config.new_profile("  Fresh "));
        assert_eq!(config.profile_active(), "Fresh");
        assert_eq!(config.groups, default_groups());
        assert!(config.looks.is_empty());
        assert_eq!(config.look(SCOREBOARD), Look::default());
        assert_eq!(
            config.shift(HOTBAR),
            [0, -2],
            "the HUD is the default at once"
        );
        // The one it left is as it was.
        assert!(config.use_profile("Default"));
        assert_eq!(config.groups, left.groups);
        assert_eq!(config.looks, left.looks);
        assert_eq!(config.shift(HOTBAR), [0, -32]);
        assert_eq!(config.look(SCOREBOARD).scale, 80);
        assert!(config.look(TOASTS).hidden);
        // Another starts from the default too, not from where this one is.
        assert!(config.new_profile("Second"));
        assert_eq!(config.groups, default_groups());
        assert!(config.looks.is_empty());
        assert_eq!(config.profile_names(), ["Default", "Fresh", "Second"]);
        // The first one made is still the default it started as.
        assert!(config.use_profile("Fresh"));
        assert_eq!(config.groups, default_groups());
        assert!(config.looks.is_empty());
        // A blank name, or one a profile has (its own too), makes nothing.
        let before = config.clone();
        for name in ["", "  ", "Default", "Fresh", "Second", " Second "] {
            assert!(!config.new_profile(name), "{name:?}");
        }
        assert_eq!(config, before);
        // The settings are the player's whole.
        config.settings.selection_indicator = SelectionIndicator::Patch;
        assert!(config.new_profile("Third"));
        assert_eq!(
            config.settings.selection_indicator,
            SelectionIndicator::Patch
        );
    }

    #[test]
    fn a_size_is_snapped_to_whole_steps_within_the_ends() {
        for (percent, snapped) in [
            (0, 30),
            (29, 30),
            (30, 30),
            (34, 30),
            (35, 40),
            (84, 80),
            (85, 90),
            (100, 100),
            (149, 150),
            (150, 150),
            (151, 150),
            (-5, 30),
            (i64::MAX, 150),
            (i64::MIN, 30),
        ] {
            assert_eq!(snap_scale(percent), snapped, "{percent}");
        }
        assert_eq!(
            (SCALE_MIN, SCALE_MAX, SCALE_STEP, SCALE_FULL),
            (30, 150, 10, 100)
        );
        assert_eq!(Look::default().factor(), 1.0);
        assert_eq!(
            Look {
                scale: 50,
                hidden: true
            }
            .factor(),
            0.5
        );
        assert!(Look::default().is_default());
        assert!(
            !Look {
                scale: 100,
                hidden: true
            }
            .is_default()
        );
        assert!(
            !Look {
                scale: 90,
                hidden: false
            }
            .is_default()
        );
    }

    /// Only the overlays that stand alone have a look; setting one for any other layer is refused.
    #[test]
    fn only_the_overlays_that_stand_alone_have_a_look_and_a_default_one_is_not_kept() {
        let mut config = Config::default();
        for id in SIZEABLE {
            assert!(sizeable(id), "{id}");
            assert!(PLACEABLE.contains(&id), "{id} can be dragged");
            assert!(layer_info(id).is_some(), "{id}");
        }
        assert_eq!(SIZEABLE.len(), 8);
        for id in [
            HOTBAR,
            CHAT,
            CHAT_INPUT,
            UNKNOWN,
            "compass:bar",
            "minecraft:made_up",
            "",
        ] {
            assert!(!sizeable(id), "{id}");
            assert!(!config.set_scale(id, 50), "{id}");
            assert!(!config.set_hidden(id, true), "{id}");
            assert!(!config.step_scale(id, true), "{id}");
            assert!(!config.step_scale(id, false), "{id}");
            assert_eq!(config.look(id), Look::default(), "{id}");
        }
        assert!(config.looks.is_empty(), "nothing was kept");
        // A look put there by hand is not read.
        let slipped = Look {
            scale: 50,
            hidden: true,
        };
        config.looks.insert(HOTBAR.to_owned(), slipped);
        assert_eq!(config.look(HOTBAR), Look::default());
        config.looks.clear();
        // A size, a step at a time, and a showing of its own.
        assert!(config.set_scale(SCOREBOARD, 80));
        assert_eq!(config.look(SCOREBOARD).scale, 80);
        assert!(config.step_scale(SCOREBOARD, false));
        assert_eq!(config.look(SCOREBOARD).scale, 70);
        assert!(config.step_scale(SCOREBOARD, true));
        assert!(config.step_scale(SCOREBOARD, true));
        assert_eq!(config.look(SCOREBOARD).scale, 90);
        assert!(config.set_hidden(SCOREBOARD, true));
        assert_eq!(
            config.look(SCOREBOARD),
            Look {
                scale: 90,
                hidden: true
            }
        );
        assert_eq!(config.look(TOASTS), Look::default(), "the others stand");
        // The ends.
        for (asked, kept) in [
            (5, 30),
            (-40, 30),
            (1000, 150),
            (i32::MAX, 150),
            (i32::MIN, 30),
        ] {
            assert!(config.set_scale(SCOREBOARD, asked));
            assert_eq!(config.look(SCOREBOARD).scale, kept, "{asked}");
        }
        assert!(config.set_scale(SCOREBOARD, 30));
        assert!(config.step_scale(SCOREBOARD, false));
        assert_eq!(
            config.look(SCOREBOARD).scale,
            SCALE_MIN,
            "no less than the least"
        );
        assert!(config.set_scale(SCOREBOARD, 150));
        assert!(config.step_scale(SCOREBOARD, true));
        assert_eq!(
            config.look(SCOREBOARD).scale,
            SCALE_MAX,
            "no more than the most"
        );
        // The look every overlay has keeps no entry.
        assert!(config.set_scale(SCOREBOARD, 100));
        assert_eq!(config.looks.len(), 1, "still hidden");
        assert!(config.set_hidden(SCOREBOARD, false));
        assert!(config.looks.is_empty());
        // Reset puts one back, size and showing both.
        assert!(config.set_scale(EFFECTS, 50));
        assert!(config.set_hidden(EFFECTS, true));
        assert!(config.set_hidden(TITLES, true));
        config.reset_look(EFFECTS);
        assert_eq!(config.look(EFFECTS), Look::default());
        assert!(config.look(TITLES).hidden, "only that overlay");
        assert_eq!(config.looks.len(), 1);
        config.reset_look(HOTBAR);
        config.reset_look("nowhere");
        assert_eq!(config.looks.len(), 1);
        // Reset Raised: the defaults have none.
        assert!(Config::default().looks.is_empty());
    }

    /// Each profile has the looks it was left with: taking up, making, renaming and deleting
    /// carry them along with the groups.
    #[test]
    fn looks_go_with_their_profile() {
        let look = |scale, hidden| Look { scale, hidden };
        let mut config = Config::default();
        assert!(config.set_scale(SCOREBOARD, 70));
        assert!(config.new_profile("B"));
        assert!(config.set_hidden(TOASTS, true));
        assert!(config.new_profile("C"));
        assert!(config.set_scale(EFFECTS, 120));
        assert_eq!(
            config.looks,
            BTreeMap::from([(EFFECTS.to_owned(), look(120, false))])
        );
        assert!(config.use_profile("Default"));
        assert_eq!(
            config.looks,
            BTreeMap::from([(SCOREBOARD.to_owned(), look(70, false))])
        );
        assert!(config.use_profile("B"));
        assert_eq!(
            config.looks,
            BTreeMap::from([(TOASTS.to_owned(), look(100, true))])
        );
        // A rename is only a name: the looks stay with it.
        assert!(config.rename_profile("Bee"));
        assert_eq!(config.look(TOASTS), look(100, true));
        assert!(config.use_profile("C"));
        assert_eq!(config.look(EFFECTS), look(120, false));
        assert_eq!(config.look(TOASTS), Look::default());
        // Deleting a profile takes its looks with it, and takes up the next one's.
        assert_eq!(config.profile_names(), ["Bee", "C", "Default"]);
        assert!(config.delete_profile());
        assert_eq!(config.profile_active(), "Default");
        assert_eq!(config.look(SCOREBOARD), look(70, false));
        assert_eq!(config.look(EFFECTS), Look::default());
        assert_eq!(config.profile_names(), ["Bee", "Default"]);
        assert!(
            config
                .profiles
                .others
                .values()
                .all(|other| { !other.looks.contains_key(EFFECTS) })
        );
        // Dragging keeps what the layer looks like.
        let moved = config.placed(SCOREBOARD, [-4, 6]);
        assert_eq!(moved.looks, config.looks);
        assert_eq!(moved.shift(SCOREBOARD), [-4, 6]);
    }

    /// The looks are in the profiles' file; the mod's file is the mod's, as it is, and a player with
    /// no looks has the files they had.
    #[test]
    fn looks_are_kept_in_the_profiles_file_and_the_mods_file_stays_the_mods() {
        let dir = std::env::temp_dir().join(format!("horizon-raised-looks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let profiles = dir.join(PROFILES_FILE);
        // Nothing the player made: no file, and no new one for the looks.
        let plain = Config::default();
        plain.save(&path).unwrap();
        assert!(!path.exists());
        assert!(!profiles.exists());
        // The mod's file is the same text with or without looks.
        let mut looked = plain.clone();
        assert!(looked.set_scale(SCOREBOARD, 80));
        assert!(looked.set_hidden(TOASTS, true));
        assert_eq!(looked.to_json(), plain.to_json());
        assert!(!looked.to_json().contains("looks"));
        assert!(!looked.to_json().contains("scale"));
        let mut altered = Config::default();
        altered.set_offset("Default", None, Some(9));
        let mut altered_looked = altered.clone();
        assert!(altered_looked.set_scale(BOSSBAR, 60));
        assert_eq!(altered_looked.to_json(), altered.to_json());
        // Looks alone are enough for the profiles' file, and not for the mod's.
        looked.save(&path).unwrap();
        assert!(!path.exists(), "the groups are the mod's own");
        assert!(profiles.exists());
        let text = std::fs::read_to_string(&profiles).unwrap();
        assert!(text.contains("\"looks\""), "{text}");
        assert!(text.contains("\"minecraft:scoreboard\""), "{text}");
        assert!(text.contains("\"scale\": 80"), "{text}");
        assert!(text.contains("\"hidden\": true"), "{text}");
        assert_eq!(Config::load(&path), looked);
        // The looks of every profile come back, the one in use and the others.
        let mut many = Config::default();
        assert!(many.set_scale(BOSSBAR, 60));
        assert!(many.new_profile("Two"));
        assert!(many.set_hidden(PLAYER_LIST, true));
        many.save(&path).unwrap();
        let back = Config::load(&path);
        assert_eq!(back, many);
        assert_eq!(back.profile_active(), "Two");
        assert!(back.look(PLAYER_LIST).hidden);
        assert_eq!(back.profiles.others["Default"].looks[BOSSBAR].scale, 60);
        // Put back as the player had none: the file is written without them.
        let mut bare = back.clone();
        bare.reset_look(PLAYER_LIST);
        assert!(bare.use_profile("Default"));
        bare.reset_look(BOSSBAR);
        bare.save(&path).unwrap();
        assert!(
            !std::fs::read_to_string(&profiles)
                .unwrap()
                .contains("looks")
        );
        assert_eq!(Config::load(&path), bare);
        // A file from before the looks reads, with none.
        std::fs::write(
            &profiles,
            r#"{ "active": "A", "profiles": { "A": {}, "B": {} } }"#,
        )
        .unwrap();
        let old = Config::load(&path);
        assert_eq!(old.profile_names(), ["A", "B"]);
        assert!(old.looks.is_empty());
        assert!(old.profiles.others["B"].looks.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// With no looks, the profiles' file is written as it always was.
    #[test]
    fn the_profiles_file_of_a_player_with_no_looks_is_as_it_was() {
        /// What the file was before it held the looks.
        #[derive(Serialize)]
        struct Before {
            active: String,
            profiles: BTreeMap<String, BTreeMap<String, Group>>,
        }
        let mut config = Config::default();
        config.set_offset("Default", None, Some(9));
        assert!(config.new_profile("Wide"));
        config = config.placed(HOTBAR, [0, -12]);
        assert!(config.new_profile("Tall"));
        let mut profiles = BTreeMap::new();
        for (name, other) in &config.profiles.others {
            profiles.insert(name.clone(), other.groups.clone());
        }
        profiles.insert(config.profiles.active.clone(), config.groups.clone());
        let before = Before {
            active: config.profiles.active.clone(),
            profiles,
        };
        let now = config.profiles.to_json(&config.groups, &config.looks);
        assert_eq!(now, serde_json::to_string_pretty(&before).unwrap());
        assert!(!now.contains("looks"));
    }

    /// What is wrong in the looks of the file never costs the profiles: an entry is made the best
    /// of, or left out.
    #[test]
    fn a_bad_looks_section_costs_no_profile() {
        let dir = std::env::temp_dir().join(format!("horizon-raised-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let profiles = dir.join(PROFILES_FILE);
        let look = |scale, hidden| Look { scale, hidden };
        std::fs::write(
            &profiles,
            r#"{
              "active": "A",
              "profiles": { "A": {}, "B": {}, "C": {} },
              "looks": {
                "A": {
                  "minecraft:scoreboard": { "scale": 85, "hidden": true },
                  "minecraft:toasts": { "scale": 900 },
                  "minecraft:effects": { "scale": -3, "hidden": "yes" },
                  "minecraft:hotbar": { "scale": 50 },
                  "mymod:bar": { "scale": 50, "hidden": true },
                  "minecraft:titles": { "scale": 100, "hidden": false },
                  "minecraft:bossbar": 7,
                  "minecraft:action_bar": { "scale": "big" },
                  "minecraft:player_list": {}
                },
                "B": [1, 2],
                "C": { "minecraft:scoreboard": { "scale": 60.4 } },
                "Nobody": { "minecraft:scoreboard": { "scale": 50 } }
              }
            }"#,
        )
        .unwrap();
        let read = Config::load(&path);
        assert_eq!(read.profile_names(), ["A", "B", "C"]);
        assert_eq!(
            read.looks,
            BTreeMap::from([
                (SCOREBOARD.to_owned(), look(90, true)),
                (TOASTS.to_owned(), look(150, false)),
                (EFFECTS.to_owned(), look(30, false)),
            ]),
            "brought onto the scale, and what is not an overlay's is left out"
        );
        assert!(read.profiles.others["B"].looks.is_empty());
        assert_eq!(
            read.profiles.others["C"].looks,
            BTreeMap::from([(SCOREBOARD.to_owned(), look(60, false))])
        );
        assert!(!profiles.with_extension("json.bad").exists());
        // Whatever shape the section has, the profiles are read, and no file is kept as bad.
        for section in [
            "null",
            "5",
            "\"looks\"",
            "[]",
            "[{}]",
            "true",
            "{}",
            "{ \"A\": 1 }",
        ] {
            std::fs::write(
                &profiles,
                format!(r#"{{ "active": "A", "profiles": {{ "A": {{}}, "B": {{}} }}, "looks": {section} }}"#),
            )
            .unwrap();
            let read = Config::load(&path);
            assert_eq!(read.profile_names(), ["A", "B"], "{section}");
            assert!(read.looks.is_empty(), "{section}");
            assert!(!profiles.with_extension("json.bad").exists(), "{section}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_layer_is_made_bigger_or_smaller_about_the_point_of_its_box_it_is_anchored_to() {
        let rect = [100.0, 40.0, 60.0, 20.0];
        // Left, top, right, bottom, and the middles: 100, 40, 160, 60 and 130, 50.
        let expect = [
            (Position::None, [130.0, 50.0]),
            (Position::Left, [100.0, 50.0]),
            (Position::Right, [160.0, 50.0]),
            (Position::Top, [130.0, 40.0]),
            (Position::Bottom, [130.0, 60.0]),
            (Position::TopLeft, [100.0, 40.0]),
            (Position::TopRight, [160.0, 40.0]),
            (Position::BottomLeft, [100.0, 60.0]),
            (Position::BottomRight, [160.0, 60.0]),
        ];
        assert_eq!(expect.len(), Position::ALL.len());
        for (position, point) in expect {
            assert_eq!(pivot(position, rect), point, "{position:?}");
            // That point stays where it is, however big the box is made.
            for factor in [0.3, 0.5, 1.0, 1.5] {
                let moved = scale_rect(rect, point, factor);
                assert!(near_rect(
                    moved,
                    [
                        point[0] + (100.0 - point[0]) * factor,
                        point[1] + (40.0 - point[1]) * factor,
                        60.0 * factor,
                        20.0 * factor
                    ]
                ));
                let again = pivot(position, moved);
                assert!(
                    near(again[0], point[0]) && near(again[1], point[1]),
                    "{position:?} {factor}"
                );
            }
        }
        // A point goes the way the factor says, from the pivot.
        assert_eq!(scale_point([10.0, 20.0], [0.0, 0.0], 2.0), [20.0, 40.0]);
        assert_eq!(scale_point([10.0, 20.0], [10.0, 20.0], 0.5), [10.0, 20.0]);
        assert_eq!(scale_point([10.0, 20.0], [20.0, 20.0], 0.5), [15.0, 20.0]);
        // The scoreboard, anchored to the right: half its size, it stays on the right edge, and
        // in the middle of its height.
        let board = [330.0, 80.0, 96.0, 60.0];
        let half = Look {
            scale: 50,
            hidden: false,
        };
        assert_eq!(
            looked_rect(SCOREBOARD, half, board),
            [378.0, 95.0, 48.0, 30.0]
        );
        // Every overlay keeps the point it is anchored by, at any size.
        for id in SIZEABLE {
            let rect = [200.0, 100.0, 80.0, 40.0];
            let was = pivot(anchor(id), rect);
            for scale in (SCALE_MIN..=SCALE_MAX).step_by(SCALE_STEP as usize) {
                let look = Look {
                    scale,
                    hidden: false,
                };
                let now = pivot(anchor(id), looked_rect(id, look, rect));
                assert!(near(now[0], was[0]) && near(now[1], was[1]), "{id} {scale}");
            }
        }
        // At full size, and for a layer that is not an overlay, the box is as it is.
        let full = Look::default();
        let big = Look {
            scale: 150,
            hidden: true,
        };
        assert_eq!(looked_rect(SCOREBOARD, full, board), board);
        assert_eq!(looked_rect(HOTBAR, big, board), board);
        assert_eq!(looked_rect(UNKNOWN, big, board), board);
        // Hiding does not change a box, only its size does.
        let hidden = Look {
            scale: 100,
            hidden: true,
        };
        assert_eq!(looked_rect(SCOREBOARD, hidden, board), board);
    }

    /// Where an overlay that is not there stands in the editor is its stand-in, sized as it would be.
    #[test]
    fn a_stand_in_is_sized_about_the_same_point_and_stays_on_the_screen() {
        for (w, h) in [
            (320.0, 240.0),
            (427.0, 240.0),
            (393.0, 852.0),
            (639.0, 294.0),
        ] {
            for id in SIZEABLE {
                let stand = stand_in(id, w, h).expect(id);
                for scale in [30, 50, 80, 100] {
                    let look = Look {
                        scale,
                        hidden: false,
                    };
                    let [x, y, bw, bh] = looked_rect(id, look, stand);
                    assert!(
                        x >= -0.5 && y >= -0.5 && x + bw <= w + 0.5 && y + bh <= h + 0.5,
                        "{id} {scale}% on {w}x{h}"
                    );
                    assert!(
                        near(bw, stand[2] * look.factor()) && near(bh, stand[3] * look.factor())
                    );
                }
            }
        }
        // The scoreboard is anchored to the right: its stand-in keeps its right edge.
        let [x, _, w, _] = stand_in(SCOREBOARD, 427.0, 240.0).unwrap();
        let [sx, _, sw, _] = looked_rect(
            SCOREBOARD,
            Look {
                scale: 50,
                hidden: false,
            },
            stand_in(SCOREBOARD, 427.0, 240.0).unwrap(),
        );
        assert!(near(sx + sw, x + w));
    }

    #[test]
    fn an_items_scissor_is_sized_about_the_pivot_in_pixels_and_cuts_no_pixel_of_it() {
        // About its own corner: the corner stays.
        assert_eq!(
            scale_scissor([100, 200, 30, 40], [100.0, 200.0], 0.5),
            [100, 200, 15, 20]
        );
        // About a point beside it.
        assert_eq!(
            scale_scissor([100, 60, 40, 20], [160.0, 100.0], 0.5),
            [130, 80, 20, 10]
        );
        assert_eq!(
            scale_scissor([40, 40, 20, 20], [50.0, 50.0], 2.0),
            [30, 30, 40, 40]
        );
        // The edges go outwards: 3 to 8 is 4.5 to 12 at one and a half times.
        assert_eq!(scale_scissor([3, 3, 5, 5], [0.0, 0.0], 1.5), [4, 4, 8, 8]);
        // Nothing is left of the screen's corner, and what is left of it is cut off, not wrapped.
        assert_eq!(
            scale_scissor([10, 10, 20, 20], [50.0, 50.0], 2.0),
            [0, 0, 10, 10]
        );
        assert_eq!(
            scale_scissor([0, 0, 10, 10], [50.0, 50.0], 2.0),
            [0, 0, 0, 0]
        );
        // A scissor that shows nothing goes on showing nothing, however it is sized.
        assert_eq!(
            scale_scissor([5, 5, 0, 0], [0.0, 0.0], 1.5)[2..],
            [0, 0][..]
        );
    }

    /// A run drawn at another size: every vertex and every item's scissor, about the pivot, and
    /// nothing else.
    #[test]
    fn drawing_a_run_at_another_size_moves_its_vertices_and_the_items_scissors_and_nothing_else() {
        let white = 0xFFFF_FFFF;
        let mut vertices = vec![
            vertex(10.0, 10.0, white),
            vertex(20.0, 20.0, white),
            vertex(100.0, 40.0, white),
            vertex(120.0, 60.0, white),
            vertex(140.0, 80.0, 0x80FF_0000),
        ];
        let mut blends = vec![
            (0..2, DrawBlend::Depth([40, 40, 8, 8])),
            (2..3, DrawBlend::Depth([400, 160, 40, 40])),
            (3..4, DrawBlend::DepthGlint([400, 160, 40, 40])),
            (4..5, DrawBlend::Additive),
        ];
        // The layer's own run starts at the third vertex and the second blend.
        resize_run(
            &mut vertices[2..],
            &mut blends[1..],
            4.0,
            [100.0, 40.0],
            0.5,
        );
        let pos = |vertices: &[HudVertex], i: usize| vertices[i].pos;
        assert_eq!(pos(&vertices, 0), [10.0, 10.0], "before the layer");
        assert_eq!(pos(&vertices, 1), [20.0, 20.0]);
        assert_eq!(pos(&vertices, 2), [100.0, 40.0], "the pivot stays");
        assert_eq!(pos(&vertices, 3), [110.0, 50.0]);
        assert_eq!(pos(&vertices, 4), [120.0, 60.0]);
        assert_eq!(
            vertices[4].color, 0x80FF_0000,
            "nothing but the place changes"
        );
        assert_eq!(blends[0].1, DrawBlend::Depth([40, 40, 8, 8]));
        // The pivot is at 400, 160 in pixels, at four to a GUI pixel.
        assert_eq!(blends[1].1, DrawBlend::Depth([400, 160, 20, 20]));
        assert_eq!(blends[2].1, DrawBlend::DepthGlint([400, 160, 20, 20]));
        assert_eq!(blends[3].1, DrawBlend::Additive);
        assert_eq!(blends[1].0, 2..3, "the runs are where they were");
        // Bigger, about the same point.
        resize_run(
            &mut vertices[2..],
            &mut blends[1..],
            4.0,
            [100.0, 40.0],
            3.0,
        );
        assert_eq!(pos(&vertices, 3), [130.0, 70.0]);
        assert_eq!(blends[1].1, DrawBlend::Depth([400, 160, 60, 60]));
        // Full size: nothing is touched.
        let before: Vec<[f32; 2]> = vertices.iter().map(|v| v.pos).collect();
        resize_run(&mut vertices, &mut blends, 4.0, [3.3, 4.4], 1.0);
        assert_eq!(before, vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
        assert_eq!(blends[1].1, DrawBlend::Depth([400, 160, 60, 60]));
        // Nothing to resize.
        resize_run(&mut [], &mut [], 4.0, [0.0, 0.0], 0.5);
    }

    /// Taking a layer's draw away leaves the vertices and the runs of them in step.
    #[test]
    fn taking_what_a_layer_drew_away_keeps_the_vertices_and_their_runs_in_step() {
        let white = 0xFFFF_FFFF;
        let make = |n: usize| {
            (0..n)
                .map(|i| vertex(i as f32, 0.0, white))
                .collect::<Vec<_>>()
        };
        let in_step = |vertices: &[HudVertex], blends: &[(std::ops::Range<u32>, DrawBlend)]| {
            let end = vertices.len() as u32;
            blends
                .iter()
                .all(|(range, _)| range.start < range.end && range.end <= end)
                && blends.windows(2).all(|w| w[0].0.end <= w[1].0.start)
        };
        // A layer with runs of its own: they go, and the ones before stay.
        let mut vertices = make(6);
        let mut blends = vec![
            (0..2, DrawBlend::Additive),
            (2..4, DrawBlend::Depth([4, 4, 8, 8])),
            (4..6, DrawBlend::Additive),
        ];
        discard_run(&mut vertices, &mut blends, 2, 1);
        assert_eq!(vertices.len(), 2);
        assert_eq!(blends, [(0..2, DrawBlend::Additive)]);
        assert!(in_step(&vertices, &blends));
        // A run the layer's first vertices were joined to is cut where the layer began.
        let mut vertices = make(5);
        let mut blends = vec![(0..5, DrawBlend::Additive)];
        discard_run(&mut vertices, &mut blends, 3, 1);
        assert_eq!(vertices.len(), 3);
        assert_eq!(blends, [(0..3, DrawBlend::Additive)]);
        assert!(in_step(&vertices, &blends));
        // A layer that began a run of its own at its first vertex leaves none of it.
        let mut vertices = make(4);
        let mut blends = vec![(0..2, DrawBlend::Additive), (2..4, DrawBlend::Invert)];
        discard_run(&mut vertices, &mut blends, 2, 1);
        assert_eq!(blends, [(0..2, DrawBlend::Additive)]);
        // A layer that drew nothing leaves it all.
        let mut vertices = make(3);
        let mut blends = vec![(0..3, DrawBlend::Additive)];
        discard_run(&mut vertices, &mut blends, 3, 1);
        assert_eq!(vertices.len(), 3);
        assert_eq!(blends, [(0..3, DrawBlend::Additive)]);
        // A layer with the first vertex of the frame, and the first run.
        let mut vertices = make(3);
        let mut blends = vec![(0..3, DrawBlend::Additive)];
        discard_run(&mut vertices, &mut blends, 0, 0);
        assert!(vertices.is_empty() && blends.is_empty());
        // A mark past the end (what was drawn is already gone) changes nothing and does not panic.
        let mut vertices = make(2);
        let mut blends = vec![(0..2, DrawBlend::Additive)];
        discard_run(&mut vertices, &mut blends, 9, 9);
        assert_eq!(vertices.len(), 2);
        assert_eq!(blends, [(0..2, DrawBlend::Additive)]);
    }

    #[test]
    fn a_hidden_overlay_in_the_editor_keeps_its_colour_and_a_part_of_its_opacity() {
        // Opaque, at 35 percent: 255 * 35 / 100, rounded.
        assert_eq!(dimmed(0xFF11_2233, HIDDEN_ALPHA), 0x5911_2233);
        assert_eq!(dimmed(0xFF11_2233, 100), 0xFF11_2233);
        assert_eq!(dimmed(0xFF11_2233, 500), 0xFF11_2233);
        assert_eq!(dimmed(0xFF11_2233, 0), 0x0011_2233);
        assert_eq!(dimmed(0x0011_2233, HIDDEN_ALPHA), 0x0011_2233);
        // Half of an alpha of 128 is 64.
        assert_eq!(dimmed(0x80AA_BBCC, 50), 0x40AA_BBCC);
        let mut vertices = vec![vertex(1.0, 2.0, 0xFF00_00FF), vertex(3.0, 4.0, 0x8000_FF00)];
        dim_run(&mut vertices, 50);
        assert_eq!(vertices[0].color, 0x8000_00FF);
        assert_eq!(vertices[1].color, 0x4000_FF00);
        assert_eq!(vertices[0].pos, [1.0, 2.0], "only the colour");
        assert_eq!(vertices[1].pos, [3.0, 4.0]);
    }
}
