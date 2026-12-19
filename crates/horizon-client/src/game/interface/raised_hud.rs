// Follows Raised (https://github.com/yurisuika/Raised), by Yurisuika, which is under the GNU Lesser
// General Public License v3.0 or later: each layer of the HUD is moved as it is drawn, here around
// what each layer of Horizon's HUD draws. Horizon PE's own Rust (THIRD_PARTY_NOTICES.md).

//! Raised on the HUD: each layer of the HUD moves by what the player's groups give it
//! (`horizon_client::raised`), what it draws and, where a finger or a pointer reads it, where it
//! reads it. The layers draw as they always did and are moved after, by their vertices and the
//! scissors of the items among them. The overlays that stand alone (`raised::sizeable`) are first
//! drawn bigger or smaller about the point of their box they are anchored to, or taken away when the
//! player hides them (`raised::Look`); the sum and the order are in [`apply`].
use super::Game;
use horizon_client::hud::{Blend, HudBatch};
use horizon_client::raised::{self, Look};

/// Where the HUD's own area stands while Raised's editor is open (`raised_place.rs`): the HUD lays
/// itself out in the screen less its safe margins, and less of its height where the hotbar is
/// drawn bigger.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::game) struct RaisedArea {
    /// Its top left corner in the window's GUI pixels.
    pub(in crate::game) origin: [f32; 2],
    /// The size the layers lay out in.
    pub(in crate::game) size: [f32; 2],
}

/// What is drawn between `begin` and `finish` is moved by `finish`.
pub(super) struct HudShift {
    first_vertex: usize,
    first_blend: usize,
}

impl HudShift {
    pub(super) fn begin(batch: &HudBatch) -> Self {
        Self {
            first_vertex: batch.vertices.len(),
            first_blend: batch.blends.len(),
        }
    }

    /// The box of what was drawn since `begin`, before it is moved: x, y, width, height. None when
    /// nothing was.
    pub(super) fn bounds(&self, batch: &HudBatch) -> Option<[f32; 4]> {
        let drawn = batch.vertices.get(self.first_vertex..)?;
        let first = drawn.first()?;
        let mut lo = first.pos;
        let mut hi = first.pos;
        for vertex in drawn {
            lo = [lo[0].min(vertex.pos[0]), lo[1].min(vertex.pos[1])];
            hi = [hi[0].max(vertex.pos[0]), hi[1].max(vertex.pos[1])];
        }
        Some([lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]])
    }

    /// Draws what was drawn since `begin` `factor` times its size, about `pivot` (GUI pixels): the
    /// vertices, and the scissors of the items among them.
    pub(super) fn resize(&self, batch: &mut HudBatch, pivot: [f32; 2], factor: f32) {
        let scale = batch.scale;
        let vertices = batch
            .vertices
            .get_mut(self.first_vertex..)
            .unwrap_or_default();
        let blends = batch.blends.get_mut(self.first_blend..).unwrap_or_default();
        raised::resize_run(vertices, blends, scale, pivot, factor);
    }

    /// Takes away what was drawn since `begin`, the runs of it too.
    pub(super) fn discard(self, batch: &mut HudBatch) {
        raised::discard_run(
            &mut batch.vertices,
            &mut batch.blends,
            self.first_vertex,
            self.first_blend,
        );
    }

    /// Dims what was drawn since `begin`, to `percent` of its opacity.
    pub(super) fn dim(&self, batch: &mut HudBatch, percent: u32) {
        let vertices = batch
            .vertices
            .get_mut(self.first_vertex..)
            .unwrap_or_default();
        raised::dim_run(vertices, percent);
    }

    /// Moves what was drawn since `begin` by `shift` GUI pixels (x, y).
    pub(super) fn finish(self, batch: &mut HudBatch, shift: [i32; 2]) {
        if shift == [0, 0] {
            return;
        }
        let [dx, dy] = shift.map(|v| v as f32);
        for vertex in &mut batch.vertices[self.first_vertex..] {
            vertex.pos[0] += dx;
            vertex.pos[1] += dy;
        }
        // An item's scissor is in pixels, and a layer moved up or left of the screen's corner
        // has none left there.
        let [px, py] = [dx, dy].map(|v| (v * batch.scale).round() as i64);
        for (_, blend) in &mut batch.blends[self.first_blend..] {
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                rect[0] = (i64::from(rect[0]) + px).max(0) as u32;
                rect[1] = (i64::from(rect[1]) + py).max(0) as u32;
            }
        }
    }
}

