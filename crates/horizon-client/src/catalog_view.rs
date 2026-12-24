//! Horizon PE: how the Catalog's screen is laid out and drawn.
//!
//! The kinds of things to look for and one search box stand along the top. Down the left side are
//! the categories, each with how many it has, and beside them the list as cards: two columns
//! where there is room, so a phone shows six where it showed three. What the cards say and do
//! is the screen's own (`game/starling/mod_catalog.rs`, which only a phone compiles); here is
//! what a desktop's tests can check.
//!
//! Distances are in the screen's units: 700 of them are a landscape phone's short side
//! ([`density`]), so a finger's target (44 points) is about 70.
use crate::android_control_theme::{self as art, Icon};
use crate::ui_theme::{Face, Ui, color};
use std::ops::Range;

pub const MARGIN: f32 = 16.0;
/// The bar along the top, and the list's own line under it.
pub const HEAD_H: f32 = 88.0;
const SUB_H: f32 = 62.0;
const BAR_H: f32 = 64.0;
/// The categories' column, and the space between it and the list.
const SIDE_W: f32 = 264.0;
const SIDE_GAP: f32 = 16.0;
const SIDE_ROW_H: f32 = 60.0;
const SIDE_TITLE_H: f32 = 46.0;
/// A card, the space around it, and the least width two of them share a line at.
pub const CARD_H: f32 = 166.0;
const GAP: f32 = 12.0;
const CARD_LEAST: f32 = 455.0;
const CARD_IN: f32 = 14.0;
const PICTURE: f32 = 80.0;
const CARD_BUTTON: [f32; 2] = [118.0, 50.0];
/// The line at the end of the list, and what is under the list while there is something to say.
pub const END_H: f32 = 96.0;
pub const FOOT_H: f32 = 88.0;

/// Text sizes: only these, as each letter of each size takes room among the screen's pictures.
pub const HEADING_TEXT: f32 = 28.0;
pub const TITLE_TEXT: f32 = 25.0;
pub const BODY_TEXT: f32 = 21.0;
const SMALL_TEXT: f32 = 20.0;
const TAG_TEXT: f32 = 15.0;
/// The lines they stand on.
pub const BODY_LINE: f32 = 31.0;
const SMALL_LINE: f32 = 28.0;
pub const TAG_H: f32 = 26.0;

/// The screen's scale for a window of `w` x `h` pixels. A tablet is held as near as a phone and
/// shows more, not the same things larger; upright, the width decides.
pub fn density(w: f32, h: f32) -> f32 {
    let units = if w < h {
        [900.0, 700.0]
    } else if w < h * 1.65 {
        [1320.0, 820.0]
    } else {
        [1040.0, 700.0]
    };
    (w / units[0]).min(h / units[1]).clamp(1.0, 4.0)
}

/// Sets `ui` to this screen's scale.
pub fn fit(ui: &mut Ui<'_>) {
    let pixels = [ui.w * ui.density, ui.h * ui.density];
    ui.density = density(pixels[0], pixels[1]);
    [ui.w, ui.h] = pixels.map(|side| side / ui.density);
}

/// [`fit`] for the toolkit that draws pictures and icons.
pub fn fit_art(ui: &mut art::Ui<'_>) {
    let pixels = [ui.w * ui.density, ui.h * ui.density];
    ui.density = density(pixels[0], pixels[1]);
    [ui.w, ui.h] = pixels.map(|side| side / ui.density);
}

/// Where everything stands: rectangles are x, y, width, height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The whole screen, and the part clear of the notch: left, top, right, bottom.
    pub size: [f32; 2],
    pub area: [f32; 4],
    /// Something is said under the list.
    foot: bool,
}

impl Layout {
    /// `insets`: how far the notch reaches in from the left, top, right and bottom.
    pub fn new(size: [f32; 2], insets: [f32; 4], foot: bool) -> Self {
        let [left, top, right, bottom] = insets;
        Self {
            size,
            area: [
                left + MARGIN,
                top,
                size[0] - right - MARGIN,
                size[1] - bottom,
            ],
            foot,
        }
    }

    /// Where the list's lower end is.
    fn bottom(&self) -> f32 {
        self.area[3] - if self.foot { FOOT_H } else { 0.0 }
    }

