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
//! This is the data and its arithmetic; the game moves what each layer draws by [`Config::shift`]
//! (`game/interface/raised_hud.rs`), and the options page (`options_ui`) edits it.
use crate::hud_layout::GuiDraw;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The config file's name, in the game's settings folder, as the mod's: Gson's pretty JSON.
pub const FILE: &str = "raised.json";

/// The most an offset slider goes to, in GUI pixels. (The mod's goes to the screen's size; a
/// file may hold more, and it is used as it is.)
pub const OFFSET_MOST: i32 = 256;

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

/// The layer's entry in the registry, by its id.
pub fn layer_info(id: &str) -> Option<&'static LayerInfo> {
    LAYERS.iter().find(|layer| layer.id == id)
}

/// The name a layer is shown by: the registry's, or a layer a file names that this game has no
/// name for (a mod's).
pub fn layer_name(id: &str) -> String {
    match layer_info(id) {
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

    /// Sets the x and the y of the group listed `index`th (no less than nothing, no more than
    /// the slider's end: the files hold what they hold).
    pub fn set_offset_at(&mut self, index: usize, x: Option<i32>, y: Option<i32>) {
        if let Some(name) = self.name_at(index) {
            self.set_offset(
                &name,
                x.map(|v| v.clamp(0, OFFSET_MOST)),
                y.map(|v| v.clamp(0, OFFSET_MOST)),
            );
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

    /// The layers of the registry a group does not hold yet, in the registry's order.
    pub fn available_layers(&self, group: &str) -> Vec<&'static LayerInfo> {
        let held = self.groups.get(group);
        LAYERS
            .iter()
            .filter(|layer| held.is_none_or(|group| !group.layers.contains_key(layer.id)))
            .collect()
    }

    /// The config in the mod's file: Gson's pretty print, two spaces.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// `Config.load`: the file, or the mod's defaults for a file there is not or one that does
    /// not read (a file the player is mid-way through editing is not written over until the
    /// next change).
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Config>(&bytes).ok())
            .unwrap_or_default()
    }

    /// `Config.save`. The defaults write no file: there is nothing of the player's to keep.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if *self == Self::default() && !path.exists() {
            return Ok(());
        }
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, self.to_json())?;
        std::fs::rename(temp, path)
    }
}

/// The vanilla indicator's sprite in `hud_layout`.
const SELECTION: &str = "hud/hotbar_selection";

/// Mends the selection indicator in the hotbar's `draws` (`HudMixin.patchHotbarSelector` and
/// `replaceHotbarSelector*`): with `square` (a pack brought `raised:hud/hotbar_selection`) the
/// square sprite takes its place; otherwise the sprite's top row is drawn once more under it, which
/// is what the missing 24th row is.
pub fn mend_selection(draws: &mut Vec<GuiDraw>, how: SelectionIndicator, square: bool) {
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
    let wants_square = matches!(how, SelectionIndicator::Replace | SelectionIndicator::Auto);
    if wants_square && square {
        // The pack's sprite is a namespace's own: it is drawn from the atlas by its key.
        draws[at] = GuiDraw::Blit {
            texture: SQUARE_SPRITE_KEY.into(),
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
    // vertically mirrored (one row is the same flipped).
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
        mend_selection(&mut draws, SelectionIndicator::None, true);
        assert_eq!(draws, hotbar());
        // Patched: the top row once more, in the row below the sprite.
        for how in [SelectionIndicator::Patch, SelectionIndicator::Auto] {
            let mut draws = hotbar();
            mend_selection(&mut draws, how, false);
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
            mend_selection(&mut draws, how, true);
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
        mend_selection(&mut draws, SelectionIndicator::Patch, true);
        assert_eq!(draws.len(), 3);
        // Replace with no square one to use is the patch.
        let mut draws = hotbar();
        mend_selection(&mut draws, SelectionIndicator::Replace, false);
        assert_eq!(draws.len(), 3);
        // A hotbar without a selection (a spectator's) is left as it is.
        let mut draws = vec![sprite("hud/hotbar", 100, 218, 182, 22)];
        mend_selection(&mut draws, SelectionIndicator::Patch, false);
        assert_eq!(draws.len(), 1);
    }
}
