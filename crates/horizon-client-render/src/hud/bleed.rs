//! Backgrounds under the camera housing. A menu is laid out clear of the notch or the Dynamic
//! Island and of the player's menu margins (`HudBatch::bleed`), but what it paints from one end
//! of its area to the other goes on to the frame's edge, so no strip of the world is left bare
//! beside a menu.
use super::HudBatch;

/// A rectangle this near an end of the area, in GUI pixels, reaches it: screens lay out in whole
/// GUI pixels in an area that may end within one.
const NEAR: f32 = 1.0;

impl HudBatch {
    /// `rect` (x, y, width, height), out to the frame's edges where it ends at the area's: one
    /// that fills the area's width or height grows at every end it reaches. Any other, a button
    /// in a corner say, stays as it is.
    pub fn bled(&self, rect: [f32; 4]) -> [f32; 4] {
        let [left, top, right, bottom] = self.bleed;
        if self.bleed == [0.0; 4] {
            return rect;
        }
        let [x, y, w, h] = rect;
        let ends = [
            x <= 0.0,
            y <= 0.0,
            x + w > self.width - NEAR,
            y + h > self.height - NEAR,
        ];
        if !(ends[0] && ends[2] || ends[1] && ends[3]) {
            return rect;
        }
        let x0 = if ends[0] { x - left } else { x };
        let y0 = if ends[1] { y - top } else { y };
        let x1 = if ends[2] {
            (x + w).max(self.width) + right
        } else {
            x + w
        };
        let y1 = if ends[3] {
            (y + h).max(self.height) + bottom
        } else {
            y + h
        };
        [x0, y0, x1 - x0, y1 - y0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> HudBatch {
        let mut batch = HudBatch::scratch([600, 300]);
        (batch.width, batch.height) = (500.0, 280.0);
        batch.bleed = [30.0, 0.0, 30.0, 20.0];
        batch
    }

    #[test]
    fn a_background_reaches_the_frames_edges() {
        let batch = area();
        assert_eq!(
            batch.bled([0.0, 0.0, 500.0, 280.0]),
            [-30.0, 0.0, 560.0, 300.0]
        );
        // Laid out in whole GUI pixels.
        assert_eq!(
            batch.bled([0.0, 0.0, 499.5, 279.4]),
            [-30.0, 0.0, 560.0, 300.0]
        );
        // A header, a footer, and a column at the side.
        assert_eq!(
            batch.bled([0.0, 0.0, 500.0, 33.0]),
            [-30.0, 0.0, 560.0, 33.0]
        );
        assert_eq!(
            batch.bled([0.0, 250.0, 500.0, 30.0]),
            [-30.0, 250.0, 560.0, 50.0]
        );
        assert_eq!(
            batch.bled([0.0, 0.0, 90.0, 280.0]),
            [-30.0, 0.0, 120.0, 300.0]
        );
    }

    #[test]
    fn a_button_stays_where_it_is() {
        let batch = area();
        for rect in [
            [0.0, 0.0, 60.0, 20.0],
            [440.0, 260.0, 60.0, 20.0],
            [2.0, 266.0, 496.0, 12.0],
            [150.0, 100.0, 200.0, 20.0],
        ] {
            assert_eq!(batch.bled(rect), rect);
        }
        let mut whole = area();
        whole.bleed = [0.0; 4];
        let all = [0.0, 0.0, 500.0, 280.0];
        assert_eq!(whole.bled(all), all);
    }

    /// Tiles keep their size, and a cut at the area's ends lets the strips beside it stand.
    #[test]
    fn a_cut_to_the_area_keeps_the_strips() {
        let mut batch = area();
        let solid = super::super::Rect {
            u0: 0.5,
            v0: 0.5,
            u1: 0.5,
            v1: 0.5,
            w: 1,
            h: 1,
        };
        batch.rect_uv(0.0, 40.0, 500.0, 100.0, solid, u32::MAX);
        batch.clip_since(0, 0.0, 50.0, 500.0, 90.0);
        let xs = batch.vertices.iter().map(|v| v.pos[0]);
        let ys = batch.vertices.iter().map(|v| v.pos[1]);
        assert_eq!(xs.clone().fold(f32::INFINITY, f32::min), -30.0);
        assert_eq!(xs.fold(f32::NEG_INFINITY, f32::max), 530.0);
        assert_eq!(ys.clone().fold(f32::INFINITY, f32::min), 50.0);
        assert_eq!(ys.fold(f32::NEG_INFINITY, f32::max), 90.0);
    }
}