    /// The categories' column.
    pub fn side(&self) -> [f32; 4] {
        let [left, top, _, bottom] = self.area;
        [left, top + HEAD_H, SIDE_W, bottom - top - HEAD_H]
    }

    /// The list.
    pub fn list(&self) -> [f32; 4] {
        let [left, top, right, _] = self.area;
        let x = left + SIDE_W + SIDE_GAP;
        let y = top + HEAD_H + SUB_H;
        [x, y, right - x, self.bottom() - y]
    }

    /// A mod's own page, which has the whole width.
    pub fn page(&self) -> [f32; 4] {
        let [left, top, right, _] = self.area;
        let y = top + HEAD_H;
        [left, y, right - left, self.bottom() - y]
    }

    /// Where what an install says stands, under the list or (`page`) a mod's own page, while it
    /// says something.
    pub fn foot(&self, page: bool) -> Option<[f32; 4]> {
        let [x, _, w, _] = if page { self.page() } else { self.list() };
        self.foot
            .then(|| [x, self.bottom() + 8.0, w, FOOT_H - 8.0 - MARGIN])
    }

    /// How far the screen goes on below the list: what is scrolled shows there too.
    pub fn below(&self) -> f32 {
        self.size[1] - self.bottom()
    }

    /// How many cards stand side by side.
    pub fn columns(&self) -> usize {
        let [_, _, w, _] = self.list();
        (((w + GAP) / (CARD_LEAST + GAP)) as usize).max(1)
    }

    /// The card at place `at` of the list, scrolled by `scrolled`.
    pub fn card(&self, at: usize, scrolled: f32) -> [f32; 4] {
        let [x, y, w, _] = self.list();
        let columns = self.columns();
        let width = (w + GAP) / columns as f32 - GAP;
        let (row, column) = ((at / columns) as f32, (at % columns) as f32);
        [
            x + column * (width + GAP),
            y + row * (CARD_H + GAP) - scrolled,
            width,
            CARD_H,
        ]
    }

    /// How tall `count` cards are, without the line at the end.
    fn cards_h(&self, count: usize) -> f32 {
        count.div_ceil(self.columns()) as f32 * (CARD_H + GAP)
    }

    /// How tall the list of `count` cards is.
    pub fn content_h(&self, count: usize) -> f32 {
        self.cards_h(count) + END_H
    }

    /// The line after `count` cards.
    pub fn end(&self, count: usize, scrolled: f32) -> [f32; 4] {
        let [x, y, w, _] = self.list();
        [x, y + self.cards_h(count) - scrolled, w, END_H]
    }

    /// The places of the `count` cards that show, and of those within `ahead` below them.
    pub fn shown(&self, scrolled: f32, ahead: f32, count: usize) -> Range<usize> {
        let [_, _, _, view] = self.list();
        let (columns, line) = (self.columns(), CARD_H + GAP);
        let first = (scrolled / line).floor().max(0.0) as usize * columns;
        let end = ((scrolled + view + ahead) / line).ceil().max(0.0) as usize * columns;
        first.min(count)..end.min(count)
    }
}

/// The part of `rect` between `top` and `bottom`, if any: a button half under what is above the
/// list takes a finger only where it shows.
pub fn shown_part(rect: [f32; 4], top: f32, bottom: f32) -> Option<[f32; 4]> {
    let y0 = rect[1].max(top);
    let y1 = (rect[1] + rect[3]).min(bottom);
    (y1 > y0).then_some([rect[0], y0, rect[2], y1 - y0])
}

/// `text` in lines of at most `width`.
pub fn wrapped(ui: &Ui<'_>, face: Face, size: f32, width: f32, text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && ui.measure(face, size, &next) > width {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    lines.push(line);
    lines
}

/// `text` on one line that fits `width`, cut with dots if it must be.
pub fn fitted(ui: &Ui<'_>, face: Face, size: f32, width: f32, text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if ui.measure(face, size, &text) <= width {
        return text;
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let cut = format!("{}...", chars.iter().collect::<String>().trim_end());
        if ui.measure(face, size, &cut) <= width {
            return cut;
        }
    }
    String::new()
}

