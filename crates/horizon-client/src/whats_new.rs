//! Horizon PE: what a release brought, said once on the title screen of the first start with it
//! (game/pocket/whats_new.rs), whether the app was updated or installed new.
//!
//! Only what a player notices or asked for: the features, and the faults reported in this
//! port's issues. Each line is one short sentence, so the card is read in a moment.
//!
//! A release that follows others closely carries their notes under its own ([`Earlier`], the
//! newest first): the card scrolls, and whoever skipped a release reads what it brought too.

/// A release's notes.
#[derive(Debug, PartialEq, Eq)]
pub struct Notes {
    pub version: &'static str,
    /// How the touch controls are played now, said first: what a player must know to enjoy
    /// them. None where a release changed nothing about them.
    pub controls: &'static [&'static str],
    pub new: &'static [&'static str],
    pub fixed: &'static [&'static str],
    /// The releases before, when they are so recent that many never saw their notes: shown
    /// under these, the newest first, below what the card shows at first.
    pub earlier: &'static [Earlier],
    /// Horizon PE: the card has a "New mods" button, which lists the mods this release added
    /// to the Catalog ([`new_mods`]).
    pub mods_list: bool,
}

/// An earlier release's notes as a later one's card carries them: its lines word for word,
/// without the ones said above them on the same card.
#[derive(Debug, PartialEq, Eq)]
pub struct Earlier {
    /// The part's title on the card.
    pub heading: &'static str,
    /// The version whose notes these are.
    pub version: &'static str,
    /// Its own Controls part, all of it.
    pub controls: &'static [&'static str],
    pub new: &'static [&'static str],
    pub fixed: &'static [&'static str],
}

const CONTROLS_1_1_1: &[&str] = &[
    "Hold Attack to keep hitting. No tapping: it hits each time your weapon is ready.",
    "Hold Use to keep placing. Blocks go the same way, so a bridge stays straight.",
    "Hitbox size: raise it and a near miss still hits. Options > Controls > Touch.",
];
const NEW_1_1_1: &[&str] = &["Your own music keeps playing while you play."];
const FIXED_1_1_1: &[&str] = &[
    "Leaves and plants wave again with a shader pack.",
    "The mods button on the title screen follows a build to its end.",
    "The Catalog no longer offers mods an iPhone can't run.",
];

/// 1.1.1's notes under a later release's: all of them, its Controls part too.
const EARLIER_1_1_1: Earlier = Earlier {
    heading: "In 1.1.1",
    version: "1.1.1",
    controls: CONTROLS_1_1_1,
    new: NEW_1_1_1,
    fixed: FIXED_1_1_1,
};

/// 1.1.0's notes under a later release's: its own lines, but for its two about holding Attack
/// and Use, which 1.1.1's Controls part, above them on every card that carries these, says.
const EARLIER_1_1_0: Earlier = Earlier {
    heading: "In 1.1.0",
    version: "1.1.0",
    controls: &[],
    new: &[
        "The game engine is over 31,000 changes newer (Starling 0.8 to 0.9).",
        "A bigger hotbar you can slide along. Its size is in the Control Hub.",
        "A Catalog button on the title screen: mods, shaders and resource packs.",
        "Mods from the catalog are built into the app from Options > Mods.",
    ],
    fixed: &[
        "A mouse now works on iPhone and iPad.",
        "HDR can be turned on in the video settings.",
        "The catalog lists far more mods.",
        "The game no longer crashes at a grindstone.",
    ],
};

