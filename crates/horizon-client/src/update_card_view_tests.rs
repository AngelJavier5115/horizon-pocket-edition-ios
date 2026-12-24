use super::*;
use crate::catalog_view::tests::{SCREENS, apart, atlas, batch, painted, within};
use crate::catalog_view::{density, fit};
use crate::hud::HudBatch;
use crate::update_card::tests::every_card;
use std::collections::BTreeMap;

/// Every page there is, by its title and the buttons it has.
fn pages() -> Vec<Page> {
    let mut pages = BTreeMap::new();
    for card in every_card() {
        let page = card.page().unwrap();
        pages.insert(format!("{page:?}"), page);
    }
    pages.into_values().collect()
}

fn laid(page: &Page, ui: &Ui<'_>, insets: [f32; 4]) -> Laid {
    let size = [ui.w, ui.h];
    Laid::new(page, size, insets, &|face, size, text| {
        ui.measure(face, size, text)
    })
}

/// Whatever a page says stands on its card, clear of the notch and of its buttons, and every
/// button takes a finger where it shows.
#[test]
fn every_page_fits_every_screen() {
    let (atlas, pages) = (atlas(), pages());
    for (name, pixels, insets) in SCREENS {
        let units = density(pixels[0] as f32, pixels[1] as f32);
        let insets = insets.map(|side| side / units);
        let mut batch: HudBatch = batch(pixels);
        let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit(&mut ui);
        let clear = [
            insets[0],
            insets[1],
            ui.w - insets[0] - insets[2],
            ui.h - insets[1] - insets[3],
        ];
        for page in &pages {
            let laid = laid(page, &ui, insets);
            let title = &page.title;
            assert!(
                within(laid.card, clear),
                "{name}, {title}: {:?} in {clear:?}",
                laid.card
            );
            let [x, y, w, h] = laid.card;
            let inner = [x + PAD, y + PAD, w - 2.0 * PAD, h - 2.0 * PAD];
            let mut stands: Vec<[f32; 4]> = Vec::new();
            for line in &laid.lines {
                let wide = ui.measure(line.face, line.size, &line.text);
                let rect = [line.at[0], line.at[1], wide, line.size * 1.45];
                assert!(within(rect, inner), "{name}, {title}: {line:?}");
                stands.push(rect);
            }
            stands.extend(laid.bar.map(|(rect, _)| rect));
            for (rect, choice) in &laid.choices {
                assert!(rect[2] >= 250.0 && rect[3] >= 66.0, "{name}: {choice:?}");
                let note = ui.measure(Face::Regular, NOTE_TEXT, choice.note);
                assert!(note + 16.0 <= rect[2], "{name}: {choice:?}");
                assert_eq!(laid.at(middle(*rect)), Some(choice.press));
                stands.push(*rect);
            }
            for (rect, button) in &laid.buttons {
                let label = ui.measure(Face::Semibold, BODY_TEXT, &button.label);
                assert!(rect[2] >= label + 16.0, "{name}, {title}: {button:?}");
                assert!(rect[2] >= 130.0 && rect[3] >= 66.0, "{name}: {button:?}");
                assert_eq!(laid.at(middle(*rect)), Some(button.press));
                stands.push(*rect);
            }
            for (i, one) in stands.iter().enumerate() {
                assert!(within(*one, inner), "{name}, {title}: {one:?}");
                for other in &stands[..i] {
                    assert!(apart(*one, *other), "{name}, {title}: {one:?} {other:?}");
                }
            }
            // Between the buttons, and beside the card, nothing is pressed.
            assert_eq!(laid.at([x + 1.0, y + 1.0]), None);
            assert_eq!(laid.at([0.0, 0.0]), None);
        }
    }
}

fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
    [x + w / 2.0, y + h / 2.0]
}

/// Draws the card as the game does. With `HORIZON_CATALOG_SHOTS` naming a folder, the pictures
/// are kept there to look at: each page on the smallest iPhone, and the fullest on others too.
#[test]
fn the_card_is_drawn_whole() {
    let shots = std::env::var_os("HORIZON_CATALOG_SHOTS").map(std::path::PathBuf::from);
    // One page of each title and first button: the most said wins.
    let mut titled: BTreeMap<String, Page> = BTreeMap::new();
    let said = |page: &Page| {
        let words = page.body.iter().chain(&page.steps).map(String::len);
        words.sum::<usize>() + 100 * page.buttons.iter().flatten().count()
    };
    for page in pages() {
        let first = page.buttons.first().map(|row| row[0].label.as_str());
        let key = format!("{} / {}", page.title, first.unwrap_or_default());
        if titled.get(&key).is_none_or(|kept| said(kept) < said(&page)) {
            titled.insert(key, page);
        }
    }
    let mut drawn = Vec::new();
    for (i, page) in titled.values().enumerate() {
        let full = !page.choices.is_empty() || page.steps.len() == 3;
        for (at, (name, pixels, insets)) in SCREENS.into_iter().enumerate() {
            // The others are what the fit above checks.
            if at == 0 || (full && at % 3 == 1) {
                drawn.push((format!("update-{i:02}-{name}"), page, pixels, insets));
            }
        }
    }
    for (name, page, pixels, insets) in drawn {
        crate::ui_theme::reset_atlas();
        let atlas = atlas();
        let mut batch = batch(pixels);
        let units = density(pixels[0] as f32, pixels[1] as f32);
        let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit(&mut ui);
        let fresh = crate::ui_theme::ui_generation(&atlas);
        let laid = laid(page, &ui, insets.map(|side| side / units));
        let held = page.choices.first().map(|choice| choice.press);
        draw(&mut ui, &laid, held);
        ui.finish();
        assert!(!batch.patches.is_empty(), "{name}: nothing written");
        let now = crate::ui_theme::ui_generation(&atlas);
        assert_eq!(now, fresh, "{name}: the letters ran out of room");
        let Some(shots) = &shots else {
            continue;
        };
        std::fs::create_dir_all(shots).unwrap();
        let file = shots.join(format!("{}.png", name.replace(' ', "-")));
        let mut png = png::Encoder::new(std::fs::File::create(file).unwrap(), pixels[0], pixels[1]);
        png.set_color(png::ColorType::Rgba);
        let mut png = png.write_header().unwrap();
        png.write_image_data(&painted(&batch, &atlas, pixels))
            .unwrap();
    }
}
