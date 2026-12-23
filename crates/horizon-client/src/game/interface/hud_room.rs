//! The HUD's `Room` this frame (`docs/ui-kit.md`): what vanilla's HUD shows that Horizon's own
//! overlays keep clear of. `hud` empties it each frame and `hud_layers` fills it in before the
//! world's HUD draws, into `ui.room`; the controller notice, splitscreen's join strip and the
//! radial menu read it. With it, the frame's `motion::Clock` (`hud_clock`), and whether an
//! overlay holds the view (`overlay_holds_view`), which what vanilla draws there gives way to.
use super::{CREATIVE_SHIFT, Game, Screen};
use horizon_client::hud::HudBatch;
use horizon_client::hud_kit::motion::Clock;
use horizon_client::hud_kit::room::{Keep, Room};
use horizon_client::{boss_overlay, hud_layout, hud_overlays};

/// The HUD works in local safe-area coordinates. Move its vertices and item
/// scissors back into the full frame after drawing it.
pub(super) struct HudArea {
    full: [f32; 2],
    bleed: [f32; 4],
    origin: [f32; 2],
    first_vertex: usize,
    first_blend: usize,
}

impl HudArea {
    pub(super) fn begin(batch: &mut HudBatch, [left, top, right, bottom]: [f32; 4]) -> Self {
        let area = Self {
            full: [batch.width, batch.height],
            bleed: batch.bleed,
            origin: [left, top],
            first_vertex: batch.vertices.len(),
            first_blend: batch.blends.len(),
        };
        batch.width -= left + right;
        batch.height -= top + bottom;
        batch.bleed = [0.0; 4];
        area
    }

    /// A menu's area: its backgrounds go on to the frame's edges (`HudBatch::bled`).
    pub(super) fn begin_menu(batch: &mut HudBatch, insets: [f32; 4]) -> Self {
        let area = Self::begin(batch, insets);
        batch.bleed = insets;
        area
    }

    pub(super) fn finish(self, batch: &mut HudBatch) {
        let [x, y] = self.origin;
        [batch.width, batch.height] = self.full;
        batch.bleed = self.bleed;
        if self.origin == [0.0; 2] {
            return;
        }
        for vertex in &mut batch.vertices[self.first_vertex..] {
            vertex.pos[0] += x;
            vertex.pos[1] += y;
        }
        for (_, blend) in &mut batch.blends[self.first_blend..] {
            use horizon_client::hud::Blend;
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                rect[0] += (x * batch.scale) as u32;
                rect[1] += (y * batch.scale) as u32;
            }
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(super) fn local_point(&self, point: [f32; 2], scale: f32) -> [f32; 2] {
        std::array::from_fn(|axis| point[axis] / scale - self.origin[axis])
    }
}

/// Horizon PE: what is drawn between `begin` and `finish` comes out `zoom` times its size, from
/// the area's top left corner: inside, the area is that much smaller, so what lays itself out at
/// its bottom middle (the hotbar) ends at the real bottom middle, only bigger.
pub(super) struct HudZoom {
    size: [f32; 2],
    zoom: f32,
    first_vertex: usize,
    first_blend: usize,
}

impl HudZoom {
    /// `lift`: how much of the area's bottom was given up to what is zoomed (`hotbar_lift`).
    pub(super) fn begin(batch: &mut HudBatch, zoom: f32, lift: f32) -> Self {
        let area = Self {
            size: [batch.width, batch.height],
            zoom,
            first_vertex: batch.vertices.len(),
            first_blend: batch.blends.len(),
        };
        batch.width /= zoom;
        batch.height = (batch.height + lift) / zoom;
        area
    }