/// Every change of 1.1.2 a player can see (the owner's word, 2026-11-30): its card scrolls.
const NEW_1_1_2: &[&str] = &[
    "A build with your mods now takes about 5 minutes, not 30 to 60.",
    "35 older-format mods are in the Catalog, under Older. Tap New mods to see them.",
    "ViaHorizon in the Catalog joins servers of older versions, 1.8 up to 1.21.",
    "Zoom and waypoint mods bring their touch buttons, shown only with the mod.",
    "The Mods page names a mod that makes a build take 30 to 60 minutes.",
    "The Mods page says how many builds are ahead of yours, and can stop yours.",
    "A finished build put away by mistake can be brought back on the Mods page.",
    "The Catalog says Installed for a built-in mod, and when a mod is unfinished.",
    "Hotbar Magnifier: turn it off in the Control Hub's Buttons tab.",
    "Virtual mouse: two fingers scroll, and a tap off the chat hides the keyboard.",
];
const FIXED_1_1_2: &[&str] = &[
    "With Frame Generation on, the game no longer freezes as a world opens.",
    "Frame Generation shows each frame sooner: less delay after a touch.",
    "A frame cap of 60 gives 60 frames a second on a 120 Hz screen, not 50 to 58.",
    "A mouse or the virtual mouse can press the Catalog and What's New buttons.",
    "You can type in the forms a server shows you, such as a login.",
    "Hold Attack keeps hitting other players, as it does monsters.",
    "Mods keep their settings when you close the game.",
    "A mod's key works from the touch buttons, such as VeinSweep's sneak.",
    "An older mod's own screen brings up the keyboard for its text boxes.",
    "Shader packs made for Iris work fully again, such as Photon's moving plants.",
    "The Mods page follows a build as it goes, without being opened again.",
];

/// 1.1.2's notes under a later release's: all of them (it had no Controls part).
const EARLIER_1_1_2: Earlier = Earlier {
    heading: "In 1.1.2",
    version: "1.1.2",
    controls: &[],
    new: NEW_1_1_2,
    fixed: FIXED_1_1_2,
};

// Horizon PE: the Bridge button and Hold Attack speed are played from the touch controls: said
// first, as a Controls part.
const CONTROLS_1_1_3: &[&str] = &[
    "Bridge button: tap it, then pull the stick back holding Use to bridge fast.",
    "Hold Attack speed: on servers like Hypixel, hit 5 to 12 times a second.",
];
const NEW_1_1_3: &[&str] = &[
    "Turn the Bridge button on in Options > Controls > Touch: it ends the top row.",
    "Hold Attack speed is in Options > Controls > Touch, under Hitbox size.",
];
const FIXED_1_1_3: &[&str] =
    &["With a shader pack, a frame cap of 60 holds 60 instead of falling to 40."];

/// 1.1.3's notes under a later release's: all of them, its Controls part too.
const EARLIER_1_1_3: Earlier = Earlier {
    heading: "In 1.1.3",
    version: "1.1.3",
    controls: CONTROLS_1_1_3,
    new: NEW_1_1_3,
    fixed: FIXED_1_1_3,
};

const FIXED_1_1_4: &[&str] =
    &["A server's resource pack, as on CubeCraft, no longer spoils the touch buttons."];

/// 1.1.4's notes under a later release's: its one fix (it had no Controls or New part).
const EARLIER_1_1_4: Earlier = Earlier {
    heading: "In 1.1.4",
    version: "1.1.4",
    controls: &[],
    new: &[],
    fixed: FIXED_1_1_4,
};

const NEW_1_1_5: &[&str] = &[
    "Raised moves the HUD where you want it: Options > Controls > Touch > Raised.",
    "Each Raised profile keeps its own layout, and New starts from the default one.",
    "Raised can shrink or hide the scoreboard, boss bars and other overlays.",
    "The H and ... buttons are one item in the controls editor: move, size, fade.",
    "Buttons have a new Single mode: one press per touch (Mode in the editor).",
    "Fullbright now works on servers too: Graphics > Quality > Lighting and entities.",
    "Sound on silent plays the game with the silent switch on (Music & Sounds).",
    "The title screen shows while the game loads, not a black screen with a log.",
    "28 more mods in the Catalog can be built into the app.",
];
const FIXED_1_1_5: &[&str] = &[
    "The D-pad's middle button stays in the middle of the D-pad.",
    "The hotbar can be as big with the D-pad as with the joystick.",
    "Attack no longer stays on after a finger lifts as a screen opens.",
    "One tap no longer keeps placing blocks until the next tap.",
    "A hold to mine works with a shield or food in the offhand.",
    "Scroll Wheel Down goes to the next slot, and the wheel buttons scroll menus.",
    "Buttons at 0% opacity still take touches.",
    "A Swipe button now holds only while your finger is over it.",
    "Sprint no longer flickers on and off on a slow server.",
    "On a friend's world, your items come back after the host signs in or out.",
    "With a shader pack, leaf edges no longer show what is behind them.",
    "With a shader pack, far land no longer shows black squares.",
    "A shader pack that stops the app is turned off at the next start.",
    "A shader pack now turns on in a world that has a content mod.",
    "A Catalog mod is built in the version that was checked to build.",
    "Data packs you add are offered in Create World.",
    "A resource pack that lists a Java mod as required now installs without it.",
    "A resource pack with a badly named model file loads its other models.",
    "A control layout copied into the Controls folder now shows up and loads.",
    "Bedrock Inventory stays off once you turn it off.",
    "JEI is gone from the Catalog: its author took the mod's files down.",
];

