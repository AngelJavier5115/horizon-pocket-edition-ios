use super::*;
use std::collections::BTreeSet;

/// The mods the Catalog lists on an iPhone: the registry's that this app builds or loads, and the
/// older-format ones.
fn listed() -> Vec<serde_json::Value> {
    let read = |text: &str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
    let index = read(include_str!("../../../packaging/ios/registry/index.json"));
    let native = read(include_str!(
        "../../../packaging/ios/catalog-buildable.json"
    ));
    let content = read(include_str!("../../../packaging/ios/catalog-content.json"));
    let older = read(include_str!(
        "../../../packaging/ios/registry/older-catalog.json"
    ));
    let has = |list: &serde_json::Value, id: &str| list["mods"].get(id).is_some();
    let mut found: Vec<serde_json::Value> = index["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            let id = p["id"].as_str().unwrap();
            match p["kind"].as_str().unwrap() {
                "native-mod" => has(&native, id),
                _ => has(&content, id),
            }
        })
        .cloned()
        .collect();
    let have: BTreeSet<String> = found.iter().map(|p| p["id"].to_string()).collect();
    found.extend(
        (older["projects"].as_array().unwrap().iter())
            .filter(|p| !have.contains(&p["id"].to_string()))
            .cloned(),
    );
    assert!(found.len() > 200, "{} mods", found.len());
    found
}

/// The shelf of [`listed`]: each mod's id beside its listing.
fn shelf() -> (Vec<String>, Vec<Listing>) {
    let strings = |v: &serde_json::Value| -> Vec<String> {
        let list = v.as_array().into_iter().flatten();
        list.map(|s| s.as_str().unwrap().to_owned()).collect()
    };
    let mods = listed();
    mods.iter()
        .map(|p| {
            let id = p["id"].as_str().unwrap();
            let line = shelved(id);
            let said = |own: Option<&'static str>, key: &str| {
                own.unwrap_or(p[key].as_str().unwrap()).to_owned()
            };
            let name = said(line.and_then(|l| l.name), "name");
            let about = said(line.and_then(|l| l.about), "summary");
            let (categories, tags) = (strings(&p["categories"]), strings(&p["tags"]));
            let listing = Listing::new(&Facts {
                id,
                name: &name,
                about: &about,
                author: p["authors"][0].as_str().unwrap_or_default(),
                downloads: p["downloads"].as_u64().unwrap_or(0),
                published: p["versions"][0]["published"].as_str().unwrap_or_default(),
                categories: &categories,
                tags: &tags,
            });
            (id.to_owned(), listing)
        })
        .unzip()
}

fn found(text: &str) -> Vec<String> {
    let (ids, list) = shelf();
    order(&list, text, Sort::Popular, |_, _| true)
        .into_iter()
        .map(|i| ids[i].clone())
        .collect()
}

#[test]
fn every_line_can_be_read() {
    let mut seen = BTreeSet::new();
    for line in SHELVES
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        let (id, _) = read_line(line).unwrap_or_else(|| panic!("{line}"));
        assert!(seen.insert(id), "{id} has two lines");
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        assert!((4..=5).contains(&parts.len()), "{line}");
        for key in parts[2].split_whitespace() {
            assert!(key == LAST || index_of(key).is_some(), "{id}: {key}?");
        }
        assert!(!shelved(id).unwrap().categories.is_empty(), "{id}");
    }
}

/// Every mod the app lists has a name a player can read, a category, and a line that says what it
/// does: none is "A Horizon port of <id>.".
#[test]
fn every_listed_mod_is_sorted_by_hand() {
    for p in listed() {
        let id = p["id"].as_str().unwrap();
        let line = shelved(id).unwrap_or_else(|| panic!("{id} has no line in shelves.txt"));
        let name = line.name.unwrap_or(p["name"].as_str().unwrap());
        assert!(
            name.chars().any(char::is_uppercase) && !name.contains('_'),
            "{id} is called {name:?}"
        );
        let about = line.about.unwrap_or(p["summary"].as_str().unwrap());
        assert!(!about.starts_with("A Horizon port of"), "{id}: {about}");
        assert!((10..=100).contains(&about.chars().count()), "{id}: {about}");
    }
}

#[test]
fn every_category_has_mods_and_none_has_most_of_them() {
    let (ids, list) = shelf();
    for (category, count) in CATEGORIES.iter().zip(counts(&list)) {
        assert!(count >= 4, "{} has {count}", category.name);
        assert!(count * 4 < ids.len(), "{} has {count}", category.name);
    }
}

#[test]
fn a_mod_is_found_by_its_name_first() {
    for (typed, first) in [
        ("zoom", "zoom"),
        ("waymap", "waymap"),
        ("Jade", "jade"),
        ("right click harvest", "rightclickharvest"),
        ("rightclickharvest", "rightclickharvest"),
        ("ender io", "enderio"),
        ("enderio", "enderio"),
        ("sophis", "sophisticatedcore"),
        ("carry", "carryon"),
    ] {
        assert_eq!(
            found(typed).first().map(String::as_str),
            Some(first),
            "{typed}"
        );
    }
}