    pub(super) fn finish(self, batch: &mut HudBatch) {
        [batch.width, batch.height] = self.size;
        if self.zoom == 1.0 {
            return;
        }
        for vertex in &mut batch.vertices[self.first_vertex..] {
            vertex.pos[0] *= self.zoom;
            vertex.pos[1] *= self.zoom;
        }
        for (_, blend) in &mut batch.blends[self.first_blend..] {
            use horizon_client::hud::Blend;
            if let Blend::Depth(rect) | Blend::DepthGlint(rect) = blend {
                *rect = rect.map(|v| (v as f32 * self.zoom).round() as u32);
            }
        }
    }
}

/// Horizon PE: how much higher a hotbar `zoom` times its size reaches, in GUI pixels: what
/// stands on the hotbar (hearts, the experience bar, the held item's name, chat) stands on it
/// still.
pub(super) fn hotbar_lift(zoom: f32) -> f32 {
    22.0 * (zoom - 1.0)
}

/// Horizon PE: how far the notch or the Dynamic Island reaches into `batch`'s view from its left,
/// top, right and bottom, in GUI pixels: none with "Avoid camera cutout" off.
fn housing(batch: &HudBatch, settings: &horizon_client::settings::Settings) -> [f32; 4] {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if settings.touch.avoid_cutout {
        return crate::android::safe_insets().map(|px| px as f32 / batch.scale.max(1.0));
    }
    let _ = (batch, settings);
    [0.0; 4]
}

/// A menu's margins in the frame `batch`: the player's own, and the camera housing's. `editing`:
/// the sliders of the player's are open, and the page they are on stays where it is.
pub(super) fn menu_margins(
    batch: &HudBatch,
    settings: &horizon_client::settings::Settings,
    editing: bool,
) -> [f32; 4] {
    use horizon_client::android_display::{
        DisplayOption as D, clear_of_housing, interface_safe_zone,
    };
    let phone = cfg!(any(target_os = "android", target_os = "ios"));
    let margins = if editing || !phone {
        [0; 2]
    } else {
        [D::InterfaceHorizontal, D::InterfaceVertical].map(|option| option.value(settings))
    };
    let size = [batch.width, batch.height];
    let zone = interface_safe_zone(size, margins);
    clear_of_housing(size, zone, housing(batch, settings))
}

impl Game<'_> {
    /// Horizon PE: how many times its size the hotbar is drawn (`TouchControls::fit_big_hotbar`).
    pub(super) fn hotbar_zoom(&self) -> f32 {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.mobile.controls.hotbar_fit.zoom
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            1.0
        }
    }

    /// Horizon PE: while a finger slides along the hotbar it covers the slot it is on: the slot
    /// is shown again above it, twice the hotbar's size, with the item in it. Not with the
    /// player's "Hotbar magnifier" off (`Settings::hotbar_magnifier`).
    pub(super) fn draw_hotbar_pick(&self, batch: &mut HudBatch, zoom: f32, lift: f32) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            if !self.mobile.hotbar.active() || !self.mobile.controls.settings.hotbar_magnifier {
                return;
            }
            let area = HudZoom::begin(batch, zoom * 2.0, lift);
            // In here the hotbar is half its size: slots of 10, a strip of 11.
            let middle = batch.width / 2.0 + (self.selected as f32 - 4.0) * 10.0;
            let most = (batch.width - 25.0).max(1.0);
            let x = (middle - 12.0).clamp(1.0, most).floor();
            let y = (batch.height - 11.0 - 4.0 - 24.0).floor();
            let shade = horizon_client::hud::rgba(0, 0, 0, 180);
            batch.fill(&self.gui.atlas, x + 1.0, y + 1.0, 22.0, 21.0, shade);
            let frame = [hud_layout::GuiDraw::Sprite {
                sprite: "hud/hotbar_selection".into(),
                x: x as i32,
                y: y as i32,
                w: 24,
                h: 23,
                region: None,
                color: hud_layout::WHITE,
                blend: hud_layout::Blend::Textured,
            }];
            hud_layout::paint(batch, &self.gui.atlas, &frame);
            if let Some(stack) = self.inventory[self.selected].as_ref() {
                self.draw_item(batch, stack, x + 4.0, y + 4.0);
            }
            area.finish(batch);
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = (batch, zoom, lift);
        }
    }

    /// Menus use the framebuffer's GUI scale and lay out within its safe area.
    pub(in crate::game) fn interface_batch(&self, size: [u32; 2]) -> HudBatch {
        let mut batch = HudBatch::new(size, self.settings.gui_scale_inputs());
        let [left, top, right, bottom] = self.interface_insets(&batch);
        batch.width -= left + right;
        batch.height -= top + bottom;
        batch
    }

    pub(super) fn interface_area(&self, batch: &mut HudBatch) -> HudArea {
        let insets = self.interface_insets(batch);
        HudArea::begin_menu(batch, insets)
    }

    pub(super) fn draw_interface_overlays(&mut self, batch: &mut HudBatch) {
        let area = self.interface_area(batch);
        self.draw_slot_touch(batch);
        // The confirmation screen takes the dialog's place.
        if self.command_prompt.is_none() {
            self.draw_dialog(batch);
        }
        self.draw_pack_prompt(batch);
        self.draw_code_of_conduct(batch);
        self.draw_link_prompt(batch);
        area.finish(batch);

        self.draw_touch(batch);
        self.draw_kinetic_info(batch);

        let area = self.interface_area(batch);
        self.draw_chat_bar(batch);
        self.draw_command_prompt(batch);
        area.finish(batch);
        // Horizon PE: over everything a screen draws, as a pointer is.
        #[cfg(target_os = "ios")]
        self.draw_ios_pointer(batch);
    }

    fn interface_insets(&self, batch: &HudBatch) -> [f32; 4] {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if self.screen != Screen::Playing
            || self.title.is_some()
            || self.screen_over_playing()
            || self.remote_loading()
        {
            // Keep the editor in place while its sliders preview the menu bounds.
            let editing = self.screen == Screen::Options && self.ui.options.display_open();
            return menu_margins(batch, &self.settings, editing);
        }
        let _ = batch;
        [0.0; 4]
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    pub(super) fn button_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        use horizon_client::android_display::{DisplayOption as D, interface_safe_zone};
        interface_safe_zone(
            [batch.width, batch.height],
            [
                D::ButtonsHorizontal.value(&self.settings),
                D::ButtonsVertical.value(&self.settings),
            ],
        )
    }

    /// Rebase the pointer when the menu opens, closes, or changes size.
    pub(super) fn sync_interface_cursor(&mut self, size: [u32; 2]) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let full = HudBatch::new(size, self.settings.gui_scale_inputs());
            let [x, y, _, _] = self.interface_insets(&full);
            let [old_x, old_y] = std::mem::replace(&mut self.ui.interface_origin, [x, y]);
            self.cursor.0 += old_x - x;
            self.cursor.1 += old_y - y;
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let _ = size;
    }

    pub(in crate::game) fn interface_point(&self, p: [f32; 2], scale: f32) -> (f32, f32) {
        let [x, y] = self.interface_origin();
        (p[0] / scale - x, p[1] / scale - y)
    }

    pub(in crate::game) fn interface_window_point(
        &self,
        point: (f32, f32),
        scale: f32,
    ) -> winit::dpi::PhysicalPosition<f64> {
        let [x, y] = self.interface_origin();
        winit::dpi::PhysicalPosition::new(
            f64::from((point.0 + x) * scale),
            f64::from((point.1 + y) * scale),
        )
    }

    pub(in crate::game) fn interface_origin(&self) -> [f32; 2] {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            self.ui.interface_origin
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            [0.0; 2]
        }
    }

    pub(super) fn draw_performance_overlays(&mut self, batch: &mut HudBatch) {
        let hud = self.text_safe_insets(batch);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if self.title.is_some() || self.screen != Screen::Playing {
            // The compact counter sits below Back in the utility buttons' layout.
            let area = HudArea::begin(batch, self.button_safe_insets(batch));
            self.frame_graph.draw_compact(
                self.settings.horizon.overlay,
                batch,
                &self.gui.atlas,
                25.0,
            );
            area.finish(batch);

            let area = HudArea::begin(batch, hud);
            self.draw_stats_overlay(batch);
            area.finish(batch);
            return;
        }
        let area = HudArea::begin(batch, hud);
        self.frame_graph
            .draw(self.settings.horizon.overlay, batch, &self.gui.atlas);
        self.draw_stats_overlay(batch);
        area.finish(batch);
    }

    pub(super) fn draw_hud_crosshair(
        &mut self,
        batch: &mut HudBatch,
        spectator: bool,
        indicator: u8,
        strength: f32,
        delay: f32,
    ) {
        let (wi, hi) = (batch.width as i32, batch.height as i32);
        // Hud.extractCrosshair / extractItemHotbar / extractPlayerHealth /
        // extractVehicleHealth and the experience bar, laid out by hud_layout.
        // Combat feel Legacy hides the attack indicator unless the player keeps it.
        // The 3D crosshair (F3) takes the 2D one's place.
        // Hud.extractCrosshair: a spectator only sees it over something to open.
        if self.camera_type.is_first_person()
            && (!spectator || self.spectator_crosshair())
            && !self.debug_crosshair()
            && !self.touch_hides_crosshair()
            && !self.overlay_holds_view()
        {
            let attack = (indicator == 1).then_some(strength);
            let full = attack.is_some_and(|a| {
                hud_layout::full_attack_indicator(a, delay, self.crosshair_living())
            });
            let draws = hud_layout::crosshair(wi, hi, attack, full);
            // Under one creative window it hides; Bedrock Inventory has a gap at the middle.
            if self.screen != Screen::Creative || CREATIVE_SHIFT.get() == 0.0 {
                self.gui_layer("minecraft:crosshair", batch, |g, batch| {
                    // The custom crosshair takes the sprite's place (the first draw); the
                    // attack indicator stays.
                    if g.custom_crosshair() {
                        g.draw_custom_crosshair(batch, wi, hi);
                        hud_layout::paint(batch, &g.gui.atlas, &draws[1..]);
                    } else {
                        hud_layout::paint(batch, &g.gui.atlas, &draws);
                    }
                });
            }
        }
    }

    pub(super) fn hud_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            use horizon_client::android_controls::pocket::above_home_bar;
            use horizon_client::android_display::{DisplayOption as D, safe_zone};
            let zone = safe_zone(
                [batch.width, batch.height],
                [
                    D::SafeHorizontal.value(&self.settings),
                    D::SafeVertical.value(&self.settings),
                ],
            );
            // Horizon PE: the hotbar, and the HUD on it, stand above the strip iOS keeps at
            // the bottom for the home bar: a thumb on the hotbar is then not on the edge the
            // system's own swipes start from. A device with a home button has no strip, and
            // Android has none here.
            let strip = if cfg!(target_os = "ios") {
                crate::android::safe_insets()[3] as f32 / batch.scale.max(1.0)
            } else {
                0.0
            };
            above_home_bar(zone, strip, batch.height)
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let _ = batch;
            [0.0; 4]
        }
    }

    /// The HUD's margins for lines of text along the edges, F3 and the frame graph: clear of the
    /// notch or the Dynamic Island too (issue 47), where the HUD itself stays in the middle.
    pub(super) fn text_safe_insets(&self, batch: &HudBatch) -> [f32; 4] {
        let zone = self.hud_safe_insets(batch);
        horizon_client::android_display::beside_housing(
            [batch.width, batch.height],
            zone,
            housing(batch, &self.settings),
        )
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn draw_safe_zone(
        &self,
        batch: &mut HudBatch,
        zone: horizon_client::android_display::SafeZone,
    ) {
        use horizon_client::android_display::SafeZone;
        let (margins, color) = match zone {
            SafeZone::Hud => (self.hud_safe_insets(batch), 0xffffffff),
            SafeZone::Interface => (
                menu_margins(batch, &self.settings, false),
                horizon_client::hud::rgba(188, 171, 255, 255),
            ),
            SafeZone::Buttons => (
                self.button_safe_insets(batch),
                horizon_client::hud::rgba(115, 225, 193, 255),
            ),
        };
        let [left, top, right, bottom] = margins;
        let [right, bottom] = [batch.width - right - 2.0, batch.height - bottom - 2.0];
        for (x, y, dx, dy) in [
            (left, top, 1.0, 1.0),
            (right, top, -1.0, 1.0),
            (left, bottom, 1.0, -1.0),
            (right, bottom, -1.0, -1.0),
        ] {
            for [x, y, w, h] in [
                [x.min(x + 12.0 * dx), y, 14.0, 2.0],
                [x, y.min(y + 12.0 * dy), 2.0, 14.0],
            ] {
                batch.fill(&self.gui.atlas, x + 1.0, y + 1.0, w, h, 0xff162026);
                batch.fill(&self.gui.atlas, x, y, w, h, color);
            }
        }
    }
    pub(super) fn preview_display_safe_zone(&mut self, batch: &mut HudBatch) {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if self.screen == Screen::Options {
            let [l, t, r, b] = self.interface_insets(batch);
            if let Some(zone) = self.ui.options.safe_zone_preview(
                &self.settings,
                (batch.width - l - r, batch.height - t - b),
                self.cursor,
            ) {
                self.draw_safe_zone(batch, zone);
            }
        }
        let _ = batch;
    }
    /// The HUD's clock this frame (`hud_kit::motion`): still, so overlays show their motion
    /// settled, while the game is paused, frame-stepped (`HORIZON_STILL`, a screenshot
    /// sequence) or a repro recording or replay runs.
    pub(super) fn hud_clock(&self) -> Clock {
        let still = self.pause
            || self.clock.still()
            || self.screenshot_sequence.is_some()
            || self.repro.recording_active()
            || self.repro.replaying();
        Clock::new(std::time::Instant::now(), still)
    }

    /// What the HUD shows on a `w` x `h` GUI px view this frame, as keep-outs: the boss bars
    /// while the HUD shows (`show_hud`: not F1, not Replay Studio), as wide as the bar or its
    /// widest name.
    pub(super) fn hud_room(&self, w: f32, h: f32, show_hud: bool) -> Room {
        let mut room = Room::new(w, h);
        if !show_hud {
            return room;
        }
        let (wi, hi) = (w as i32, h as i32);
        let bars = self.boss_overlay.bars(boss_overlay::now_millis());
        let drawn = hud_overlays::boss_bars_drawn(hi, bars.len());
        if drawn > 0 {
            let font = &self.gui.atlas.font;
            let half = bars[..drawn]
                .iter()
                .map(|b| (hud_layout::width(font, &b.name.resolve_legacy()) + 1) / 2)
                .fold(hud_overlays::BOSS_BAR_WIDTH / 2, i32::max);
            let bottom = hud_overlays::boss_bars_bottom(hi, bars.len());
            // Horizon PE: where Raised has put the boss bars, and how big it draws them. Hidden,
            // they keep nothing out, except where Raised's editor shows them dimmed.
            let look = self.raised_look(horizon_client::raised::BOSSBAR);
            if !look.hidden || self.raised_recording() {
                let shift = self
                    .raised_shift(horizon_client::raised::BOSSBAR)
                    .map(|v| v as f32);
                room.add(
                    Keep::BossBars,
                    boss_keep(wi, half, bottom, shift, look.factor()),
                );
            }
        }
        room
    }

    /// The status rows above the hotbar in a `w` x `h` GUI px view, from what they draw this
    /// frame (`draws`): a keep-out from their highest row's top down, as wide as the hotbar. Called
    /// as they are laid out, after `hud_room`, so the overlays drawn over the HUD see them.
    pub(super) fn keep_status_rows(&mut self, draws: &[hud_layout::GuiDraw], w: i32, h: i32) {
        if let Some(top) = hud_layout::draws_top(draws).filter(|top| *top < h) {
            let half = hud_overlays::HOTBAR_HALF_WIDTH;
            // Horizon PE: the rows stand where Raised has put the hotbar's layer.
            let [dx, dy] = self.raised_shift(horizon_client::raised::HOTBAR);
            let top = (top + dy).max(0);
            self.ui.room.add(
                Keep::StatusRows,
                [
                    (w / 2 - half + dx) as f32,
                    top as f32,
                    (2 * half) as f32,
                    (h - top) as f32,
                ],
            );
        }
    }

    /// An overlay holds the middle of the view (the radial menu, once it shows: a quick tap of
    /// its opener draws nothing, so nothing blinks). The 2D and F3 crosshairs, the chat's lines,
    /// the toasts and the first-person hands give way to it.
    pub(super) fn overlay_holds_view(&self) -> bool {
        self.pad_radial_shown()
    }

    /// ToastManager.extractRenderState: F1 hides the toasts (`hidden`), and so does an overlay
    /// holding the view, as the radial menu's page tabs run across the top where the toasts are.
    /// They go on timing out meanwhile, as under F1.
    pub(super) fn draw_every_toast(&mut self, batch: &mut HudBatch, hidden: bool) {
        let hidden = hidden || self.overlay_holds_view();
        self.draw_toast_stack(batch, hidden);
    }

    /// The toasts, all kinds, where Raised puts them (its "toasts" layer).
    pub(in crate::game) fn draw_toast_stack(&mut self, batch: &mut HudBatch, hidden: bool) {
        self.raised_layer(horizon_client::raised::TOASTS, batch, |g, batch| {
            g.draw_toasts(batch, hidden);
            g.draw_tutorial_toasts(batch, hidden);
            g.draw_pack_toasts(batch, hidden);
            g.draw_music_toast(batch, hidden);
        });
    }

    /// The hands drawn in first person this frame: none while an overlay holds the view, as the
    /// radial menu's tiles sit where they are.
    pub(super) fn hands_shown(&self) -> [bool; 2] {
        if self.overlay_holds_view() {
            [false; 2]
        } else {
            self.hands_to_render()
        }
    }
}

