use super::*;
use crate::hud::{GuiScale, HudAtlas, HudBatch, Rect};

/// Screens an iPhone or iPad has, in pixels, with how far the notch, the Dynamic Island and the
/// home bar reach in from the left, top, right and bottom.
pub(crate) const SCREENS: [(&str, [u32; 2], [f32; 4]); 8] = [
    ("iPhone SE", [1334, 750], [0.0; 4]),
    ("iPhone 13 mini", [2340, 1080], [150.0, 0.0, 150.0, 63.0]),
    ("iPhone 15 Pro", [2556, 1179], [177.0, 0.0, 177.0, 63.0]),
    ("iPhone 13 Pro Max", [2778, 1284], [141.0, 0.0, 141.0, 63.0]),
    ("iPhone 17 Pro", [2622, 1206], [186.0, 0.0, 186.0, 63.0]),
    ("iPad mini", [2266, 1488], [0.0, 48.0, 0.0, 40.0]),
    ("iPad Pro 13", [2752, 2064], [0.0, 48.0, 0.0, 40.0]),
    (
        "iPhone 15 Pro upright",
        [1179, 2556],
        [0.0, 177.0, 0.0, 102.0],
    ),
];

fn layout(pixels: [u32; 2], insets: [f32; 4], foot: bool) -> Layout {
    let size = pixels.map(|side| side as f32);
    let units = density(size[0], size[1]);
    Layout::new(
        size.map(|side| side / units),
        insets.map(|side| side / units),
        foot,
    )
}

pub(crate) fn apart(a: [f32; 4], b: [f32; 4]) -> bool {
    let gone = |i: usize| a[i] + a[i + 2] <= b[i] + 0.01 || b[i] + b[i + 2] <= a[i] + 0.01;
    gone(0) || gone(1)
}

/// To a unit: what is drawn stands on whole pixels, and a pixel is a unit at the most.
pub(crate) fn within(inner: [f32; 4], outer: [f32; 4]) -> bool {
    (0..2).all(|i| {
        inner[i] >= outer[i] - 1.0 && inner[i] + inner[i + 2] <= outer[i] + outer[i + 2] + 1.0
    })
}

#[test]
fn everything_stands_clear_of_the_notch_and_of_each_other() {
    for (name, pixels, insets) in SCREENS {
        for foot in [false, true] {
            let layout = layout(pixels, insets, foot);
            let units = density(pixels[0] as f32, pixels[1] as f32);
            let clear = [
                insets[0] / units,
                insets[1] / units,
                (pixels[0] as f32 - insets[0] - insets[2]) / units,
                (pixels[1] as f32 - insets[1] - insets[3]) / units,
            ];
            let mut parts = vec![layout.side(), layout.list()];
            parts.extend(layout.foot(false));
            for (i, part) in parts.iter().enumerate() {
                assert!(within(*part, clear), "{name}: {part:?} in {clear:?}");
                for other in &parts[..i] {
                    assert!(apart(*part, *other), "{name}: {part:?} {other:?}");
                }
            }
            assert!(within(layout.page(), clear), "{name}");
        }
    }
}

/// A screen on its side shows two columns, and every screen at least six cards at once, the last
/// ones in part.
#[test]
fn a_screen_shows_many_cards() {
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, false);
        let upright = pixels[0] < pixels[1];
        assert_eq!(layout.columns(), if upright { 1 } else { 2 }, "{name}");
        let shown = layout.shown(0.0, 0.0, 200).len();
        assert!(shown >= 6, "{name} shows {shown}");
    }
}

#[test]
fn the_cards_fill_the_list_and_keep_apart() {
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, false);
        let [x, _, w, view] = layout.list();
        let cards: Vec<_> = (0..12).map(|at| layout.card(at, 0.0)).collect();
        for (i, card) in cards.iter().enumerate() {
            assert!(card[0] >= x - 0.01 && card[0] + card[2] <= x + w + 0.01);
            assert!(
                cards[..i].iter().all(|other| apart(*card, *other)),
                "{name}"
            );
        }
        // Scrolled to its end, the last card and the line after it show whole.
        let most = layout.content_h(31) - view;
        let [_, y, _, h] = layout.end(31, most);
        assert!(y + h <= layout.list()[1] + view + 0.01, "{name}");
        let [_, last, _, _] = layout.card(30, most);
        assert!(last + CARD_H <= y, "{name}");
        // And those that show are the ones said to.
        let shown = layout.shown(most, 0.0, 31);
        assert_eq!(shown.end, 31);
        for at in 0..31 {
            let [_, y, _, h] = layout.card(at, most);
            let top = layout.list()[1];
            let seen = y + h > top && y < top + view;
            assert!(!seen || shown.contains(&at), "{name}: {at}");
        }
    }
}

