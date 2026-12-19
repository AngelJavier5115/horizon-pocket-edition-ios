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
//!
//! The overlays that stand alone (`raised::sizeable`: the scoreboard, boss bars, effects, action
//! bar, titles, subtitles, toasts and player list) also have a row of buttons under the arrows
//! while one is picked: smaller, bigger, hide or show, and back to the game's own size
//! (`raised::Look`). Their boxes are the size they are drawn at, so what a finger holds is what it
//! sees; a hidden one stays in the editor, dimmed, so it can be picked and shown again. Every change
//! is kept for Undo with the groups, as one config.
use super::Game;
use horizon_client::{
    hud::{HudBatch, rgba},
    pvp_hud,
    raised::{self, Config, Look, PLACEABLE, Rect},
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
    /// The picked overlay one step smaller.
    SizeDown,
    /// The picked overlay one step bigger.
    SizeUp,
    /// Its size in words, between the two: not a button, it only keeps a finger off the boxes.
    SizeText,
    /// Hides the picked overlay, or shows it when it is hidden.
    Hide,
    /// Its size and its showing back to the game's own.
    ResetLook,
}

const BUTTON_W: f32 = 80.0;
const BUTTON_H: f32 = 20.0;
const GAP: f32 = 4.0;
const ARROW: f32 = 20.0;
/// The size row: Smaller and Bigger, the size between them, Hide and Reset.
const STEP_W: f32 = 24.0;
const SIZE_W: f32 = 56.0;
const HIDE_W: f32 = 44.0;
const RESET_W: f32 = 48.0;
/// How far the readout and the buttons reach down from the top of the row of three, and the room
/// kept under them.
const TOOLBAR_H: f32 = 88.0;
const MARGIN: f32 = 6.0;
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
/// nudge it a pixel, and, when it is one of the overlays that can be sized (`sized`), under them a
/// row: smaller, its size, bigger, Hide and Reset.
fn toolbar(size: (f32, f32), picked: bool, sized: bool) -> Vec<(Tool, Rect, &'static str)> {
    let row = BUTTON_W * 3.0 + GAP * 2.0;
    let left = ((size.0 - row) / 2.0).floor().max(0.0);
    let top = (size.1 / 2.0 + 10.0)
        .floor()
        .min(size.1 - TOOLBAR_H - MARGIN)
        .max(0.0);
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
        let arrows_top = top + BUTTON_H + 24.0;
        for (i, (label, step)) in arrows.into_iter().enumerate() {
            let at = [x + i as f32 * (ARROW + GAP), arrows_top, ARROW, ARROW];
            tools.push((Tool::Nudge(step), at, label));
        }
        if sized {
            let y = arrows_top + ARROW + GAP;
            let width = STEP_W * 2.0 + SIZE_W + GAP * 2.0 + 2.0 * GAP + HIDE_W + GAP + RESET_W;
            let x = ((size.0 - width) / 2.0).floor().max(0.0);
            let down = [x, y, STEP_W, BUTTON_H];
            let text = [x + STEP_W + GAP, y, SIZE_W, BUTTON_H];
            let up = [text[0] + SIZE_W + GAP, y, STEP_W, BUTTON_H];
            let hide = [up[0] + STEP_W + 2.0 * GAP, y, HIDE_W, BUTTON_H];
            let reset = [hide[0] + HIDE_W + GAP, y, RESET_W, BUTTON_H];
            tools.push((Tool::SizeDown, down, "-"));
            tools.push((Tool::SizeText, text, ""));
            tools.push((Tool::SizeUp, up, "+"));
            tools.push((Tool::Hide, hide, "Hide"));
            tools.push((Tool::ResetLook, reset, "Reset"));
        }
    }
    tools
}

