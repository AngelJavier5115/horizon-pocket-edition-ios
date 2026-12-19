//! The version the catalog installs: the one CI checked (a pin), never a newer one nobody checked,
//! and nothing at all when the checked one is gone. A local registry, no network.
use horizon_mod_package::index::Index;
use serde_json::json;
use starling_catalog::browser::horizon::{pinned_in, Registry};
use starling_catalog::browser::{Source, GAME};
use starling_catalog::Shelf;
use std::collections::HashMap;

fn hash(letter: &str) -> String {
    letter.repeat(64)
}

/// A project of the registry's index with `versions` (version, SHA-256 letter), newest first.
fn project(id: &str, kind: &str, versions: &[(&str, &str)]) -> serde_json::Value {
    let versions: Vec<_> = versions
        .iter()
        .map(|(version, letter)| {
            json!({
                "version": version,
                "published": "2026-12-01",
                "api": "native-1/a/b",
                "game": GAME,
                "file": {
                    "name": format!("{id}-{version}.hmod"),
                    "url": format!("https://github.com/x/y/releases/download/{id}-{version}/{id}-{version}.hmod"),
                    "size": 10,
                    "sha256": hash(letter),
                }
            })
        })
        .collect();
    json!({
        "id": id,
        "kind": kind,
        "name": id.to_uppercase(),
        "summary": "A mod.",
        "license": "MIT",
        "source": "https://github.com/x/y",
        "versions": versions,
    })
}

fn index_text(projects: Vec<serde_json::Value>, revoked: serde_json::Value) -> String {
    json!({
        "schema": 1,
        "generated": "2026-12-19T00:00:00Z",
        "projects": projects,
        "revoked": revoked,
    })
    .to_string()
}

fn pins(list: &[(&str, &str)]) -> HashMap<String, String> {
    list.iter()
        .map(|(id, version)| (id.to_string(), version.to_string()))
        .collect()
}

#[test]
fn a_pinned_mod_installs_the_checked_version_though_the_registry_has_a_newer_one() {
    let text = index_text(
        vec![project(
            "zoom",
            "native-mod",
            &[("0.4.0", "a"), ("0.3.0", "b"), ("0.2.0", "c")],
        )],
        json!([]),
    );
    let index = Index::parse(&text).unwrap();
    let zoom = index.project("zoom").unwrap();
    let version = |pins: &HashMap<String, String>| {
        pinned_in(&index, zoom, pins).map(|chosen| chosen.map(|v| v.version.clone()))
    };
    assert_eq!(
        version(&pins(&[("zoom", "0.3.0")])),
        Some(Ok("0.3.0".into()))
    );
    // The newest can be the pinned one too, and an older one.
    assert_eq!(
        version(&pins(&[("zoom", "0.4.0")])),
        Some(Ok("0.4.0".into()))
    );
    assert_eq!(
        version(&pins(&[("zoom", "0.2.0")])),
        Some(Ok("0.2.0".into()))
    );
    // Not pinned: nothing is said, and the launcher's own choice (the newest) stands. Another
    // project's pin is not this one's.
    assert_eq!(version(&pins(&[])), None);
    assert_eq!(version(&pins(&[("other", "0.3.0")])), None);
}

#[test]
fn a_pinned_version_taken_down_is_refused_not_swapped_for_another() {
    let projects = || {
        vec![project(
            "zoom",
            "native-mod",
            &[("0.4.0", "a"), ("0.3.0", "b")],
        )]
    };
    // Its file named: only that version goes, and the newest stays as it was.
    let named = index_text(
        projects(),
        json!([{ "id": "zoom", "sha256": hash("b"), "reason": "It is unsafe.", "date": "2026-12-02" }]),
    );
    let index = Index::parse(&named).unwrap();
    let zoom = index.project("zoom").unwrap();
    let refused = pinned_in(&index, zoom, &pins(&[("zoom", "0.3.0")]))
        .unwrap()
        .unwrap_err();
    assert!(
        refused.contains("0.3.0 was taken down: It is unsafe."),
        "{refused}"
    );
    assert!(pinned_in(&index, zoom, &pins(&[("zoom", "0.4.0")]))
        .unwrap()
        .is_ok());
    // Every version of it (no SHA-256 in the entry).
    let all = index_text(
        projects(),
        json!([{ "id": "zoom", "reason": "Its author left.", "date": "2026-12-02" }]),
    );
    let index = Index::parse(&all).unwrap();
    let zoom = index.project("zoom").unwrap();
    for version in ["0.4.0", "0.3.0"] {
        let refused = pinned_in(&index, zoom, &pins(&[("zoom", version)]))
            .unwrap()
            .unwrap_err();
        assert!(
            refused.contains("was taken down: Its author left."),
            "{refused}"
        );
    }
}

