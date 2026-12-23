//! Horizon PE: the Catalog's Mods shelf in order: the categories a player browses, which of them
//! a mod is in, the words it is found by, and how the list is sorted.
//!
//! The registry's own categories don't do it: most of its mods are filed under "utility", and
//! about ninety have no name but their id. `packaging/ios/registry/shelves.txt` names, sorts and
//! describes every mod this app lists; a mod it does not know yet is sorted by what the registry
//! says of it ([`guess`]).
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Every mod sorted by hand, a line each.
const SHELVES: &str = include_str!("../../../packaging/ios/registry/shelves.txt");

/// A category of the Mods shelf.
pub struct Category {
    /// Its name in `shelves.txt`.
    pub key: &'static str,
    /// Its name on the screen.
    pub name: &'static str,
    /// The registry's categories that mean it, and the words that tell of it: for a mod that is
    /// not sorted by hand.
    registry: &'static [&'static str],
    words: &'static [&'static str],
}

const fn category(
    key: &'static str,
    name: &'static str,
    registry: &'static [&'static str],
    words: &'static [&'static str],
) -> Category {
    Category {
        key,
        name,
        registry,
        words,
    }
}

/// The categories, as the Catalog lists them.
pub const CATEGORIES: [Category; 14] = [
    category(
        "hud",
        "Maps & HUD",
        &[],
        &[
            "hud",
            "map",
            "minimap",
            "waypoint",
            "waypoints",
            "tooltip",
            "tooltips",
            "overlay",
            "coordinates",
        ],
    ),
    category(
        "controls",
        "Camera & controls",
        &[],
        &[
            "zoom",
            "camera",
            "freecam",
            "keybind",
            "keybinds",
            "controls",
            "crosshair",
        ],
    ),
    category(
        "looks",
        "Looks & sound",
        &["audio"],
        &[
            "shader",
            "shaders",
            "lighting",
            "lights",
            "particles",
            "sound",
            "sounds",
            "music",
            "animation",
            "animations",
            "fog",
            "sky",
            "fps",
        ],
    ),
    category("handy", "Handy tweaks", &["transportation"], &["tweaks"]),
    category(
        "chat",
        "Chat & servers",
        &["social", "management"],
        &["chat", "server", "emoji", "commands", "discord", "motd"],
    ),
    category(
        "storage",
        "Storage",
        &["storage"],
        &[
            "storage",
            "backpack",
            "backpacks",
            "chest",
            "chests",
            "drawers",
        ],
    ),
    category(
        "building",
        "Building",
        &["decoration"],
        &["building", "furniture", "decorative", "decoration", "lamps"],
    ),
    category(
        "gear",
        "Tools & armor",
        &["equipment"],
        &[
            "armor", "armour", "tools", "weapons", "sword", "swords", "gems",
        ],
    ),
    category(
        "machines",
        "Machines",
        &["technology"],
        &["machine", "machines", "energy", "generator", "reactor"],
    ),
    category(
        "pipes",
        "Redstone & pipes",
        &[],
        &["redstone", "pipe", "pipes", "cables", "automation", "logic"],
    ),
    category(
        "magic",
        "Magic",
        &["magic"],
        &["magic", "spells", "enchanting", "mana", "ritual", "altar"],
    ),
    category(
        "food",
        "Food & farming",
        &["food"],
        &["food", "crop", "crops", "farming", "cooking"],
    ),
    category(
        "worlds",
        "Worlds & mobs",
        &["adventure", "worldgen", "mobs"],
        &[
            "dimension",
            "structure",
            "structures",
            "dungeon",
            "dungeons",
            "biome",
            "biomes",
            "boss",
            "bosses",
            "mobs",
        ],
    ),
    category(
        "packs",
        "For mod packs",
        &["library"],
        &["library", "modpack", "scripting"],
    ),
];

/// The categories of a shelf of Modrinth's packs under a heading: Modrinth's name for each, and
/// the one on the screen.
pub type Group = (&'static str, &'static [(&'static str, &'static str)]);