/// `text` in at most `most` lines that fit `width`, the last cut with dots if it must be.
pub fn fitted_lines(
    ui: &Ui<'_>,
    face: Face,
    size: f32,
    width: f32,
    most: usize,
    text: &str,
) -> Vec<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut lines = wrapped(ui, face, size, width, &text);
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(rest);
    }
    lines
        .iter()
        .map(|line| fitted(ui, face, size, width, line))
        .collect()
}

/// `text` in the middle of `rect`.
pub fn label(ui: &mut Ui<'_>, rect: [f32; 4], size: f32, ink: u32, text: &str) {
    let width = ui.measure(Face::Semibold, size, text);
    let x = rect[0] + (rect[2] - width) / 2.0;
    ui.text_line(Face::Semibold, size, rect[3], x, rect[1], ink, text);
}

/// A button's plate with round ends, and its words.
pub fn pill(ui: &mut Ui<'_>, rect: [f32; 4], fill: u32, ink: u32, text: &str) {
    ui.rounded(rect[0], rect[1], rect[2], rect[3], rect[3] / 2.0, fill);
    label(ui, rect, BODY_TEXT, ink, text);
}

/// How wide a button of `text` is.
pub fn pill_w(ui: &Ui<'_>, text: &str) -> f32 {
    ui.measure(Face::Semibold, BODY_TEXT, text) + 40.0
}

fn tag_w(ui: &Ui<'_>, text: &str) -> f32 {
    ui.measure(Face::Semibold, TAG_TEXT, text) + 16.0
}

/// A tag's plate at (`x`, `y`) with `text` on it; how wide it is.
pub fn tag(ui: &mut Ui<'_>, x: f32, y: f32, (text, fill, ink): (&str, u32, u32)) -> f32 {
    let width = tag_w(ui, text);
    ui.rounded(x, y, width, TAG_H, 7.0, fill);
    ui.text_line(Face::Semibold, TAG_TEXT, TAG_H, x + 8.0, y, ink, text);
    width
}

/// The search box as it is now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search<'a> {
    pub text: &'a str,
    /// What it says while it is empty.
    pub hint: &'a str,
    /// The keyboard types in it.
    pub typing: bool,
}

/// Where the parts of the top bar were drawn.
#[derive(Clone, Debug, Default)]
pub struct Head {
    pub shelves: Vec<[f32; 4]>,
    pub search: [f32; 4],
    /// The cross that empties the search box, while there is something in it.
    pub clear: Option<[f32; 4]>,
    pub close: [f32; 4],
}

/// The bar along the top: the shelves with the one that is open, the search box, and Close. Its
/// icons are [`draw_head_icons`]'s.
pub fn draw_head(
    ui: &mut Ui<'_>,
    layout: &Layout,
    shelves: &[&str],
    open: usize,
    search: Search<'_>,
) -> Head {
    let [left, top, right, _] = layout.area;
    let [w, _] = layout.size;
    ui.fill(0.0, 0.0, w, top + HEAD_H, color::bg());
    let y = top + 12.0;
    let mut head = Head {
        close: [right - BAR_H, y, BAR_H, BAR_H],
        ..Head::default()
    };
    let text = BODY_TEXT;
    let widths: Vec<f32> = shelves
        .iter()
        .map(|name| ui.measure(Face::Semibold, text, name) + 36.0)
        .collect();
    let bar = widths.iter().sum::<f32>() + 8.0;
    ui.rounded(left, y, bar, BAR_H, BAR_H / 2.0, color::raised());
    let mut x = left + 4.0;
    for (i, (name, width)) in shelves.iter().zip(widths).enumerate() {
        let plate = [x, y + 4.0, width, BAR_H - 8.0];
        if i == open {
            pill(ui, plate, color::text(), color::bg(), name);
        } else {
            label(ui, plate, text, color::MUTED, name);
        }
        // All of the bar's height takes the finger.
        head.shelves.push([x, y - 6.0, width, BAR_H + 12.0]);
        x += width;
    }

    let x = left + bar + GAP;
    head.search = [x, y, (head.close[0] - GAP - x).max(120.0), BAR_H];
    let [x, y, w, h] = head.search;
    ui.rounded(x, y, w, h, h / 2.0, color::raised());
    if search.typing {
        ui.border(x, y, w, h, h / 2.0, color::ACCENT);
    }
    let clear = !search.text.is_empty();
    if clear {
        head.clear = Some([x + w - BAR_H, y, BAR_H, h]);
    }
    let (words, ink) = if search.text.is_empty() && !search.typing {
        (search.hint, color::muted())
    } else {
        (search.text, color::text())
    };
    let room = w - 58.0 - if clear { BAR_H } else { 20.0 };
    let words = fitted(ui, Face::Regular, BODY_TEXT, room, words);
    let end = ui.text_line(Face::Regular, BODY_TEXT, h, x + 58.0, y, ink, &words);
    if search.typing {
        ui.fill(x + 59.0 + end, y + 16.0, 2.0, h - 32.0, color::ACCENT);
    }
    let [x, y, w, h] = head.close;
    ui.rounded(x, y, w, h, h / 2.0, color::raised());
    head
}

