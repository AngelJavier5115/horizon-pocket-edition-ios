//! A slider's control: its track, between a button that takes it one step back and one that takes
//! it one step on. A finger on the track lands a step or two beside the one it wants (issue 47);
//! the buttons go to it. A controller steps the row itself with Left and Right, as before.
use super::Columns;
use crate::{
    graphics_style as style,
    hud::{HudAtlas, HudBatch},
    text::Text,
};

/// The widest a control gets.
const WIDEST: f32 = 172.0;
/// Between the track and a button.
const GAP: f32 = 2.0;
/// How far beside the button at the name's side a press still counts as on it.
const REACH: f32 = 4.0;

impl Columns {
    /// Where every row's control ends.
    pub(super) fn control_end(&self) -> f32 {
        self.list_x + self.list_w - style::INSET
    }
    /// A slider's whole control: its left end, and its width with the buttons. It stays in the
    /// row's right half: a controller's focus rests on the row's middle, on nothing to press.
    pub(super) fn control(&self) -> (f32, f32) {
        let room = (self.list_w / 2.0 - style::INSET - REACH - 1.0).floor();
        let w = room.clamp(style::CONTROL_W, WIDEST);
        (self.control_end() - w, w)
    }
    /// A slider's track.
    pub(crate) fn track(&self) -> (f32, f32) {
        let (x, w) = self.control();
        let side = style::CONTROL_H + GAP;
        (x + side, w - 2.0 * side)
    }
    /// The buttons of the slider whose row is at `y`: back, and on.
    pub(super) fn steppers(&self, y: f32) -> [[f32; 4]; 2] {
        let (x, w) = self.control();
        let y = y + (style::ROW - style::CONTROL_H) / 2.0;
        [x, x + w - style::CONTROL_H].map(|x| [x, y, style::CONTROL_H, style::CONTROL_H])
    }
    /// The button a press at `x` on a slider's row is on (`true`: on), if any: they take the
    /// row's whole height, and all that is beside the track at its far end.
    pub(super) fn stepper_at(&self, x: f32) -> Option<bool> {
        let (start, _) = self.control();
        let (track, width) = self.track();
        if x > track + width {
            Some(true)
        } else {
            (start - REACH..track).contains(&x).then_some(false)
        }
    }
}

/// The two buttons of the slider at `position`, whose row is at `y`. `on`: the one the pointer is
/// on. One with nowhere left to go is greyed, as are both on a row that can't be used.
pub(super) fn draw(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    cols: &Columns,
    y: f32,
    position: f32,
    (on, live): (Option<bool>, bool),
) {
    let ends = [position > 0.0, position < 1.0];
    for (i, rect) in cols.steppers(y).into_iter().enumerate() {
        let face = Text::literal(if i == 0 { "-" } else { "+" });
        let flags = (on == Some(i == 1), live && ends[i], false);
        style::button(batch, atlas, rect, &face, flags);
    }
}