/// 1.1.5's notes under a later release's: all of them (it had no Controls part).
const EARLIER_1_1_5: Earlier = Earlier {
    heading: "In 1.1.5",
    version: "1.1.5",
    controls: &[],
    new: NEW_1_1_5,
    fixed: FIXED_1_1_5,
};

const NEW_1_1_6: &[&str] = &[
    "The Catalog is rebuilt: pick a category, or search by name or what a mod does.",
    "Every slider in the settings has a - and a + button.",
    "A Shaders switch turns your shader pack off, and the same one back on.",
];
const FIXED_1_1_6: &[&str] = &[
    "Universal Anger works for piglins, wolves, bees, endermen and polar bears.",
    "Create New World: Open Pack Folder opens the folder and finds your packs.",
    "HDR no longer darkens the world behind see-through buttons.",
    "Menus and F3 stay clear of the notch and the Dynamic Island.",
    "Frame Generation rests while it would only slow the game, and says so.",
    "Control layouts made by other tools load, or say why they can't.",
    "A mod too new for this app no longer stops your build: the Mods page names it.",
];

/// 1.1.6's notes under a later release's: all of them (it had no Controls part).
const EARLIER_1_1_6: Earlier = Earlier {
    heading: "In 1.1.6, the release before",
    version: "1.1.6",
    controls: &[],
    new: NEW_1_1_6,
    fixed: FIXED_1_1_6,
};

const NOTES: &[Notes] = &[
    Notes {
        version: "1.1.7",
        controls: &[],
        new: &[
            "Updates go straight to your sideloading app: SideStore, AltStore or FlareStore.",
            "In LiveContainer, the update card copies the link and says where to paste it.",
            "Updates, a button on the title screen, looks for a new version any time.",
            "Horizon PE is a source: your sideloading app can show new versions by itself.",
        ],
        fixed: &[
            "An app with your own mods is told to update from Options > Mods.",
            "A downloaded update waits for the title screen, not over your world.",
        ],
        // 1.1.6 to 1.1.0 came out in the weeks before: their news is said again, the newest
        // first, for whoever skipped them. 1.1.2's part names the New mods button.
        earlier: &[
            EARLIER_1_1_6,
            EARLIER_1_1_5,
            EARLIER_1_1_4,
            EARLIER_1_1_3,
            EARLIER_1_1_2,
            EARLIER_1_1_1,
            EARLIER_1_1_0,
        ],
        mods_list: true,
    },
    Notes {
        version: "1.1.6",
        controls: &[],
        new: NEW_1_1_6,
        fixed: FIXED_1_1_6,
        // 1.1.5 to 1.1.0 came out in the weeks before: their news is said again, the newest
        // first, for whoever skipped them. 1.1.2's part names the New mods button.
        earlier: &[
            EARLIER_1_1_5,
            EARLIER_1_1_4,
            EARLIER_1_1_3,
            EARLIER_1_1_2,
            EARLIER_1_1_1,
            EARLIER_1_1_0,
        ],
        mods_list: true,
    },
    Notes {
        version: "1.1.5",
        // Raised and the rest are things to turn on, not how the game is played: no Controls
        // part. Every change a player can see, as 1.1.2's card (the owner's word, 2026-12-19:
        // flawless): the card scrolls, the most noticed lines first.
        controls: &[],
        new: NEW_1_1_5,
        fixed: FIXED_1_1_5,
        // 1.1.4, 1.1.3, 1.1.2, 1.1.1 and 1.1.0 came out days before: their news is said again,
        // the newest first, for whoever skipped them. 1.1.2's part names the New mods button.
        earlier: &[
            EARLIER_1_1_4,
            EARLIER_1_1_3,
            EARLIER_1_1_2,
            EARLIER_1_1_1,
            EARLIER_1_1_0,
        ],
        mods_list: true,
    },
    Notes {
        version: "1.1.4",
        // A fix alone: the card has no Controls or New part.
        controls: &[],
        new: &[],
        fixed: FIXED_1_1_4,
        // 1.1.3, 1.1.2, 1.1.1 and 1.1.0 came out days before: their news is said again, the
        // newest first, for whoever skipped them. 1.1.2's part names the New mods button: kept.
        earlier: &[EARLIER_1_1_3, EARLIER_1_1_2, EARLIER_1_1_1, EARLIER_1_1_0],
        mods_list: true,
    },
    Notes {
        version: "1.1.3",
        controls: CONTROLS_1_1_3,
        new: NEW_1_1_3,
        fixed: FIXED_1_1_3,
        // 1.1.2, 1.1.1 and 1.1.0 came out days before: their news is said again, the newest
        // first, for whoever skipped them. 1.1.2's part names the New mods button: kept.
        earlier: &[EARLIER_1_1_2, EARLIER_1_1_1, EARLIER_1_1_0],
        mods_list: true,
    },
    Notes {
        version: "1.1.2",
        // The controls are played as 1.1.1's part below says: 1.1.2 adds options and the buttons
        // a zoom or waypoint mod brings, nothing a player must learn.
        controls: &[],
        new: NEW_1_1_2,
        fixed: FIXED_1_1_2,
        // 1.1.1 and 1.1.0 came out days before: their news is said again, the newer first,
        // for whoever skipped them.
        earlier: &[EARLIER_1_1_1, EARLIER_1_1_0],
        mods_list: true,
    },
    Notes {
        version: "1.1.1",
        // 1.1.0 came out the day before: its controls and its news are said again here, for
        // whoever went from 1.0.0 straight to this one.
        controls: CONTROLS_1_1_1,
        new: NEW_1_1_1,
        fixed: FIXED_1_1_1,
        earlier: &[EARLIER_1_1_0],
        mods_list: false,
    },
    NOTES_1_1_0,
];

