//! Horizon PE: what older-format mods ask of the game besides its hooks, on every edition, and
//! the keys of theirs a touch button presses.
//!
//! - Which world is open, for a mod that keeps something for each (Waymap's waypoints), and
//!   whether a text field of a mod's own screen is being typed in, so a phone's keyboard comes
//!   up for it.
//! - The touch controls' Zoom button (held) and the two waypoint buttons (taps): there while a
//!   mod they are for is in the app and turned on (`ZOOM`, `WAYPOINTS`, `ADD_WAYPOINT`). A mod
//!   reads its key through `native_mod_key` (the player's choice in Options > Mods, else its
//!   default), so what is pressed here is that same key by name, and it reaches the mods as a
//!   keyboard's does (`native_key`): the mod can't tell it from a keyboard's. The game's own
//!   bindings don't hear it: the button is the mod's, and B (Atlas's and Ayynox's waypoint key)
//!   is also the game's emote wheel.
//!
//! The Mods edition's file of this name also has its controller's binds for these.
use super::{Game, Screen};

/// A mod's key: the mod, the key's name in it, and the key pressed when the player chose none.
pub(super) struct ModKey {
    pub mod_id: &'static str,
    pub name: &'static str,
    pub default: &'static str,
}

/// A button's keys: one of each mod that does what the button is for. It presses the key of
/// every one of them that is in the app and on (a key two of them share, once).
pub(super) struct ModButton {
    pub keys: &'static [ModKey],
}

/// Zoom, held: Zoom's key (`key.zoom.zoom`, Z) and Classic Zoom's (V). (The buttons are the
/// touch controls', so a build without them has none.)
#[allow(dead_code)]
pub(super) const ZOOM: ModButton = ModButton {
    keys: &[
        ModKey {
            mod_id: "zoom",
            name: "zoom",
            default: "key.keyboard.z",
        },
        ModKey {
            mod_id: "classic_zoom",
            name: "zoom",
            default: "key.keyboard.v",
        },
    ],
};

/// The voice button, a tap: Navi's mute toggle. Voice activation is the most practical mode
/// on a phone; the player can change it in Options > Mods > Navi's Voice Chat > Config.
#[allow(dead_code)]
pub(super) const VOICE_MUTE: ModButton = ModButton {
    keys: &[ModKey {
        mod_id: "navis_voice_chat",
        name: "mute",
        default: "key.keyboard.m",
    }],
};
/// The waypoints, a tap: Waymap's list (M when none is chosen: Waymap takes M as well as its
/// own default), Waypoints' list (M), Atlas's list (U) and Ayynox's world map with its
/// waypoints (M).
#[allow(dead_code)]
pub(super) const WAYPOINTS: ModButton = ModButton {
    keys: &[
        ModKey {
            mod_id: "waymap",
            name: "panel",
            default: "key.keyboard.m",
        },
        ModKey {
            mod_id: "waypoints",
            name: "list",
            default: "key.keyboard.m",
        },
        ModKey {
            mod_id: "atlas",
            name: "list",
            default: "key.keyboard.u",
        },
        ModKey {
            mod_id: "ayynoxs_worldmap",
            name: "open",
            default: "key.keyboard.m",
        },
    ],
};
/// A waypoint here, a tap: Waymap's (N), Waypoints' (N), Atlas's (B) and Ayynox's minimap's (B).
#[allow(dead_code)]
pub(super) const ADD_WAYPOINT: ModButton = ModButton {
    keys: &[
        ModKey {
            mod_id: "waymap",
            name: "add",
            default: "key.keyboard.n",
        },
        ModKey {
            mod_id: "waypoints",
            name: "create",
            default: "key.keyboard.n",
        },
        ModKey {
            mod_id: "atlas",
            name: "create",
            default: "key.keyboard.b",
        },
        ModKey {
            mod_id: "ayynoxs_minimap",
            name: "waypoint",
            default: "key.keyboard.b",
        },
    ],
};

/// What is held, and which of the mods are in this app.
#[derive(Default)]
pub(super) struct ModKeys {
    /// Who holds which key down: the touch button or the controller, and each key as it was
    /// pressed (let go of by that name, whatever the player chooses meanwhile).
    held: Vec<(&'static str, String)>,
    /// The ids of the native mods in this app, asked once.
    built: Option<Vec<String>>,
    /// The mod whose own screen is open says one of its text fields was tapped: the phone's
    /// keyboard is up for it (`native_mod_screen_typing`).
    typing: bool,
}

impl Game<'_> {
    /// Whether native mod `id` is in this app (built in, on or off).
    fn mod_key_built(&mut self, id: &str) -> bool {
        if self.mod_keys.built.is_none() {
            let mut mods = Vec::new();
            self.native_mods(&mut mods);
            self.mod_keys.built = Some(mods.into_iter().map(|m| m.id).collect());
        }
        let built = self.mod_keys.built.as_ref();
        built.is_some_and(|ids| ids.iter().any(|m| m == id))
    }

    /// Whether a mod `button` is for is in this app: the touch controls' editor lists the
    /// button then. (Asked by the touch controls, so not by a build without them.)
    #[allow(dead_code)]
    pub(super) fn mod_button_built(&mut self, button: &ModButton) -> bool {
        button.keys.iter().any(|key| self.mod_key_built(key.mod_id))
    }

