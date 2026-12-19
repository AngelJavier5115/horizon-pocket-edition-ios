// Adapted from Horizon Android (MIT). Copyright (c) 2026 Ludovic Marie and the Horizon contributors.
// See THIRD_PARTY_NOTICES.md and LICENSE.
use crate::Result;
use std::{fs, path::Path};

/// The start's own fetch of the control textures (game.rs): the files on disk are checked, and
/// the missing or changed ones fetched. On iOS on a thread of its own, so the window does not wait
/// for the check of sixty files or for the network (the files are written whole, so a read never
/// sees half of one; a picture that is not there yet is drawn from the next start). Android as
/// before: before the window.
pub fn fetch_at_start(root: &Path) {
    let root = root.to_path_buf();
    let run = move || {
        if let Err(e) = fetch(&root, |_, _| {}) {
            log::warn!("Original Android control textures: {e}");
        }
    };
    if cfg!(target_os = "ios") {
        let _ = std::thread::Builder::new()
            .name("control textures".into())
            .spawn(run);
    } else {
        run();
    }
}

pub fn fetch(root: &Path, progress: impl Fn(u64, u64)) -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../packaging/android/bedrock-controls.json"
    ))?;
    let revision = manifest["revision"]
        .as_str()
        .ok_or("Missing control revision")?;
    let target = root.join("assets/minecraft/textures/gui/bedrock");
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(std::time::Duration::from_secs(30))
        .timeout_read(std::time::Duration::from_secs(60))
        .build();
    let entries = manifest["files"]
        .as_array()
        .ok_or("Missing control files")?;
    progress(0, entries.len() as u64);
    for (index, entry) in entries.iter().enumerate() {
        let name = entry["path"].as_str().ok_or("Missing control path")?;
        let hash = entry["sha256"].as_str().ok_or("Missing control checksum")?;
        let size = entry["size"]
            .as_u64()
            .filter(|n| *n <= 1024 * 1024)
            .ok_or("Invalid control size")?;
        let relative = Path::new(name);
        if relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("Invalid control destination".into());
        }
        let file = target.join(relative);
        if fs::read(&file).is_ok_and(|data| {
            data.len() as u64 == size && format!("{:x}", Sha256::digest(data)) == hash
        }) {
            progress(index as u64 + 1, entries.len() as u64);
            continue;
        }
        let source = if name == "LICENSE.md" {
            "LICENSE.md".into()
        } else {
            format!(
                "resource_pack/textures/{}",
                entry["source"].as_str().ok_or("Missing control source")?
            )
        };
        let url =
            format!("https://raw.githubusercontent.com/Mojang/bedrock-samples/{revision}/{source}");
        let mut bytes = Vec::new();
        agent
            .get(&url)
            .call()?
            .into_reader()
            .take(size + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size || format!("{:x}", Sha256::digest(&bytes)) != hash {
            return Err(format!("Control texture checksum mismatch: {name}").into());
        }
        fs::create_dir_all(file.parent().ok_or("Missing texture parent")?)?;
        write_atomically(&file, &bytes)?;
        progress(index as u64 + 1, entries.len() as u64);
    }
    Ok(())
}

/// Writes `bytes` to `file` so that no reader sees half of them: beside it first (a name the
/// folder's `.png` listing does not take), then renamed over it. The game's loader reads this
/// folder while a start's download may still be writing it (game.rs), and a start that ends
/// mid-write leaves no damaged texture behind.
fn write_atomically(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let written = fs::write(&part, bytes).and_then(|()| fs::rename(&part, file));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_texture_is_written_whole_and_replaces_the_old_one_with_no_temporary_left() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hud.png");
        write_atomically(&file, b"first").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"first");
        // A second write replaces the first, whatever its size.
        write_atomically(&file, b"the second, longer").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"the second, longer");
        write_atomically(&file, b"3rd").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"3rd");
        let names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["hud.png"], "no temporary file is left");
    }

    #[test]
    fn a_write_that_fails_leaves_the_old_texture_and_no_leftover() {
        let dir = tempfile::tempdir().unwrap();
        // A folder where the file belongs: the rename over it cannot succeed.
        let file = dir.path().join("hud.png");
        fs::create_dir(&file).unwrap();
        assert!(write_atomically(&file, b"new").is_err());
        assert!(file.is_dir(), "the old entry is untouched");
        let mut part = file.as_os_str().to_owned();
        part.push(".part");
        assert!(!std::path::Path::new(&part).exists());
        // A folder that is not there: nothing is written at all.
        assert!(write_atomically(&dir.path().join("missing").join("a.png"), b"x").is_err());
    }

    #[test]
    #[ignore = "downloads the pinned control textures from Mojang"]
    fn fresh_resources_receive_the_complete_verified_overlay() {
        let root =
            std::env::temp_dir().join(format!("starling-fresh-controls-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fetch(&root, |_, _| {}).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../packaging/android/bedrock-controls.json"
        ))
        .unwrap();
        for entry in manifest["files"].as_array().unwrap() {
            let path = root
                .join("assets/minecraft/textures/gui/bedrock")
                .join(entry["path"].as_str().unwrap());
            assert_eq!(
                fs::metadata(path).unwrap().len(),
                entry["size"].as_u64().unwrap()
            );
        }
        // A restart uses the already verified local files.
        fetch(&root, |_, _| {}).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