/// The keep-out of the boss bars in a view `wi` GUI px wide: `half` the width of the widest bar or
/// name, `bottom` the lowest edge of the bars (from the view's top). Raised draws them `factor`
/// times their size about the middle of their top edge (where the first name's top is), and moves
/// them by `shift`. At a factor of one, as the game lays them out.
fn boss_keep(wi: i32, half: i32, bottom: i32, shift: [f32; 2], factor: f32) -> [f32; 4] {
    let [dx, dy] = shift;
    // The first bar's name sits 9 px above the bar.
    let top = (hud_overlays::BOSS_BAR_TOP - 9) as f32;
    let half = half as f32 * factor;
    let bottom = top + (bottom as f32 - top) * factor;
    [
        (wi / 2) as f32 - half + dx,
        dy.max(0.0),
        2.0 * half,
        // Moved down, the bars' height is the same from `y`; moved up, what is left of them below
        // the view's top.
        (bottom + dy.min(0.0)).max(0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the keep-out was made before the bars could be drawn at another size.
    fn boss_keep_before(wi: i32, half: i32, bottom: i32, [dx, dy]: [f32; 2]) -> [f32; 4] {
        [
            (wi / 2 - half) as f32 + dx,
            dy.max(0.0),
            (2 * half) as f32,
            (bottom as f32 + dy.min(0.0)).max(0.0),
        ]
    }

    #[test]
    fn the_boss_bars_keep_out_is_as_it_was_at_full_size() {
        for wi in [320, 427, 569, 852, 1001] {
            for half in [91, 100, 143, 260] {
                for bottom in [17, 36, 55] {
                    for shift in [[0.0, 0.0], [12.0, 7.0], [-30.0, -20.0], [-1000.0, -1000.0]] {
                        assert_eq!(
                            boss_keep(wi, half, bottom, shift, 1.0),
                            boss_keep_before(wi, half, bottom, shift),
                            "{wi} {half} {bottom} {shift:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_boss_bars_keep_out_is_as_big_as_they_are_drawn_about_the_middle_of_their_top() {
        let full = boss_keep(427, 91, 17, [0.0, 0.0], 1.0);
        assert_eq!(full, [122.0, 0.0, 182.0, 17.0]);
        // Half the size: half as wide, round the middle of the view; the bottom comes up toward
        // the top of the name (3 px down), not the screen's top.
        let half = boss_keep(427, 91, 17, [0.0, 0.0], 0.5);
        assert_eq!(half, [167.5, 0.0, 91.0, 10.0]);
        assert!(
            (half[0] + half[2] / 2.0 - 213.0).abs() < 1e-3,
            "still centred"
        );
        // One and a half times: wider and lower, and the moves are not sized.
        let big = boss_keep(427, 91, 17, [0.0, 0.0], 1.5);
        assert_eq!(big, [76.5, 0.0, 273.0, 24.0]);
        let moved = boss_keep(427, 91, 17, [10.0, 6.0], 0.5);
        assert_eq!([moved[0] - 10.0, moved[1] - 6.0], [half[0], half[1]]);
        assert_eq!(moved[2], half[2]);
        // Moved up past the top, what is left of the bars' height is below it.
        let up = boss_keep(427, 91, 17, [0.0, -6.0], 0.5);
        assert_eq!((up[1], up[3]), (0.0, 4.0));
        // Never a negative size, however far up.
        assert_eq!(boss_keep(427, 91, 17, [0.0, -500.0], 0.3)[3], 0.0);
        // Smaller keeps out less, at every step of the scale.
        let mut last = f32::MAX;
        for scale in (30..=150).rev().step_by(10) {
            let keep = boss_keep(427, 91, 36, [0.0, 0.0], scale as f32 / 100.0);
            assert!(keep[2] < last, "{scale}");
            last = keep[2];
            assert!(keep[2] > 0.0 && keep[3] > 0.0, "{scale}");
        }
    }
}
