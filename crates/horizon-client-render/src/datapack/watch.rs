//! What the Data Packs screen notices while it is open: packs added to or removed from the new
//! world's folder and, on a phone, packs put in the game folder's `datapacks`.
use super::{IMPORTED_PACKS, discover_folder};
use std::{
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

/// The names in a folder of packs, and when each changed.
type Stamp = Vec<(String, Option<SystemTime>)>;

/// Whether the player can't reach Create World's own folder: it is in the app's temporary files,
/// which a phone's file manager does not show.
const PHONE: bool = cfg!(any(target_os = "ios", target_os = "android"));

fn stamp(dir: &Path) -> Stamp {
    let mut stamp: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let modified = e.metadata().and_then(|m| m.modified()).ok();
            (e.file_name().to_string_lossy().into_owned(), modified)
        })
        .collect();
    stamp.sort();
    stamp
}
/// How many files are in `dir`, at any depth, and their bytes: still growing while a pack is
/// being copied in.
fn weight(dir: &Path) -> (usize, u64) {
    let mut total = (0, 0);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(meta) = e.metadata() else {
            continue;
        };
        let (files, bytes) = if meta.is_dir() {
            weight(&e.path())
        } else {
            (1, meta.len())
        };
        total = (total.0 + files, total.1 + bytes);
    }
    total
}

/// The folder "Open Pack Folder" opens for the new world's packs in `dir`. On a phone that is the
/// game folder's `datapacks`, the one the screen names: Files can't show `dir` and stopped at "On
/// My iPhone" (issue 47).
pub fn folder_to_open(dir: &Path) -> PathBuf {
    let game = PHONE.then(|| std::env::current_dir().ok()).flatten();
    reachable(dir, game.as_deref())
}
fn reachable(dir: &Path, game: Option<&Path>) -> PathBuf {
    match game {
        Some(game) if !dir.starts_with(game) => game.join(IMPORTED_PACKS),
        _ => dir.to_owned(),
    }
}

/// `PackSelectionScreen.Watcher` for the Data Packs screen.
#[derive(Debug, Default)]
pub struct Watch {
    /// The new world's folder as last listed, and when it was last looked at.
    seen: Stamp,
    looked: Option<Instant>,
    imported: Option<Imported>,
}
impl Watch {
    /// The screen opens on the new world's folder `dir`.
    pub fn new(dir: &Path) -> Self {
        let game = PHONE.then(|| std::env::current_dir().ok()).flatten();
        Self::with_game(dir, game.as_deref())
    }
    fn with_game(dir: &Path, game: Option<&Path>) -> Self {
        let mut imported = game.map(|game| Imported {
            folder: game.join(IMPORTED_PACKS),
            ..Default::default()
        });
        if let Some(imported) = &mut imported {
            imported.bring(dir);
        }
        Self {
            seen: stamp(dir),
            looked: Some(Instant::now()),
            imported,
        }
    }
    /// Once a second: whether the packs of `dir` changed since they were last listed.
    pub fn changed(&mut self, dir: &Path) -> bool {
        if self.looked.is_some_and(|at| at.elapsed().as_secs() < 1) {
            return false;
        }
        self.looked = Some(Instant::now());
        self.look(dir)
    }
    fn look(&mut self, dir: &Path) -> bool {
        if let Some(imported) = &mut self.imported {
            imported.bring(dir);
        }
        let now = stamp(dir);
        let changed = now != self.seen;
        self.seen = now;
        changed
    }
}

