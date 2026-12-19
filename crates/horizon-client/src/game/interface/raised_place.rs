// Follows Raised (https://github.com/yurisuika/Raised), by Yurisuika, which is under the GNU Lesser
// General Public License v3.0 or later: the groups, layers and offsets this edits are the mod's.
// The editor itself is Horizon PE's own (the mod has no screen to drag its layers on): Rust written
// for this game (THIRD_PARTY_NOTICES.md).

//! Raised on the screen: the HUD's layers, each in a box where it stands, which the player drags
//! to where it is wanted. It is the HUD editor's screen (`hud_editor.rs`) in another mode: the
//! game goes on drawing the HUD underneath, so what is dragged is what is seen, and the boxes are
//! drawn over it.
//!
//! A drag changes the groups of the mod's config as the mod's own screens would
//! (`Config::placed`): the layer's group moves, and with it the layers that go the same way. The
//! boxes of the layers the HUD drew this frame are what they drew (`raised_hud.rs` measures them
//! while the editor is open); a layer with nothing to show has a stand-in (`raised::stand_in`).
use super::Game;
use horizon_client::{
    hud::{HudBatch, rgba},
    pvp_hud,
    raised::{self, Config, PLACEABLE, Rect},
    text::Text,
    ui,
};

/// What Raised's editor holds while it is open.
#[derive(Default)]
pub(super) struct RaisedPlace {
    /// The layer picked: the readout and the arrows are its.
    selected: Option<&'static str>,
    /// The layer a finger holds.
    held: Option<Held>,
    /// The lines the held box snapped to, in the HUD's own coordinates: a vertical one at x, a
    /// horizontal one at y.
    guides: (Option<f32>, Option<f32>),
    /// The config as it was before each change; the last is the first to come back.
    undo: Vec<Config>,
}

/// A layer under a finger.
struct Held {
    id: &'static str,
    /// The config as it was when the finger landed: every move is made from it, so the finger can
    /// go back to where it was and the layers are back as they were.
    start: Config,
    /// The cursor then, in the HUD's coordinates.
    from: [f32; 2],
    /// Every layer's box then.
    rects: Vec<(&'static str, Rect)>,
    moved: bool,
}

/// What the buttons do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Undo,
    Reset,
    Done,
    /// The picked layer, by this many pixels (x, y).
    Nudge([i32; 2]),
}

const BUTTON_W: f32 = 80.0;
const BUTTON_H: f32 = 20.0;
const GAP: f32 = 4.0;
const ARROW: f32 = 20.0;
/// How far from a box a finger still has it.
const SLOP: f32 = 3.0;
/// How many changes Undo goes back through.
const UNDO: usize = 40;
const WHITE: u32 = 0xB0FF_FFFF;
const YELLOW: u32 = 0xFFFF_FF55;
const CYAN: u32 = 0xFF55_FFFF;

fn colour(c: u32) -> u32 {
    let [a, r, g, b] = c.to_be_bytes();
    rgba(r, g, b, a)
}

/// The buttons in a view of `size`, in the middle under where titles stand, so the HUD's pieces
/// are left clear: Undo, Reset Layer and Done in a row, then, with a layer picked, the arrows that
/// nudge it a pixel.
fn toolbar(size: (f32, f32), picked: bool) -> Vec<(Tool, Rect, &'static str)> {
    let row = BUTTON_W * 3.0 + GAP * 2.0;
    let left = ((size.0 - row) / 2.0).floor().max(0.0);
    let top = (size.1 / 2.0 + 10.0).floor().min(size.1 - 70.0).max(0.0);
    let mut tools = vec![
        (Tool::Undo, [left, top, BUTTON_W, BUTTON_H], "Undo"),
        (
            Tool::Reset,
            [left + BUTTON_W + GAP, top, BUTTON_W, BUTTON_H],
            "Reset Layer",
        ),
        (
            Tool::Done,
            [left + 2.0 * (BUTTON_W + GAP), top, BUTTON_W, BUTTON_H],
            "Done",
        ),
    ];
    if picked {
        let arrows = [("<", [-1, 0]), ("^", [0, -1]), ("v", [0, 1]), (">", [1, 0])];
        let width = arrows.len() as f32 * ARROW + (arrows.len() as f32 - 1.0) * GAP;
        let x = ((size.0 - width) / 2.0).floor();
        for (i, (label, step)) in arrows.into_iter().enumerate() {
            let at = [
                x + i as f32 * (ARROW + GAP),
                top + BUTTON_H + 24.0,
                ARROW,
                ARROW,
            ];
            tools.push((Tool::Nudge(step), at, label));
        }
    }
    tools
}