const NOTES_1_1_0: Notes = Notes {
    version: "1.1.0",
    controls: &[],
    new: &[
        "The game engine is over 31,000 changes newer (Starling 0.8 to 0.9).",
        "Hold Attack on a monster: no tapping, it hits each time your weapon is ready.",
        "Hold Use with blocks: they all go the same way, so a bridge stays straight.",
        "A bigger hotbar you can slide along. Its size is in the Control Hub.",
        "A Catalog button on the title screen: mods, shaders and resource packs.",
        "Mods from the catalog are built into the app from Options > Mods.",
    ],
    fixed: &[
        "A mouse now works on iPhone and iPad.",
        "HDR can be turned on in the video settings.",
        "The catalog lists far more mods.",
        "The game no longer crashes at a grindstone.",
    ],
    earlier: &[],
    mods_list: false,
};

/// The notes of `version`, if it has any.
pub fn notes(version: &str) -> Option<&'static Notes> {
    NOTES.iter().find(|notes| notes.version == version)
}

/// Horizon PE: what each mod 1.1.2 added to the Catalog does, by id, in plain words for the
/// card's list. The authors' own summaries are the Catalog's; some say nothing on a phone or
/// only name the mod. Every older-format mod a build of this release takes has its line (tested).
const NEW_MODS_1_1_2: &[(&str, &str)] = &[
    ("appleskin", "how much hunger and saturation a food gives"),
    (
        "armor_status",
        "your armour and held items, with their durability",
    ),
    ("atlas", "a minimap, a world map and waypoints"),
    ("ayynoxs_map_pack", "a minimap and a world map"),
    ("classic_zoom", "zoom in 3 times with the zoom button"),
    ("coords_hud", "your position and the way you face"),
    (
        "distant_horizons",
        "faraway land drawn simply, so you see much further",
    ),
    ("dynamiclights", "a held or dropped torch lights the way"),
    (
        "elytratrails",
        "trails behind you as you fly with an elytra",
    ),
    (
        "enchantmenthints",
        "what each enchantment does, under its name",
    ),
    (
        "fair_freecam",
        "fly the camera away from your player, kept out of walls if you like",
    ),
    (
        "fullbright_horizon",
        "the world at full brightness, turned on and off",
    ),
    (
        "fullbright_nofog",
        "full brightness and no fog, each turned on and off",
    ),
    (
        "held_item_info",
        "the held item's durability, count and enchantments",
    ),
    (
        "inventory_profiles",
        "sorts your inventory, refills used-up stacks and keeps tools from breaking",
    ),
    (
        "invisible_frames",
        "sneak and use an item frame to make it invisible",
    ),
    ("jade", "says what you are looking at"),
    (
        "killc",
        "a /kill command for you and the players in your world",
    ),
    (
        "light_overlay",
        "where mobs can spawn, or each block's light level",
    ),
    ("lookat", "the block you look at, named in a tooltip"),
    (
        "rarity_borders",
        "each slot's border in the colour of its item's rarity",
    ),
    (
        "resourcify",
        "find and install resource packs from Modrinth in the game",
    ),
    (
        "rider_hud",
        "your mount's health, your hunger and the jump bar as you ride",
    ),
    (
        "rightharvest",
        "tap a ripe crop: it is picked and sown again",
    ),
    (
        "rmotd",
        "messages of the day that take turns, for a world others join",
    ),
    ("shulker_peek", "a shulker box's contents in its tooltip"),
    ("smartf3", "a tidier debug screen"),
    ("status_effect_hud", "your effects and their time left"),
    (
        "stuck",
        "a /stuck command takes a trapped player to a safe place",
    ),
    ("treefall", "cut one log and the whole tree falls"),
    (
        "veinminer",
        "break one block of an ore vein or a tree and the rest goes with it",
    ),
    ("viahorizon", "join servers of Minecraft 1.8 up to 1.21"),
    (
        "waymap",
        "waypoints you name and colour, in the world and on a minimap",
    ),
    (
        "waypoints",
        "waypoints with their names and distances in the world",
    ),
    ("zoom", "zoom in with the zoom button"),
];