/// The game folder's `datapacks`, whose packs join the new world's folder.
#[derive(Debug, Default)]
struct Imported {
    folder: PathBuf,
    /// The folder when its packs were last copied over.
    brought: Stamp,
    /// The folder and its weight at the last look, when it had changed: once two looks in a row
    /// find the same, nothing is still being copied in.
    settling: Option<(Stamp, (usize, u64))>,
}
impl Imported {
    fn bring(&mut self, dir: &Path) {
        let now = stamp(&self.folder);
        if now == self.brought {
            self.settling = None;
            return;
        }
        let state = (now, weight(&self.folder));
        if self.settling.as_ref() != Some(&state) {
            self.settling = Some(state);
            return;
        }
        self.settling = None;
        let (now, _) = state;
        for pack in discover_folder(&self.folder) {
            let name = pack.id.strip_prefix("file/").unwrap_or(&pack.id);
            let at = |stamp: &Stamp| stamp.iter().find(|(n, _)| n == name).map(|(_, at)| *at);
            let to = dir.join(name);
            // One already there stays (a chosen pack of the same name), unless it was replaced in
            // `datapacks` while the screen was open.
            let replaced = at(&self.brought).is_some_and(|before| Some(before) != at(&now));
            if to.exists() {
                if !replaced {
                    continue;
                }
                remove(&to);
            }
            if let Err(e) = super::copy(&self.folder.join(name), &to) {
                log::warn!("Horizon: the data pack {name} is not offered: {e}");
                remove(&to);
            }
        }
        self.brought = now;
    }
}
fn remove(path: &Path) {
    let _ = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folders(PathBuf);
    impl Folders {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("hz-pack-watch-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("game")).unwrap();
            std::fs::create_dir_all(root.join("new")).unwrap();
            Self(root)
        }
        fn game(&self) -> PathBuf {
            self.0.join("game")
        }
        /// The new world's folder.
        fn dir(&self) -> PathBuf {
            self.0.join("new")
        }
        fn import(&self, pack: &str, note: &str) {
            write(&self.game().join(IMPORTED_PACKS).join(pack), note);
        }
        fn offered(&self) -> Vec<String> {
            discover_folder(&self.dir())
                .into_iter()
                .map(|p| p.id)
                .collect()
        }
        fn note(&self, pack: &str) -> String {
            std::fs::read_to_string(self.dir().join(pack).join("note.txt")).unwrap()
        }
    }
    impl Drop for Folders {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn write(pack: &Path, note: &str) {
        std::fs::create_dir_all(pack).unwrap();
        let meta = r#"{"pack":{"description":"fixture","min_format":121,"max_format":121}}"#;
        std::fs::write(pack.join("pack.mcmeta"), meta).unwrap();
        std::fs::write(pack.join("note.txt"), note).unwrap();
    }

    /// Issue 47: the button opens the folder the screen names, not the app's temporary files.
    #[test]
    fn a_phone_opens_the_folder_files_can_show() {
        let game = Path::new("/app/Documents");
        let new = Path::new("/app/tmp/mcworld-1");
        assert_eq!(reachable(new, Some(game)), game.join("datapacks"));
        // A saved world's packs are in the game folder already, and a desktop shows any folder.
        let saved = game.join("saves/World/datapacks");
        assert_eq!(reachable(&saved, Some(game)), saved);
        assert_eq!(reachable(new, None), new);
    }

    #[test]
    fn packs_put_in_the_phone_folder_appear_while_the_screen_is_open() {
        let f = Folders::new("added");
        let (game, dir) = (f.game(), f.dir());
        // No `datapacks` folder yet.
        let mut watch = Watch::with_game(&dir, Some(&game));
        assert!(!watch.look(&dir));
        // One being copied in waits until it stops growing.
        f.import("sky", "half");
        assert!(!watch.look(&dir));
        std::fs::write(game.join("datapacks/sky/more.txt"), "the rest").unwrap();
        assert!(!watch.look(&dir));
        assert!(watch.look(&dir), "whole now");
        assert_eq!(f.offered(), ["file/sky"]);
        assert!(dir.join("sky/more.txt").is_file());
        assert!(!watch.look(&dir), "once");
        // Another, beside the first.
        f.import("caves", "whole");
        assert!(!watch.look(&dir));
        assert!(watch.look(&dir));
        assert_eq!(f.offered(), ["file/caves", "file/sky"]);
    }

    #[test]
    fn a_pack_already_in_the_new_world_stays_unless_it_was_replaced() {
        let f = Folders::new("kept");
        let (game, dir) = (f.game(), f.dir());
        write(&dir.join("twin"), "chosen");
        f.import("twin", "imported");
        let mut watch = Watch::with_game(&dir, Some(&game));
        watch.look(&dir);
        assert_eq!(f.note("twin"), "chosen");
        // Replaced in `datapacks` since: the player's newer copy is the one offered.
        // (A moment later: a file system's clock ticks in milliseconds.)
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::remove_dir_all(game.join("datapacks/twin")).unwrap();
        f.import("twin", "newer");
        assert!(!watch.look(&dir));
        assert!(watch.look(&dir));
        assert_eq!(f.note("twin"), "newer");
    }

    #[test]
    fn a_desktop_watches_the_new_worlds_folder_alone() {
        let f = Folders::new("desktop");
        let dir = f.dir();
        let mut watch = Watch::with_game(&dir, None);
        f.import("sky", "whole");
        assert!(!watch.look(&dir) && !watch.look(&dir));
        assert!(f.offered().is_empty());
        write(&dir.join("dropped"), "whole");
        assert!(watch.look(&dir));
        assert!(!watch.look(&dir));
    }
}