/// What Raised does with what layer `id` drew since `mark`: hidden, it is taken away (kept, and
/// dimmed, while Raised's editor is `measuring`, so it can be picked and shown again); then drawn
/// bigger or smaller about the point of its box the layer is anchored to; then moved by `shift`.
/// The order is the one the editor's boxes are made in: a box is sized where it stands, and the
/// groups move it. Gives the box of what is left, sized and not yet moved, when `measuring`.
fn apply(
    mark: HudShift,
    batch: &mut HudBatch,
    id: &str,
    look: Look,
    shift: [i32; 2],
    measuring: bool,
) -> Option<[f32; 4]> {
    let sized = look.scale != raised::SCALE_FULL;
    let mut seen = if measuring || sized {
        mark.bounds(batch)
    } else {
        None
    };
    if look.hidden {
        if !measuring {
            mark.discard(batch);
            return None;
        }
        mark.dim(batch, raised::HIDDEN_ALPHA);
    }
    if sized && let Some(rect) = seen {
        let pivot = raised::pivot(raised::anchor(id), rect);
        mark.resize(batch, pivot, look.factor());
        seen = Some(raised::scale_rect(rect, pivot, look.factor()));
    }
    mark.finish(batch, shift);
    seen.filter(|_| measuring)
}

impl Game<'_> {
    /// By how much Raised moves HUD layer `id` (`horizon_client::raised`), in GUI pixels (x, y).
    /// Only on a phone or a tablet: the mod is a part of the touch screen's HUD.
    pub(in crate::game) fn raised_shift(&self, id: &str) -> [i32; 2] {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.settings.raised.shift(id)
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = id;
            [0, 0]
        }
    }

    /// How Raised makes HUD layer `id` look: its size, and whether it shows. Only on a phone or a
    /// tablet, as the move is, and only for the overlays that stand alone.
    pub(in crate::game) fn raised_look(&self, id: &str) -> Look {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.settings.raised.look(id)
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = id;
            Look::default()
        }
    }

    /// By how much Raised moves the HUD layer a mod registered, `id` (`<mod id>:<path>`): as the
    /// groups that hold it say, and, when none does, as its "unknown" layer, where the mod puts
    /// the layers it was not told of.
    pub(in crate::game) fn raised_mod_layer_shift(&self, id: &str) -> [i32; 2] {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let raised = &self.settings.raised;
            if raised.holds(id) {
                raised.shift(id)
            } else {
                raised.shift(horizon_client::raised::UNKNOWN)
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = id;
            [0, 0]
        }
    }

    /// Draws with `draw`, then does with what it drew what Raised says of layer `id`: sizes it,
    /// hides it, and moves it ([`apply`]). A layer the player has not touched is drawn as it was.
    pub(in crate::game) fn raised_layer<R>(
        &mut self,
        id: &str,
        batch: &mut HudBatch,
        draw: impl FnOnce(&mut Self, &mut HudBatch) -> R,
    ) -> R {
        let shift = self.raised_shift(id);
        let look = self.raised_look(id);
        // While Raised's editor is open each layer's box is measured, moved or not.
        let measuring = self.raised_recording();
        if shift == [0, 0] && look.is_default() && !measuring {
            return draw(self, batch);
        }
        let mark = HudShift::begin(batch);
        let drawn = draw(self, batch);
        let seen = apply(mark, batch, id, look, shift, measuring);
        if measuring {
            self.raised_note_box(id, seen);
        }
        drawn
    }

    /// Keeps the box of what a layer drew this frame, as big as it is drawn and before Raised moved
    /// it, joined to what the layer drew of it already (the hotbar's layer is drawn by several of
    /// the game's).
    fn raised_note_box(&mut self, id: &str, rect: Option<[f32; 4]>) {
        let Some([x, y, w, h]) = rect else {
            return;
        };
        match self.ui.raised_seen.iter_mut().find(|(seen, _)| seen == id) {
            Some((_, seen)) => {
                let (left, top) = (seen[0].min(x), seen[1].min(y));
                let right = (seen[0] + seen[2]).max(x + w);
                let bottom = (seen[1] + seen[3]).max(y + h);
                *seen = [left, top, right - left, bottom - top];
            }
            None => self.ui.raised_seen.push((id.to_owned(), [x, y, w, h])),
        }
    }

    /// A new frame of the HUD begins, in an area of `size` whose corner stands at `margins`: what
    /// the editor measured last frame is forgotten.
    pub(in crate::game) fn raised_note_area(&mut self, margins: [f32; 4], size: [f32; 2]) {
        if !self.raised_recording() {
            return;
        }
        self.ui.raised_seen.clear();
        self.ui.raised_area = RaisedArea {
            origin: [margins[0], margins[1]],
            size,
        };
    }

    /// Mends the hotbar's selection indicator: the square sprite (a pack's, else the mod's own)
    /// takes the vanilla one's place where the setting says, and otherwise, once Raised has
    /// lifted the hotbar, the vanilla sprite gets the row it is short of, a row that was below the
    /// screen's edge until now (`horizon_client::raised::mend_selection`).
    pub(in crate::game) fn raised_mend_hotbar(
        &self,
        draws: &mut Vec<horizon_client::hud_layout::GuiDraw>,
    ) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let raised = &self.settings.raised;
            let how = raised.settings.selection_indicator;
            if how != horizon_client::raised::SelectionIndicator::None {
                let lifted = raised.shift(horizon_client::raised::HOTBAR)[1] < 0;
                // Whether a resource pack brought its own square sprite (Auto looks for it).
                let pack = self
                    .gui
                    .atlas
                    .sprites
                    .contains_key(horizon_client::raised::SQUARE_SPRITE_KEY);
                horizon_client::raised::mend_selection(draws, how, pack, lifted);
            }
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = draws;
        }
    }

    /// Where a point of the screen (GUI pixels, as the HUD's area has them) is in layer `id`
    /// before Raised moved it: what a touch or a pointer on the layer asks.
    pub(in crate::game) fn raised_unshifted(&self, id: &str, point: [f32; 2]) -> [f32; 2] {
        let [dx, dy] = self.raised_shift(id);
        [point[0] - dx as f32, point[1] - dy as f32]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_client::hud::HudVertex;

    fn vertex(x: f32, y: f32) -> HudVertex {
        HudVertex {
            pos: [x, y],
            ..bytemuck::Zeroable::zeroed()
        }
    }

    #[test]
    fn a_layer_moves_what_it_drew_and_its_items_scissors_and_nothing_else() {
        let mut batch = HudBatch::scratch([800, 600]);
        let scale = batch.scale;
        // Drawn before the layer: it stays.
        batch.vertices.push(vertex(1.0, 2.0));
        batch.blends.push((0..1, Blend::Depth([10, 10, 5, 5])));
        let mark = HudShift::begin(&batch);
        batch.vertices.push(vertex(10.0, 20.0));
        batch.vertices.push(vertex(14.0, 24.0));
        batch.blends.push((1..3, Blend::Depth([100, 200, 30, 30])));
        batch
            .blends
            .push((3..4, Blend::DepthGlint([100, 200, 30, 30])));
        batch.blends.push((4..5, Blend::Alpha));
        mark.finish(&mut batch, [3, -5]);
        assert_eq!(batch.vertices[0].pos, [1.0, 2.0]);
        assert_eq!(batch.vertices[1].pos, [13.0, 15.0]);
        assert_eq!(batch.vertices[2].pos, [17.0, 19.0]);
        assert_eq!(batch.blends[0].1, Blend::Depth([10, 10, 5, 5]));
        let (px, py) = ((3.0 * scale).round() as i64, (-5.0 * scale).round() as i64);
        let moved = [(100 + px) as u32, (200 + py) as u32, 30, 30];
        assert_eq!(batch.blends[1].1, Blend::Depth(moved));
        assert_eq!(batch.blends[2].1, Blend::DepthGlint(moved));
        assert_eq!(batch.blends[3].1, Blend::Alpha);
        // A layer moved past the screen's corner has no scissor left there, not a wrapped one.
        let mark = HudShift::begin(&batch);
        batch.vertices.push(vertex(0.0, 0.0));
        batch.blends.push((5..6, Blend::Depth([4, 4, 8, 8])));
        mark.finish(&mut batch, [-1000, -1000]);
        assert_eq!(batch.blends[4].1, Blend::Depth([0, 0, 8, 8]));
        // Not moved: nothing changes.
        let before = batch.vertices[1].pos;
        HudShift::begin(&batch).finish(&mut batch, [0, 0]);
        assert_eq!(batch.vertices[1].pos, before);
    }

    #[test]
    fn the_box_of_a_layer_is_what_it_drew_since_it_began_before_it_is_moved() {
        let mut batch = HudBatch::scratch([800, 600]);
        // Drawn before the layer: not in its box.
        batch.vertices.push(vertex(500.0, 400.0));
        let mark = HudShift::begin(&batch);
        assert_eq!(mark.bounds(&batch), None, "nothing drawn yet");
        batch.vertices.push(vertex(10.0, 20.0));
        batch.vertices.push(vertex(40.0, 25.0));
        batch.vertices.push(vertex(12.0, 50.0));
        assert_eq!(mark.bounds(&batch), Some([10.0, 20.0, 30.0, 30.0]));
        // Moving it afterwards does not change what was measured before.
        let measured = mark.bounds(&batch);
        mark.finish(&mut batch, [7, 7]);
        assert_eq!(measured, Some([10.0, 20.0, 30.0, 30.0]));
        assert_eq!(batch.vertices[1].pos, [17.0, 27.0]);
    }

    fn colored(x: f32, y: f32, color: u32) -> HudVertex {
        HudVertex {
            color,
            ..vertex(x, y)
        }
    }

    fn looks(scale: u8, hidden: bool) -> Look {
        Look { scale, hidden }
    }

    /// A scoreboard-like layer drawn from the batch's next vertex: a box of 300 to 396 by 100 to
    /// 160 GUI pixels, and an item inside it, 300 to 320 by 110 to 130, with its scissor in pixels
    /// at two to a GUI pixel (an 800 by 600 window).
    fn board(batch: &mut HudBatch) -> HudShift {
        let mark = HudShift::begin(batch);
        let first = batch.vertices.len() as u32;
        for (x, y) in [
            (300.0, 100.0),
            (396.0, 100.0),
            (396.0, 160.0),
            (300.0, 160.0),
        ] {
            batch.vertices.push(colored(x, y, 0xFFFF_FFFF));
        }
        batch.vertices.push(colored(300.0, 110.0, 0xFFFF_FFFF));
        batch.vertices.push(colored(320.0, 130.0, 0xFFFF_FFFF));
        batch
            .blends
            .push((first + 4..first + 6, Blend::Depth([600, 220, 40, 40])));
        mark
    }

    fn places(batch: &HudBatch) -> Vec<[f32; 2]> {
        batch.vertices.iter().map(|v| v.pos).collect()
    }

    #[test]
    fn a_layer_at_another_size_is_sized_about_its_anchor_and_then_moved() {
        let mut batch = HudBatch::scratch([800, 600]);
        assert_eq!(batch.scale, 2.0);
        // Before the layer: it stays.
        batch.vertices.push(vertex(5.0, 5.0));
        let mark = board(&mut batch);
        // The scoreboard is anchored to the right: at half its size it keeps its right edge and the
        // middle of its height, (396, 130), and the groups' shift then moves what is left.
        let seen = apply(
            mark,
            &mut batch,
            raised::SCOREBOARD,
            looks(50, false),
            [-5, 10],
            true,
        );
        assert_eq!(seen, Some([348.0, 115.0, 48.0, 30.0]), "sized, not moved");
        assert_eq!(
            places(&batch),
            [
                [5.0, 5.0],
                [343.0, 125.0],
                [391.0, 125.0],
                [391.0, 155.0],
                [343.0, 155.0],
                // The item: 348 to 358 by 120 to 130 sized, moved by -5 and 10.
                [343.0, 130.0],
                [353.0, 140.0],
            ]
        );
        // Its scissor is in pixels, at two to a GUI pixel: about (792, 260) and half its size it is
        // 696 to 716 by 240 to 260, and the shift moves it by -10 and 20 pixels.
        assert_eq!(batch.blends, [(5..7, Blend::Depth([686, 260, 20, 20]))]);
    }

    #[test]
    fn a_layer_is_sized_where_it_is_drawn_and_moved_after() {
        for (scale, shift) in [
            (50u8, [10, -4]),
            (150, [-30, 12]),
            (30, [0, 20]),
            (70, [2, 2]),
        ] {
            let mut batch = HudBatch::scratch([800, 600]);
            let mark = board(&mut batch);
            let seen = apply(
                mark,
                &mut batch,
                raised::SCOREBOARD,
                looks(scale, false),
                shift,
                true,
            )
            .unwrap();
            let f = f32::from(scale) / 100.0;
            let (sx, sy) = (shift[0] as f32, shift[1] as f32);
            // The right edge (396) and the middle of the height (130) are where they were drawn;
            // the shift is added to the sized box, and is not sized itself.
            let want = [
                [396.0 - 96.0 * f + sx, 130.0 - 30.0 * f + sy],
                [396.0 + sx, 130.0 - 30.0 * f + sy],
                [396.0 + sx, 130.0 + 30.0 * f + sy],
                [396.0 - 96.0 * f + sx, 130.0 + 30.0 * f + sy],
            ];
            for (got, want) in places(&batch).iter().zip(want) {
                assert!(
                    (got[0] - want[0]).abs() < 1e-3 && (got[1] - want[1]).abs() < 1e-3,
                    "{scale}% {shift:?}: {got:?} {want:?}"
                );
            }
            // The box the editor measures is the sized one, before the groups' shift.
            assert!((seen[0] + seen[2] - 396.0).abs() < 1e-3, "{scale}%");
            assert!((seen[1] + seen[3] / 2.0 - 130.0).abs() < 1e-3, "{scale}%");
            assert!((seen[2] - 96.0 * f).abs() < 1e-3 && (seen[3] - 60.0 * f).abs() < 1e-3);
            // The item's scissor is sized about the same point in pixels, then moved by the shift.
            let sized = raised::scale_scissor([600, 220, 40, 40], [792.0, 260.0], f);
            let Blend::Depth(got) = batch.blends[0].1 else {
                panic!("a scissor");
            };
            let moved = [
                (i64::from(sized[0]) + i64::from(shift[0]) * 2).max(0) as u32,
                (i64::from(sized[1]) + i64::from(shift[1]) * 2).max(0) as u32,
                sized[2],
                sized[3],
            ];
            assert_eq!(got, moved, "{scale}% {shift:?}");
        }
    }

    #[test]
    fn a_layer_at_full_size_is_moved_as_it_always_was() {
        for shift in [[0, 0], [3, -5], [-1000, -1000]] {
            let mut sized = HudBatch::scratch([800, 600]);
            let mark = board(&mut sized);
            let seen = apply(
                mark,
                &mut sized,
                raised::TOASTS,
                Look::default(),
                shift,
                false,
            );
            assert_eq!(seen, None, "nothing is measured while the editor is shut");
            let mut as_before = HudBatch::scratch([800, 600]);
            board(&mut as_before).finish(&mut as_before, shift);
            assert_eq!(places(&sized), places(&as_before), "{shift:?}");
            assert_eq!(sized.blends, as_before.blends, "{shift:?}");
        }
        // Measured at full size, the box is what was drawn.
        let mut batch = HudBatch::scratch([800, 600]);
        let mark = board(&mut batch);
        let seen = apply(
            mark,
            &mut batch,
            raised::TOASTS,
            Look::default(),
            [7, 7],
            true,
        );
        assert_eq!(seen, Some([300.0, 100.0, 96.0, 60.0]));
    }

    #[test]
    fn a_hidden_layer_is_taken_away_and_only_dimmed_while_the_editor_is_open() {
        // Shut: what the layer drew, the vertices and the runs of them, is gone; what was drawn
        // before it stays, even a run the layer's first vertices were joined to.
        let mut batch = HudBatch::scratch([800, 600]);
        batch.vertices.push(vertex(5.0, 5.0));
        batch.blends.push((0..1, Blend::Additive));
        let mark = HudShift::begin(&batch);
        for x in [300.0, 310.0, 320.0, 330.0] {
            batch.vertices.push(vertex(x, 100.0));
        }
        batch.blends[0].0.end = 5;
        batch.vertices.push(vertex(310.0, 110.0));
        batch.vertices.push(vertex(320.0, 130.0));
        batch.blends.push((5..7, Blend::Depth([600, 220, 40, 40])));
        let seen = apply(
            mark,
            &mut batch,
            raised::SCOREBOARD,
            looks(80, true),
            [-5, 10],
            false,
        );
        assert_eq!(seen, None);
        assert_eq!(places(&batch), [[5.0, 5.0]]);
        assert_eq!(batch.blends, [(0..1, Blend::Additive)]);
        // The frame goes on from there, in step.
        batch.vertices.push(vertex(9.0, 9.0));
        assert_eq!(
            batch.runs(),
            vec![(0..1, Blend::Additive), (1..2, Blend::Alpha)]
        );
        // Open: it stays, dimmed, as big as it is made, so the editor can pick it and show it
        // again.
        let mut batch = HudBatch::scratch([800, 600]);
        let mark = board(&mut batch);
        let seen = apply(
            mark,
            &mut batch,
            raised::SCOREBOARD,
            looks(50, true),
            [0, 0],
            true,
        );
        assert_eq!(batch.vertices.len(), 6);
        assert_eq!(seen, Some([348.0, 115.0, 48.0, 30.0]));
        let dim = raised::dimmed(0xFFFF_FFFF, raised::HIDDEN_ALPHA);
        assert_ne!(dim, 0xFFFF_FFFF);
        assert!(batch.vertices.iter().all(|v| v.color == dim));
        assert_eq!(batch.blends, [(4..6, Blend::Depth([696, 240, 20, 20]))]);
        // A layer that drew nothing has nothing to take away, size or measure.
        let mut batch = HudBatch::scratch([800, 600]);
        for (look, measuring) in [(looks(50, true), false), (looks(50, false), true)] {
            let mark = HudShift::begin(&batch);
            let seen = apply(mark, &mut batch, raised::TITLES, look, [3, 3], measuring);
            assert_eq!(seen, None);
            assert!(batch.vertices.is_empty() && batch.blends.is_empty());
        }
    }

    #[test]
    fn a_layer_with_no_anchor_is_sized_about_the_middle_of_its_box() {
        // The titles stand in the middle: the box 100 to 200 by 80 to 120 at 150% stays around
        // (150, 100).
        let mut batch = HudBatch::scratch([800, 600]);
        let mark = HudShift::begin(&batch);
        for (x, y) in [(100.0, 80.0), (200.0, 120.0)] {
            batch.vertices.push(vertex(x, y));
        }
        let seen = apply(
            mark,
            &mut batch,
            raised::TITLES,
            looks(150, false),
            [0, 0],
            true,
        );
        assert_eq!(seen, Some([75.0, 70.0, 150.0, 60.0]));
        assert_eq!(places(&batch), [[75.0, 70.0], [225.0, 130.0]]);
    }
}