/// The resource packs' shelf.
pub const PACK_GROUPS: [Group; 3] = [
    (
        "STYLE",
        &[
            ("vanilla-like", "Vanilla-like"),
            ("realistic", "Realistic"),
            ("simplistic", "Simple"),
            ("themed", "Themed"),
            ("decoration", "Decoration"),
            ("combat", "PvP"),
            ("tweaks", "Small tweaks"),
            ("utility", "Handy"),
            ("cursed", "Silly"),
        ],
    ),
    (
        "CHANGES",
        &[
            ("blocks", "Blocks"),
            ("items", "Items"),
            ("equipment", "Tools & armor"),
            ("entities", "Mobs"),
            ("environment", "Sky & weather"),
            ("gui", "Menus & HUD"),
            ("models", "3D models"),
            ("audio", "Sounds"),
            ("fonts", "Fonts"),
            ("locale", "Languages"),
        ],
    ),
    (
        "RESOLUTION",
        &[
            ("8x-", "8x or less"),
            ("16x", "16x"),
            ("32x", "32x"),
            ("48x", "48x"),
            ("64x", "64x"),
            ("128x", "128x"),
            ("256x", "256x"),
            ("512x+", "512x or more"),
        ],
    ),
];

/// The shader packs' shelf. How fast one is, is what its author says.
pub const SHADER_GROUPS: [Group; 3] = [
    (
        "SPEED",
        &[
            ("potato", "Fastest"),
            ("low", "Fast"),
            ("medium", "Medium"),
            ("high", "Slow"),
            ("screenshot", "For screenshots"),
        ],
    ),
    (
        "STYLE",
        &[
            ("vanilla-like", "Vanilla-like"),
            ("semi-realistic", "Semi-realistic"),
            ("realistic", "Realistic"),
            ("fantasy", "Fantasy"),
            ("cartoon", "Cartoon"),
            ("cursed", "Silly"),
        ],
    ),
    (
        "FEATURES",
        &[
            ("shadows", "Shadows"),
            ("reflections", "Reflections"),
            ("atmosphere", "Sky & fog"),
            ("foliage", "Waving plants"),
            ("bloom", "Bloom"),
            ("colored-lighting", "Colored lights"),
            ("pbr", "PBR materials"),
            ("path-tracing", "Path tracing"),
        ],
    ),
];

/// Where a mod no category's words are found in goes.
const ELSEWHERE: &str = "handy";
/// The word among a line's categories that sorts the mod after the others.
const LAST: &str = "last";

fn index_of(key: &str) -> Option<usize> {
    CATEGORIES.iter().position(|c| c.key == key)
}

/// A mod's line of `shelves.txt`.
#[derive(Debug, Default, PartialEq)]
pub struct Shelved {
    /// Its name and what it does, where the registry's say too little.
    pub name: Option<&'static str>,
    pub about: Option<&'static str>,
    /// Its categories, its own first.
    pub categories: Vec<usize>,
    /// It does little or nothing by itself: it is listed after the others.
    pub last: bool,
    /// Words it is looked for by that are in none of the others.
    pub also: &'static str,
}

/// A line of `shelves.txt`: the mod's id, and what it says of it. None for a remark or a blank.
fn read_line(line: &'static str) -> Option<(&'static str, Shelved)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split('|').map(str::trim);
    let id = parts.next()?;
    let mut said = || parts.next().filter(|words| !words.is_empty());
    let (name, categories, about, also) = (said(), said()?, said(), said());
    let shelved = Shelved {
        name,
        about,
        categories: categories.split_whitespace().filter_map(index_of).collect(),
        last: categories.split_whitespace().any(|word| word == LAST),
        also: also.unwrap_or_default(),
    };
    Some((id, shelved))
}

fn lines() -> &'static BTreeMap<&'static str, Shelved> {
    static LINES: OnceLock<BTreeMap<&'static str, Shelved>> = OnceLock::new();
    LINES.get_or_init(|| SHELVES.lines().filter_map(read_line).collect())
}

/// What `shelves.txt` says of the mod `id`, if it has a line.
pub fn shelved(id: &str) -> Option<&'static Shelved> {
    lines().get(id)
}

/// Every line on what a mod does.
#[cfg(test)]
pub fn abouts() -> impl Iterator<Item = &'static str> {
    lines().values().filter_map(|line| line.about)
}

