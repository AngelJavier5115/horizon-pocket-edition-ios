//! Horizon PE's mod builds, the app's side (game/pocket/native_builds_ios.rs draws and follows
//! them): what is asked of the mod builds service (packaging/mod-builds-worker) and what it
//! answers.
//!
//! An iPhone runs no code its app did not ship with, so a catalog mod is compiled into the app:
//! the service starts that build on GitHub for the player, who needs no account there, and hands
//! the finished .ipa over. A build is asked for with the release it is of (this app's edition and
//! version, as its tag), the mods (`id@version`, as the catalog names them) and a number this
//! device made up, which only counts how many builds it started today.
use crate::ios_releases::Edition;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The service this app was built to ask (`HORIZON_MOD_BUILDS_URL` when the app was built, a
/// variable of the repository it was built in): none in a build made without one.
const BUILT_WITH: Option<&str> = option_env!("HORIZON_MOD_BUILDS_URL");

/// The catalog's native mods this engine builds into the app, as the catalog-mods-check
/// workflow found them when the app was built (packaging/ios/catalog-buildable.json): each
/// compiled against this source's mod API.
const BUILDABLE: &str = include_str!("../../../packaging/ios/catalog-buildable.json");

/// The mods of the list `list` (`{"mods": {"<id>": "<version>"}}`) that `id_ok` takes, each with
/// the version its check proved: CI compiled that version, and no other. The version is empty
/// when the list names none a build could ask for (an older list of ids alone): the mod is then
/// installed in its newest, as before the lists named versions. None when it is no list of mods.
fn checked_in(
    list: &serde_json::Value,
    id_ok: impl Fn(&str) -> bool,
) -> Option<std::collections::BTreeMap<String, String>> {
    Some(
        list["mods"]
            .as_object()?
            .iter()
            .filter(|(id, _)| id_ok(id))
            .map(|(id, version)| {
                let version = version.as_str().filter(|v| names_a_version(v));
                (id.clone(), version.unwrap_or_default().to_owned())
            })
            .collect(),
    )
}

/// The mods of the list `text` for the engine `engine`, each with its checked version
/// ([`checked_in`]); None when it is not a list or is another engine's.
fn buildable_in(
    text: &str,
    engine: Option<&str>,
) -> Option<(String, std::collections::BTreeMap<String, String>)> {
    let list: serde_json::Value = serde_json::from_str(text).ok()?;
    let of = list["engine"].as_str()?;
    if engine.is_some_and(|engine| engine != of) {
        return None;
    }
    let mods = checked_in(&list, |id| names_a_mod(id, "0"))?;
    Some((of.to_owned(), mods))
}

/// The catalog's native mods a build of this app can take, by id, each with the version the
/// check compiled (the catalog installs that one, not a newer one nobody checked): the list the
/// app was built with, or the repository's newer one for the same engine (mods published since),
/// asked for once. It blocks: the catalog asks from its search thread.
pub fn buildable() -> &'static std::collections::BTreeMap<String, String> {
    LIST.get_or_init(|| {
        let (engine, built_with) = buildable_in(BUILDABLE, None).unwrap_or_default();
        let url = format!(
            "https://raw.githubusercontent.com/{}/main/packaging/ios/catalog-buildable.json",
            crate::ios_releases::REPOSITORY
        );
        fetched(&url)
            .and_then(|text| buildable_in(&text, Some(&engine)))
            .map_or(built_with, |(_, newer)| newer)
    })
}

/// A small file of the repository's, as text; None when it can't be had.
fn fetched(url: &str) -> Option<String> {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .build()
        .get(url)
        .call()
        .ok()
        .and_then(|response| response.into_string().ok())
}

/// The catalog's content mods an iPhone runs, as the catalog-content-check workflow found
/// them when the app was built (packaging/ios/catalog-content.json): each a package of content
/// alone. A content mod may carry code as WebAssembly, which an iPhone app is not allowed to
/// run, and the registry's index does not say which do.
const CONTENT: &str = include_str!("../../../packaging/ios/catalog-content.json");

/// The mods of the list `text`, each with the version whose package was opened and found to be
/// content alone ([`checked_in`]); None when it is not a list.
fn content_in(text: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let list: serde_json::Value = serde_json::from_str(text).ok()?;
    checked_in(&list, |_| true)
}

/// The catalog's content mods this app runs, by id, each with the version that was checked (the
/// catalog installs that one: a newer one may carry code): the repository's list (mods published
/// since the app was built), else the one the app was built with, asked for once. None when
/// neither reads: then nothing is known, and nothing is to be hidden for it. It blocks: the
/// catalog asks from its search thread.
pub fn runnable_content() -> Option<&'static std::collections::BTreeMap<String, String>> {
    static LIST: std::sync::OnceLock<Option<std::collections::BTreeMap<String, String>>> =
        std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let url = format!(
            "https://raw.githubusercontent.com/{}/main/packaging/ios/catalog-content.json",
            crate::ios_releases::REPOSITORY
        );
        fetched(&url)
            .and_then(|text| content_in(&text))
            .or_else(|| content_in(CONTENT))
    })
    .as_ref()
}

/// [`buildable`]'s list, once it was asked for.
static LIST: std::sync::OnceLock<std::collections::BTreeMap<String, String>> =
    std::sync::OnceLock::new();

/// [`buildable`] without the network, for what is drawn: the list the catalog asked for, if it
/// has, else the one the app was built with.
pub fn buildable_known() -> &'static std::collections::BTreeMap<String, String> {
    static OWN: std::sync::OnceLock<std::collections::BTreeMap<String, String>> =
        std::sync::OnceLock::new();
    LIST.get()
        .unwrap_or_else(|| OWN.get_or_init(|| buildable_in(BUILDABLE, None).unwrap_or_default().1))
}