/// Whether button `tool` does anything: with a layer `picked`, something to undo (`can_undo`), and
/// the `look` of the picked layer (no smaller than the least, no bigger than the most, and a reset
/// only where something is changed).
fn tool_active(tool: Tool, picked: bool, can_undo: bool, look: Look) -> bool {
    match tool {
        Tool::Undo => can_undo,
        Tool::Reset | Tool::Nudge(_) | Tool::Hide => picked,
        Tool::Done => true,
        Tool::SizeDown => picked && look.scale > raised::SCALE_MIN,
        Tool::SizeUp => picked && look.scale < raised::SCALE_MAX,
        Tool::ResetLook => picked && !look.is_default(),
        Tool::SizeText => false,
    }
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

/// What is not as the game has it for a layer, in words: how far it is moved, how big it is made
/// and that it is hidden ("12 right, 7 up, 80%, hidden"); "where the game puts it" when none.
fn state_text(shift: [i32; 2], look: Look) -> String {
    let mut parts = Vec::new();
    if shift != [0, 0] {
        parts.push(moved_text(shift));
    }
    if look.scale != raised::SCALE_FULL {
        parts.push(format!("{}%", look.scale));
    }
    if look.hidden {
        parts.push("hidden".to_owned());
    }
    if parts.is_empty() {
        moved_text(shift)
    } else {
        parts.join(", ")
    }
}

/// The readout for a picked layer called `name`: its state, the layers that go with it, and, for an
/// overlay with a `look` that is still as the game has it, where to find its size and Hide, when
/// the line still `fits` the view.
fn picked_text(
    name: &str,
    shift: [i32; 2],
    look: Option<Look>,
    with: &[String],
    fits: impl Fn(&str) -> bool,
) -> String {
    let mut line = format!("{name}: {}", state_text(shift, look.unwrap_or_default()));
    if !with.is_empty() {
        line = format!("{line}. Goes with {}", with.join(", "));
    }
    if look.is_some_and(|look| look.is_default()) {
        let hinted = format!("{line}. Size and Hide are below");
        if fits(&hinted) {
            return hinted;
        }
    }
    line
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

/// Each layer's box in the HUD's own coordinates, where it stands now, and whether it drew
/// anything: what it drew this frame (`seen`, as big as it is made) or, where it drew nothing, its
/// stand-in in an area of `area`, made as big as the layer's look says, and moved as `shift` says.
fn place_boxes(
    seen: &[(String, Rect)],
    area: (f32, f32),
    shift: impl Fn(&str) -> [i32; 2],
    look: impl Fn(&str) -> Look,
) -> Vec<(&'static str, Rect, bool)> {
    PLACEABLE
        .iter()
        .filter_map(|&id| {
            let drawn = seen.iter().find(|(name, _)| name == id).map(|(_, r)| *r);
            let [x, y, bw, bh] = match drawn {
                Some(rect) => rect,
                None => raised::looked_rect(id, look(id), raised::stand_in(id, area.0, area.1)?),
            };
            let [dx, dy] = shift(id);
            Some((id, [x + dx as f32, y + dy as f32, bw, bh], drawn.is_some()))
        })
        .collect()
}

/// The layer under `point` (HUD coordinates) among `boxes`: of those there, the smallest, which a
/// bigger one around it would otherwise hide. A finger a little off a box still has it.
fn box_at(boxes: &[(&'static str, Rect, bool)], point: [f32; 2]) -> Option<&'static str> {
    boxes
        .iter()
        .filter(|(_, [x, y, w, h], _)| {
            point[0] >= x - SLOP
                && point[0] < x + w + SLOP
                && point[1] >= y - SLOP
                && point[1] < y + h + SLOP
        })
        .min_by(|a, b| (a.1[2] * a.1[3]).total_cmp(&(b.1[2] * b.1[3])))
        .map(|(id, ..)| *id)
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
        place_boxes(
            &self.ui.raised_seen,
            self.raised_area_size(),
            |id| self.raised_shift(id),
            |id| self.raised_look(id),
        )
    }

    /// The layer under `point` (HUD coordinates): of those there, the smallest, which a bigger one
    /// around it would otherwise hide.
    fn raised_box_at(&self, point: [f32; 2]) -> Option<&'static str> {
        box_at(&self.raised_boxes(), point)
    }

    /// A press: a button, else the layer under the cursor, which the finger then holds (the right
    /// button sends a layer back to where the game puts it).
    pub(super) fn raised_place_press(&mut self, right: bool) {
        let size = self.gui_size();
        let selected = self.raised_place().and_then(|p| p.selected);
        let sized = selected.is_some_and(raised::sizeable);
        for (tool, [x, y, w, h], _) in toolbar(size, selected.is_some(), sized) {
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
        let (picked, can_undo) = (place.selected, !place.undo.is_empty());
        let look = picked.map_or_else(Look::default, |id| self.settings.raised.look(id));
        tool_active(tool, picked.is_some(), can_undo, look)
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
            Tool::SizeDown | Tool::SizeUp => {
                if let Some(id) = picked {
                    self.raised_edit(|config| config.step_scale(id, tool == Tool::SizeUp));
                }
            }
            Tool::Hide => {
                if let Some(id) = picked {
                    self.raised_edit(|config| {
                        let hidden = config.look(id).hidden;
                        config.set_hidden(id, !hidden)
                    });
                }
            }
            Tool::ResetLook => {
                if let Some(id) = picked {
                    self.raised_edit(|config| {
                        config.reset_look(id);
                        true
                    });
                }
            }
            Tool::SizeText => {}
        }
    }

    /// Moves layer `id` by `delta` more pixels, kept for Undo.
    fn raised_change(&mut self, id: &'static str, delta: [i32; 2]) {
        self.raised_edit(|config| {
            *config = config.placed(id, delta);
            true
        });
    }

    /// Changes the config with `edit` (which says whether it could), and keeps what it was for
    /// Undo and what it is in the settings, unless nothing changed.
    fn raised_edit(&mut self, edit: impl FnOnce(&mut Config) -> bool) {
        let before = self.settings.raised.clone();
        let mut after = before.clone();
        if !edit(&mut after) || after == before {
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
        let sized = selected.is_some_and(raised::sizeable);
        let look = selected.map_or_else(Look::default, |id| self.settings.raised.look(id));
        let atlas = &self.gui.atlas;
        let readout = match (selected, shift) {
            (Some(id), Some(shift)) => {
                let others: Vec<String> = together
                    .iter()
                    .filter(|other| other.as_str() != id)
                    .map(|other| raised::layer_name(other))
                    .collect();
                // No wider than the view less a little room, or the plate runs off its edges.
                let fits = |line: &str| atlas.font.width_text(&Text::literal(line)) + 8.0 <= w;
                let name = raised::layer_name(id);
                picked_text(&name, shift, sized.then_some(look), &others, fits)
            }
            _ => format!(
                "Profile: {}. Drag a box to move it. Tap one to pick it.",
                self.settings.raised.profile_active()
            ),
        };
        let picked = selected.is_some();
        let tools = toolbar((w, h), picked, sized);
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
            let mut name = raised::layer_name(id);
            if self.settings.raised.look(id).hidden {
                name.push_str(" (hidden)");
            }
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
                if tool == Tool::SizeText {
                    // Its size, in a plate between the two buttons that change it.
                    let text = Text::literal(format!("Size {}%", look.scale));
                    let tw = atlas.font.width_text(&text);
                    batch.fill(atlas, x, y, bw, bh, rgba(0, 0, 0, 170));
                    let tx = x + ((bw - tw) / 2.0).floor();
                    batch.text_styled(atlas, &text, tx, y + 6.0, u32::MAX, true);
                    continue;
                }
                let active = tool_active(tool, picked, can_undo, look);
                let label = if tool == Tool::Hide && look.hidden {
                    "Show"
                } else {
                    label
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

    /// The screens a HUD is laid out in: the smallest the game makes, a wide one, and the tall and
    /// the wide shapes of a phone.
    const SCREENS: [(f32, f32); 7] = [
        (320.0, 180.0),
        (320.0, 240.0),
        (427.0, 240.0),
        (569.0, 262.0),
        (393.0, 852.0),
        (852.0, 393.0),
        (640.0, 294.0),
    ];

    #[test]
    fn the_buttons_sit_in_the_middle_clear_of_each_other_and_the_edges() {
        for screen in SCREENS {
            for (picked, sized, count) in [(false, false, 3), (true, false, 7), (true, true, 12)] {
                let tools = toolbar(screen, picked, sized);
                assert_eq!(tools.len(), count, "{screen:?} {picked} {sized}");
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
    fn the_size_row_is_under_the_arrows_in_the_order_smaller_size_bigger_hide_reset() {
        for screen in SCREENS {
            let tools = toolbar(screen, true, true);
            let find = |tool: Tool| {
                tools
                    .iter()
                    .find(|(t, ..)| *t == tool)
                    .map(|(_, r, l)| (*r, *l))
            };
            let (down, _) = find(Tool::SizeDown).unwrap();
            let (text, _) = find(Tool::SizeText).unwrap();
            let (up, _) = find(Tool::SizeUp).unwrap();
            let (hide, hide_label) = find(Tool::Hide).unwrap();
            let (reset, _) = find(Tool::ResetLook).unwrap();
            let arrows = tools
                .iter()
                .filter(|(t, ..)| matches!(t, Tool::Nudge(_)))
                .map(|(_, r, _)| *r)
                .collect::<Vec<_>>();
            assert_eq!(arrows.len(), 4);
            let arrows_bottom = arrows.iter().map(|r| r[1] + r[3]).fold(0.0, f32::max);
            // One row, under the arrows, left to right in the order a finger reads them.
            for rect in [down, text, up, hide, reset] {
                assert_eq!(rect[1], down[1], "{screen:?}");
                assert_eq!(rect[3], BUTTON_H);
                assert!(rect[1] >= arrows_bottom, "{screen:?} under the arrows");
            }
            assert!(down[0] < text[0] && text[0] < up[0] && up[0] < hide[0] && hide[0] < reset[0]);
            // Centred, as the rows above it are.
            let (left, right) = (down[0], reset[0] + reset[2]);
            assert!(
                ((left + right) / 2.0 - screen.0 / 2.0).abs() <= 1.0,
                "{screen:?}"
            );
            // The buttons a finger presses are no smaller than the arrows.
            for rect in [down, up, hide, reset] {
                assert!(rect[2] >= ARROW && rect[3] >= ARROW, "{screen:?} {rect:?}");
            }
            assert_eq!(hide_label, "Hide");
            // No overlap in portrait or landscape with the layers' own readout either: it is above
            // the arrows, which are above the row.
            assert!(down[1] > arrows_bottom - 1.0);
        }
        // Not picked, or an overlay that has no size: no row.
        for (picked, sized) in [(false, false), (false, true), (true, false)] {
            let tools = toolbar((320.0, 240.0), picked, sized);
            assert!(
                tools.iter().all(|(t, ..)| !matches!(
                    t,
                    Tool::SizeDown | Tool::SizeUp | Tool::SizeText | Tool::Hide | Tool::ResetLook
                )),
                "{picked} {sized}"
            );
        }
        // The three buttons above are where they were, whatever is picked.
        let unpicked = toolbar((427.0, 240.0), false, false);
        let sized = toolbar((427.0, 240.0), true, true);
        assert_eq!(unpicked[..], sized[..3]);
    }

    #[test]
    fn a_button_is_ready_when_it_has_something_to_do() {
        let default = Look::default();
        let look = |scale, hidden| Look { scale, hidden };
        // Nothing picked: only Undo (with something to undo) and Done.
        for tool in [
            Tool::Reset,
            Tool::Nudge([1, 0]),
            Tool::SizeDown,
            Tool::SizeUp,
            Tool::Hide,
            Tool::ResetLook,
            Tool::SizeText,
        ] {
            assert!(!tool_active(tool, false, true, default), "{tool:?}");
        }
        assert!(tool_active(Tool::Done, false, false, default));
        assert!(!tool_active(Tool::Undo, true, false, default));
        assert!(tool_active(Tool::Undo, false, true, default));
        // Picked: the arrows, Reset Layer and Hide always.
        for tool in [Tool::Reset, Tool::Nudge([0, 1]), Tool::Hide] {
            assert!(tool_active(tool, true, false, default), "{tool:?}");
            assert!(tool_active(tool, true, false, look(30, true)), "{tool:?}");
        }
        // Smaller and bigger stop at the ends of the scale.
        assert!(tool_active(Tool::SizeDown, true, false, default));
        assert!(tool_active(Tool::SizeUp, true, false, default));
        assert!(!tool_active(
            Tool::SizeDown,
            true,
            false,
            look(raised::SCALE_MIN, false)
        ));
        assert!(tool_active(
            Tool::SizeUp,
            true,
            false,
            look(raised::SCALE_MIN, false)
        ));
        assert!(tool_active(
            Tool::SizeDown,
            true,
            false,
            look(raised::SCALE_MAX, false)
        ));
        assert!(!tool_active(
            Tool::SizeUp,
            true,
            false,
            look(raised::SCALE_MAX, false)
        ));
        // Reset only where something is changed: the size, or the showing.
        assert!(!tool_active(Tool::ResetLook, true, false, default));
        assert!(tool_active(Tool::ResetLook, true, false, look(80, false)));
        assert!(tool_active(Tool::ResetLook, true, false, look(100, true)));
        // The size in words is not a button.
        assert!(!tool_active(Tool::SizeText, true, true, look(80, true)));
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

    #[test]
    fn what_is_not_as_the_game_has_it_is_said_in_words() {
        let look = |scale, hidden| Look { scale, hidden };
        let none = [0, 0];
        assert_eq!(state_text(none, Look::default()), "where the game puts it");
        assert_eq!(state_text([12, -7], Look::default()), "12 right, 7 up");
        assert_eq!(state_text(none, look(80, false)), "80%");
        assert_eq!(state_text(none, look(100, true)), "hidden");
        assert_eq!(state_text(none, look(30, true)), "30%, hidden");
        assert_eq!(state_text([-3, 0], look(150, true)), "3 left, 150%, hidden");
    }

    #[test]
    fn the_readout_of_a_picked_layer_says_its_size_and_where_to_find_it_when_it_fits() {
        let look = |scale, hidden| Look { scale, hidden };
        let roomy = |_: &str| true;
        let cramped = |_: &str| false;
        let with = ["Hotbar".to_owned(), "Chat".to_owned()];
        // A layer that has no size says nothing of one, fitting or not.
        for fits in [&roomy as &dyn Fn(&str) -> bool, &cramped] {
            assert_eq!(
                picked_text("Hotbar", [0, -2], None, &[], fits),
                "Hotbar: 2 up"
            );
            assert_eq!(
                picked_text("Hotbar", [0, 0], None, &with, fits),
                "Hotbar: where the game puts it. Goes with Hotbar, Chat"
            );
        }
        // An overlay left as the game has it points at the row of buttons, when the line fits.
        assert_eq!(
            picked_text("Scoreboard", [0, 0], Some(Look::default()), &[], roomy),
            "Scoreboard: where the game puts it. Size and Hide are below"
        );
        assert_eq!(
            picked_text("Scoreboard", [0, 0], Some(Look::default()), &[], cramped),
            "Scoreboard: where the game puts it"
        );
        assert_eq!(
            picked_text("Action Bar", [0, -2], Some(Look::default()), &with, roomy),
            "Action Bar: 2 up. Goes with Hotbar, Chat. Size and Hide are below"
        );
        // Once its size or its showing is changed, the line says so and needs no pointing.
        assert_eq!(
            picked_text("Scoreboard", [0, 0], Some(look(80, false)), &[], roomy),
            "Scoreboard: 80%"
        );
        assert_eq!(
            picked_text("Toasts", [5, 0], Some(look(100, true)), &[], roomy),
            "Toasts: 5 right, hidden"
        );
    }

    /// What the HUD drew this frame, as big as it is drawn, and what the editor makes of it.
    fn drawn(boxes: &[(&str, Rect)]) -> Vec<(String, Rect)> {
        boxes.iter().map(|(id, r)| (id.to_string(), *r)).collect()
    }

    fn find(boxes: &[(&'static str, Rect, bool)], id: &str) -> (Rect, bool) {
        let (_, rect, drawn) = boxes.iter().find(|(name, ..)| *name == id).unwrap();
        (*rect, *drawn)
    }

    #[test]
    fn a_box_is_what_the_layer_drew_moved_and_a_stand_in_where_it_drew_nothing() {
        let no_shift = |_: &str| [0, 0];
        let full = |_: &str| Look::default();
        let seen = drawn(&[(raised::SCOREBOARD, [330.0, 80.0, 48.0, 30.0])]);
        let boxes = place_boxes(&seen, (427.0, 240.0), no_shift, full);
        // What it drew is its box, and is said to have drawn.
        assert_eq!(
            find(&boxes, raised::SCOREBOARD),
            ([330.0, 80.0, 48.0, 30.0], true)
        );
        // Every layer the editor can place has a box, and the others are stand-ins.
        assert_eq!(boxes.len(), PLACEABLE.len());
        let (stand, was_drawn) = find(&boxes, raised::TITLES);
        assert!(!was_drawn);
        assert_eq!(
            Some(stand),
            raised::stand_in(raised::TITLES, 427.0, 240.0),
            "a stand-in as it is at full size"
        );
        // The groups' shift moves a box, drawn or not.
        let shift = |id: &str| {
            if id == raised::SCOREBOARD || id == raised::TITLES {
                [-4, 6]
            } else {
                [0, 0]
            }
        };
        let boxes = place_boxes(&seen, (427.0, 240.0), shift, full);
        assert_eq!(
            find(&boxes, raised::SCOREBOARD).0,
            [326.0, 86.0, 48.0, 30.0]
        );
        let [x, y, w, h] = stand;
        assert_eq!(find(&boxes, raised::TITLES).0, [x - 4.0, y + 6.0, w, h]);
    }

    #[test]
    fn the_box_of_a_stand_in_is_as_big_as_the_layer_is_made_and_a_drawn_one_is_not_made_twice() {
        let no_shift = |_: &str| [0, 0];
        let half = |id: &str| {
            if id == raised::SCOREBOARD || id == raised::TOASTS {
                Look {
                    scale: 50,
                    hidden: false,
                }
            } else {
                Look::default()
            }
        };
        // Nothing drawn: the stand-in is sized, about the point the layer is anchored at.
        let boxes = place_boxes(&[], (427.0, 240.0), no_shift, half);
        for id in [raised::SCOREBOARD, raised::TOASTS] {
            let stand = raised::stand_in(id, 427.0, 240.0).unwrap();
            let (rect, drawn) = find(&boxes, id);
            assert!(!drawn);
            assert_eq!(rect, raised::looked_rect(id, half(id), stand));
            assert!(
                (rect[2] - stand[2] / 2.0).abs() < 1e-3 && (rect[3] - stand[3] / 2.0).abs() < 1e-3
            );
            assert!(
                rect[0] >= stand[0] - 1e-3 && rect[1] >= stand[1] - 1e-3,
                "{id} stays inside"
            );
        }
        // Drawn: the measured box already is the size it was drawn at, which is not made smaller
        // again.
        let seen = drawn(&[(raised::SCOREBOARD, [378.0, 95.0, 48.0, 30.0])]);
        let boxes = place_boxes(&seen, (427.0, 240.0), no_shift, half);
        assert_eq!(
            find(&boxes, raised::SCOREBOARD),
            ([378.0, 95.0, 48.0, 30.0], true)
        );
        // Not an overlay: a look it was never given changes nothing.
        let odd = |_: &str| Look {
            scale: 50,
            hidden: true,
        };
        let boxes = place_boxes(&[], (427.0, 240.0), no_shift, odd);
        assert_eq!(
            find(&boxes, raised::HOTBAR).0,
            raised::stand_in(raised::HOTBAR, 427.0, 240.0).unwrap()
        );
    }

    #[test]
    fn a_finger_has_the_box_a_layer_is_drawn_in_not_the_one_it_was_and_a_hidden_one_too() {
        let no_shift = |_: &str| [0, 0];
        let full = |_: &str| Look::default();
        // The scoreboard at full size was 330..426 by 80..140; made half the size it keeps its
        // right edge and the middle of its height: 378..426 by 95..125.
        let seen = drawn(&[(raised::SCOREBOARD, [378.0, 95.0, 48.0, 30.0])]);
        let boxes = place_boxes(&seen, (427.0, 240.0), no_shift, full);
        assert_eq!(box_at(&boxes, [400.0, 110.0]), Some(raised::SCOREBOARD));
        // Where the box was and is not any more: not it (a little off a box still has it).
        assert_eq!(box_at(&boxes, [340.0, 110.0]), None);
        assert_eq!(
            box_at(&boxes, [378.0 - 2.0, 110.0]),
            Some(raised::SCOREBOARD)
        );
        assert_eq!(box_at(&boxes, [378.0 - 6.0, 110.0]), None);
        assert_eq!(box_at(&boxes, [400.0, 95.0 - 5.0]), None);
        // A hidden overlay is still drawn (dimmed) in the editor and measured: it is picked as
        // any other, and a stand-in one that is hidden too.
        let hidden = |id: &str| Look {
            scale: 100,
            hidden: id == raised::SCOREBOARD || id == raised::TITLES,
        };
        let boxes = place_boxes(&seen, (427.0, 240.0), no_shift, hidden);
        assert_eq!(box_at(&boxes, [400.0, 110.0]), Some(raised::SCOREBOARD));
        let [x, y, w, h] = find(&boxes, raised::TITLES).0;
        assert_eq!(
            box_at(&boxes, [x + w / 2.0, y + h / 2.0]),
            Some(raised::TITLES)
        );
        // Of two boxes over a point, the smaller: a layer is not lost under a bigger one.
        let nested = vec![
            ("big", [0.0, 0.0, 100.0, 100.0], true),
            ("small", [40.0, 40.0, 10.0, 10.0], true),
        ];
        assert_eq!(box_at(&nested, [45.0, 45.0]), Some("small"));
        assert_eq!(box_at(&nested, [10.0, 10.0]), Some("big"));
        assert_eq!(box_at(&nested, [300.0, 300.0]), None);
    }
}