/// An atlas whose region for letters and pictures is as large as the game's.
pub(crate) fn atlas() -> HudAtlas {
    let mut atlas = HudAtlas::boot();
    (atlas.width, atlas.height) = (2048, 2048);
    atlas.sprites.insert(
        "horizon/ui-text".into(),
        Rect {
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 0.5,
            w: 2048,
            h: 1024,
        },
    );
    atlas
}

pub(crate) fn batch(pixels: [u32; 2]) -> HudBatch {
    HudBatch::new(
        pixels,
        GuiScale {
            requested: 0,
            unicode: false,
        },
    )
}

/// The units everything drawn in `batch` takes: x, y, width, height.
fn drawn_in(batch: &HudBatch) -> [f32; 4] {
    // As `fit` counts them: a batch is a whole number of its own units, a little over the screen.
    let units = batch.scale / density(batch.width * batch.scale, batch.height * batch.scale);
    let mut ends = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for vertex in &batch.vertices {
        let at = vertex.pos.map(|side| side * units);
        ends = [
            ends[0].min(at[0]),
            ends[1].min(at[1]),
            ends[2].max(at[0]),
            ends[3].max(at[1]),
        ];
    }
    [ends[0], ends[1], ends[2] - ends[0], ends[3] - ends[1]]
}

const LONG: &str = "Sophisticated Backpacks and Storage for the Whole Family";

/// Whatever a card says stays on it, and its button is where it takes a finger.
#[test]
fn a_cards_words_stay_on_it() {
    let atlas = atlas();
    let joined = LONG.replace(' ', "");
    let plate = (color::ACCENT, color::ON_ACCENT);
    let tags = [
        ("OLDER \u{b7} 30-60 MIN", plate.0, plate.1),
        ("NO EFFECT YET", plate.0, plate.1),
    ];
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, false);
        let rect = layout.card(0, 0.0);
        for (title, about) in [("Zoom", ""), (LONG, LONG), (joined.as_str(), LONG)] {
            let mut batch = batch(pixels);
            let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
            fit(&mut ui);
            let button = draw_card(
                &mut ui,
                rect,
                &Card {
                    title,
                    tags: &tags,
                    meta: &[
                        "by Somebody With A Name \u{b7} 120K downloads",
                        "120K downloads",
                    ],
                    about: &format!("{about} {about} {about}"),
                    caution: false,
                    button: CardButton::Add("Install"),
                },
            );
            ui.finish();
            let drawn = drawn_in(&batch);
            assert!(within(drawn, rect), "{name}: {drawn:?} in {rect:?}");
            let button = button.unwrap();
            assert!(within(button, rect), "{name}: {button:?}");
            assert!(button[2] >= 70.0 && button[3] >= 70.0, "{name}");
        }
    }
}

/// What a mod does is said whole: none of the Mods shelf's lines is cut short on any screen.
#[test]
fn every_mods_line_is_read_whole() {
    let atlas = atlas();
    let mut cut = std::collections::BTreeSet::new();
    for (name, pixels, insets) in SCREENS {
        let [_, _, w, _] = layout(pixels, insets, false).card(0, 0.0);
        let mut batch = batch(pixels);
        let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit(&mut ui);
        for about in crate::catalog_shelves::abouts() {
            let room = w - 2.0 * CARD_IN;
            if wrapped(&ui, Face::Regular, SMALL_TEXT, room, about).len() > 2 {
                cut.insert((about, name));
            }
        }
        ui.finish();
    }
    assert!(cut.is_empty(), "{cut:#?}");
}