/// The words of `text`, in small letters.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// `text` in small letters with nothing between its words: "Right Click" is "rightclick".
fn squashed(text: &str) -> String {
    words(text).collect()
}

/// What the registry says of a mod: what [`Listing::new`] makes its listing from.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts<'a> {
    pub id: &'a str,
    /// As the list shows them (`shelves.txt`'s, where it has them).
    pub name: &'a str,
    pub about: &'a str,
    pub author: &'a str,
    pub downloads: u64,
    /// The day it was first published (`2026-11-23`), empty when nobody says.
    pub published: &'a str,
    pub categories: &'a [String],
    pub tags: &'a [String],
}

/// The category of a mod that is not sorted by hand: the one most of what the registry says of it
/// points to.
fn guess(facts: &Facts<'_>) -> usize {
    let name: Vec<String> = words(facts.name).chain(words(facts.id)).collect();
    let about: Vec<String> = words(facts.about).collect();
    let points = |c: &Category| {
        let is = |word: &String| c.words.contains(&word.as_str());
        let filed = facts
            .categories
            .iter()
            .filter(|&f| c.registry.contains(&f.as_str()));
        3 * filed.count()
            + 3 * name.iter().filter(|&w| is(w)).count()
            + 2 * facts.tags.iter().filter(|&t| is(t)).count()
            + about.iter().filter(|&w| is(w)).count()
    };
    let elsewhere = index_of(ELSEWHERE).unwrap_or_default();
    // The first of those with the most points: `max_by_key` gives the last.
    (0..CATEGORIES.len())
        .rev()
        .max_by_key(|&i| points(&CATEGORIES[i]))
        .filter(|&i| points(&CATEGORIES[i]) > 0)
        .unwrap_or(elsewhere)
}

/// How the list is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// The most downloaded first; in a search, the best match.
    #[default]
    Popular,
    Newest,
    Name,
}

/// A mod on the shelf: where it stands and the words it is found by. Made once for a list.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub categories: Vec<usize>,
    last: bool,
    downloads: u64,
    published: String,
    /// Its name in small letters, its words, and both the name and the id without spaces.
    name: String,
    name_words: Vec<String>,
    squashed: String,
    id: String,
    /// Words that say what it is: the registry's tags, `shelves.txt`'s.
    strong: Vec<String>,
    about: Vec<String>,
    /// Words that may bring it up behind the others: its author, its categories' names.
    weak: Vec<String>,
}

impl Listing {
    pub fn new(facts: &Facts<'_>) -> Self {
        let line = shelved(facts.id);
        let categories = line
            .map(|line| line.categories.clone())
            .filter(|categories| !categories.is_empty())
            .unwrap_or_else(|| vec![guess(facts)]);
        let also = line.map_or("", |line| line.also);
        // "port" and "horizon" are on nearly every mod: they tell nothing.
        let tags = facts
            .tags
            .iter()
            .filter(|t| !["port", "horizon"].contains(&t.as_str()));
        Self {
            last: line.is_some_and(|line| line.last),
            downloads: facts.downloads,
            published: facts.published.to_owned(),
            name: facts.name.to_lowercase(),
            name_words: words(facts.name).collect(),
            squashed: squashed(facts.name),
            id: squashed(facts.id),
            strong: tags.flat_map(|tag| words(tag)).chain(words(also)).collect(),
            about: words(facts.about).collect(),
            weak: words(facts.author)
                .chain(categories.iter().flat_map(|&c| words(CATEGORIES[c].name)))
                .collect(),
            categories,
        }
    }

    /// How well `word`, one of a search, fits; None when it does not at all.
    fn word_fits(&self, word: &str) -> Option<u32> {
        let whole = |list: &[String]| list.iter().any(|w| w == word);
        let starts = |list: &[String]| list.iter().any(|w| w.starts_with(word));
        let within = word.chars().count() >= 3;
        Some(if whole(&self.name_words) {
            100
        } else if starts(&self.name_words) {
            80
        } else if whole(&self.strong) {
            60
        } else if within && (self.squashed.contains(word) || self.id.contains(word)) {
            50
        } else if starts(&self.strong) {
            40
        } else if whole(&self.about) {
            30
        } else if starts(&self.about) {
            20
        } else if starts(&self.weak) || (within && self.strong.iter().any(|w| w.contains(word))) {
            10
        } else {
            return None;
        })
    }