/// The version of the catalog mod `id` that builds, when `version` is a newer one: nobody compiled
/// it against this engine, and one made for a later mod API ends the whole build with an error.
/// The catalog installs the checked version, but a mod installed before it did (1.1.4 and earlier
/// took the newest), or copied into the folder, stays as it is. An older version than the checked
/// one was checked in its day, and is left alone.
pub fn too_new(id: &str, version: &str) -> Option<&'static str> {
    too_new_in(buildable_known(), id, version)
}

fn too_new_in<'a>(
    checked: &'a std::collections::BTreeMap<String, String>,
    id: &str,
    version: &str,
) -> Option<&'a str> {
    let checked = checked.get(id).filter(|checked| !checked.is_empty())?;
    crate::starling_releases::newer(version, checked).then_some(checked.as_str())
}

/// What the Mods page says of the mods left out of a build for being too new ([`too_new`]): each
/// by its title, the version there and the one that builds.
pub fn too_new_words(mods: &[(String, String, String)]) -> String {
    let named: Vec<String> = mods
        .iter()
        .map(|(title, there, builds)| format!("{title} {there} (this app builds {builds})"))
        .collect();
    let one = mods.len() == 1;
    format!(
        "{} {} too new for this app, and {} left out of the build. Install {} again from the \
         Catalog to get the version that builds.",
        named.join(", "),
        if one { "is" } else { "are" },
        if one { "is" } else { "are" },
        if one { "it" } else { "them" }
    )
}

/// The older-format mods a build of this release may take (packaging/ios/older-mods.json: the
/// release's own list, which the game its builds start from was prepared for), and how each is
/// built.
const OLDER: &str = include_str!("../../../packaging/ios/older-mods.json");

/// How an older-format mod is built into the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Older {
    /// The version this release builds.
    pub version: String,
    /// It needs the whole game compiled with it ([`FULL_MINUTES`]), not the 5-minute build: a
    /// build with it is that long, whatever else it has.
    pub full: bool,
}

fn older_in(text: &str) -> std::collections::BTreeMap<String, Older> {
    let Ok(list) = serde_json::from_str::<serde_json::Value>(text) else {
        return Default::default();
    };
    list["mods"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, m)| {
            let version = m["version"].as_str()?;
            names_a_mod(id, version).then(|| {
                let full = m["route"].as_str() == Some("full");
                let version = version.to_owned();
                (id.clone(), Older { version, full })
            })
        })
        .collect()
}

/// The Catalog's entries for those mods, in the registry index's format
/// (packaging/ios/registry/older-catalog.json, tools/older_catalog.py): the registry lists that
/// format no more.
const OLDER_CATALOG: &str = include_str!("../../../packaging/ios/registry/older-catalog.json");

/// [`OLDER_CATALOG`] as the catalog adds it to the registry's index: a file kept in this
/// repository (a Mods edition mod's, packaged) is downloaded from the branch or tag the app was
/// built from, which has it.
pub fn older_catalog() -> String {
    let at = option_env!("HORIZON_IOS_BRANCH")
        .filter(|at| !at.is_empty())
        .unwrap_or("main");
    OLDER_CATALOG.replace("{ref}", at)
}

/// The older-format mods a build of this app's release takes, by id.
pub fn older() -> &'static std::collections::BTreeMap<String, Older> {
    static LIST: std::sync::OnceLock<std::collections::BTreeMap<String, Older>> =
        std::sync::OnceLock::new();
    LIST.get_or_init(|| older_in(OLDER))
}

/// The mods of a build (`id@version`) that make it compile the whole game, by id, in order.
pub fn needs_full(mods: &[String]) -> Vec<String> {
    needs_full_in(older(), mods)
}

fn needs_full_in(list: &std::collections::BTreeMap<String, Older>, mods: &[String]) -> Vec<String> {
    let ids: std::collections::BTreeSet<&str> = mods
        .iter()
        .map(|m| id_of(m))
        .filter(|id| list.get(*id).is_some_and(|o| o.full))
        .collect();
    ids.into_iter().map(str::to_owned).collect()
}

/// The most mods a build takes (the service's own limit is its to change; this is the app's).
pub const MOST_MODS: usize = 24;

/// The service's address, without a slash at its end; None when this build has none.
pub fn service() -> Option<&'static str> {
    address(BUILT_WITH)
}

fn address(built_with: Option<&'static str>) -> Option<&'static str> {
    let url = built_with?.trim().trim_end_matches('/');
    (url.starts_with("https://") && url.len() > "https://".len()).then_some(url)
}

/// The release tag a build of `edition` at `version` is made at (`v1.1.0-shared-worlds`).
pub fn tag(edition: Edition, version: &str) -> String {
    format!("v{version}{}", edition.tag_suffix())
}

/// Whether `id` and `version` name a mod as the service takes it (its `MOD`): a build is not
/// asked for with anything else, which it would refuse whole.
pub fn names_a_mod(id: &str, version: &str) -> bool {
    let id_ok = (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !id.starts_with('_');
    id_ok && names_a_version(version)
}

/// The version half of [`names_a_mod`].
fn names_a_version(version: &str) -> bool {
    (1..=32).contains(&version.len())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'_' | b'-'))
        && version.as_bytes()[0].is_ascii_alphanumeric()
}

/// `id@version`, as a request names a mod.
pub fn named(id: &str, version: &str) -> String {
    format!("{id}@{version}")
}

/// The id of a request's mod.
pub fn id_of(named: &str) -> &str {
    named.split_once('@').map_or(named, |(id, _)| id)
}

/// The body of the request for a build.
pub fn request(tag: &str, mods: &[String], device: &str) -> String {
    serde_json::json!({ "tag": tag, "mods": mods, "device": device }).to_string()
}