/// The top bar's parts keep apart, on the narrowest screen too, and each is as large as a finger.
#[test]
fn the_top_bar_has_room_for_all_of_it() {
    let atlas = atlas();
    let shelves = ["Mods", "Resource packs", "Shader packs"];
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, false);
        let mut batch = batch(pixels);
        let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit(&mut ui);
        let search = Search {
            text: "a search that goes on and on and on and on and on and on and on",
            hint: "",
            typing: true,
        };
        let head = draw_head(&mut ui, &layout, &shelves, 1, search);
        let choices = [
            ("Other versions", true),
            ("Popular", true),
            ("Newest", false),
            ("Updated", false),
        ];
        let chosen = draw_sub(&mut ui, &layout, "Vanilla-like", "24 packs", &choices);
        ui.finish();
        let mut parts = head.shelves.clone();
        parts.extend([head.search, head.close]);
        for (i, part) in parts.iter().enumerate() {
            assert!(part[2] >= 60.0 && part[3] >= 60.0, "{name}: {part:?}");
            assert!(part[0] >= layout.area[0] - 0.1, "{name}: {part:?}");
            assert!(
                part[0] + part[2] <= layout.area[2] + 0.1,
                "{name}: {part:?}"
            );
            for other in &parts[..i] {
                assert!(apart(*part, *other), "{name}: {part:?} {other:?}");
            }
        }
        assert!(within(head.clear.unwrap(), head.search), "{name}");
        let [x, top, _, _] = layout.list();
        for part in &chosen {
            assert!(part[0] >= x, "{name}: {part:?}");
            assert!(part[1] + part[3] <= top + 0.1, "{name}: {part:?}");
            assert!(parts.iter().all(|other| apart(*part, *other)), "{name}");
        }
    }
}

/// The categories take a finger only where they show, and all of them can be scrolled to.
#[test]
fn every_category_can_be_reached() {
    let atlas = atlas();
    let mut rows = vec![SideRow::Title("CATEGORIES")];
    rows.extend(
        crate::catalog_shelves::CATEGORIES
            .iter()
            .map(|c| SideRow::Row {
                name: c.name,
                count: Some(42),
                picked: false,
            }),
    );
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, false);
        let side = layout.side();
        let most = (side_h(&rows) - side[3]).max(0.0);
        let mut reached = std::collections::BTreeSet::new();
        for scrolled in [0.0, most / 2.0, most] {
            let mut batch = batch(pixels);
            let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
            fit(&mut ui);
            for (at, rect) in draw_side(&mut ui, &layout, &rows, scrolled) {
                assert!(within(rect, side), "{name}: {rect:?}");
                if rect[3] >= SIDE_ROW_H - 0.1 {
                    reached.insert(at);
                }
            }
            ui.finish();
        }
        assert_eq!(reached.len(), rows.len() - 1, "{name}");
    }
}

