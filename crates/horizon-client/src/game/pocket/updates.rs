// game-module-cfg: target_os = "ios"
//! iOS: the update card over the title screen, when this repository has a newer release of this
//! app's edition (`horizon_client::ios_releases`), and the title's "Updates" button that opens
//! it any time. What it says and does is `horizon_client::update_card`, how it looks
//! `horizon_client::update_card_view`; here is what only the phone does: looking for the
//! release, opening the player's sideloading app with it (or with the update list), and the
//! other way, the .ipa downloaded and handed to the share sheet.
//!
//! The card shows over the title's main page alone, so nothing of it comes up in a world: a
//! download that ends meanwhile waits for the player to be back.
//!
//! `STARLING_UPDATE_TEST=<version>` makes the app take itself for that version.
use super::Game;
use horizon_client::{
    catalog_view::{density, fit},
    hud::HudBatch,
    ios_releases,
    options_ui::Page,
    starling_releases::Update as Release,
    store_links::{Place, Signs, Store, list_address},
    text::Text,
    ui,
    ui_theme::{Ui, ui_generation},
    update_card::{Card, Do, Kind, Press},
    update_card_view::{Laid, draw},
};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use winit::event::{Touch, TouchPhase};

/// How long Tomorrow keeps the card from coming by itself.
const LATER: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a page shows before its buttons answer: not to a tap meant for what was there.
const HOLD: Duration = Duration::from_millis(300);

struct Updates {
    /// None until the game's first frame.
    card: Option<Card>,
    /// The page as last drawn, and since when it shows.
    laid: Option<Laid>,
    since: Option<Instant>,
    /// The finger that went down on a button.
    finger: Option<(u64, Press)>,
    /// Count the links opened and the downloads begun: an answer to an earlier one is no news.
    links: u64,
    downloads: u64,
    /// Stops the download under way.
    cancel: Option<Arc<AtomicBool>>,
}

/// One for the whole app, as the title screen is.
static UPDATES: Mutex<Updates> = Mutex::new(Updates {
    card: None,
    laid: None,
    since: None,
    finger: None,
    links: 0,
    downloads: 0,
    cancel: None,
});

/// What the threads and iOS answer, for the next frame.
enum Answer {
    Looked {
        found: Result<Option<Release>, ()>,
        ask: bool,
    },
    Opened(u64, bool),
    Progress(u64, u64, u64),
    Downloaded(u64, Result<String, String>),
}

static ANSWERS: Mutex<Vec<Answer>> = Mutex::new(Vec::new());

fn updates() -> MutexGuard<'static, Updates> {
    UPDATES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn answer(answer: Answer) {
    let mut answers = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
    // Of the download's progress only the last counts.
    if matches!(answer, Answer::Progress(..)) {
        answers.retain(|a| !matches!(a, Answer::Progress(..)));
    }
    answers.push(answer);
}

/// Where the .ipa is downloaded to.
fn folder() -> PathBuf {
    horizon_client::logging::private_home().join("updates")
}

/// Written by Tomorrow: the time (Unix seconds) before which the card doesn't come by itself.
fn later() -> PathBuf {
    horizon_client::logging::private_home().join("update-later")
}