/// A build's key, as the service makes it (packaging/mod-builds-worker, `buildKey`): the first 12
/// bytes of the SHA-256 of its release's tag and its mods (`id@version`, sorted), in hex. The app
/// knows it before the service answers, so a build is stopped even while the request for it is
/// on its way.
pub fn build_key(tag: &str, mods: &[String]) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(format!("{tag}\n{}", mods.join(",")).as_bytes());
    digest[..12].iter().map(|b| format!("{b:02x}")).collect()
}

/// The body of the request to stop a build this device started (`/v1/build/<key>/cancel`): the
/// service stops it only while no other player waits for the same build.
pub fn stop_request(device: &str) -> String {
    serde_json::json!({ "device": device }).to_string()
}

/// What the service answers a request to stop a build (`/v1/build/<key>/cancel`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// GitHub was asked to stop it, or it had ended without being made: either way it is over.
    Stopped,
    /// GitHub does not list it yet (a few seconds after it was asked for): asked again.
    Again,
    /// It goes on, and why: made already, or another player waits for the same build.
    GoesOn(String),
}

/// The service's answer to a stop. None when it is not one (a refusal, a page of an error):
/// asked again.
pub fn read_stop(text: &str) -> Option<Stop> {
    let answer: serde_json::Value = serde_json::from_str(text).ok()?;
    Some(match answer["stopped"].as_bool()? {
        true => Stop::Stopped,
        false if answer["again"].as_bool() == Some(true) => Stop::Again,
        false => Stop::GoesOn(answer["why"].as_str().unwrap_or_default().trim().to_owned()),
    })
}

/// Seconds between two tries at stopping a build, from the tap on "Stop the build": soon at
/// first (GitHub lists a build a few seconds after it is asked for, and takes a moment to stop
/// one), then less often, for about nine minutes. A stop still not answered is asked again at
/// the app's next start, for [`STOP_FOR`].
pub const STOP_WAITS: [u64; 14] = [0, 3, 5, 5, 10, 10, 15, 20, 30, 30, 60, 60, 120, 180];

/// How long after its tap a stop not yet answered is asked again at the app's start (seconds).
pub const STOP_FOR: u64 = 60 * 60;

/// What the Mods page says while a build is being stopped.
pub const STOPPING: &str = "Stopping the build...";

/// What it says when the service can't be reached to stop it.
pub const STOP_UNREACHED: &str =
    "The build service can't be reached to stop the build: the app asks again when it starts.";

/// What it says when the build was made before it could be stopped.
const ALREADY_MADE: &str =
    "The build had already been made: there was nothing to stop. Tap Build to have it.";

/// What it says when the build goes on for another player who waits for it too.
const GOES_ON: &str = "You no longer wait for this build, but it goes on.";

/// What the Mods page says once a stop has its answer, and whether it is a warning.
pub fn stop_line(stop: &Stop) -> (String, bool) {
    match stop {
        Stop::Stopped => ("The build was stopped.".to_owned(), false),
        Stop::Again => (STOPPING.to_owned(), false),
        Stop::GoesOn(why) if why == "The build has ended." => (ALREADY_MADE.to_owned(), false),
        Stop::GoesOn(why) if why.is_empty() => (GOES_ON.to_owned(), true),
        Stop::GoesOn(why) => (format!("{GOES_ON} {why}"), true),
    }
}

/// Where a build stands, as the service says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Built, and its file is there to fetch (its size in bytes).
    Ready { size: u64 },
    /// Asked for; GitHub has not started on it. `ahead`: how many other players' builds were
    /// asked for before it and are not finished, when the service says (one set up before
    /// 1.1.2 does not).
    Queued { ahead: Option<u32> },
    /// Being built since then (GitHub's time, as it gave it).
    Building { since: String },
    /// It failed, and where.
    Failed { reason: String },
    /// The service knows no such build (never asked for, or its file has expired).
    None,
}

/// The service's answer about a build: its key and its state. Err when the answer is not one.
pub fn read_state(text: &str) -> Result<(String, State), String> {
    let answer: serde_json::Value =
        serde_json::from_str(text).map_err(|_| "The build service's answer was not one.")?;
    let key = answer["key"]
        .as_str()
        .filter(|key| key.len() == 24 && key.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("The build service's answer names no build.")?;
    // How many builds are ahead of a waiting one, when the service says.
    let ahead = answer["ahead"].as_u64().map(|n| n.min(9_999) as u32);
    let state = match answer["state"].as_str().unwrap_or_default() {
        "ready" => State::Ready {
            size: answer["size"].as_u64().unwrap_or_default(),
        },
        "queued" => State::Queued { ahead },
        "building" => State::Building {
            since: answer["since"].as_str().unwrap_or_default().to_owned(),
        },
        "failed" => State::Failed {
            reason: answer["reason"]
                .as_str()
                .filter(|reason| !reason.is_empty())
                .unwrap_or("The build failed.")
                .to_owned(),
        },
        "none" => State::None,
        other => {
            return Err(format!(
                "The build service said {other:?}, which this app does not know."
            ));
        }
    };
    Ok((key.to_owned(), state))
}

/// Why the service refused, from its answer's body (`{"error": ...}`); None when it gave none.
pub fn refusal(text: &str) -> Option<String> {
    let answer: serde_json::Value = serde_json::from_str(text).ok()?;
    answer["error"]
        .as_str()
        .filter(|why| !why.is_empty())
        .map(str::to_owned)
}

/// The number this device counts its builds by, kept in `path`: 32 hex digits made up once. It
/// says nothing of the device or its player.
pub fn device(path: &Path) -> String {
    if let Ok(kept) = std::fs::read_to_string(path) {
        let kept = kept.trim();
        if kept.len() == 32 && kept.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return kept.to_owned();
        }
    }
    use std::hash::{BuildHasher, Hasher};
    // Two of the standard library's randomly keyed hashers: 128 bits of the system's randomness.
    let half = || {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    };
    let made = format!("{:016x}{:016x}", half(), half());
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, &made);
    made
}