/// The top bar's magnifying glass and crosses.
pub fn draw_head_icons(ui: &mut art::Ui<'_>, head: &Head) {
    let [x, y, _, h] = head.search;
    ui.icon(
        Icon::Search,
        x + 22.0,
        y + (h - 24.0) / 2.0,
        24.0,
        color::muted(),
    );
    let mut cross = |[x, y, w, h]: [f32; 4], size: f32, ink: u32| {
        let at = [x + (w - size) / 2.0, y + (h - size) / 2.0];
        ui.icon(Icon::Close, at[0], at[1], size, ink);
    };
    cross(head.close, 26.0, color::text());
    if let Some(clear) = head.clear {
        cross(clear, 20.0, color::MUTED);
    }
}

/// What stands in the categories' column.
#[derive(Clone, Copy, Debug)]
pub enum SideRow<'a> {
    Title(&'a str),
    Row {
        name: &'a str,
        /// How many the list has of it, when that is known.
        count: Option<usize>,
        picked: bool,
    },
}

impl SideRow<'_> {
    fn height(&self) -> f32 {
        match self {
            SideRow::Title(_) => SIDE_TITLE_H,
            SideRow::Row { .. } => SIDE_ROW_H,
        }
    }
}

/// How tall `rows` are, with some space after the last.
pub fn side_h(rows: &[SideRow<'_>]) -> f32 {
    rows.iter().map(SideRow::height).sum::<f32>() + MARGIN
}

/// The categories' column, scrolled by `scrolled`. The rows that show, by their place in `rows`,
/// and where they take a finger. Drawn before the top bar, which covers what goes under it.
pub fn draw_side(
    ui: &mut Ui<'_>,
    layout: &Layout,
    rows: &[SideRow<'_>],
    scrolled: f32,
) -> Vec<(usize, [f32; 4])> {
    let [x, top, w, h] = layout.side();
    let mut shown = Vec::new();
    let mut y = top - scrolled;
    for (i, row) in rows.iter().enumerate() {
        let (at, tall) = (y, row.height());
        y += tall;
        if at + tall <= top || at >= layout.size[1] {
            continue;
        }
        match *row {
            SideRow::Title(name) => {
                let line = tall - 14.0;
                ui.text_line(
                    Face::Semibold,
                    SMALL_TEXT,
                    line,
                    x + MARGIN,
                    at + 12.0,
                    color::muted(),
                    name,
                );
            }
            SideRow::Row {
                name,
                count,
                picked,
            } => {
                let (ink, soft) = if picked {
                    ui.rounded(x, at + 2.0, w, tall - 4.0, 12.0, color::text());
                    (color::bg(), color::bg())
                } else {
                    (color::text(), color::muted())
                };
                let mut room = w - 2.0 * MARGIN;
                if let Some(count) = count {
                    let count = count.to_string();
                    let width = ui.measure(Face::Regular, SMALL_TEXT, &count);
                    let end = x + w - MARGIN - width;
                    ui.text_line(Face::Regular, SMALL_TEXT, tall, end, at, soft, &count);
                    room -= width + 8.0;
                }
                let name = fitted(ui, Face::Medium, BODY_TEXT, room, name);
                ui.text_line(Face::Medium, BODY_TEXT, tall, x + MARGIN, at, ink, &name);
                if let Some(part) = shown_part([x, at, w, tall], top, top + h) {
                    shown.push((i, part));
                }
            }
        }
    }
    shown
}

/// The line over the list: what it shows and how many, and on its right the `choices` with the
/// ones that are on. Where each of those takes a finger.
pub fn draw_sub(
    ui: &mut Ui<'_>,
    layout: &Layout,
    title: &str,
    note: &str,
    choices: &[(&str, bool)],
) -> Vec<[f32; 4]> {
    let [x, top, w, _] = layout.list();
    let y = top - SUB_H;
    ui.fill(x - 8.0, y, layout.size[0] - x + 8.0, SUB_H, color::bg());
    let widths: Vec<f32> = choices.iter().map(|(name, _)| pill_w(ui, name)).collect();
    let mut at = x + w - widths.iter().sum::<f32>();
    let room = at - x - GAP;
    let mut rects = Vec::new();
    for ((name, on), width) in choices.iter().zip(widths) {
        let plate = [at, y + 5.0, width, SUB_H - 12.0];
        if *on {
            pill(ui, plate, color::hover(), color::text(), name);
        } else {
            label(ui, plate, BODY_TEXT, color::muted(), name);
        }
        rects.push([at, y - 4.0, width, SUB_H + 4.0]);
        at += width;
    }
    let line = SUB_H - 8.0;
    let title = fitted(ui, Face::Semibold, HEADING_TEXT, room, title);
    let end = ui.text_line(
        Face::Semibold,
        28.0,
        line,
        x,
        y + 2.0,
        color::text(),
        &title,
    );
    if ui.measure(Face::Regular, SMALL_TEXT, note) <= room - end - MARGIN {
        ui.text_line(
            Face::Regular,
            SMALL_TEXT,
            line,
            x + end + 14.0,
            y + 4.0,
            color::muted(),
            note,
        );
    }
    rects
}

/// What stands where a card's button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardButton<'a> {
    /// A button that adds the mod.
    Add(&'a str),
    /// Any other button.
    Plain(&'a str),
    /// No button: what is so already.
    Done(&'a str),
    Wait(&'a str),
}

/// A card's words.
#[derive(Clone, Copy, Debug)]
pub struct Card<'a> {
    pub title: &'a str,
    /// Its tags' words, plates and inks: as many as there is room for, the first first.
    pub tags: &'a [(&'a str, u32, u32)],
    /// What stands beside the tags: the first of these that fits there.
    pub meta: &'a [&'a str],
    pub about: &'a str,
    /// `about` is something to know before installing it.
    pub caution: bool,
    pub button: CardButton<'a>,
}

/// Where the picture of the card at `rect` is.
pub fn card_picture(rect: [f32; 4]) -> [f32; 4] {
    [rect[0] + CARD_IN, rect[1] + CARD_IN, PICTURE, PICTURE]
}

/// A card at `rect`, its picture left out. Where its button takes a finger, if it has one: the
/// plate and the card's edge around it.
pub fn draw_card(ui: &mut Ui<'_>, rect: [f32; 4], card: &Card<'_>) -> Option<[f32; 4]> {
    let [x, y, w, h] = rect;
    ui.rounded(x, y, w, h, 14.0, color::raised());
    let [button_w, button_h] = CARD_BUTTON;
    let plate = [x + w - CARD_IN - button_w, y + CARD_IN, button_w, button_h];
    let size = BODY_TEXT;
    let pressed = match card.button {
        CardButton::Add(word) => {
            pill(ui, plate, color::hover(), color::ACCENT, word);
            true
        }
        CardButton::Plain(word) => {
            pill(ui, plate, color::hover(), color::text(), word);
            true
        }
        CardButton::Done(word) => {
            label(ui, plate, size, color::SUCCESS, word);
            false
        }
        CardButton::Wait(word) => {
            label(ui, plate, size, color::muted(), word);
            false
        }
    };
    let text_x = x + CARD_IN + PICTURE + CARD_IN;
    let room = plate[0] - text_x - CARD_IN;
    // A long name takes two smaller lines: cut short, it would be hard to tell from another.
    let ink = color::text();
    if ui.measure(Face::Semibold, TITLE_TEXT, card.title) <= room {
        let line = 38.0;
        ui.text_line(
            Face::Semibold,
            TITLE_TEXT,
            line,
            text_x,
            y + 18.0,
            ink,
            card.title,
        );
    } else {
        let lines = fitted_lines(ui, Face::Semibold, BODY_TEXT, room, 2, card.title);
        let mut at = y + if lines.len() == 1 { 22.0 } else { 10.0 };
        for words in &lines {
            ui.text_line(Face::Semibold, BODY_TEXT, 26.0, text_x, at, ink, words);
            at += 25.0;
        }
    }
    // Under the button, so that it has the card's whole width.
    let line = y + CARD_IN + PICTURE - TAG_H;
    let end = x + w - CARD_IN;
    let mut at = text_x;
    for words in card.tags {
        if at + tag_w(ui, words.0) > end {
            break;
        }
        at += tag(ui, at, line, *words) + 8.0;
    }
    let fits = |words: &&&str| at + ui.measure(Face::Regular, SMALL_TEXT, words) <= end;
    if let Some(words) = card.meta.iter().find(fits) {
        let ink = color::muted();
        ui.text_line(Face::Regular, SMALL_TEXT, TAG_H, at, line, ink, words);
    }
    let ink = if card.caution {
        color::ACCENT
    } else {
        color::MUTED
    };
    let about = fitted_lines(
        ui,
        Face::Regular,
        SMALL_TEXT,
        w - 2.0 * CARD_IN,
        2,
        card.about,
    );
    for (i, words) in about.iter().enumerate() {
        let line = y + CARD_IN + PICTURE + 8.0 + i as f32 * SMALL_LINE;
        ui.text_line(
            Face::Regular,
            SMALL_TEXT,
            SMALL_LINE,
            x + CARD_IN,
            line,
            ink,
            words,
        );
    }
    pressed.then(|| {
        [
            plate[0] - CARD_IN,
            y,
            button_w + 2.0 * CARD_IN,
            button_h + 2.0 * CARD_IN,
        ]
    })
}

/// What covers the cards under the list, and what is said there.
#[derive(Clone, Copy, Debug)]
pub enum Foot<'a> {
    /// How far an install is, 0 to 1.
    Progress { line: &'a str, done: f32 },
    /// What an install or a removal said, with a button for what comes next, if there is one.
    Said {
        text: &'a str,
        failed: bool,
        next: Option<&'a str>,
    },
}

/// Where the parts of the foot were drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct FootParts {
    pub next: Option<[f32; 4]>,
    /// The cross that puts it away ([`draw_foot_icons`] draws it).
    pub dismiss: Option<[f32; 4]>,
}