/// Horizon PE: what the card's list of new mods says first: where they are, and how long a
/// build with them takes. A mod that takes longer says so on its own line.
pub fn new_mods_intro() -> String {
    format!(
        "Find them in the Catalog, under Older. Install one, then tap Build on the Mods page: a \
         build takes about {} minutes, unless the mod's line says otherwise.",
        crate::mod_builds::USUAL_MINUTES
    )
}

/// Horizon PE: the mods 1.1.2 added to the Catalog, the older-format ones a build of this
/// release takes (`mod_builds::older`), one line each for the card's list, by the name the
/// Catalog gives it: what it does, and the build's time when it needs the whole game built.
/// `built`: the ids of the mods in this app, which say so instead.
pub fn new_mods(built: &std::collections::BTreeSet<String>) -> Vec<String> {
    use crate::mod_builds::{FULL_MINUTES, older, older_catalog};
    let index: serde_json::Value = serde_json::from_str(&older_catalog()).unwrap_or_default();
    let name_of = |id: &str| -> String {
        index["projects"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|project| project["id"].as_str() == Some(id))
            .and_then(|project| project["name"].as_str())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned()
    };
    let mut rows: Vec<(String, String)> = NEW_MODS_1_1_2
        .iter()
        .filter_map(|&(id, does)| {
            let how = older().get(id)?;
            let name = name_of(id);
            let line = if built.contains(id) {
                format!("{name}: {does}. In this app already.")
            } else if how.full {
                format!("{name}: {does}. A build with it takes {FULL_MINUTES} minutes.")
            } else {
                format!("{name}: {does}.")
            };
            Some((name.to_lowercase(), line))
        })
        .collect();
    rows.sort();
    rows.into_iter().map(|(_, line)| line).collect()
}