    /// How well `query` fits: every word of it has to. None when it does not.
    fn fits(&self, query: &Query) -> Option<u32> {
        let mut fit = 0;
        for word in &query.words {
            fit += self.word_fits(word)?;
        }
        // The name itself, typed whole or begun, comes before the mods that only speak of it.
        Some(
            if self.squashed == query.squashed || self.id == query.squashed {
                fit + 1000
            } else if self.squashed.starts_with(&query.squashed) {
                fit + 500
            } else {
                fit
            },
        )
    }

    /// How well `query` fits with a slip of the finger or two: "minmap", "applskin".
    fn nearly_fits(&self, query: &Query) -> Option<u32> {
        let mut fit = 0;
        for word in &query.words {
            let near = |w: &String| slips(word, w);
            let name = self.name_words.iter().chain([&self.squashed]).any(near);
            fit += self
                .word_fits(word)
                .or_else(|| name.then_some(8))
                .or_else(|| self.strong.iter().any(near).then_some(4))?;
        }
        Some(fit)
    }
}

/// A search, taken apart.
struct Query {
    words: Vec<String>,
    squashed: String,
}

/// Whether `typed` begins `word` but for a slip or two: a letter wrong, missing or too many (two
/// of them from eight letters on). The first letter has to be right, and three letters are too
/// few to tell.
fn slips(typed: &str, word: &str) -> bool {
    let (typed, word): (Vec<char>, Vec<char>) = (typed.chars().collect(), word.chars().collect());
    let most = match typed.len() {
        0..=3 => return false,
        4..=7 => 1,
        _ => 2,
    };
    if typed.first() != word.first() {
        return false;
    }
    // The edit distance from `typed` to every beginning of `word`.
    let mut row: Vec<usize> = (0..=word.len()).collect();
    for (i, a) in typed.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, b) in word.iter().enumerate() {
            let here = (before + usize::from(a != b))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row.iter().min().is_some_and(|&least| least <= most)
}

/// The mods of `list` that `keep` keeps and `text` finds, by their place in it, in the order to
/// show them. A search that finds nothing is tried again with a slip of the finger allowed.
pub fn order(
    list: &[Listing],
    text: &str,
    sort: Sort,
    keep: impl Fn(usize, &Listing) -> bool,
) -> Vec<usize> {
    let query = Query {
        words: words(text).collect(),
        squashed: squashed(text),
    };
    let kept: Vec<usize> = (0..list.len()).filter(|&i| keep(i, &list[i])).collect();
    let mut found: Vec<(u32, usize)> = if query.words.is_empty() {
        kept.iter().map(|&i| (0, i)).collect()
    } else {
        let by = |fits: fn(&Listing, &Query) -> Option<u32>| -> Vec<(u32, usize)> {
            let fit = |&i: &usize| Some((fits(&list[i], &query)?, i));
            kept.iter().filter_map(fit).collect()
        };
        let exact = by(Listing::fits);
        if exact.is_empty() {
            by(Listing::nearly_fits)
        } else {
            exact
        }
    };
    found.sort_by(|&(fit_a, a), &(fit_b, b)| {
        let (a, b) = (&list[a], &list[b]);
        let by_name = || a.name.cmp(&b.name);
        let popular = || b.downloads.cmp(&a.downloads);
        match sort {
            Sort::Popular => fit_b
                .cmp(&fit_a)
                .then(a.last.cmp(&b.last))
                .then_with(popular)
                .then_with(by_name),
            Sort::Newest => (b.published.cmp(&a.published))
                .then_with(popular)
                .then_with(by_name),
            Sort::Name => by_name(),
        }
    });
    found.into_iter().map(|(_, i)| i).collect()
}

/// How many mods of `list` are in each category.
pub fn counts(list: &[Listing]) -> [usize; CATEGORIES.len()] {
    let mut counts = [0; CATEGORIES.len()];
    for &category in list.iter().flat_map(|listing| &listing.categories) {
        counts[category] += 1;
    }
    counts
}

#[cfg(test)]
#[path = "catalog_shelves_tests.rs"]
mod tests;