/// What an install says, under the list or (`page`) a mod's own page.
pub fn draw_foot(ui: &mut Ui<'_>, layout: &Layout, page: bool, foot: Foot<'_>) -> FootParts {
    let mut parts = FootParts::default();
    let Some([x, y, w, h]) = layout.foot(page) else {
        return parts;
    };
    // The cards go under it, and end there.
    let [screen_w, screen_h] = layout.size;
    let top = y - 8.0;
    ui.fill(
        x - 8.0,
        top,
        screen_w - x + 8.0,
        screen_h - top,
        color::bg(),
    );
    ui.rounded(x, y, w, h, 14.0, color::hover());
    let left = x + MARGIN + 2.0;
    let mut right = x + w - MARGIN - 2.0;
    match foot {
        Foot::Progress { line, done } => {
            let line = fitted(ui, Face::Regular, BODY_TEXT, right - left, line);
            let ink = color::text();
            ui.text_line(Face::Regular, BODY_TEXT, 36.0, left, y + 4.0, ink, &line);
            let (bar, full) = (y + h - 20.0, right - left);
            ui.rounded(left, bar, full, 8.0, 4.0, color::raised());
            let done = (full * done.clamp(0.0, 1.0)).max(8.0);
            ui.rounded(left, bar, done, 8.0, 4.0, color::ACCENT);
        }
        Foot::Said { text, failed, next } => {
            let cross = [x + w - h, y, h, h];
            parts.dismiss = Some(cross);
            right = cross[0];
            if let Some(word) = next {
                let width = pill_w(ui, word);
                let plate = [right - width, y + 6.0, width, h - 12.0];
                pill(ui, plate, color::ACCENT, color::ON_ACCENT, word);
                parts.next = Some([plate[0], y, width, h]);
                right = plate[0] - GAP;
            }
            let ink = if failed { color::DANGER } else { color::text() };
            let lines = fitted_lines(ui, Face::Regular, SMALL_TEXT, right - left, 2, text);
            let mut at = y + (h - lines.len() as f32 * SMALL_LINE) / 2.0;
            for line in &lines {
                ui.text_line(Face::Regular, SMALL_TEXT, SMALL_LINE, left, at, ink, line);
                at += SMALL_LINE;
            }
        }
    }
    parts
}

