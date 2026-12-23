use super::*;
use crate::android_controls::{ControlStyle, PresetMeta};

const SIZE: (f32, f32) = (760.0, 350.0);

fn list(count: usize) -> TouchUi {
    let preset = |i: usize| PresetMeta {
        id: if i == 0 {
            "default".into()
        } else {
            format!("mine-{i}")
        },
        name: format!("Mine {i}"),
        description: String::new(),
        system: ControlStyle::Mcpe,
        is_default: i == 0,
    };
    let mut ui = TouchUi::default();
    ui.presets_modal_open = true;
    ui.cached_presets = (0..count).map(preset).collect();
    ui.cached_presets_style = Some(ControlStyle::Mcpe);
    ui
}
fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

/// Only the first five layouts showed, and there was no way to the others.
#[test]
fn every_layout_is_on_a_page_and_can_be_picked() {
    let settings = Settings::default();
    let mut ui = list(12);
    ui.skipped_presets = vec![Skipped {
        file: "broken.json".into(),
        why: "Why.".into(),
    }];
    let place = Place::of(SIZE, 13);
    assert!(place.pages > 1);
    let bottom = place.row(place.rows - 1);
    assert!(bottom[1] + bottom[3] <= place.turn[0][1], "over the pager");
    let mut picked = Vec::new();
    for _ in 0..place.pages {
        for i in 0..place.rows {
            match ui.press_presets(SIZE, middle(place.row(i)), &settings) {
                InGameMenuAction::SelectPreset(id) => picked.push(id),
                other => assert_eq!(other, InGameMenuAction::Close),
            }
        }
        ui.press_presets(SIZE, middle(place.turn[1]), &settings);
    }
    let all: Vec<_> = ui.cached_presets.iter().map(|p| p.id.clone()).collect();
    assert_eq!(
        picked, all,
        "each once; the file that can't be used is none"
    );
    assert_eq!(ui.presets_page, place.pages - 1, "stays on the last page");
    for _ in 0..place.pages {
        ui.press_presets(SIZE, middle(place.turn[0]), &settings);
    }
    assert_eq!(ui.presets_page, 0);
    assert!(ui.presets_modal_open);
    ui.press_presets(SIZE, middle(place.back), &settings);
    assert!(!ui.presets_modal_open);
}

#[test]
fn a_few_layouts_need_no_pages() {
    for count in 1..=3 {
        let place = Place::of(SIZE, count);
        assert_eq!(place.pages, 1);
        assert!(place.rows >= count);
    }
    // The smallest screen still shows rows, all inside the card.
    let place = Place::of((320.0, 240.0), 9);
    let bottom = place.row(place.rows - 1);
    assert!(bottom[1] + bottom[3] <= place.turn[0][1]);
}

#[test]
fn delete_asks_twice_and_the_default_has_none() {
    let settings = Settings::default();
    let mut ui = list(2);
    let place = Place::of(SIZE, 2);
    let delete = |i| middle(Place::buttons(place.row(i))[2]);
    assert_eq!(
        ui.press_presets(SIZE, delete(0), &settings),
        InGameMenuAction::SelectPreset("default".into())
    );
    assert_eq!(
        ui.press_presets(SIZE, delete(1), &settings),
        InGameMenuAction::Close
    );
    assert_eq!(
        ui.press_presets(SIZE, delete(1), &settings),
        InGameMenuAction::DeletePreset("mine-1".into())
    );
}

#[test]
fn a_reason_breaks_between_words() {
    let lines = two_lines("one two  three four", |s| s.len() <= 9);
    assert_eq!(lines, ["one two", "three four"]);
    assert_eq!(two_lines("one", |_| true), ["one", ""]);
    assert_eq!(two_lines("unbreakable", |_| false), ["unbreakable", ""]);
}
