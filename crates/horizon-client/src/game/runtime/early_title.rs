//! The real title while the rest of the game loads (iOS), and the guard that keeps a bad start
//! from repeating (`Loading::show_startup_console`, loading_screen.rs).
//!
//! A phone showed the console on black from the window until the world's renderer was built,
//! while the computer draws the title as soon as its menu files are in and goes on drawing it
//! while the rest loads. The iPhone does that now. Drawing a title beside a renderer that builds
//! its pipelines on another thread is what the computers do (gfx/boot.rs), but the iPhone's GPU
//! has not shown it yet, so a start guards itself the way a shader pack's does
//! (`graphics::PACK_MARKER`): a marker file is written before the title's first frame and
//! removed once the game took over, or the setup or a failure did, or the app went to the
//! background (the system may end it there, which is no fault of the title's). A start that
//! finds the marker left behind (the last one ended while the title was drawn: a crash, a hang,
//! the system's end) shows the console for that start, as before, and removes the marker once
//! the game is up, so one bad start costs the next one its early title and no player is ever
//! shut out.
use super::Game;
use std::path::{Path, PathBuf};

/// The marker's name, in the player's folder beside `options.txt` (as `graphics::HDR_MARKER`).
pub(super) const MARKER: &str = "horizon-early-title-pending";

/// Whether this start may draw the title early, given whether the marker the last start wrote is
/// still there.
pub(super) fn early_title_allowed(marker_present: bool) -> bool {
    !marker_present
}

/// Whether this platform and this start draw the title early at all: iOS only, and only where
/// the game files are laid out (`prepared`). Without them the loader fails and the setup's
/// screen comes, so a title drawn first would show for a moment and be taken away.
pub(super) fn early_title_here(ios: bool, prepared: bool) -> bool {
    ios && prepared
}

/// What the marker holds: nothing a start reads, only why the file is there.
const MARKER_TEXT: &str = "the title was drawn while the game loaded\n";

fn write_marker(marker: &Path) -> std::io::Result<()> {
    std::fs::write(marker, MARKER_TEXT)
}

fn remove_marker(marker: &Path) {
    let _ = std::fs::remove_file(marker);
}

/// One start's early title: whether it may draw, and the marker it keeps while it does.
#[derive(Debug, Default)]
pub(super) struct EarlyTitle {
    /// Where the marker goes. None where the title is not drawn early (not iOS): nothing is
    /// read or written there.
    marker: Option<PathBuf>,
    /// The title is not drawn early in this process: the last start left its marker, the marker
    /// could not be written, or the game has been handed over already.
    held_back: bool,
    /// This start wrote the marker, and it is on disk now.
    marked: bool,
}

impl EarlyTitle {
    /// This start's guard: `marker` is where the marker goes, `here` whether this platform draws
    /// the title early. A marker found there holds this start back (once, in the log).
    pub(super) fn start(marker: PathBuf, here: bool) -> Self {
        if !here {
            return Self::default();
        }
        let found = marker.exists();
        if found {
            log::warn!(
                "Horizon: the last start ended while the title was drawn early; this start shows the console until the game is loaded"
            );
        }
        Self {
            marker: Some(marker),
            held_back: !early_title_allowed(found),
            marked: false,
        }
    }

    /// This process's: iOS draws the title early, the other platforms keep their console. Not
    /// while the game files are not laid out (`prepared`: the first start, or the first after an
    /// update that brought other tables): the setup's screen takes over once the loader finds
    /// them missing, and a title that showed first would be taken away again.
    pub(super) fn at_start(prepared: bool) -> Self {
        Self::start(
            Game::options_path().with_file_name(MARKER),
            early_title_here(cfg!(target_os = "ios"), prepared),
        )
    }

    /// Whether the title may be drawn early now (once its menu files are in).
    pub(super) fn allowed(&self) -> bool {
        self.marker.is_some() && !self.held_back
    }

    /// A frame of the title is about to be drawn while the game loads: the marker is on disk
    /// first. Without it nothing guards the start, so a marker that can't be written ends the
    /// early title (the console shows from the next frame).
    pub(super) fn drawing(&mut self) {
        if self.marked || self.held_back {
            return;
        }
        let Some(marker) = &self.marker else {
            return;
        };
        match write_marker(marker) {
            Ok(()) => self.marked = true,
            Err(error) => {
                self.held_back = true;
                log::warn!(
                    "Horizon: the early title's marker {} was not written ({error}): the console shows while the game loads",
                    marker.display()
                );
            }
        }
    }

