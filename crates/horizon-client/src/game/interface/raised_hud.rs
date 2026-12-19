// Follows Raised (https://github.com/yurisuika/Raised), by Yurisuika, which is under the GNU Lesser
// General Public License v3.0 or later: each layer of the HUD is moved as it is drawn, here around
// what each layer of Horizon's HUD draws. Horizon PE's own Rust (THIRD_PARTY_NOTICES.md).

//! Raised on the HUD: each layer of the HUD moves by what the player's groups give it
//! (`horizon_client::raised`), what it draws and, where a finger or a pointer reads it, where it
//! reads it. The layers draw as they always did and are moved after, by their vertices and the
//! scissors of the items among them.
use super::Game;
use horizon_client::hud::{Blend, HudBatch};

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

    /// Draws with `draw`, then moves what it drew by what Raised gives layer `id`.
    pub(in crate::game) fn raised_layer<R>(
        &mut self,
        id: &str,
        batch: &mut HudBatch,
        draw: impl FnOnce(&mut Self, &mut HudBatch) -> R,
    ) -> R {
        let shift = self.raised_shift(id);
        // While Raised's editor is open each layer's box is measured, moved or not.
        let measuring = self.raised_recording();
        if shift == [0, 0] && !measuring {
            return draw(self, batch);
        }
        let mark = HudShift::begin(batch);
        let drawn = draw(self, batch);
        if measuring {
            self.raised_note_box(id, mark.bounds(batch));
        }
        mark.finish(batch, shift);
        drawn
    }

    /// Keeps what a layer drew this frame, before Raised moved it, joined to what the layer drew
    /// of it already (the hotbar's layer is drawn by several of the game's).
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
}