/// How far a layer is from where the game puts it, in words: "12 right, 7 up".
fn moved_text(shift: [i32; 2]) -> String {
    let part = |v: i32, plus: &str, minus: &str| match v {
        0 => None,
        v if v > 0 => Some(format!("{v} {plus}")),
        v => Some(format!("{} {minus}", -v)),
    };
    let parts: Vec<String> = [
        part(shift[0], "right", "left"),
        part(shift[1], "down", "up"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if parts.is_empty() {
        "where the game puts it".to_owned()
    } else {
        parts.join(", ")
    }
}

/// How far, at most, boxes that cover `from..to` of a `screen`-long axis may go each way and stay
/// on the screen; a box already partly off it may stay where it is.
fn travel(from: f32, to: f32, screen: f32) -> (i32, i32) {
    let back = (-from).min(0.0).ceil() as i32;
    let forward = (screen - to).max(0.0).floor() as i32;
    (back, forward)
}

/// Whether two boxes share some pixels.
fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

impl Game<'_> {
    /// Whether Raised's editor is open: the HUD then measures what each layer draws.
    pub(in crate::game) fn raised_recording(&self) -> bool {
        self.pvp
            .editor
            .as_ref()
            .is_some_and(|editor| editor.raised.is_some())
    }

    fn raised_place(&mut self) -> Option<&mut RaisedPlace> {
        self.pvp
            .editor
            .as_mut()
            .and_then(|editor| editor.raised.as_mut())
    }

    /// How far the HUD's own area is from the menu's, where the editor draws and the cursor is.
    fn raised_offset(&self) -> [f32; 2] {
        let hud = self.ui.raised_area.origin;
        let menu = self.interface_origin();
        [hud[0] - menu[0], hud[1] - menu[1]]
    }

    /// The cursor in the HUD's own coordinates, where the layers' boxes are.
    fn raised_cursor(&self) -> [f32; 2] {
        let [x, y] = self.raised_offset();
        [self.cursor.0 - x, self.cursor.1 - y]
    }

    /// The size of the HUD's area, where the layers lie: what it laid out in this frame, or the
    /// menu's size before it has drawn.
    fn raised_area_size(&self) -> (f32, f32) {
        let size = self.ui.raised_area.size;
        if size[0] > 0.0 && size[1] > 0.0 {
            (size[0], size[1])
        } else {
            self.gui_size()
        }
    }

    /// Each layer's box in the HUD's own coordinates, where it stands now: what it drew this frame
    /// (or its stand-in) and what Raised moves it by, and whether it drew anything.
    fn raised_boxes(&self) -> Vec<(&'static str, Rect, bool)> {
        let (w, h) = self.raised_area_size();
        PLACEABLE
            .iter()
            .filter_map(|&id| {
                let seen = self
                    .ui
                    .raised_seen
                    .iter()
                    .find(|(seen, _)| seen == id)
                    .map(|(_, rect)| *rect);
                let [x, y, bw, bh] = seen.or_else(|| raised::stand_in(id, w, h))?;
                let [dx, dy] = self.raised_shift(id);
                Some((id, [x + dx as f32, y + dy as f32, bw, bh], seen.is_some()))
            })
            .collect()
    }

    /// The layer under `point` (HUD coordinates): of those there, the smallest, which a bigger one
    /// around it would otherwise hide.
    fn raised_box_at(&self, point: [f32; 2]) -> Option<&'static str> {
        self.raised_boxes()
            .into_iter()
            .filter(|(_, [x, y, w, h], _)| {
                point[0] >= x - SLOP
                    && point[0] < x + w + SLOP
                    && point[1] >= y - SLOP
                    && point[1] < y + h + SLOP
            })
            .min_by(|a, b| (a.1[2] * a.1[3]).total_cmp(&(b.1[2] * b.1[3])))
            .map(|(id, ..)| id)
    }

    /// A press: a button, else the layer under the cursor, which the finger then holds (the right
    /// button sends a layer back to where the game puts it).
    pub(super) fn raised_place_press(&mut self, right: bool) {
        let size = self.gui_size();
        let picked = self.raised_place().is_some_and(|p| p.selected.is_some());
        for (tool, [x, y, w, h], _) in toolbar(size, picked) {
            if !ui::hovered(self.cursor, x, y, w, h) {
                continue;
            }
            if !right && self.raised_tool_ready(tool) {
                self.audio.play_button_click();
                self.raised_tool(tool);
            }
            return;
        }
        let at = self.raised_cursor();
        let hit = self.raised_box_at(at);
        if right {
            if let Some(id) = hit {
                self.raised_reset_layer(id);
            }
            return;
        }
        let rects: Vec<(&'static str, Rect)> = self
            .raised_boxes()
            .into_iter()
            .map(|(id, rect, _)| (id, rect))
            .collect();
        let start = self.settings.raised.clone();
        let Some(place) = self.raised_place() else {
            return;
        };
        place.selected = hit;
        place.held = hit.map(|id| Held {
            id,
            start,
            from: at,
            rects,
            moved: false,
        });
    }

    /// The cursor moved: the held layer follows, snapping to the screen's edges and middle and to
    /// the layers that do not go with it, and staying on the screen.
    pub(super) fn raised_place_drag(&mut self) {
        let cursor = self.raised_cursor();
        let (aw, ah) = self.raised_area_size();
        let Some(place) = self.raised_place() else {
            return;
        };
        let Some(held) = place.held.as_mut() else {
            return;
        };
        let Some(&(_, rect)) = held.rects.iter().find(|(id, _)| *id == held.id) else {
            return;
        };
        let along = [
            held.start.moves_with(held.id, 0),
            held.start.moves_with(held.id, 1),
        ];
        let goes = |axis: usize, id: &str| along[axis].iter().any(|go| go == id);
        let others = |axis: usize| -> Vec<(f32, f32)> {
            held.rects
                .iter()
                .filter(|(id, _)| !goes(axis, id))
                .map(|(_, r)| (r[axis], r[axis + 2]))
                .collect()
        };
        let want = [
            rect[0] + cursor[0] - held.from[0],
            rect[1] + cursor[1] - held.from[1],
        ];
        let (x, guide_x) = pvp_hud::snap(want[0], rect[2], aw, &others(0));
        let (y, guide_y) = pvp_hud::snap(want[1], rect[3], ah, &others(1));
        let mut delta = [(x - rect[0]).round() as i32, (y - rect[1]).round() as i32];
        // The layers that go with it stay on the screen too.
        for (axis, screen) in [(0usize, aw), (1usize, ah)] {
            let span = held
                .rects
                .iter()
                .filter(|(id, _)| goes(axis, id))
                .map(|(_, r)| (r[axis], r[axis] + r[axis + 2]))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
            if let Some((from, to)) = span {
                let (back, forward) = travel(from, to, screen);
                delta[axis] = delta[axis].clamp(back, forward);
            }
        }
        let placed = held.start.placed(held.id, delta);
        held.moved |= delta != [0, 0];
        place.guides = (guide_x, guide_y);
        self.settings.raised = placed;
    }

    /// The finger lifted: the move is kept, and Undo goes back to before it.
    pub(super) fn raised_place_release(&mut self) {
        let now = self.settings.raised.clone();
        let Some(place) = self.raised_place() else {
            return;
        };
        place.guides = (None, None);
        let Some(held) = place.held.take() else {
            return;
        };
        if held.moved && held.start != now {
            place.undo.push(held.start);
            if place.undo.len() > UNDO {
                place.undo.remove(0);
            }
            self.settings.save(&Self::options_path());
        }
    }

    /// Whether a button does anything now.
    fn raised_tool_ready(&mut self, tool: Tool) -> bool {
        let Some(place) = self.raised_place() else {
            return false;
        };
        match tool {
            Tool::Undo => !place.undo.is_empty(),
            Tool::Reset | Tool::Nudge(_) => place.selected.is_some(),
            Tool::Done => true,
        }
    }

    fn raised_tool(&mut self, tool: Tool) {
        let picked = self.raised_place().and_then(|place| place.selected);
        match tool {
            Tool::Done => self.close_hud_editor(),
            Tool::Undo => {
                let back = self.raised_place().and_then(|place| place.undo.pop());
                if let Some(config) = back {
                    self.settings.raised = config;
                    self.settings.save(&Self::options_path());
                }
            }
            Tool::Reset => {
                if let Some(id) = picked {
                    self.raised_reset_layer(id);
                }
            }
            Tool::Nudge(step) => {
                if let Some(id) = picked {
                    self.raised_change(id, step);
                }
            }
        }
    }

    /// Moves layer `id` by `delta` more pixels, kept for Undo.
    fn raised_change(&mut self, id: &'static str, delta: [i32; 2]) {
        let before = self.settings.raised.clone();
        let after = before.placed(id, delta);
        if after == before {
            return;
        }
        self.settings.raised = after;
        if let Some(place) = self.raised_place() {
            place.undo.push(before);
            if place.undo.len() > UNDO {
                place.undo.remove(0);
            }
        }
        self.settings.save(&Self::options_path());
    }

    /// Layer `id` back where the mod's own defaults put it.
    fn raised_reset_layer(&mut self, id: &'static str) {
        let [x, y] = Config::default().shift(id);
        let [now_x, now_y] = self.settings.raised.shift(id);
        if let Some(place) = self.raised_place() {
            place.selected = Some(id);
        }
        self.raised_change(id, [x - now_x, y - now_y]);
    }

    /// The editor over the HUD: a box around each layer, the picked one lit with the ones that go
    /// with it, the lines a held one snapped to, and the buttons while no finger holds one.
    pub(super) fn draw_raised_place(&mut self, batch: &mut HudBatch) {
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Background);
        let (w, h) = (batch.width, batch.height);
        let offset = self.raised_offset();
        let boxes = self.raised_boxes();
        let cursor = self.raised_cursor();
        let hot = self.raised_box_at(cursor);
        let (selected, held, guides, can_undo) = match self.raised_place() {
            Some(place) => (
                place.selected,
                place.held.as_ref().map(|held| held.id),
                place.guides,
                !place.undo.is_empty(),
            ),
            None => (None, None, (None, None), false),
        };
        // The layers that go with the picked one, when it is moved.
        let together: Vec<String> = selected
            .map(|id| {
                let mut ids = self.settings.raised.moves_with(id, 0);
                ids.extend(self.settings.raised.moves_with(id, 1));
                ids
            })
            .unwrap_or_default();
        let shift = selected.map(|id| self.settings.raised.shift(id));
        let readout = match (selected, shift) {
            (Some(id), Some(shift)) => {
                let name = raised::layer_name(id);
                let others: Vec<String> = together
                    .iter()
                    .filter(|other| other.as_str() != id)
                    .map(|other| raised::layer_name(other))
                    .collect();
                let mut line = format!("{name}: {}", moved_text(shift));
                if !others.is_empty() {
                    line = format!("{line}. Goes with {}", others.join(", "));
                }
                line
            }
            _ => format!(
                "Profile: {}. Drag a box to move it. Tap one to pick it.",
                self.settings.raised.profile_active()
            ),
        };
        let picked = selected.is_some();
        let tools = toolbar((w, h), picked);
        let atlas = &self.gui.atlas;
        // Each box: a frame, a tint where the layer shows nothing, and its name.
        let mut tags: Vec<Rect> = Vec::new();
        let mut ordered: Vec<&(&'static str, Rect, bool)> = boxes.iter().collect();
        // Bigger first, so a smaller box's name is not laid under a bigger one's.
        ordered.sort_by(|a, b| (b.1[2] * b.1[3]).total_cmp(&(a.1[2] * a.1[3])));
        for &&(id, [bx, by, bw, bh], drawn) in &ordered {
            let (x, y) = (bx + offset[0], by + offset[1]);
            let lit = selected == Some(id) || held == Some(id);
            let near = held.is_none() && hot == Some(id);
            let linked = !lit && together.iter().any(|other| other == id);
            let line = if lit || near {
                YELLOW
            } else if linked {
                CYAN
            } else {
                WHITE
            };
            let tint = if lit {
                0x40FF_FF55
            } else if !drawn {
                0x30FF_FFFF
            } else {
                0
            };
            if tint != 0 {
                batch.fill(atlas, x, y, bw, bh, colour(tint));
            }
            let thick = if lit { 2.0 } else { 1.0 };
            let c = colour(line);
            batch.fill(atlas, x - thick, y - thick, bw + 2.0 * thick, thick, c);
            batch.fill(atlas, x - thick, y + bh, bw + 2.0 * thick, thick, c);
            batch.fill(atlas, x - thick, y, thick, bh, c);
            batch.fill(atlas, x + bw, y, thick, bh, c);
            // The name: above the box, else below it, else inside it, where no other name is.
            let name = raised::layer_name(id);
            let tw = atlas.font.width_text(&Text::literal(name.clone()));
            let tx = x.clamp(0.0, (w - tw - 2.0).max(0.0));
            let candidates = [
                [tx, y - 11.0, tw + 2.0, 10.0],
                [tx, y + bh + 2.0, tw + 2.0, 10.0],
                [tx + 1.0, y + 2.0, tw + 2.0, 10.0],
            ];
            let place = candidates
                .into_iter()
                .find(|c| c[1] >= 0.0 && c[1] + c[3] <= h && !tags.iter().any(|t| overlaps(*t, *c)))
                .or(if lit { Some(candidates[0]) } else { None });
            if let Some(tag) = place {
                tags.push(tag);
                batch.fill(atlas, tag[0], tag[1], tag[2], tag[3], rgba(0, 0, 0, 170));
                let ink = if lit || near {
                    colour(YELLOW)
                } else {
                    u32::MAX
                };
                batch.text_styled(
                    atlas,
                    &Text::literal(name),
                    tag[0] + 1.0,
                    tag[1] + 1.0,
                    ink,
                    true,
                );
            }
        }
        if let Some(x) = guides.0 {
            batch.fill(atlas, x + offset[0], 0.0, 1.0, h, colour(CYAN));
        }
        if let Some(y) = guides.1 {
            batch.fill(atlas, 0.0, y + offset[1], w, 1.0, colour(CYAN));
        }
        // The buttons stay out of the way of a finger dragging.
        if held.is_none() {
            let top = tools[0].1[1];
            let text = Text::literal(readout);
            let tw = atlas.font.width_text(&text);
            let tx = ((w - tw) / 2.0).floor().max(0.0);
            batch.fill(
                atlas,
                tx - 3.0,
                top + BUTTON_H + 5.0,
                tw + 6.0,
                11.0,
                rgba(0, 0, 0, 170),
            );
            batch.text_styled(atlas, &text, tx, top + BUTTON_H + 6.0, u32::MAX, true);
            for (tool, [x, y, bw, bh], label) in tools {
                let active = match tool {
                    Tool::Undo => can_undo,
                    Tool::Reset | Tool::Nudge(_) => picked,
                    Tool::Done => true,
                };
                let hover = active && ui::hovered(self.cursor, x, y, bw, bh);
                ui::button(
                    batch,
                    atlas,
                    x,
                    y,
                    bw,
                    bh,
                    &Text::literal(label),
                    active,
                    hover,
                );
            }
        }
        self.draw_screen_phase(batch, horizon_client::screen_draw::RenderPhase::Foreground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_buttons_sit_in_the_middle_clear_of_each_other_and_the_edges() {
        for screen in [(320.0, 180.0), (427.0, 240.0), (569.0, 262.0)] {
            for picked in [false, true] {
                let tools = toolbar(screen, picked);
                assert_eq!(tools.len(), if picked { 7 } else { 3 });
                for (i, (_, a, _)) in tools.iter().enumerate() {
                    assert!(
                        a[0] >= 0.0
                            && a[1] >= 0.0
                            && a[0] + a[2] <= screen.0
                            && a[1] + a[3] <= screen.1,
                        "{screen:?} {a:?}"
                    );
                    for (_, b, _) in &tools[i + 1..] {
                        assert!(!overlaps(*a, *b), "{screen:?} {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_a_layer_has_moved_is_said_in_words() {
        assert_eq!(moved_text([0, 0]), "where the game puts it");
        assert_eq!(moved_text([12, -7]), "12 right, 7 up");
        assert_eq!(moved_text([-3, 0]), "3 left");
        assert_eq!(moved_text([0, 5]), "5 down");
    }

    #[test]
    fn boxes_stay_on_the_screen_unless_they_already_were_off_it() {
        // Covering 10..50 of a 100 long axis: 10 back, 50 forward.
        assert_eq!(travel(10.0, 50.0, 100.0), (-10, 50));
        // Partly off the left: it may stay, or go forward, never further off.
        assert_eq!(travel(-5.0, 40.0, 100.0), (-5, 60));
        // Off the right: it may stay where it is.
        assert_eq!(travel(80.0, 120.0, 100.0), (-80, 0));
    }

    #[test]
    fn boxes_that_share_a_pixel_overlap() {
        assert!(overlaps([0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0]));
        assert!(!overlaps([0.0, 0.0, 10.0, 10.0], [10.0, 0.0, 10.0, 10.0]));
    }
}
