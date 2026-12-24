//! Horizon PE, iOS: how the update card (`update_card.rs`) is laid out and drawn: a card in the
//! middle of the title screen, in the Catalog's scale (`catalog_view.rs`) with larger letters, its
//! buttons as tall as a finger's target. Nothing here is the phone's, so a desktop's tests lay out and
//! draw every page on every screen.
use crate::catalog_view::MARGIN;
use crate::ui_theme::{Face, Ui, color};
use crate::update_card::{Button, Choice, Page, Press};

const CARD_W: f32 = 820.0;
const PAD: f32 = 28.0;
const HEADING_TEXT: f32 = 34.0;
const TITLE_LINE: f32 = 50.0;
const BODY_TEXT: f32 = 25.0;
const BODY_LINE: f32 = 37.0;
const PARAGRAPH: f32 = 10.0;
/// A step's number, and its words beside it.
const STEP_IN: f32 = 40.0;
const BAR_H: f32 = 12.0;
const CHOICE_H: f32 = 78.0;
const MAIN_H: f32 = 80.0;
const BUTTON_H: f32 = 70.0;
const GAP: f32 = 12.0;
const NOTE_TEXT: f32 = 17.0;

/// A page, placed: rectangles are x, y, width, height in the screen's units.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub card: [f32; 4],
    /// Each line of the title, the body and the steps: where, and how it is written.
    lines: Vec<Line>,
    pub bar: Option<([f32; 4], f32)>,
    pub choices: Vec<([f32; 4], Choice)>,
    pub buttons: Vec<([f32; 4], Button)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    at: [f32; 2],
    face: Face,
    size: f32,
    /// The title's ink, or the body's softer one.
    strong: bool,
    text: String,
}