/// A build the player asked for, as the app keeps it between starts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// The release it is of.
    pub tag: String,
    /// Its mods (`id@version`), sorted.
    pub mods: Vec<String>,
    /// When it was asked for (seconds since 1970).
    pub asked: u64,
    /// Its key, once the service gave it.
    #[serde(default)]
    pub key: Option<String>,
    /// The finished .ipa, downloaded.
    #[serde(default)]
    pub ipa: Option<String>,
    #[serde(default)]
    pub failed: Option<String>,
    /// Finished, and put away with Dismiss: its file is kept and it can be brought back.
    #[serde(default)]
    pub dismissed: bool,
}

impl Pending {
    /// Still being built or fetched.
    pub fn under_way(&self) -> bool {
        self.failed.is_none() && self.ipa.is_none()
    }

    /// Finished and waiting to be installed: said on the title screen and at each start.
    pub fn waiting(&self) -> bool {
        self.ipa.is_some() && !self.dismissed
    }

    /// Dismiss, on the build's card: true when the build is to be forgotten. A finished build
    /// is only put away the first time, its file kept, so a Dismiss tapped by mistake is undone
    /// (the player has no other way to the file). One that failed or is still being made, and a
    /// finished one dismissed again, is forgotten.
    pub fn dismiss(&mut self) -> bool {
        if self.ipa.is_some() && !self.dismissed {
            self.dismissed = true;
            return false;
        }
        true
    }
}

/// How long a build usually takes, in minutes. The mod builder compiles the mods and links the
/// program against the release's compiled game (.github/workflows/mod-builder.yml); a build
/// used to compile the whole game, 30 to 60 minutes. The Mods page says it and so do a
/// release's notes (whats_new.rs), which a test there keeps in step with this.
pub const USUAL_MINUTES: u32 = 5;

/// How long a build takes that compiles the whole game ([`Older::full`]), in minutes.
pub const FULL_MINUTES: &str = "30 to 60";

/// The Catalog's tag on an older-format mod's row: the build time with it, short
/// ([`USUAL_MINUTES`], [`FULL_MINUTES`]; a test keeps them the same).
pub const OLDER_TAG: &str = "OLDER · 5 MIN";
pub const OLDER_FULL_TAG: &str = "OLDER · 30-60 MIN";

/// What the Mods page says while a build waits its turn, `minutes` after it was asked for.
/// GitHub lends a few machines at a time, so a build waits while other players' are made: said
/// so, with how many are ahead when the service knows, so nobody takes the wait for a build
/// that hangs.
pub fn waiting_line(ahead: Option<u32>, minutes: u64) -> String {
    let line = match ahead {
        Some(0) => "Yours is next: waiting for a free machine".to_owned(),
        Some(1) => "In line: 1 other player's build is ahead of yours".to_owned(),
        Some(n) => format!("In line: {n} other players' builds are ahead of yours"),
        None => "In line for a free machine, behind any builds asked for earlier".to_owned(),
    };
    format!("{line} ({minutes} min so far).")
}

/// What the Mods page says while a build is being made, `minutes` after it was asked for;
/// `full`: it compiles the whole game.
pub fn building_line(minutes: u64, full: bool) -> String {
    if full {
        format!("Building: {minutes} min so far, usually {FULL_MINUTES}.")
    } else {
        format!("Building: {minutes} min so far, usually about {USUAL_MINUTES}.")
    }
}

/// What the Mods page says of a build before one is asked for; `full`: it would compile the
/// whole game.
pub fn build_note(full: bool) -> String {
    let takes = if full {
        format!("{FULL_MINUTES} minutes")
    } else {
        format!("about {USUAL_MINUTES} minutes")
    };
    format!(
        "On iPhone and iPad a mod with code is built into the app. Tap Build. It takes {takes}, \
         longer when many players are building, or no time if someone built the same mods \
         before. You don't have to wait: keep playing, or close the app."
    )
}

/// Why a build compiles the whole game, said before it is asked for: `full` are the mods that
/// need it, by the names the page gives them.
pub fn full_line(full: &[String]) -> String {
    let (needs, them) = if full.len() == 1 {
        ("needs", "it")
    } else {
        ("need", "them")
    };
    format!(
        "This build takes {FULL_MINUTES} minutes: {} {needs} the whole game built. Without \
         {them}, a build takes about {USUAL_MINUTES}.",
        mods_label(full)
    )
}

