//! The Control Hub's list of control layouts ("Control Presets"), a page at a time, with the
//! files of the Controls folder the game can't use under them, each with the reason (issue 43).
use super::{InGameMenuAction, PresetDialogState, TouchUi};
use crate::{
    android_control_theme::{Face, Icon, Ui, active_theme},
    android_controls::{Settings, read::Skipped},
    hud::rgba,
};

const ROW_H: f32 = 46.0;
const STEP: f32 = ROW_H + 6.0;
const PAGER_H: f32 = 30.0;

/// Where the list's parts are on a screen of (`w`, `h`), in dp, with `count` rows to show.
struct Place {
    card: [f32; 4],
    back: [f32; 4],
    rows: usize,
    pages: usize,
    /// The buttons to the page before and the page after, where there is more than one.
    turn: [[f32; 4]; 2],
}
impl Place {
    fn of((w, h): (f32, f32), count: usize) -> Self {
        let mdw = (w - 24.0).clamp(320.0, 520.0);
        let mdh = (h - 18.0).clamp(248.0, 360.0);
        let (mdx, mdy) = ((w - mdw) * 0.5, (h - mdh) * 0.5);
        let fit = |room: f32| (room / STEP).floor().max(1.0) as usize;
        let mut rows = fit(mdh - 60.0);
        if count > rows {
            rows = fit(mdh - 60.0 - PAGER_H);
        }
        let turn_y = mdy + mdh - PAGER_H - 8.0;
        Self {
            card: [mdx, mdy, mdw, mdh],
            back: [mdx + mdw - 78.0, mdy + 10.0, 64.0, 28.0],
            rows,
            pages: count.div_ceil(rows).max(1),
            turn: [mdx + 14.0, mdx + mdw - 14.0 - 90.0].map(|x| [x, turn_y, 90.0, PAGER_H]),
        }
    }
    fn row(&self, i: usize) -> [f32; 4] {
        let [x, y, w, _] = self.card;
        [x + 14.0, y + 48.0 + i as f32 * STEP, w - 28.0, ROW_H]
    }
    /// A row's Copy, Edit and Delete buttons.
    fn buttons([x, y, w, _]: [f32; 4]) -> [[f32; 4]; 3] {
        let end = x + w;
        [
            [end - 68.0, y + 8.0, 60.0, 30.0],
            [end - 104.0, y + 8.0, 30.0, 30.0],
            [end - 140.0, y + 8.0, 30.0, 30.0],
        ]
    }
}

/// `text` in at most two lines of `width`, broken between words.
fn two_lines(text: &str, fits: impl Fn(&str) -> bool) -> [String; 2] {
    let mut first = String::new();
    let mut rest = text;
    while let Some(word) = rest.split_whitespace().next() {
        let longer = format!("{first}{}{word}", if first.is_empty() { "" } else { " " });
        if !first.is_empty() && !fits(&longer) {
            break;
        }
        first = longer;
        rest = &rest[rest.find(word).unwrap_or(0) + word.len()..];
    }
    [first, rest.trim().to_owned()]
}