/// The notes to show an app of `version`: its own, unless they were seen. `seen`: the version
/// whose notes the player last closed, as the app wrote it down.
pub fn due(version: &str, seen: Option<&str>) -> Option<&'static Notes> {
    notes(version).filter(|notes| seen.map(str::trim) != Some(notes.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_show_once_for_an_update_and_for_a_new_install() {
        let notes = due("1.1.0", None).expect("a new install");
        assert_eq!(notes.version, "1.1.0");
        assert!(due("1.1.0", Some("1.0.0")).is_some(), "an update");
        assert!(due("1.1.0", Some("1.1.0\n")).is_none(), "seen");
        assert!(due("1.0.0", None).is_none(), "a version without notes");
        assert!(due("", None).is_none());
        // Each release has its own: an app of 1.1.0 that updates reads 1.1.1's.
        assert_eq!(
            due("1.1.1", Some("1.1.0")).map(|n| n.version),
            Some("1.1.1")
        );
        assert_eq!(
            due("1.1.2", Some("1.1.1")).map(|n| n.version),
            Some("1.1.2")
        );
        assert_eq!(
            due("1.1.3", Some("1.1.2")).map(|n| n.version),
            Some("1.1.3")
        );
        assert_eq!(
            due("1.1.4", Some("1.1.3")).map(|n| n.version),
            Some("1.1.4")
        );
        assert_eq!(
            due("1.1.5", Some("1.1.4")).map(|n| n.version),
            Some("1.1.5")
        );
        assert_eq!(
            due("1.1.6", Some("1.1.5")).map(|n| n.version),
            Some("1.1.6")
        );
        assert_eq!(
            due("1.1.7", Some("1.1.6")).map(|n| n.version),
            Some("1.1.7")
        );
    }

    /// The app's own version has its notes: the card shows on the first start with it.
    #[test]
    fn this_release_has_notes() {
        let project = include_str!("../../../packaging/ios/project.yml");
        let version = project
            .lines()
            .find_map(|line| line.trim().strip_prefix("MARKETING_VERSION:"))
            .map(str::trim)
            .expect("MARKETING_VERSION");
        assert!(notes(version).is_some(), "{version}");
    }

    /// The time a build takes is said as the Mods page says it (`mod_builds::USUAL_MINUTES`).
    #[test]
    fn the_notes_give_the_build_time_the_mods_page_gives() {
        let notes = notes("1.1.2").expect("1.1.2's notes");
        let said = format!("about {} minutes", crate::mod_builds::USUAL_MINUTES);
        assert!(notes.new.iter().any(|line| line.contains(&said)), "{said}");
    }

    /// The card's "New mods" list: every older-format mod the release builds, once, by name,
    /// each saying how long a build with it takes, or that the app has it; and the notes say
    /// how many there are.
    #[test]
    fn the_new_mods_list_names_every_mod_the_catalog_gained() {
        use std::collections::BTreeSet;
        let older = crate::mod_builds::older();
        // Every older-format mod a build takes has its line, once, and the list no other.
        let said: BTreeSet<&str> = NEW_MODS_1_1_2.iter().map(|(id, _)| *id).collect();
        let taken: BTreeSet<&str> = older.keys().map(String::as_str).collect();
        assert_eq!(said, taken);
        assert_eq!(said.len(), NEW_MODS_1_1_2.len(), "each once");
        // The Catalog has each, and each line is short and plain, its full stop the list's.
        let index: serde_json::Value =
            serde_json::from_str(&crate::mod_builds::older_catalog()).expect("the older catalog");
        let projects = index["projects"].as_array().expect("projects");
        for (id, does) in NEW_MODS_1_1_2 {
            assert!(projects.iter().any(|p| p["id"] == *id), "{id}");
            assert!(!does.is_empty() && does.len() <= 80, "{id}: {does}");
            assert!(!does.ends_with('.'), "{id}: {does}");
            assert!(does.starts_with(char::is_lowercase), "{id}: {does}");
        }
        let none = BTreeSet::new();
        let list = new_mods(&none);
        assert_eq!(list.len(), older.len());
        // By name, as the Catalog names it: the words before the line's first ": ".
        let names: Vec<String> = list
            .iter()
            .map(|line| line.split(": ").next().unwrap_or_default().to_lowercase())
            .collect();
        assert!(names.windows(2).all(|w| w[0] < w[1]), "{names:?}");
        for line in &list {
            assert!(line.ends_with('.') && !line.contains(".."), "{line}");
        }
        let atlas = "Atlas: a minimap, a world map and waypoints.";
        assert!(list.iter().any(|l| l == atlas), "{list:?}");
        // Only a mod that needs the whole game built says its time; the intro says the rest's.
        let via = list
            .iter()
            .find(|l| l.starts_with("ViaHorizon: "))
            .expect("ViaHorizon");
        assert_eq!(
            via,
            "ViaHorizon: join servers of Minecraft 1.8 up to 1.21. A build with it takes 30 to \
             60 minutes."
        );
        let timed = list.iter().filter(|l| l.contains("minutes")).count();
        assert_eq!(timed, older.values().filter(|o| o.full).count());
        assert!(
            new_mods_intro().contains("a build takes about 5 minutes"),
            "{}",
            new_mods_intro()
        );
        // One this app has says so.
        let built: BTreeSet<String> = ["zoom".to_owned()].into();
        let with = new_mods(&built);
        let zoom = "Zoom: zoom in with the zoom button. In this app already.";
        assert!(with.iter().any(|l| l == zoom), "{with:?}");
        // The notes' count is the list's.
        let notes = notes("1.1.2").expect("1.1.2's notes");
        assert!(notes.mods_list);
        let said = format!("{} older-format mods are in the Catalog", list.len());
        assert!(
            notes.new.iter().any(|line| line.starts_with(&said)),
            "{said}"
        );
    }

    /// 1.1.7's card has its own notes, then those of 1.1.6 down to 1.1.0; 1.1.2's had 1.1.1's
    /// and 1.1.0's.
    #[test]
    fn the_newest_card_carries_the_releases_before_it_in_order() {
        let notes = notes("1.1.7").expect("1.1.7's notes");
        let carried: Vec<_> = notes.earlier.iter().map(|e| e.version).collect();
        assert_eq!(
            carried,
            [
                "1.1.6", "1.1.5", "1.1.4", "1.1.3", "1.1.2", "1.1.1", "1.1.0"
            ]
        );
        // Its 1.1.2 part names the New mods button: the card has it.
        assert!(notes.mods_list);
        let older = super::notes("1.1.2").expect("1.1.2's notes");
        let carried: Vec<_> = older.earlier.iter().map(|e| e.version).collect();
        assert_eq!(carried, ["1.1.1", "1.1.0"]);
    }

    /// What a card carries of an earlier release is that release's own lines, word for word,
    /// each of them or said above it on the same card: nothing of it is lost or reworded.
    #[test]
    fn an_earlier_releases_notes_are_its_own_words() {
        let mut carried = 0;
        for notes in NOTES {
            // A Controls part above an earlier release's: the card's own, then each part's.
            let mut controls_above = !notes.controls.is_empty();
            for earlier in notes.earlier {
                carried += 1;
                assert!(earlier.heading.contains(earlier.version));
                let theirs = super::notes(earlier.version).expect("the earlier release's notes");
                // Its Controls part whole, unless the card's own is the same one.
                if notes.controls != theirs.controls {
                    assert_eq!(earlier.controls, theirs.controls);
                }
                for (ours, own) in [(earlier.new, theirs.new), (earlier.fixed, theirs.fixed)] {
                    assert!(!ours.is_empty() || own.is_empty());
                    for line in ours {
                        assert!(own.contains(line), "{line}");
                    }
                    // The lines left out are the ones a Controls part above them says.
                    let left: Vec<_> = own.iter().filter(|l| !ours.contains(*l)).collect();
                    assert!(left.iter().all(|l| l.starts_with("Hold ")), "{left:?}");
                    assert!(left.is_empty() || controls_above, "{left:?}");
                }
                controls_above |= !earlier.controls.is_empty();
            }
        }
        assert_eq!(
            carried, 28,
            "1.1.1 carries one release, 1.1.2 two, and so on to 1.1.7's seven"
        );
    }

    /// Each line is one short sentence. (1.1.2's and 1.1.5's cards name every change, the
    /// owner's word, and scroll; the releases before kept theirs to a screen.)
    #[test]
    fn the_notes_are_short() {
        for notes in NOTES {
            // A release of fixes alone has no New part (1.1.4); the card skips an empty part.
            assert!(!notes.fixed.is_empty());
            assert!(!notes.new.is_empty() || notes.version == "1.1.4");
            if !matches!(notes.version, "1.1.2" | "1.1.5") {
                // What the card shows before it is scrolled: a heading costs a line and a half,
                // and the card is no taller with three of them.
                let headings = if notes.controls.is_empty() { 2 } else { 3 };
                let lines = notes.controls.len() + notes.new.len() + notes.fixed.len();
                assert!(lines + 2 * headings <= 14, "a card, not a page");
            }
            let earlier = notes.earlier.iter();
            let earlier = earlier.flat_map(|e| e.controls.iter().chain(e.new).chain(e.fixed));
            let own = notes.controls.iter().chain(notes.new).chain(notes.fixed);
            for line in own.chain(earlier) {
                assert!(line.chars().count() <= 80, "{line}");
                assert!(line.ends_with('.'), "{line}");
            }
        }
    }
}