/// A list of mods in words: "a", "a and b", "a, b and c".
pub fn mods_label(mods: &[String]) -> String {
    match mods {
        [] => "no mods".to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_is_asked_for_at_its_editions_tag() {
        assert_eq!(tag(Edition::Standard, "1.1.0"), "v1.1.0");
        assert_eq!(tag(Edition::SharedWorlds, "1.1.0"), "v1.1.0-shared-worlds");
        let body = request("v1.1.0", &["zoom@1.0.0".into()], &"a".repeat(32));
        let read: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(read["tag"], "v1.1.0");
        assert_eq!(read["mods"][0], "zoom@1.0.0");
        assert_eq!(read["device"].as_str().unwrap().len(), 32);
    }

    #[test]
    fn only_what_the_service_takes_is_named() {
        assert!(names_a_mod("zoom", "1.0.0"));
        assert!(names_a_mod("coords_hud", "3.0.0-beta+1"));
        assert_eq!(named("zoom", "1.0.0"), "zoom@1.0.0");
        assert_eq!(id_of("zoom@1.0.0"), "zoom");
        for (id, version) in [
            ("", "1"),
            ("Zoom", "1"),
            ("zoom mod", "1"),
            ("_zoom", "1"),
            ("zoom", ""),
            ("zoom", "1 0"),
            ("zoom", ".1"),
            ("zoom", "1@2"),
        ] {
            assert!(!names_a_mod(id, version), "{id:?} {version:?}");
        }
        assert!(!names_a_mod(&"a".repeat(65), "1"));
        assert!(!names_a_mod("a", &"1".repeat(33)));
    }

    #[test]
    fn the_services_answers_are_read() {
        let key = "ba70882d6f53e8e4d6c2b19a";
        let read = |body: &str| read_state(&format!(r#"{{"key":"{key}",{body}}}"#));
        assert_eq!(
            read(r#""state":"ready","size":123"#),
            Ok((key.to_owned(), State::Ready { size: 123 }))
        );
        let waits = |body: &str| read(body).unwrap().1;
        assert_eq!(waits(r#""state":"queued""#), State::Queued { ahead: None });
        assert_eq!(
            waits(r#""state":"queued","since":"2026-11-24T11:50:00Z","ahead":7"#),
            State::Queued { ahead: Some(7) }
        );
        assert_eq!(
            read(r#""state":"building","since":"2026-11-24T11:50:00Z""#)
                .unwrap()
                .1,
            State::Building {
                since: "2026-11-24T11:50:00Z".into()
            }
        );
        assert_eq!(
            read(r#""state":"failed","reason":"The build failed at: Build the game.""#)
                .unwrap()
                .1,
            State::Failed {
                reason: "The build failed at: Build the game.".into()
            }
        );
        assert_eq!(read(r#""state":"none""#).unwrap().1, State::None);
        // Not an answer, no key, a state this app does not know.
        assert!(read_state("<html>").is_err());
        assert!(read_state(r#"{"state":"ready"}"#).is_err());
        assert!(read_state(r#"{"key":"short","state":"ready"}"#).is_err());
        assert!(read(r#""state":"paused""#).is_err());
        assert_eq!(
            refusal(r#"{"error":"This device has started 6 builds today."}"#).as_deref(),
            Some("This device has started 6 builds today.")
        );
        assert_eq!(refusal("no"), None);
        assert_eq!(refusal(r#"{"error":""}"#), None);
    }

    #[test]
    fn a_device_keeps_the_number_it_made_up() {
        let dir = std::env::temp_dir().join(format!("horizon-mod-builds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("private").join("mod-builds-device");
        let first = device(&path);
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(device(&path), first);
        // A file that is not one is made again.
        std::fs::write(&path, "me").unwrap();
        let again = device(&path);
        assert_eq!(again.len(), 32);
        assert_ne!(again, "me");
        assert_eq!(device(&path), again);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The content mods the catalog offers on an iPhone are the ones without code: the list
    /// the app carries reads, and the WebAssembly mods are not on it (a player was offered
    /// Jade's and got "mod.wasm is not a valid shared group member").
    #[test]
    fn the_content_list_has_no_mod_with_code() {
        let listed = content_in(CONTENT).expect("the list the app carries");
        assert!(listed.len() >= 30, "{}", listed.len());
        assert!(listed.contains_key("additional_lights"));
        for code in ["jade_horizon", "clumps", "world_atlas", "speedometer"] {
            assert!(!listed.contains_key(code), "{code}");
        }
        assert!(content_in("<html>").is_none());
        assert!(content_in(r#"{"checked":"x"}"#).is_none());
        assert_eq!(content_in(r#"{"mods":{}}"#).map(|l| l.len()), Some(0));
    }

    /// The catalog installs the version CI checked, so the lists the app carries must name one for
    /// every mod, or a mod without one would be installed in its newest, unchecked.
    #[test]
    fn the_lists_the_app_carries_name_the_checked_version_of_each_mod() {
        for (what, list) in [
            (
                "catalog-buildable.json",
                buildable_in(BUILDABLE, None).unwrap().1,
            ),
            ("catalog-content.json", content_in(CONTENT).unwrap()),
        ] {
            assert!(!list.is_empty(), "{what}");
            for (id, version) in &list {
                assert!(names_a_version(version), "{what}: {id}: {version:?}");
            }
        }
        // The versions come as the check wrote them, whatever the id.
        let content =
            content_in(r#"{"mods":{"Hello":"1.2.3","dark":"x y","older":1,"plain":""}}"#).unwrap();
        assert_eq!(
            content.into_iter().collect::<Vec<_>>(),
            [
                ("Hello".to_owned(), "1.2.3".to_owned()),
                // A version no build could ask for, or none: the mod stays listed, unpinned
                // (empty), as a list of ids alone always read.
                ("dark".to_owned(), String::new()),
                ("older".to_owned(), String::new()),
                ("plain".to_owned(), String::new()),
            ]
        );
    }

    /// The mods that ended players' builds on 1.1.5: installed in the registry's newest before the
    /// catalog kept to the checked version, and still asked for in it.
    #[test]
    fn a_mod_newer_than_its_checked_version_is_left_out_of_a_build() {
        let checked: std::collections::BTreeMap<String, String> = [
            ("iceandfire", "0.2.1"),
            ("disenchanting_table", "0.2.1"),
            ("dynamictrees", "0.1.17"),
            ("unpinned", ""),
        ]
        .map(|(id, version)| (id.to_owned(), version.to_owned()))
        .into();
        let too_new = |id, version| too_new_in(&checked, id, version);
        assert_eq!(too_new("iceandfire", "0.2.11"), Some("0.2.1"));
        assert_eq!(too_new("disenchanting_table", "0.2.12"), Some("0.2.1"));
        assert_eq!(too_new("dynamictrees", "0.1.38"), Some("0.1.17"));
        // The checked one, and one before it, are built as they are.
        assert_eq!(too_new("iceandfire", "0.2.1"), None);
        assert_eq!(too_new("dynamictrees", "0.1.15"), None);
        // Nothing is known of these.
        assert_eq!(too_new("unpinned", "9.0.0"), None);
        assert_eq!(too_new("another", "9.0.0"), None);
        // No version this app would install is one it then leaves out.
        for (id, version) in buildable_known() {
            assert_eq!(super::too_new(id, version), None, "{id} {version}");
        }
    }

    #[test]
    fn the_mods_page_says_which_version_builds() {
        let of = |title: &str, there: &str, builds: &str| {
            (title.to_owned(), there.to_owned(), builds.to_owned())
        };
        let one = [of("Ice and Fire", "0.2.11", "0.2.1")];
        assert_eq!(
            too_new_words(&one),
            "Ice and Fire 0.2.11 (this app builds 0.2.1) is too new for this app, and is left \
             out of the build. Install it again from the Catalog to get the version that builds."
        );
        let two = [one[0].clone(), of("Dynamic Trees", "0.1.38", "0.1.17")];
        assert_eq!(
            too_new_words(&two),
            "Ice and Fire 0.2.11 (this app builds 0.2.1), Dynamic Trees 0.1.38 (this app builds \
             0.1.17) are too new for this app, and are left out of the build. Install them again \
             from the Catalog to get the version that builds."
        );
    }

    #[test]
    fn the_buildable_list_is_this_engines_or_none() {
        let (engine, built_with) = buildable_in(BUILDABLE, None).expect("the list the app carries");
        // What is drawn knows the list without asking for it; the mods that change the game's own
        // source (in the catalog, and in no build) are not on it.
        assert_eq!(buildable_known(), &built_with);
        assert!(!built_with.contains_key("voice_chat") && !built_with.contains_key("freecam_plus"));
        assert!(!engine.is_empty());
        assert!(built_with.keys().all(|id| names_a_mod(id, "0")));
        let text =
            r#"{"engine":"starling-0.9.0","mods":{"zoom":"1.0.0","Bad Id":"1","gamma":"2"}}"#;
        let (of, mods) = buildable_in(text, Some("starling-0.9.0")).unwrap();
        assert_eq!(of, "starling-0.9.0");
        assert_eq!(
            mods.into_iter().collect::<Vec<_>>(),
            [
                ("gamma".to_owned(), "2".to_owned()),
                ("zoom".to_owned(), "1.0.0".to_owned())
            ]
        );
        // A list of ids alone (before the lists named versions) still reads: the mods are on it,
        // with no version to hold them to.
        let (_, old) =
            buildable_in(r#"{"engine":"e","mods":{"zoom":true,"gamma":null}}"#, None).unwrap();
        assert_eq!(old.get("zoom").map(String::as_str), Some(""));
        assert_eq!(old.len(), 2);
        // Another engine's list, and what is no list.
        assert!(buildable_in(text, Some("starling-0.10.0")).is_none());
        assert!(buildable_in("<html>", None).is_none());
        assert!(buildable_in(r#"{"engine":"x"}"#, None).is_none());
    }

    #[test]
    fn a_service_is_an_https_address_without_its_last_slash() {
        assert_eq!(address(None), None);
        assert_eq!(address(Some("")), None);
        assert_eq!(address(Some("http://builds.example")), None);
        assert_eq!(address(Some("https://")), None);
        assert_eq!(
            address(Some("https://builds.example/ ")),
            Some("https://builds.example")
        );
    }

    #[test]
    fn a_pending_build_reads_back_and_older_files_too() {
        let p = Pending {
            tag: "v1.1.0".into(),
            mods: vec!["zoom@1.0.0".into()],
            asked: 7,
            key: Some("k".into()),
            ..Pending::default()
        };
        assert!(p.under_way());
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Pending>(&text).unwrap(), p);
        // 1.0.0's file (a build followed on GitHub with a token) is not one of these.
        assert!(serde_json::from_str::<Pending>(r#"{"mods":["zoom"],"asked":1,"run":5}"#).is_err());
        assert_eq!(mods_label(&[]), "no mods");
        assert_eq!(
            mods_label(&["a".into(), "b".into(), "c".into()]),
            "a, b and c"
        );
    }

    #[test]
    fn a_finished_build_dismissed_by_mistake_comes_back() {
        let mut ready = Pending {
            ipa: Some("/builds/HorizonPE-mods.ipa".into()),
            ..Pending::default()
        };
        assert!(ready.waiting());
        // The first Dismiss puts it away: the file and the record stay.
        assert!(!ready.dismiss());
        assert!(ready.dismissed && ready.ipa.is_some() && !ready.waiting());
        // Kept between starts, and brought back.
        let text = serde_json::to_string(&ready).unwrap();
        let mut back: Pending = serde_json::from_str(&text).unwrap();
        assert!(back.dismissed);
        back.dismissed = false;
        assert!(back.waiting());
        // Dismissed again while put away, it is forgotten.
        assert!(!back.dismiss());
        assert!(back.dismiss());
        // A build that failed or is still being made has no file to keep.
        assert!(Pending::default().dismiss());
        let mut failed = Pending {
            failed: Some("The build failed.".into()),
            ..Pending::default()
        };
        assert!(failed.dismiss());
        // A record written before this (1.1.1's) reads as not put away.
        let old: Pending = serde_json::from_str(r#"{"tag":"v1.1.1","mods":[],"asked":1}"#).unwrap();
        assert!(!old.dismissed);
        assert_eq!(stop_request("abc"), r#"{"device":"abc"}"#);
    }

    #[test]
    fn a_waiting_build_says_whose_builds_it_waits_for() {
        let said = |ahead| waiting_line(ahead, 4);
        assert_eq!(
            said(Some(12)),
            "In line: 12 other players' builds are ahead of yours (4 min so far)."
        );
        assert_eq!(
            said(Some(1)),
            "In line: 1 other player's build is ahead of yours (4 min so far)."
        );
        assert_eq!(
            said(Some(0)),
            "Yours is next: waiting for a free machine (4 min so far)."
        );
        // A service that does not say how many (one set up before 1.1.2).
        assert!(said(None).starts_with("In line for a free machine"));
    }

    /// The Catalog's row tags say the times the Mods page says.
    #[test]
    fn the_catalogs_row_tags_give_the_build_times() {
        assert_eq!(OLDER_TAG, format!("OLDER · {USUAL_MINUTES} MIN"));
        assert_eq!(
            OLDER_FULL_TAG,
            format!("OLDER · {} MIN", FULL_MINUTES.replace(" to ", "-"))
        );
    }

    #[test]
    fn the_mods_page_says_how_long_a_build_takes_now() {
        let line = building_line(3, false);
        assert_eq!(line, "Building: 3 min so far, usually about 5.");
        let note = build_note(false);
        assert!(note.contains("about 5 minutes, longer when"), "{note}");
        assert!(note.contains("or no time if someone built"));
        // The whole game's compile is no longer what a player waits for.
        assert!(!note.contains("30 to 60"), "{note}");
        assert!(!line.contains("30 to 60"), "{line}");
    }

    /// A build with an older mod that needs the whole game compiled is that long, and the page
    /// says which mod makes it so before Build is tapped; one without such a mod is 5 minutes.
    #[test]
    fn a_mod_that_needs_the_whole_game_makes_the_whole_build_long_and_is_named() {
        let list = older_in(
            r#"{"engine":"e","mods":{
                "zoom":{"version":"2.0.0","sha256":"x","route":"fast"},
                "viahorizon":{"version":"0.8.8-dev","sha256":"y","route":"full"},
                "Bad":{"version":"1","route":"full"}}}"#,
        );
        assert_eq!(list.len(), 2, "an id the service refuses is not listed");
        assert!(!list["zoom"].full && list["viahorizon"].full);
        let fast = ["zoom@2.0.0".to_owned(), "jei@1.0".to_owned()];
        assert!(needs_full_in(&list, &fast).is_empty());
        let mixed = ["zoom@2.0.0".to_owned(), "viahorizon@0.8.8-dev".to_owned()];
        assert_eq!(needs_full_in(&list, &mixed), ["viahorizon"]);
        assert_eq!(
            full_line(&["ViaHorizon".to_owned()]),
            "This build takes 30 to 60 minutes: ViaHorizon needs the whole game built. \
             Without it, a build takes about 5."
        );
        assert!(full_line(&["A".to_owned(), "B".to_owned()]).contains("A and B need the whole"));
        assert!(build_note(true).contains("It takes 30 to 60 minutes, longer when"));
        assert_eq!(
            building_line(12, true),
            "Building: 12 min so far, usually 30 to 60."
        );
    }

    /// The older mods' Catalog entries are an index the catalog reads by the registry's own
    /// rules (one refused entry would empty the whole catalog), one entry for each mod the
    /// release builds, in its version.
    #[test]
    fn the_older_mods_catalog_is_an_index_the_catalog_reads() {
        let index = horizon_mod_package::index::Index::parse(&older_catalog())
            .expect("older-catalog.json is not an index the catalog reads");
        let listed: std::collections::BTreeSet<&String> =
            index.projects.iter().map(|p| &p.id).collect();
        let built: std::collections::BTreeSet<&String> = older().keys().collect();
        assert_eq!(listed, built, "the catalog's older mods are the release's");
        for p in &index.projects {
            assert_eq!(p.versions.len(), 1, "{}", p.id);
            assert_eq!(p.versions[0].version, older()[&p.id].version, "{}", p.id);
            assert_eq!(p.versions[0].game, "26.3", "{}", p.id);
            assert!(
                !p.summary.trim().is_empty() && !p.authors.is_empty(),
                "{}",
                p.id
            );
        }
    }

    /// Each older mod's page says more than its one-line summary (the owner's word on 1.1.2's
    /// tests): what it does, then how it is used on a phone or what to know about it, under
    /// headings the page shows. Only a mod whose author lists parts not made yet is marked
    /// unfinished.
    #[test]
    fn every_older_mods_page_has_its_own_description() {
        use crate::catalog_page::{Line, Unfinished, lines, unfinished};
        let index = horizon_mod_package::index::Index::parse(&older_catalog()).unwrap();
        for p in &index.projects {
            let text = &p.description;
            assert!(text.len() >= 200, "{}: {} bytes", p.id, text.len());
            // The page drops anything in angle brackets as markup: `/wp add <name>` lost its name.
            assert!(!text.contains('<'), "{}", p.id);
            let page = lines(text);
            let heads: Vec<&str> = page
                .iter()
                .filter_map(|line| match line {
                    Line::Heading(words) => Some(words.as_str()),
                    _ => None,
                })
                .collect();
            assert!(
                heads
                    .iter()
                    .any(|h| ["On a phone", "Good to know", "Not yet ported"].contains(h)),
                "{}: {heads:?}",
                p.id
            );
            // No Markdown marks are left on the page.
            for line in &page {
                if let Line::Text(words) | Line::Item(words) = line {
                    assert!(
                        !words.contains("**") && !words.contains('`'),
                        "{}: {words}",
                        p.id
                    );
                }
            }
            let expected = (p.id == "held_item_info").then_some(Unfinished::Parts);
            assert_eq!(unfinished(text), expected, "{}", p.id);
        }
    }

    /// Every older mod the Catalog lists installs: its file passes the very check the Catalog
    /// makes before it installs one (`check_file`: size, SHA-256, and that the file says of
    /// itself what the index lists). In 1.1.2's tests the owner's iPhone refused every one ("its
    /// pack format native-1/... isn't what the index lists"): the index said `older-format`.
    /// The files this repository keeps always; with `HORIZON_OLDER_FILES` (a folder of the
    /// others, as tools/older_files.py fetches them in ios-guard) every one.
    #[test]
    fn every_older_mod_file_passes_the_catalogs_install_check() {
        use horizon_mod_package::index::{Index, Trust, check_file};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let index = Index::parse(&older_catalog()).unwrap();
        let fetched = std::env::var_os("HORIZON_OLDER_FILES").map(std::path::PathBuf::from);
        let mut checked = 0;
        for p in &index.projects {
            let v = &p.versions[0];
            // `native-1/<horizon>/<mixins>`, two full revisions.
            assert_eq!(
                v.api.len(),
                "native-1/".len() + 40 + 1 + 40,
                "{}: {}",
                p.id,
                v.api
            );
            assert!(v.api.starts_with("native-1/"), "{}: {}", p.id, v.api);
            let kept = root.join("packaging/ios/older-bundles").join(&v.file.name);
            let path = if kept.is_file() {
                kept
            } else if let Some(dir) = &fetched {
                dir.join(&v.file.name)
            } else {
                continue;
            };
            let trust = check_file(&index, p, v, &path).unwrap_or_else(|e| panic!("{}: {e}", p.id));
            assert!(matches!(trust, Trust::Unsigned), "{}", p.id);
            checked += 1;
        }
        let all = if fetched.is_some() {
            index.projects.len()
        } else {
            13
        };
        assert!(
            checked >= all,
            "{checked} of {} checked",
            index.projects.len()
        );
    }

    /// A file this repository keeps for the catalog is the one its entry names: its size and
    /// SHA-256, and an older bundle of that mod in that version.
    #[test]
    fn the_packaged_older_mods_are_the_files_their_entries_name() {
        use sha2::Digest;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let index = horizon_mod_package::index::Index::parse(&older_catalog()).unwrap();
        let mut packaged = 0;
        for p in &index.projects {
            let file = &p.versions[0].file;
            if !file.url.starts_with("https://raw.githubusercontent.com/") {
                continue;
            }
            let path = root.join("packaging/ios/older-bundles").join(&file.name);
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(bytes.len() as u64, file.size, "{}", p.id);
            let digest: String = sha2::Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(digest, file.sha256, "{}", p.id);
            let bundle = horizon_mod_package::index::native::legacy::Bundle::read(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", p.id));
            assert_eq!(bundle.manifest.id, p.id);
            assert_eq!(bundle.manifest.version, p.versions[0].version);
            packaged += 1;
        }
        assert!(packaged >= 12, "only {packaged} packaged mods");
    }

    /// The app's key for a build is the service's (worker.test.mjs's build of these mods).
    #[test]
    fn a_builds_key_is_the_services() {
        let mods = ["appleskin@3.0.1".to_owned(), "waymap@1.2.0".to_owned()];
        assert_eq!(
            build_key("v1.1.0-shared-worlds-mods", &mods),
            "ba70882d6f53e8e4d6c2b19a"
        );
    }

    /// A stop's answer is read as the service gives it, and what the page says follows it: a
    /// final answer ends the tries, anything else is asked again.
    #[test]
    fn a_stop_is_asked_until_its_answer_is_final() {
        let stopped = serde_json::json!({ "stopped": true }).to_string();
        assert_eq!(read_stop(&stopped), Some(Stop::Stopped));
        let why = "The build is just starting.";
        let early = serde_json::json!({ "stopped": false, "again": true, "why": why });
        assert_eq!(read_stop(&early.to_string()), Some(Stop::Again));
        let shared = "Another player is waiting for this build too.";
        let goes = serde_json::json!({ "stopped": false, "why": shared });
        assert_eq!(
            read_stop(&goes.to_string()),
            Some(Stop::GoesOn(shared.to_owned()))
        );
        // A refusal or no answer at all: asked again.
        assert_eq!(
            read_stop(r#"{"error":"GitHub did not stop the build (500)."}"#),
            None
        );
        assert_eq!(read_stop("<html>"), None);
        // What the page says.
        assert_eq!(
            stop_line(&Stop::Stopped),
            ("The build was stopped.".to_owned(), false)
        );
        let (line, warning) = stop_line(&Stop::GoesOn(shared.to_owned()));
        assert!(line.ends_with(shared) && warning, "{line}");
        let (made, warning) = stop_line(&Stop::GoesOn("The build has ended.".to_owned()));
        assert!(made.contains("already been made") && !warning, "{made}");
        assert_eq!(stop_line(&Stop::Again).0, STOPPING);
        // Soon at first, then less often, for about nine minutes; then at the next starts.
        assert_eq!(STOP_WAITS[0], 0);
        assert!(STOP_WAITS.windows(2).all(|w| w[0] <= w[1]));
        let total: u64 = STOP_WAITS.iter().sum();
        assert!((480..=720).contains(&total), "{total}");
        assert!(STOP_FOR >= total);
    }

    /// The release's own list reads, and names only mods the service takes.
    #[test]
    fn the_releases_older_mods_list_reads() {
        let list = older();
        assert!(!list.is_empty(), "packaging/ios/older-mods.json has no mod");
        for (id, older) in list {
            assert!(names_a_mod(id, &older.version), "{id}@{}", older.version);
        }
        // Left out by the owner: never offered.
        for out in [
            "toggle_sprint",
            "eatinganimation",
            "serverify",
            "fence_perch",
        ] {
            assert!(!list.contains_key(out), "{out}");
        }
    }
}