#[test]
fn a_pinned_version_the_registry_no_longer_has_is_refused_not_swapped_for_another() {
    let text = index_text(
        vec![project(
            "zoom",
            "native-mod",
            &[("0.4.0", "a"), ("0.3.0", "b")],
        )],
        json!([]),
    );
    let index = Index::parse(&text).unwrap();
    let zoom = index.project("zoom").unwrap();
    let refused = pinned_in(&index, zoom, &pins(&[("zoom", "0.2.0")]))
        .unwrap()
        .unwrap_err();
    assert!(
        refused.contains("ZOOM 0.2.0 is no longer in the registry"),
        "{refused}"
    );
    // A version made for another game is no version this game installs.
    let mut other_game = index.clone();
    other_game.projects[0].versions[1].game = "1.0".into();
    let zoom = other_game.project("zoom").unwrap();
    assert!(pinned_in(&other_game, zoom, &pins(&[("zoom", "0.3.0")]))
        .unwrap()
        .is_err());
}

/// The whole of it, through the shelf and an install: a local registry, as `HORIZON_MOD_INDEX`
/// names one. One test, as the lists the catalog is given count once a run.
#[test]
fn the_mods_shelf_offers_only_what_can_be_installed_in_its_checked_version() {
    let projects = vec![
        // Newer than its checked version: on the shelf.
        project("zoom", "native-mod", &[("0.4.0", "a"), ("0.3.0", "b")]),
        // Its checked version taken down, though the newest is not: off the shelf.
        project("taken", "native-mod", &[("0.4.0", "a"), ("0.3.0", "b")]),
        // Its checked version gone from the registry: off the shelf.
        project("gone", "native-mod", &[("0.4.0", "a")]),
        // On the list of what a build takes, with no version named (an older list): its newest.
        project("free", "native-mod", &[("0.4.0", "a")]),
        // Not on that list: not a mod a build takes.
        project("other", "native-mod", &[("0.4.0", "a")]),
        // A content mod is pinned the same way.
        project("lights", "mod", &[("2.0.0", "a"), ("1.0.0", "b")]),
        project("dark", "mod", &[("2.0.0", "a"), ("1.0.0", "b")]),
    ];
    let revoked = json!([
        { "id": "taken", "sha256": hash("b"), "reason": "Unsafe.", "date": "2026-12-02" },
        { "id": "dark", "sha256": hash("b"), "reason": "Unsafe.", "date": "2026-12-02" },
    ]);
    let dir = std::env::temp_dir().join(format!("starling-catalog-pins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("index.json");
    std::fs::write(&file, index_text(projects, revoked)).unwrap();
    std::env::set_var("HORIZON_MOD_INDEX", &file);
    starling_catalog::set_game_home(dir.clone());
    starling_catalog::only_native_mods(
        ["zoom", "taken", "gone", "free"]
            .iter()
            .map(|id| id.to_string()),
    );
    starling_catalog::pin_versions(
        [
            ("zoom", "0.3.0"),
            ("taken", "0.3.0"),
            ("gone", "0.2.0"),
            ("lights", "1.0.0"),
            ("dark", "1.0.0"),
        ]
        .iter()
        .map(|(id, version)| (id.to_string(), version.to_string())),
    );

    let mut found = Vec::new();
    // Pages of two, as a long list comes: none is repeated, none skipped.
    for offset in (0..20).step_by(2) {
        let page = starling_catalog::search(Shelf::Mods, "", false, offset, 2).unwrap();
        if page.is_empty() {
            break;
        }
        found.extend(page);
    }
    let mut ids: Vec<&str> = found.iter().map(|p| p.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["free", "lights", "zoom"]);
    let row = |id: &str| found.iter().find(|p| p.id == id).unwrap();
    assert_eq!(starling_catalog::pinned_version(row("zoom")), Some("0.3.0"));
    assert_eq!(
        starling_catalog::pinned_version(row("lights")),
        Some("1.0.0")
    );
    assert_eq!(starling_catalog::pinned_version(row("free")), None);

    // Asked for anyway (a row on screen from before), an install of what is gone or taken down
    // says so and takes no other version.
    for id in ["taken", "gone", "dark"] {
        let project = Registry.project(id).unwrap();
        let refused = starling_catalog::install(&project, false, &dir, &|_, _| {}).unwrap_err();
        assert!(
            refused.contains("was taken down") || refused.contains("no longer in the registry"),
            "{id}: {refused}"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
