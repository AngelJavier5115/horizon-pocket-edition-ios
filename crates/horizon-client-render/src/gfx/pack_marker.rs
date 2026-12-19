//! A shader pack's marker (`graphics::PACK_MARKER`): written while a `shaders/` pack is in use
//! for a world, removed once it has drawn long enough (`graphics::PACK_STABLE`) and whenever the
//! world, the pack or the app is left. A start that finds it loads no pack (`Graphics::load`).
//! The game gives the path (`Renderer::set_pack_marker`); a renderer without one writes nothing,
//! as offscreen renderers and tools.
use super::Renderer;
use crate::graphics::{MarkerStep, PackUse};

impl Renderer {
    /// Where this renderer writes its marker for a shader pack in use: `graphics::PACK_MARKER`,
    /// in the game's folder.
    pub fn set_pack_marker(&mut self, marker: std::path::PathBuf) {
        self.pack_marker = Some(marker);
    }

    /// Follows the shader pack once a frame is drawn: `in_world`, the frame draws the world and
    /// not a menu. The marker is written as the pack loads, and goes once it has drawn long
    /// enough, or is not in use: the world or the pack is left, or the app is in the background.
    pub(super) fn watch_pack(&mut self, in_world: bool) {
        let using = if !in_world || self.suspended {
            PackUse::Idle
        } else if self.pack_loading.is_some() {
            PackUse::Loading
        } else if matches!(self.pack_post, Some((_, Some(_)))) {
            PackUse::Drawing
        } else {
            PackUse::Idle
        };
        self.mark_pack(using);
    }

    fn mark_pack(&mut self, using: PackUse) {
        // Without a place for it nothing is followed, so a path given later starts from nothing.
        let Some(marker) = &self.pack_marker else {
            return;
        };
        match self.pack_watch.step(using, std::time::Instant::now()) {
            MarkerStep::Keep => {}
            MarkerStep::Write => {
                let _ = std::fs::write(marker, "a shader pack is in use\n");
            }
            MarkerStep::Remove => {
                let _ = std::fs::remove_file(marker);
            }
        }
    }

    /// Removes the marker, as the app goes to the background (the system may end it there,
    /// which is not the pack's doing) or exits.
    pub fn drop_pack_marker(&mut self) {
        self.mark_pack(PackUse::Idle);
    }
}