/// The app picked to update with.
fn picked() -> PathBuf {
    horizon_client::logging::private_home().join("update-store")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// This app's version, or the one it is told to take itself for.
fn version() -> Option<(String, bool)> {
    let test = std::env::var("STARLING_UPDATE_TEST").ok();
    let pretend = test.filter(|v| !v.is_empty()).map(|v| (v, true));
    let own = || horizon_gamecontroller::app_version().map(|v| (v, false));
    pretend.or_else(own).filter(|(v, _)| !v.is_empty())
}

/// Whether the game runs inside LiveContainer.
fn place() -> Place {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    Place::of(Signs {
        contained: set("LC_HOME_PATH"),
        windowed: set("LP_HOME_PATH"),
        scheme: horizon_gamecontroller::live_container_scheme(),
        folder: horizon_gamecontroller::bundle_folder(),
    })
}

/// Which of the stores iOS says are on the phone.
fn found() -> [bool; 4] {
    Store::ALL.map(|s| horizon_gamecontroller::can_open(&format!("{}://", s.scheme())))
}

/// Looks for a newer release, in the background.
fn look(current: String, ask: bool) {
    let looking = std::thread::Builder::new()
        .name("update check".into())
        .spawn(move || {
            let name = ios_releases::EDITION.name();
            let found = newest(&current)
                .inspect(|found| {
                    if let Some(r) = found {
                        log::info!(
                            "Horizon PE: {name} {} is out (this is {current})",
                            r.version
                        );
                    }
                })
                .map_err(|e| log::info!("Horizon PE: could not look for a newer {name}: {e}"));
            answer(Answer::Looked { found, ask });
        });
    if looking.is_err() {
        answer(Answer::Looked {
            found: Err(()),
            ask,
        });
    }
}

/// The newest release of this app's edition, when it is newer than `current` and has its .ipa.
fn newest(current: &str) -> Result<Option<Release>, String> {
    let text = ureq::get(&ios_releases::releases_url())
        .set("User-Agent", &format!("HorizonPE/{current}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let releases: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !releases.is_array() {
        return Err("GitHub sent no list of releases".into());
    }
    Ok(ios_releases::update_in(
        &releases,
        ios_releases::EDITION,
        current,
    ))
}

const NO_CONNECTION: &str = "The download stopped. Check the internet connection, then try again.";
const NO_ROOM: &str = "The phone could not save the update. Make some room on it, then try again.";

/// The release's .ipa into [`folder`], checked; its name there, or what to tell the player.
fn download(release: &Release, turn: u64, cancel: &AtomicBool) -> Result<String, String> {
    let plain = |n: &str| {
        !n.is_empty()
            && !n.starts_with('.')
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !plain(&release.name) || !release.url.starts_with("https://") {
        log::warn!(
            "Horizon PE: a release's file is named oddly: {}",
            release.name
        );
        return Err("The release has no file this app can download.".into());
    }
    let lost = |e: &dyn std::fmt::Display| {
        log::warn!("Horizon PE: the update did not download: {e}");
        NO_CONNECTION.to_owned()
    };
    let full = |e: std::io::Error| {
        log::warn!("Horizon PE: the update was not saved: {e}");
        NO_ROOM.to_owned()
    };
    let dir = folder();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(full)?;
    // Its own name: a download cancelled just before may still be letting go of its file.
    let part = dir.join(format!("{}.{turn}.part", release.name));
    // No limit on the whole download (a slow network), only on each wait.
    let response = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .build()
        .get(&release.url)
        .call()
        .map_err(|e| lost(&e))?;
    let total = response
        .header("Content-Length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(release.size);
    let mut body = response.into_reader();
    let mut file = std::fs::File::create(&part).map_err(full)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    let mut done = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err("Cancelled.".into());
        }
        let n = body.read(&mut buffer).map_err(|e| lost(&e))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n]).map_err(full)?;
        done += n as u64;
        answer(Answer::Progress(turn, done, total));
    }
    file.sync_all().map_err(full)?;
    drop(file);
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    // Cut short, or not the file the release has.
    let short = release.size != 0 && done != release.size;
    if done == 0 || short || release.sha256.as_ref().is_some_and(|want| *want != got) {
        log::warn!("Horizon PE: the update came out damaged: {done} bytes, SHA-256 {got}");
        let _ = std::fs::remove_file(&part);
        return Err("The download came out damaged. Try again.".into());
    }
    std::fs::rename(&part, dir.join(&release.name)).map_err(full)?;
    Ok(release.name.clone())
}