#[test]
fn a_mod_is_found_by_what_it_does_and_by_the_mod_it_is_like() {
    for (typed, wanted) in [
        ("minimap", &["waymap", "atlas", "ayynoxs_map_pack"][..]),
        ("xaero", &["waymap", "atlas"]),
        ("backpack", &["sophisticatedcore", "vastbackpacks"]),
        ("optifine", &["zoom", "dynamiclights"]),
        ("tree", &["fallingtrees", "treefall"]),
        ("tree chop", &["fallingtrees", "treefall"]),
        ("waila", &["jade"]),
        ("fps", &["dynamicfps"]),
        ("older server", &["viahorizon"]),
        ("food", &["appleskin", "farmersdelight"]),
    ] {
        let found = found(typed);
        for id in wanted {
            assert!(found.iter().any(|f| f == id), "{typed}: {found:?}");
        }
        assert!(found.len() < 60, "{typed} finds {}", found.len());
    }
}

#[test]
fn a_slip_of_the_finger_still_finds_it() {
    for (typed, wanted) in [
        ("minmap", "waymap"),
        ("applskin", "appleskin"),
        ("waypoimts", "waypoints"),
        ("farmers deligt", "farmersdelight"),
        ("sophistcated", "sophisticatedcore"),
    ] {
        let found = found(typed);
        assert!(found.iter().any(|f| f == wanted), "{typed}: {found:?}");
        assert!(found.len() < 12, "{typed} finds {}", found.len());
    }
    assert!(found("qqqq").is_empty());
    assert!(found("zoom qqqq").is_empty());
}

#[test]
fn a_slip_is_a_letter_or_two() {
    assert!(slips("minmap", "minimap"));
    assert!(slips("minnimap", "minimap"));
    assert!(slips("wayp", "waypoints"));
    assert!(!slips("map", "mop"));
    assert!(!slips("food", "wood"));
    assert!(!slips("jade", "japan"));
    assert!(!slips("zoom", ""));
}

fn named(name: &str, downloads: u64, published: &str) -> Listing {
    Listing::new(&Facts {
        id: name,
        name,
        downloads,
        published,
        ..Facts::default()
    })
}

#[test]
fn the_list_is_sorted_as_asked() {
    let mut list = [
        named("Beta", 10, "2026-11-20"),
        named("alpha", 5, "2026-11-23"),
        named("Gamma", 900, ""),
        named("Delta", 10, "2026-11-01"),
    ];
    let by = |list: &[Listing], sort| order(list, "", sort, |_, _| true);
    assert_eq!(by(&list, Sort::Popular), [2, 0, 3, 1]);
    assert_eq!(by(&list, Sort::Newest), [1, 0, 3, 2]);
    assert_eq!(by(&list, Sort::Name), [1, 0, 3, 2]);
    // One that does nothing by itself comes after the others, however many took it.
    list[2].last = true;
    assert_eq!(by(&list, Sort::Popular), [0, 3, 1, 2]);
    // Of one category alone.
    assert_eq!(order(&list, "", Sort::Popular, |i, _| i != 0), [3, 1, 2]);
}

#[test]
fn a_mod_nobody_sorted_goes_where_its_words_point() {
    let strings = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
    let place = |name: &str, about: &str, categories: &[&str], tags: &[&str]| {
        let listing = Listing::new(&Facts {
            id: "a_mod_nobody_sorted",
            name,
            about,
            categories: &strings(categories),
            tags: &strings(tags),
            ..Facts::default()
        });
        CATEGORIES[listing.categories[0]].key
    };
    assert_eq!(
        place("Big Map", "A map.", &["utility"], &["minimap"]),
        "hud"
    );
    assert_eq!(place("Crops", "More crops.", &["food"], &[]), "food");
    assert_eq!(
        place("Item Pipes", "Moves items.", &["utility"], &["pipes"]),
        "pipes"
    );
    assert_eq!(place("Ruins", "Old towers.", &["adventure"], &[]), "worlds");
    assert_eq!(place("Something", "A thing.", &["utility"], &[]), "handy");
}

#[test]
fn no_category_stands_twice_on_a_shelf_of_packs() {
    for groups in [PACK_GROUPS, SHADER_GROUPS] {
        let rows = || groups.iter().flat_map(|(_, rows)| rows.iter());
        let keys: BTreeSet<_> = rows().map(|(key, _)| key).collect();
        let names: BTreeSet<_> = rows().map(|(_, name)| name).collect();
        assert_eq!(keys.len(), rows().count());
        assert_eq!(names.len(), rows().count());
    }
}
