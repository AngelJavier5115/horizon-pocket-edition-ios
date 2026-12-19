// Follows Raised (https://github.com/yurisuika/Raised), by Yurisuika, which is under the GNU Lesser
// General Public License v3.0 or later: each layer of the HUD is moved as it is drawn, here around
// what each layer of Horizon's HUD draws. Horizon PE's own Rust (THIRD_PARTY_NOTICES.md).

//! Raised on the HUD: each layer of the HUD moves by what the player's groups give it
//! (`horizon_client::raised`), what it draws and, where a finger or a pointer reads it, where it
//! reads it. The layers draw as they always did and are moved after, by their vertices and the
//! scissors of the items among them.
use super::Game;
use horizon_client::hud::{Blend, HudBatch};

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
        if shift == [0, 0] {
            return draw(self, batch);
        }
        let mark = HudShift::begin(batch);
        let drawn = draw(self, batch);
        mark.finish(batch, shift);
        drawn
    }

    /// Mends the hotbar's selection indicator: a pack's square sprite takes the vanilla one's
    /// place, and once Raised has lifted the hotbar the vanilla sprite gets the row it is short
    /// of, a row that was below the screen's edge until now
    /// (`horizon_client::raised::mend_selection`).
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
                let square = self
                    .gui
                    .atlas
                    .sprites
                    .contains_key(horizon_client::raised::SQUARE_SPRITE_KEY);
                horizon_client::raised::mend_selection(draws, how, square, lifted);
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