impl Game<'_> {
    /// The version of the newer release of this app's edition, if there is one: an app with mods
    /// built in is updated by a build of that release with them (native_builds_ios.rs).
    pub(super) fn newer_release_version(&self) -> Option<String> {
        let updates = updates();
        let newer = updates.card.as_ref().and_then(Card::newer);
        newer.map(|release| release.version.clone())
    }

    /// The title's main page shows, with nothing over it that the card would stand on.
    fn updates_place(&self) -> bool {
        self.title
            .as_ref()
            .is_some_and(|t| matches!(t.mode, horizon_client::title::Mode::Main))
            && !matches!(self.screen, super::Screen::Options | super::Screen::Win)
            && !self.catalog_open()
    }

    /// The card is open over the title.
    pub(super) fn updates_open(&self) -> bool {
        self.updates_place() && updates().card.as_ref().is_some_and(Card::is_open)
    }

    /// Every frame: the look at the start, then the answers that came.
    pub(super) fn poll_updates(&mut self) {
        let mut state = updates();
        if state.card.is_none() {
            // An update installed, or one left: the file goes.
            let _ = std::fs::remove_dir_all(folder());
            let app = version();
            let kind = match &app {
                Some((_, true)) => Kind::Release,
                _ => super::native_builds_ios::update_kind(),
            };
            let current = app.map(|(version, _)| version);
            let mut card = Card::new(
                ios_releases::EDITION.name(),
                current.as_deref().unwrap_or_default(),
                kind,
                place(),
                list_address(ios_releases::EDITION),
            );
            let saved = std::fs::read_to_string(picked()).unwrap_or_default();
            card.stores(Store::saved(&saved), found());
            if let Some(current) = current {
                let until = std::fs::read_to_string(later())
                    .ok()
                    .and_then(|t| t.trim().parse::<u64>().ok());
                // A clock set back does not put it off for longer.
                let put_off = until.is_some_and(|t| now() < t && t - now() <= LATER.as_secs());
                look(current, !put_off);
            } else {
                card.looked(Err(()), false);
            }
            state.card = Some(card);
            return;
        }
        drop(state);
        let here = self.updates_place();
        let answers: Vec<Answer> = {
            let mut waiting = ANSWERS.lock().unwrap_or_else(PoisonError::into_inner);
            if waiting.is_empty() {
                return;
            }
            // The share sheet comes up over the title alone.
            let (now, kept) = std::mem::take(&mut *waiting)
                .into_iter()
                .partition(|a| here || !matches!(a, Answer::Downloaded(..)));
            *waiting = kept;
            now
        };
        for answer in answers {
            let mut state = updates();
            let (link, latest) = (state.links, state.downloads);
            let Some(card) = &mut state.card else {
                return;
            };
            let before = card.page().map(|page| page.title);
            let asks = match answer {
                Answer::Looked { found, ask } => {
                    card.looked(found, ask);
                    None
                }
                Answer::Opened(of, ok) if of == link => card.opened(ok),
                Answer::Progress(of, done, total) if of == latest => {
                    card.progressed(done, total);
                    None
                }
                Answer::Downloaded(of, result) if of == latest => card.downloaded(result),
                _ => None,
            };
            if card.page().map(|page| page.title) != before {
                // Another page under the player's finger: its buttons wait for a new one.
                state.since = None;
                state.finger = None;
                state.laid = None;
            }
            drop(state);
            if let Some(asks) = asks {
                self.do_update(asks);
            }
        }
    }

    /// What the card asks of the phone.
    fn do_update(&mut self, asks: Do) {
        let mut state = updates();
        match asks {
            Do::Look => {
                drop(state);
                match version() {
                    Some((current, _)) => look(current, false),
                    None => answer(Answer::Looked {
                        found: Err(()),
                        ask: false,
                    }),
                }
            }
            Do::Open { link, copy } => {
                state.links += 1;
                let turn = state.links;
                drop(state);
                if let Some(text) = copy {
                    horizon_gamecontroller::set_clipboard_text(&text);
                }
                let scheme = link.split(':').next().unwrap_or_default().to_owned();
                let opened = move |ok| {
                    log::info!("Horizon PE: the update's {scheme} link opened: {ok}");
                    answer(Answer::Opened(turn, ok));
                };
                if !horizon_gamecontroller::open_app(&link, Box::new(opened)) {
                    answer(Answer::Opened(turn, false));
                }
            }
            Do::Copy(text) => {
                horizon_gamecontroller::set_clipboard_text(&text);
            }
            Do::Download => {
                let release = state.card.as_ref().and_then(Card::newer).cloned();
                let Some(release) = release else {
                    return;
                };
                if let Some(before) = state.cancel.take() {
                    before.store(true, Ordering::Relaxed);
                }
                state.downloads += 1;
                let turn = state.downloads;
                let cancel = Arc::new(AtomicBool::new(false));
                state.cancel = Some(cancel.clone());
                drop(state);
                // The screen may lock, or the player look elsewhere, while it comes.
                let reason = format!("update download {turn}");
                horizon_gamecontroller::background_task(&reason, true);
                let over = reason.clone();
                let going = std::thread::Builder::new()
                    .name("update download".into())
                    .spawn(move || {
                        let result = download(&release, turn, &cancel);
                        answer(Answer::Downloaded(turn, result));
                        horizon_gamecontroller::background_task(&over, false);
                    });
                if going.is_err() {
                    horizon_gamecontroller::background_task(&reason, false);
                    answer(Answer::Downloaded(turn, Err(NO_ROOM.to_owned())));
                }
            }
            Do::StopDownload => {
                if let Some(cancel) = state.cancel.take() {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
            Do::Share(name) => {
                let path = folder().join(name);
                let there = path.is_file();
                drop(state);
                let ok = there && horizon_gamecontroller::share(&path);
                let mut state = updates();
                let Some(card) = &mut state.card else {
                    return;
                };
                if there {
                    card.shared(ok);
                } else if let Some(again) = card.file_gone() {
                    drop(state);
                    self.do_update(again);
                }
            }
            Do::Keep(store) => {
                if let Err(e) = std::fs::write(picked(), store.scheme()) {
                    log::warn!("Horizon PE: the app that updates was not saved: {e}");
                }
            }
            Do::Snooze => {
                if let Err(e) = std::fs::write(later(), (now() + LATER.as_secs()).to_string()) {
                    log::warn!("Horizon PE: the update asks again at the next start: {e}");
                }
            }
            Do::Mods => {
                drop(state);
                self.open_options_at(true, Page::Mods);
            }
        }
    }

    /// The card in the middle of the title screen, the rest dimmed.
    pub(super) fn draw_updates(&self, batch: &mut HudBatch) {
        if !self.updates_open() {
            return;
        }
        // Letters share a region of the atlas with the title's: when it ran out of room on the
        // way, what was drawn before that has other pixels now, and is drawn again.
        let atlas = &self.gui.atlas;
        let (first, generation) = (batch.vertices.len(), ui_generation(atlas));
        self.draw_updates_once(batch);
        if ui_generation(atlas) != generation {
            batch.vertices.truncate(first);
            self.draw_updates_once(batch);
        }
    }

    fn draw_updates_once(&self, batch: &mut HudBatch) {
        let mut state = updates();
        let Some(page) = state.card.as_ref().and_then(Card::page) else {
            return;
        };
        let pixels = [batch.width, batch.height].map(|side| side * batch.scale);
        let units = density(pixels[0], pixels[1]);
        let insets = super::hud_room::menu_margins(batch, &self.settings, false)
            .map(|side| side * batch.scale / units);
        let mut ui = Ui::new(&self.gui.atlas, batch, (-1.0, -1.0));
        fit(&mut ui);
        let laid = Laid::new(&page, [ui.w, ui.h], insets, &|face, size, text| {
            ui.measure(face, size, text)
        });
        draw(&mut ui, &laid, state.finger.map(|(_, press)| press));
        ui.finish();
        state.since.get_or_insert_with(Instant::now);
        state.laid = Some(laid);
    }

    /// While the card shows it takes every touch: a finger that went down on a button and is
    /// lifted on it presses it.
    pub(super) fn updates_touch(&mut self, touch: &Touch) -> bool {
        if !self.updates_open() {
            return false;
        }
        let [w, h] = self.touch_size();
        let units = density(w as f32, h as f32);
        let p = [
            touch.location.x as f32 / units,
            touch.location.y as f32 / units,
        ];
        let mut state = updates();
        let on = state.laid.as_ref().and_then(|laid| laid.at(p));
        let ready = state.since.is_some_and(|since| since.elapsed() >= HOLD);
        match touch.phase {
            TouchPhase::Started if state.finger.is_none() && ready => {
                state.finger = on.map(|press| (touch.id, press));
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let Some((_, press)) = state.finger.filter(|(id, _)| *id == touch.id) else {
                    return true;
                };
                state.finger = None;
                if touch.phase == TouchPhase::Cancelled || on != Some(press) {
                    return true;
                }
                // The next page's buttons are where it is drawn.
                state.laid = None;
                state.since = None;
                let asks = state.card.as_mut().and_then(|card| card.press(press));
                drop(state);
                self.audio.play_button_click();
                if let Some(asks) = asks {
                    self.do_update(asks);
                }
            }
            _ => {}
        }
        true
    }

    /// The title screen's "Updates" button: above What's New, or Catalog while this version has
    /// no notes, and their size. x, y and width in GUI pixels.
    fn title_updates_layout(&self) -> Option<[f32; 3]> {
        let [x, y, w] = self
            .title_whats_new_layout()
            .or_else(|| self.title_catalog_layout())?;
        Some([x, y - 24.0, w])
    }

    /// The title screen's "What's New" button, and "Updates" above it.
    pub(super) fn draw_title_notes_and_updates(&self, batch: &mut HudBatch) {
        self.draw_title_whats_new(batch);
        self.draw_title_updates(batch);
    }

    /// The title screen's "Updates" button, drawn as the menu draws its own. It names the
    /// newer release while there is one.
    fn draw_title_updates(&self, batch: &mut HudBatch) {
        let Some([x, y, w]) = self.title_updates_layout() else {
            return;
        };
        let hover = ui::hovered(self.cursor, x, y, w, 20.0);
        let label = match self.newer_release_version() {
            Some(version) => Text::literal(format!("Get {version}")),
            None => Text::literal("Updates"),
        };
        ui::button(batch, &self.gui.atlas, x, y, w, 20.0, &label, true, hover);
    }

    /// A finger on the title screen's "Updates" button: lifting on it opens the card. True when
    /// the button took the touch.
    pub(super) fn title_updates_touch(&mut self, touch: &Touch) -> bool {
        let b = self.interface_batch(self.touch_size());
        let [ox, oy] = self.interface_origin();
        let at = (
            touch.location.x as f32 / b.scale - ox,
            touch.location.y as f32 / b.scale - oy,
        );
        let on = self
            .title_updates_layout()
            .is_some_and(|[x, y, w]| ui::hovered(at, x, y, w, 20.0));
        if !on || self.catalog_open() {
            return false;
        }
        if touch.phase == TouchPhase::Ended {
            self.audio.play_button_click();
            let stores = found();
            let mut state = updates();
            state.laid = None;
            state.since = None;
            state.finger = None;
            let asks = state.card.as_mut().and_then(|card| {
                card.found(stores);
                card.show()
            });
            drop(state);
            if let Some(asks) = asks {
                self.do_update(asks);
            }
        }
        true
    }
}