    /// Whether a mod `button` is for is in this app and left on in Options > Mods: the button
    /// shows then. (Asked by the touch controls, so not by a build without them.)
    #[allow(dead_code)]
    pub(super) fn mod_button_ready(&mut self, button: &ModButton) -> bool {
        button
            .keys
            .iter()
            .any(|key| self.mod_key_built(key.mod_id) && self.native_on(key.mod_id))
    }

    /// The keys `button` presses now: those of its mods in the app and on, by the player's
    /// choice, each once.
    fn mod_button_keys(&mut self, button: &ModButton) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for key in button.keys {
            if self.mod_key_built(key.mod_id) && self.native_on(key.mod_id) {
                let name = self.native_mod_key(key.mod_id, key.name, key.default);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// The mod whose own screen is open (`native_mod_screen_open`) says whether the player is
    /// typing in one of its text fields: a tap on one, until a tap elsewhere. A phone has no
    /// keys until its keyboard is up, and the game can't see a mod's fields: with this it
    /// brings the keyboard up and puts it away (starling/touch `text_context`). What is typed
    /// reaches the mod as on a computer (`native_screen_char_typed_pre`, the key hooks).
    /// Called by older-format mods (Waymap's waypoint editor), so not by a build without one.
    #[allow(dead_code)]
    pub(super) fn native_mod_screen_typing(&mut self, mod_id: &str, typing: bool) {
        if self.native_mod_screen().is_some_and(|id| id == mod_id) {
            self.mod_keys.typing = typing;
        }
    }

    /// Which world is open, for a mod that keeps something for each (Waymap's waypoints):
    /// the kind and a name that is its alone. A shared world is ("shared", its id), the same
    /// on every phone and whoever hosts it; a world of this device ("world", its folder in
    /// `saves/`, where two worlds with one name still differ); a server ("server", its
    /// address). None when no world is open.
    ///
    /// The game joins its own worlds over a connection too, whose address is "local" for
    /// every one of them: a mod that went by the address kept one list for all of them.
    /// Called by older-format mods, so not by a build without one.
    #[allow(dead_code)]
    pub(super) fn native_world_key(&self) -> Option<(&'static str, String)> {
        if self.integrated.is_none() && self.remote.is_none() {
            return None;
        }
        if let Some(id) = self.shared_world_id() {
            return Some(("shared", id.to_owned()));
        }
        if let Some(server) = &self.integrated {
            // A server started without a save folder of its own goes by its world's name.
            let name = if server.save_folder.is_empty() {
                &server.world_name
            } else {
                &server.save_folder
            };
            return Some(("world", name.clone()));
        }
        let address = &self.remote.as_ref()?.session.address;
        // The game's own world, on its way out: no world of its own any more.
        (address != "local").then(|| ("server", address.clone()))
    }

    /// The shared world in play: none on this edition, which has no shared worlds. (The Shared
    /// Worlds editions have theirs in game/pocket/shared_worlds.rs.)
    #[allow(dead_code)]
    fn shared_world_id(&self) -> Option<&str> {
        None
    }

    /// Whether the open screen is a mod's own with one of its text fields being typed in. (Asked
    /// by the touch controls' keyboard, so not by a build without them.)
    #[allow(dead_code)]
    pub(super) fn mod_screen_typing(&mut self) -> bool {
        if self.screen != Screen::Mod {
            self.mod_keys.typing = false;
        }
        self.mod_keys.typing
    }

    /// `button`'s keys go down or up for `holder` ("touch", "pad"). A key two hold is down
    /// until both let go; one that isn't held isn't let go of. (Called by the touch controls,
    /// so not by a build without them.)
    #[allow(dead_code)]
    pub(super) fn mod_key_hold(&mut self, holder: &'static str, button: &ModButton, down: bool) {
        let holding = self.mod_keys.held.iter().any(|(h, _)| *h == holder);
        if down && !holding {
            for name in self.mod_button_keys(button) {
                let already = self.mod_keys.held.iter().any(|(_, n)| *n == name);
                self.mod_keys.held.push((holder, name.clone()));
                if !already {
                    self.mod_key_send(&name, true);
                }
            }
        } else if !down && holding {
            let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.mod_keys.held)
                .into_iter()
                .partition(|(h, _)| *h == holder);
            self.mod_keys.held = others;
            for (_, name) in mine {
                if !self.mod_keys.held.iter().any(|(_, n)| *n == name) {
                    self.mod_key_send(&name, false);
                }
            }
        }
    }

    /// `button`'s keys pressed and let go. (Called by the touch controls, so not by a build
    /// without them.)
    #[allow(dead_code)]
    pub(super) fn mod_key_tap(&mut self, button: &ModButton) {
        for name in self.mod_button_keys(button) {
            self.mod_key_send(&name, true);
            self.mod_key_send(&name, false);
        }
    }

    /// The key by its name (`key.keyboard.z`) to the mods, as a keyboard's reaches them
    /// (`native_key`), and to nothing else: the game's own binding of the same key (B's emote
    /// wheel, a key the player gave to both) is not pressed by a mod's button.
    fn mod_key_send(&mut self, name: &str, down: bool) {
        self.native_key(name, down);
    }
}