impl TouchUi {
    pub(super) fn draw_presets(&self, ui: &mut Ui, settings: &Settings) {
        let theme = active_theme();
        let (text_c, muted_c) = (theme.text_primary, theme.text_muted);
        let (accent, border_c, danger_c) = (theme.accent, theme.border, theme.danger);
        ui.fill(0.0, 0.0, ui.w, ui.h, rgba(5, 4, 12, 195));
        let count = self.cached_presets.len() + self.skipped_presets.len();
        let place = Place::of((ui.w, ui.h), count);
        let page = self.presets_page.min(place.pages - 1);
        let [mdx, mdy, mdw, mdh] = place.card;
        ui.rounded(mdx, mdy, mdw, mdh, 18.0, theme.bg_solid);
        ui.stroke_rounded(mdx, mdy, mdw, mdh, 18.0, 1.5, accent);
        ui.text(
            Face::SemiBold,
            13.0,
            mdx + 16.0,
            mdy + 10.0,
            text_c,
            &format!("{} — Control Presets", settings.control_style.label()),
        );
        ui.text(
            Face::Regular,
            9.2,
            mdx + 16.0,
            mdy + 27.0,
            muted_c,
            &format!(
                "Independent presets stored in {}/",
                settings.control_style.storage_subdir()
            ),
        );
        let button = |ui: &mut Ui, [x, y, w, h]: [f32; 4], label: &str, live: bool| {
            ui.rounded(x, y, w, h, 9.0, theme.surface);
            ui.border(x, y, w, h, 9.0, border_c);
            let color = if live { text_c } else { muted_c };
            ui.centered_fit(Face::SemiBold, 10.5, [x, y, w, h], color, label);
        };
        button(ui, place.back, "Back", true);
        if place.pages > 1 {
            button(ui, place.turn[0], "Previous", page > 0);
            button(ui, place.turn[1], "Next", page + 1 < place.pages);
            let [_, y, _, h] = place.turn[0];
            ui.centered_fit(
                Face::Medium,
                10.5,
                [mdx + 110.0, y, mdw - 220.0, h],
                muted_c,
                &format!("Page {} of {}", page + 1, place.pages),
            );
        }

        for i in 0..place.rows {
            let row = place.row(i);
            let index = page * place.rows + i;
            let Some(preset) = self.cached_presets.get(index) else {
                match self.skipped_presets.get(index - self.cached_presets.len()) {
                    Some(skipped) => draw_skipped(ui, row, skipped),
                    None => break,
                }
                continue;
            };
            let [x, y, w, h] = row;
            let sel = settings.preset_id.eq_ignore_ascii_case(&preset.id);
            let face = if sel {
                theme.surface_selected
            } else {
                theme.surface
            };
            ui.rounded(x, y, w, h, 11.0, face);
            let (line, edge) = if sel { (1.6, accent) } else { (1.0, border_c) };
            ui.stroke_rounded(x, y, w, h, 11.0, line, edge);
            let dot = if sel { accent } else { muted_c };
            ui.stroke_rounded(x + 12.0, y + 16.0, 14.0, 14.0, 7.0, 1.5, dot);
            if sel {
                ui.rounded(x + 15.5, y + 19.5, 7.0, 7.0, 3.5, accent);
            }
            let [copy, edit, delete] = Place::buttons(row);
            let title = if preset.is_default {
                format!("{} (Protected Default)", preset.name)
            } else {
                preset.name.clone()
            };
            // Clear of the row's buttons.
            let end = if preset.is_default {
                copy[0]
            } else {
                delete[0]
            };
            let room = end - 8.0 - (x + 34.0);
            let title = ui.fit_text(Face::SemiBold, 11.0, &title, room);
            ui.text(Face::SemiBold, 11.0, x + 34.0, y + 6.0, text_c, &title);
            let about = ui.fit_text(Face::Regular, 9.0, &preset.description, room);
            ui.text(Face::Regular, 9.0, x + 34.0, y + 24.0, muted_c, &about);

            if !preset.is_default {
                let [bx, by, bw, bh] = edit;
                ui.rounded(bx, by, bw, bh, 8.0, theme.bg_solid);
                ui.border(bx, by, bw, bh, 8.0, border_c);
                ui.icon(Icon::Pencil, bx + 7.0, by + 7.0, 16.0, accent);
                // Delete: a first tap turns it red, a second one deletes.
                let armed = self.preset_delete_armed.as_deref() == Some(preset.id.as_str());
                let [bx, by, bw, bh] = delete;
                let face = if armed { danger_c } else { theme.bg_solid };
                ui.rounded(bx, by, bw, bh, 8.0, face);
                ui.border(bx, by, bw, bh, 8.0, if armed { danger_c } else { border_c });
                let icon = if armed { text_c } else { danger_c };
                ui.icon(Icon::Trash, bx + 7.0, by + 7.0, 16.0, icon);
            }
            let [bx, by, bw, bh] = copy;
            ui.rounded(bx, by, bw, bh, 8.0, theme.surface_selected);
            ui.border(bx, by, bw, bh, 8.0, accent);
            ui.icon(Icon::Copy, bx + 7.0, by + 8.0, 14.0, accent);
            ui.text(Face::SemiBold, 9.8, bx + 24.0, by + 7.0, text_c, "Copy");
        }
    }