/// `text` in lines no wider than `room`; a word wider than it has a line of its own.
fn wrap(text: &str, room: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && measure(&next) > room {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    lines.push(line);
    lines
}

impl Laid {
    /// `page` on a screen of `size`, clear of the notch (`insets`: left, top, right, bottom).
    pub fn new(
        page: &Page,
        size: [f32; 2],
        insets: [f32; 4],
        measure: &dyn Fn(Face, f32, &str) -> f32,
    ) -> Self {
        let [left, top, right, bottom] = insets;
        let clear = [
            left + MARGIN,
            top + MARGIN / 2.0,
            size[0] - right - MARGIN,
            size[1] - bottom - MARGIN / 2.0,
        ];
        let w = (clear[2] - clear[0]).min(CARD_W);
        // In the middle of the screen, or of what the notch leaves where that is off it.
        let x = ((size[0] - w) / 2.0).clamp(clear[0], (clear[2] - w).max(clear[0]));
        let (inner, room) = (x + PAD, w - 2.0 * PAD);
        // From the card's top, which is known once its height is.
        let mut y = PAD;
        let mut lines = Vec::new();
        let mut write = |y: &mut f32, x: f32, face, size, line_h: f32, strong, text: String| {
            lines.push(Line {
                at: [x, *y],
                face,
                size,
                strong,
                text,
            });
            *y += line_h;
        };
        let title = |text: &str| measure(Face::Semibold, HEADING_TEXT, text);
        for line in wrap(&page.title, room, &title) {
            let face = Face::Semibold;
            write(&mut y, inner, face, HEADING_TEXT, TITLE_LINE, true, line);
        }
        let body = |text: &str| measure(Face::Regular, BODY_TEXT, text);
        for paragraph in &page.body {
            y += PARAGRAPH;
            for line in wrap(paragraph, room, &body) {
                let face = Face::Regular;
                write(&mut y, inner, face, BODY_TEXT, BODY_LINE, false, line);
            }
        }
        for (i, step) in page.steps.iter().enumerate() {
            y += PARAGRAPH;
            for (at, line) in wrap(step, room - STEP_IN, &body).into_iter().enumerate() {
                if at == 0 {
                    let number = format!("{}.", i + 1);
                    let face = Face::Semibold;
                    write(&mut y, inner, face, BODY_TEXT, 0.0, true, number);
                }
                let (x, face) = (inner + STEP_IN, Face::Regular);
                write(&mut y, x, face, BODY_TEXT, BODY_LINE, false, line);
            }
        }
        let mut bar = page.bar.map(|full| {
            y += PARAGRAPH;
            let rect = [inner, y, room, BAR_H];
            y += BAR_H;
            (rect, full)
        });
        y += 18.0;
        // The apps two by two; an odd last one has the row.
        let mut choices = Vec::new();
        for pair in page.choices.chunks(2) {
            let each = (room - GAP * (pair.len() - 1) as f32) / pair.len() as f32;
            for (i, choice) in pair.iter().enumerate() {
                let x = inner + i as f32 * (each + GAP);
                choices.push(([x, y, each, CHOICE_H], choice.clone()));
            }
            y += CHOICE_H + GAP;
        }
        let mut buttons = Vec::new();
        for row in &page.buttons {
            let each = (room - GAP * (row.len() - 1) as f32) / row.len() as f32;
            let h = if row.iter().any(|b| b.main) {
                MAIN_H
            } else {
                BUTTON_H
            };
            for (i, button) in row.iter().enumerate() {
                let x = inner + i as f32 * (each + GAP);
                buttons.push(([x, y, each, h], button.clone()));
            }
            y += h + GAP;
        }
        let h = y - GAP + PAD;
        let top = ((size[1] - h) / 2.0).clamp(clear[1], (clear[3] - h).max(clear[1]));
        for line in &mut lines {
            line.at[1] += top;
        }
        if let Some((rect, _)) = &mut bar {
            rect[1] += top;
        }
        let rects = (choices.iter_mut().map(|(rect, _)| rect))
            .chain(buttons.iter_mut().map(|(rect, _)| rect));
        for rect in rects {
            rect[1] += top;
        }
        Self {
            card: [x, top, w, h],
            lines,
            bar,
            choices,
            buttons,
        }
    }

    /// The button at `p`.
    pub fn at(&self, p: [f32; 2]) -> Option<Press> {
        let on = |r: &[f32; 4]| (0..2).all(|i| p[i] >= r[i] && p[i] <= r[i] + r[i + 2]);
        let choice = self.choices.iter().find(|(r, _)| on(r));
        let button = self.buttons.iter().find(|(r, _)| on(r));
        choice
            .map(|(_, c)| c.press)
            .or(button.map(|(_, b)| b.press))
    }
}

/// Dims the screen and draws the card on it. `held`: the button a finger is on.
pub fn draw(ui: &mut Ui<'_>, laid: &Laid, held: Option<Press>) {
    let (w, h) = (ui.w, ui.h);
    ui.fill(0.0, 0.0, w, h, color::with_alpha(color::bg(), 0.72));
    let [x, y, w, h] = laid.card;
    ui.rounded(x, y, w, h, 20.0, color::bg());
    ui.border(x, y, w, h, 20.0, color::border());
    for line in &laid.lines {
        let ink = if line.strong {
            color::text()
        } else {
            color::muted()
        };
        ui.text(
            line.face, line.size, line.at[0], line.at[1], ink, &line.text,
        );
    }
    if let Some(([x, y, w, h], full)) = laid.bar {
        ui.rounded(x, y, w, h, h / 2.0, color::raised());
        ui.rounded(x, y, (w * full).max(h), h, h / 2.0, color::ACCENT);
    }
    for ([x, y, w, h], choice) in &laid.choices {
        let (x, y, w, h) = (*x, *y, *w, *h);
        let fill = plate(held == Some(choice.press));
        ui.rounded(x, y, w, h, 14.0, fill);
        ui.border(x, y, w, h, 14.0, color::border());
        let noted = !choice.note.is_empty();
        let name_y = y + if noted { 8.0 } else { (h - BODY_LINE) / 2.0 };
        let middle = x + w / 2.0;
        let (face, size) = (Face::Semibold, BODY_TEXT);
        ui.text_centered(face, size, middle, name_y, color::text(), choice.label);
        if noted {
            let (face, size) = (Face::Regular, NOTE_TEXT);
            ui.text_centered(face, size, middle, y + 45.0, color::muted(), choice.note);
        }
    }
    for ([x, y, w, h], button) in &laid.buttons {
        let (x, y, w, h) = (*x, *y, *w, *h);
        let on = held == Some(button.press);
        let (fill, ink) = match (button.main, on) {
            (true, false) => (color::ACCENT, color::ON_ACCENT),
            (true, true) => (color::with_alpha(color::ACCENT, 0.75), color::ON_ACCENT),
            (false, on) => (plate(on), color::text()),
        };
        ui.rounded(x, y, w, h, 14.0, fill);
        let (face, size) = (Face::Semibold, BODY_TEXT);
        let middle = x + w / 2.0;
        ui.text_centered(
            face,
            size,
            middle,
            y + (h - BODY_LINE) / 2.0,
            ink,
            &button.label,
        );
    }
}

fn plate(held: bool) -> u32 {
    if held {
        color::hover()
    } else {
        color::raised()
    }
}

#[cfg(test)]
#[path = "update_card_view_tests.rs"]
mod tests;