/// The cross of what the foot says.
pub fn draw_foot_icons(ui: &mut art::Ui<'_>, parts: &FootParts) {
    if let Some([x, y, w, h]) = parts.dismiss {
        let at = [x + (w - 20.0) / 2.0, y + (h - 20.0) / 2.0];
        ui.icon(Icon::Close, at[0], at[1], 20.0, color::text());
    }
}

/// Where the parts of the bar over a mod's own page were drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageHead {
    pub back: [f32; 4],
    pub button: Option<[f32; 4]>,
}

/// The bar over a mod's own page: the way back (its arrow is [`draw_page_icons`]'s), the mod's
/// name, and its button, with `said` beside it.
pub fn draw_page_head(
    ui: &mut Ui<'_>,
    layout: &Layout,
    title: &str,
    said: &str,
    button: CardButton<'_>,
) -> PageHead {
    let [left, top, right, _] = layout.area;
    ui.fill(0.0, 0.0, layout.size[0], top + HEAD_H, color::bg());
    let y = top + 12.0;
    let mut head = PageHead {
        back: [left, y, BAR_H, BAR_H],
        button: None,
    };
    ui.rounded(left, y, BAR_H, BAR_H, BAR_H / 2.0, color::raised());
    let (word, plate) = match button {
        CardButton::Add(word) => (word, Some((color::ACCENT, color::ON_ACCENT))),
        CardButton::Plain(word) => (word, Some((color::hover(), color::text()))),
        CardButton::Done(word) | CardButton::Wait(word) => (word, None),
    };
    let width = pill_w(ui, word).max(150.0);
    let rect = [right - width, y, width, BAR_H];
    match plate {
        Some((fill, ink)) => {
            pill(ui, rect, fill, ink, word);
            head.button = Some(rect);
        }
        None if matches!(button, CardButton::Done(_)) => {
            label(ui, rect, BODY_TEXT, color::SUCCESS, word);
        }
        None => label(ui, rect, BODY_TEXT, color::muted(), word),
    }
    let mut end = rect[0] - GAP;
    if !said.is_empty() {
        let width = ui.measure(Face::Semibold, BODY_TEXT, said) + 2.0 * GAP;
        end -= width;
        label(ui, [end, y, width, BAR_H], BODY_TEXT, color::SUCCESS, said);
    }
    let x = left + BAR_H + MARGIN;
    let title = fitted(ui, Face::Semibold, HEADING_TEXT, end - x, title);
    let ink = color::text();
    ui.text_line(Face::Semibold, HEADING_TEXT, BAR_H, x, y, ink, &title);
    head
}

/// The arrow of a page's way back.
pub fn draw_page_icons(ui: &mut art::Ui<'_>, head: &PageHead) {
    let [x, y, w, h] = head.back;
    let at = [x + (w - 28.0) / 2.0, y + (h - 28.0) / 2.0];
    ui.icon(Icon::ArrowLeft, at[0], at[1], 28.0, color::text());
}

/// How far down a list of `content` is, on its right edge; nothing when all of it shows. `view`
/// is the part of the screen it is in.
pub fn draw_thumb(ui: &mut Ui<'_>, view: [f32; 4], content: f32, scrolled: f32) {
    let [x, y, w, h] = view;
    if content <= h + 1.0 {
        return;
    }
    let tall = (h * h / content).max(40.0);
    let at = y + (h - tall) * (scrolled / (content - h)).clamp(0.0, 1.0);
    ui.rounded(
        x + w + 5.0,
        at,
        5.0,
        tall,
        2.5,
        color::with_alpha(color::muted(), 0.6),
    );
}

#[cfg(test)]
#[path = "catalog_view_tests.rs"]
pub(crate) mod tests;