/// What `batch` looks like, `pixels` large: only what this screen draws, squares of the atlas.
pub(crate) fn painted(batch: &HudBatch, atlas: &HudAtlas, [w, h]: [u32; 2]) -> Vec<u8> {
    let (atlas_w, atlas_h) = (atlas.width as usize, atlas.height as usize);
    let mut texels = vec![0u8; atlas_w * atlas_h * 4];
    // Under the letters: the white square flat colours are taken from.
    texels[atlas_w * (atlas_h / 2) * 4..].fill(255);
    for patch in &batch.patches {
        for row in 0..patch.height as usize {
            let line = patch.width as usize * 4;
            let to = ((patch.y as usize + row) * atlas_w + patch.x as usize) * 4;
            texels[to..to + line].copy_from_slice(&patch.rgba[row * line..][..line]);
        }
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    out.chunks_exact_mut(4).for_each(|pixel| pixel[3] = 255);
    for quad in batch.vertices.chunks_exact(6) {
        let (from, to) = (&quad[0], &quad[2]);
        let [x0, y0, x1, y1] = [from.pos[0], from.pos[1], to.pos[0], to.pos[1]]
            .map(|side| (side * batch.scale).round());
        let ink = [0, 8, 16, 24].map(|shift| (from.color >> shift & 255) as f32 / 255.0);
        for y in y0.max(0.0) as u32..(y1.max(0.0) as u32).min(h) {
            let v = (y as f32 + 0.5 - y0) / (y1 - y0);
            let v = from.uv[1] + (to.uv[1] - from.uv[1]) * v;
            for x in x0.max(0.0) as u32..(x1.max(0.0) as u32).min(w) {
                let u = (x as f32 + 0.5 - x0) / (x1 - x0);
                let u = from.uv[0] + (to.uv[0] - from.uv[0]) * u;
                let at = (v * atlas_h as f32) as usize * atlas_w + (u * atlas_w as f32) as usize;
                let texel = &texels[at * 4..][..4];
                let alpha = ink[3] * f32::from(texel[3]) / 255.0;
                let pixel = &mut out[((y * w + x) * 4) as usize..][..3];
                for (old, (ink, texel)) in pixel.iter_mut().zip(ink.iter().zip(texel)) {
                    let new = ink * f32::from(*texel);
                    *old = (f32::from(*old) * (1.0 - alpha) + new * alpha).round() as u8;
                }
            }
        }
    }
    out
}

/// Draws the Mods shelf as the game does, with what is really on it. With `HORIZON_CATALOG_SHOTS`
/// naming a folder, the pictures are kept there to look at.
#[test]
fn the_screen_is_drawn_whole() {
    use crate::catalog_shelves::{CATEGORIES, shelved};
    let shots = std::env::var_os("HORIZON_CATALOG_SHOTS").map(std::path::PathBuf::from);
    let picks = [
        ("waymap", "Waymap", "NATIVE", "12K downloads"),
        ("coords_hud", "Coordinates HUD", "NATIVE", "8K downloads"),
        ("appleskin", "AppleSkin", "NATIVE", "6K downloads"),
        ("jade", "Jade", "NATIVE", "4K downloads"),
        ("zoom", "Zoom", "NATIVE", "31K downloads"),
        (
            "sophisticatedcore",
            "Sophisticated Core",
            "CONTENT",
            "21K downloads",
        ),
        ("durability", "Durability HUD", "NATIVE", "900 downloads"),
        ("statuseffectbars", "", "NATIVE", "310 downloads"),
    ];
    for (name, pixels, insets) in SCREENS {
        let layout = layout(pixels, insets, true);
        // Nothing written yet, as after a reload, so that `painted` finds all of it among the
        // batch's patches.
        crate::ui_theme::reset_atlas();
        let atlas = atlas();
        let mut batch = batch(pixels);
        let mut ui = Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit(&mut ui);
        let fresh = crate::ui_theme::ui_generation(&atlas);
        ui.fill(0.0, 0.0, layout.size[0], layout.size[1], color::bg());
        let row = |name, count, picked| SideRow::Row {
            name,
            count: Some(count),
            picked,
        };
        let mut rows = vec![row("All mods", 231, false), row("Installed", 7, false)];
        rows.push(SideRow::Title("CATEGORIES"));
        rows.extend((CATEGORIES.iter().enumerate()).map(|(i, c)| row(c.name, 24, i == 0)));
        draw_side(&mut ui, &layout, &rows, 0.0);
        for at in layout.shown(0.0, layout.below(), picks.len()) {
            let (id, own, kind, took) = picks[at];
            let line = shelved(id).unwrap();
            let native = (kind, color::ACCENT, color::ON_ACCENT);
            let content = (kind, color::SUCCESS, color::ON_ACCENT);
            let unfinished = ("UNFINISHED", color::hover(), color::muted());
            let one = [if kind == "NATIVE" { native } else { content }];
            let two = [content, unfinished];
            let rect = layout.card(at, 0.0);
            draw_card(
                &mut ui,
                rect,
                &Card {
                    title: line.name.unwrap_or(own),
                    tags: if at == 5 { &two } else { &one },
                    meta: &[&format!("by Someone \u{b7} {took}"), took],
                    about: line.about.unwrap_or("What the registry says of it."),
                    caution: false,
                    button: match at {
                        1 => CardButton::Done("Installed"),
                        2 => CardButton::Wait("Installing"),
                        _ => CardButton::Add("Install"),
                    },
                },
            );
            let [x, y, w, h] = card_picture(rect);
            ui.rounded(x, y, w, h, 18.0, color::hex(0x3B7DD8, 255));
        }
        let search = Search {
            text: "",
            hint: "Search all mods",
            typing: false,
        };
        let shelves = ["Mods", "Resource packs", "Shader packs"];
        let head = draw_head(&mut ui, &layout, &shelves, 0, search);
        let choices = [("Popular", true), ("Newest", false), ("A to Z", false)];
        draw_sub(&mut ui, &layout, "Maps & HUD", "24 mods", &choices);
        draw_thumb(&mut ui, layout.list(), layout.content_h(24), 0.0);
        let said = Foot::Said {
            text: "Waymap is added. Build now to play it, or add more mods first.",
            failed: false,
            next: Some("Build now"),
        };
        let foot = draw_foot(&mut ui, &layout, false, said);
        ui.finish();
        let mut icons = art::Ui::new(&atlas, &mut batch, (-1.0, -1.0));
        fit_art(&mut icons);
        draw_head_icons(&mut icons, &head);
        draw_foot_icons(&mut icons, &foot);
        icons.finish();
        assert!(!batch.patches.is_empty(), "{name}: nothing written");
        // One screen's letters have room beside each other: nothing is written twice a frame.
        let now = crate::ui_theme::ui_generation(&atlas);
        assert_eq!(now, fresh, "{name}: the letters ran out of room");
        assert_eq!(batch.vertices.len() % 6, 0);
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