    /// A finger put down at `p` on the list, on a screen of `size`.
    pub(super) fn press_presets(
        &mut self,
        size: (f32, f32),
        p: [f32; 2],
        settings: &Settings,
    ) -> InGameMenuAction {
        self.ensure_presets_cache(settings.control_style);
        let inside =
            |[x, y, w, h]: [f32; 4]| p[0] >= x && p[0] < x + w && p[1] >= y && p[1] < y + h;
        let count = self.cached_presets.len() + self.skipped_presets.len();
        let place = Place::of(size, count);
        let page = self.presets_page.min(place.pages - 1);
        // A delete waits for its second tap only until the next tap elsewhere.
        let armed = self.preset_delete_armed.take();
        if !inside(place.card) || inside(place.back) {
            self.presets_modal_open = false;
            return InGameMenuAction::Close;
        }
        if place.pages > 1 {
            if inside(place.turn[0]) {
                self.presets_page = page.saturating_sub(1);
                return InGameMenuAction::Close;
            }
            if inside(place.turn[1]) {
                self.presets_page = (page + 1).min(place.pages - 1);
                return InGameMenuAction::Close;
            }
        }
        let Some(i) = (0..place.rows).find(|&i| inside(place.row(i))) else {
            return InGameMenuAction::Close;
        };
        let Some(preset) = self.cached_presets.get(page * place.rows + i) else {
            return InGameMenuAction::Close;
        };
        let [copy, edit, delete] = Place::buttons(place.row(i));
        if !preset.is_default && inside(delete) {
            if armed.as_deref() == Some(preset.id.as_str()) {
                return InGameMenuAction::DeletePreset(preset.id.clone());
            }
            self.preset_delete_armed = Some(preset.id.clone());
            return InGameMenuAction::Close;
        }
        let is_copy = inside(copy);
        if is_copy || !preset.is_default && inside(edit) {
            self.preset_dialog = Some(PresetDialogState {
                is_copy,
                target_id: preset.id.clone(),
                name_input: if is_copy {
                    format!("{} Copy", preset.name)
                } else {
                    preset.name.clone()
                },
                desc_input: preset.description.clone(),
                editing_desc: false,
            });
            return InGameMenuAction::Close;
        }
        InGameMenuAction::SelectPreset(preset.id.clone())
    }
}

/// A file the game can't use: its name, and why.
fn draw_skipped(ui: &mut Ui, [x, y, w, h]: [f32; 4], skipped: &Skipped) {
    let theme = active_theme();
    ui.stroke_rounded(x, y, w, h, 11.0, 1.0, theme.danger);
    ui.icon(Icon::FileText, x + 11.0, y + 15.0, 16.0, theme.danger);
    let room = w - 34.0 - 12.0;
    let name = format!("{} can't be used", skipped.file);
    let name = ui.fit_text(Face::SemiBold, 11.0, &name, room);
    ui.text(
        Face::SemiBold,
        11.0,
        x + 34.0,
        y + 4.0,
        theme.text_primary,
        &name,
    );
    let lines = two_lines(&skipped.why, |line| {
        ui.measure(Face::Regular, 9.0, line) <= room
    });
    for (i, line) in lines.iter().enumerate() {
        let line = ui.fit_text(Face::Regular, 9.0, line, room);
        let y = y + 19.0 + i as f32 * 11.0;
        ui.text(Face::Regular, 9.0, x + 34.0, y, theme.text_muted, &line);
    }
}

#[cfg(test)]
#[path = "presets_tests.rs"]
mod tests;