    /// The title is not what is drawn now (the setup, a failure, the console), or the app is
    /// going to the background or closing: the marker this start wrote goes. A marker the last
    /// start left stays until the game is up (`handed_over`).
    pub(super) fn left(&mut self) {
        if std::mem::take(&mut self.marked)
            && let Some(marker) = &self.marker
        {
            remove_marker(marker);
        }
    }

    /// The loading screen's work is over, the game is up or the start failed: the marker goes,
    /// the last start's too, and the title is not drawn early again in this process.
    pub(super) fn handed_over(&mut self) {
        let left_behind = self.held_back;
        self.held_back = true;
        if (std::mem::take(&mut self.marked) || left_behind)
            && let Some(marker) = &self.marker
        {
            remove_marker(marker);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().expect("a scratch folder")
    }

    #[test]
    fn a_marker_left_behind_holds_the_next_start_back() {
        assert!(early_title_allowed(false));
        assert!(!early_title_allowed(true));
    }

    #[test]
    fn the_title_is_not_drawn_early_while_the_game_files_are_not_laid_out() {
        // An update that brought other tables: their manifest went, the setup lays them out.
        assert!(!early_title_here(true, false));
        // Laid out: the title draws while the rest loads.
        assert!(early_title_here(true, true));
        // The other platforms keep their console either way.
        assert!(!early_title_here(false, true));
        assert!(!early_title_here(false, false));
    }

    #[test]
    fn a_platform_that_keeps_its_console_reads_and_writes_nothing() {
        let dir = folder();
        let marker = dir.path().join(MARKER);
        std::fs::write(&marker, "left by something else").unwrap();
        let mut title = EarlyTitle::start(marker.clone(), false);
        assert!(!title.allowed());
        title.drawing();
        title.left();
        title.handed_over();
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "left by something else"
        );
        assert!(!EarlyTitle::default().allowed());
    }

    #[test]
    fn the_marker_is_written_before_the_first_frame_and_goes_with_the_handoff() {
        let dir = folder();
        let marker = dir.path().join(MARKER);
        let mut title = EarlyTitle::start(marker.clone(), true);
        assert!(title.allowed());
        assert!(!marker.exists(), "nothing is written before a frame");
        title.drawing();
        assert!(marker.exists());
        // Frame after frame writes it once.
        std::fs::remove_file(&marker).unwrap();
        title.drawing();
        assert!(!marker.exists());
        std::fs::write(&marker, MARKER_TEXT).unwrap();
        title.handed_over();
        assert!(!marker.exists());
        assert!(!title.allowed(), "the game took over: no early title again");
    }

    #[test]
    fn the_background_and_the_setup_take_the_marker_and_the_next_frame_brings_it_back() {
        let dir = folder();
        let marker = dir.path().join(MARKER);
        let mut title = EarlyTitle::start(marker.clone(), true);
        title.drawing();
        assert!(marker.exists());
        // The app goes to the background, or a failure's screen is drawn.
        title.left();
        assert!(!marker.exists());
        assert!(title.allowed(), "the title may come back");
        title.left();
        // Back from the background: the title draws again, with its marker.
        title.drawing();
        assert!(marker.exists());
    }

    #[test]
    fn a_start_that_found_the_marker_shows_the_console_and_clears_it_with_the_handoff() {
        let dir = folder();
        let marker = dir.path().join(MARKER);
        std::fs::write(&marker, MARKER_TEXT).unwrap();
        let mut title = EarlyTitle::start(marker.clone(), true);
        assert!(!title.allowed());
        // The console frames it draws do not touch the marker: the last start's is the proof it
        // is kept until this one's game is up.
        title.drawing();
        title.left();
        assert!(marker.exists());
        title.handed_over();
        assert!(!marker.exists());
        assert!(!title.allowed());
        // The start after it is free to try again.
        assert!(EarlyTitle::start(marker, true).allowed());
    }

    #[test]
    fn a_marker_that_cannot_be_written_ends_the_early_title() {
        let dir = folder();
        // Its folder is not there.
        let marker = dir.path().join("missing").join(MARKER);
        let mut title = EarlyTitle::start(marker.clone(), true);
        assert!(title.allowed());
        title.drawing();
        assert!(!title.allowed(), "no guard, no early title");
        assert!(!marker.exists());
        // Nothing is tried again, and nothing is removed.
        title.drawing();
        title.left();
        title.handed_over();
        assert!(!title.allowed());
    }

    #[test]
    fn the_marker_sits_beside_options_txt() {
        let beside = std::path::Path::new("player").join("options.txt");
        assert_eq!(
            beside.with_file_name(MARKER),
            std::path::Path::new("player").join(MARKER)
        );
    }
}
