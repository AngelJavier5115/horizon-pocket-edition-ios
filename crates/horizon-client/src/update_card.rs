//! Horizon PE, iOS: the update card over the title screen, all of it but the drawing
//! (`update_card_view.rs`) and the phone itself (`game/pocket/updates.rs`): what it says, its
//! buttons, and what each asks for.
//!
//! An update goes in through the app the player installs the game with: the first time the card
//! asks which, and from then on one tap hands that app the release (`store_links`). iOS tells
//! the game whether the app opened and nothing more, so the card stays, with the same link to
//! open again and the release's own .ipa (the share sheet, Save to Files) always a tap away.
//! That app can also carry the update list, and shows new versions by itself.
//!
//! Inside LiveContainer the game can't be replaced while it runs: the card says how, with the
//! link copied. An app with mods built in is updated by a build of them (Options > Mods), and
//! one from a player's own fork there: both are only told.
use crate::starling_releases::Update;
use crate::store_links::{Place, Store};

/// How this app is updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The next release goes over it.
    Release,
    /// It has mods built in: a build of the next release with them goes over it.
    Mods,
    /// It was built in a player's own fork, and is there.
    Fork,
}

/// What an app is handed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Release,
    List,
}

/// The buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Update, with the app chosen before if there is one.
    Update,
    /// Choose the app.
    Other,
    /// The update list.
    List,
    Tomorrow,
    /// Not at this start again.
    No,
    Close,
    Pick(Store),
    /// The release's .ipa itself.
    Ipa,
    CopyLink,
    /// LiveContainer all the same, for a game that runs outside it.
    GoOn,
    Back,
    /// The same link once more.
    Again,
    /// The share sheet once more.
    Share,
    /// Stop the download.
    Stop,
    /// Look for a newer version again.
    Look,
    Mods,
    /// Bring LiveContainer up.
    Container,
}

/// What the phone is asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// Look for a newer release ([`Card::looked`] takes the answer).
    Look,
    /// Open the link, having copied the text if there is one ([`Card::opened`]).
    Open {
        link: String,
        copy: Option<String>,
    },
    Copy(String),
    /// Download the release's .ipa ([`Card::progressed`], [`Card::downloaded`]).
    Download,
    StopDownload,
    /// Open the share sheet on the downloaded file ([`Card::shared`]).
    Share(String),
    /// Remember this app.
    Keep(Store),
    /// Ask again in a day.
    Snooze,
    /// Open Options > Mods.
    Mods,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Shut,
    Home,
    Choose(What),
    /// LiveContainer was picked, and the game does not run in it.
    Second(What),
    Sent(What, Store),
    Missing(What, Store),
    /// Inside LiveContainer: what to do there.
    Steps(What),
    Copied,
    Downloading,
    /// The share sheet was opened on the file.
    Ready,
    /// It did not open.
    Unshared,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Going,
    Done,
    Failed,
}

/// A button as drawn: the first of a page's is its main one when `main`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub press: Press,
    pub label: String,
    pub main: bool,
}

/// An app to pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub press: Press,
    pub label: &'static str,
    pub note: &'static str,
}

/// What the card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub title: String,
    pub body: Vec<String>,
    /// Numbered, under the body.
    pub steps: Vec<String>,
    /// How far the download is.
    pub bar: Option<f32>,
    pub choices: Vec<Choice>,
    /// The rows of buttons, from the top.
    pub buttons: Vec<Vec<Button>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The edition's name, and this app's version.
    name: String,
    version: String,
    kind: Kind,
    place: Place,
    /// The app picked before.
    store: Option<Store>,
    /// Which of [`Store::ALL`] iOS says are on the phone.
    found: [bool; 4],
    /// The update list's address.
    list: String,
    look: Look,
    release: Option<Update>,
    at: At,
    /// The card came by itself, not by the title's button.
    asked: bool,
    /// The .ipa's name, downloaded since the app started.
    file: Option<String>,
    done: u64,
    total: u64,
}

const STAYS: &str = "Your worlds and settings stay.";

impl Card {
    /// The card of an app that starts, shut, while a newer release is looked for.
    pub fn new(name: &str, version: &str, kind: Kind, place: Place, list: String) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
            kind,
            place,
            store: None,
            found: [false; 4],
            list,
            look: Look::Going,
            release: None,
            at: At::Shut,
            asked: false,
            file: None,
            done: 0,
            total: 0,
        }
    }

    /// The app picked before, and which are on the phone (in [`Store::ALL`]'s order).
    pub fn stores(&mut self, picked: Option<Store>, found: [bool; 4]) {
        self.store = picked;
        self.found = found;
    }

    pub fn is_open(&self) -> bool {
        self.at != At::Shut
    }

    /// The newer release that was found.
    pub fn newer(&self) -> Option<&Update> {
        self.release.as_ref()
    }

    /// Which apps are on the phone now.
    pub fn found(&mut self, found: [bool; 4]) {
        self.found = found;
    }

    /// The title's button opens the card.
    pub fn show(&mut self) -> Option<Do> {
        if self.is_open() {
            return None;
        }
        self.at = At::Home;
        self.asked = false;
        // Found none so far: one may have come out since.
        (self.release.is_none() && self.look != Look::Going).then(|| {
            self.look = Look::Going;
            Do::Look
        })
    }

    /// The answer of a look: the newer release, None when this is the newest, or an error.
    /// `ask`: the card opens by itself on a new one.
    pub fn looked(&mut self, answer: Result<Option<Update>, ()>, ask: bool) {
        match answer {
            Ok(release) => {
                self.look = Look::Done;
                if release.is_some() {
                    self.release = release;
                    if ask && !self.is_open() {
                        self.at = At::Home;
                        self.asked = true;
                    }
                }
            }
            Err(()) => self.look = Look::Failed,
        }
    }

    /// Whether iOS opened the last [`Do::Open`]'s link. An app that did is the one remembered,
    /// unless it was handed a second copy.
    pub fn opened(&mut self, ok: bool) -> Option<Do> {
        let At::Sent(what, store) = self.at else {
            return None;
        };
        if !ok {
            self.at = At::Missing(what, store);
            return None;
        }
        (store != Store::LiveContainer && self.store != Some(store)).then(|| {
            self.store = Some(store);
            Do::Keep(store)
        })
    }

    pub fn progressed(&mut self, done: u64, total: u64) {
        (self.done, self.total) = (done, total);
    }

    /// The download ended: the file's name, or why there is none.
    pub fn downloaded(&mut self, result: Result<String, String>) -> Option<Do> {
        if self.at != At::Downloading {
            return None;
        }
        match result {
            Ok(file) => {
                self.file = Some(file.clone());
                self.at = At::Ready;
                Some(Do::Share(file))
            }
            Err(why) => {
                self.at = At::Failed(why);
                None
            }
        }
    }

    /// Whether the share sheet opened.
    pub fn shared(&mut self, ok: bool) {
        if matches!(self.at, At::Ready | At::Unshared) {
            self.at = if ok { At::Ready } else { At::Unshared };
        }
    }

    /// The downloaded file went (iOS cleared it): it is downloaded again.
    pub fn file_gone(&mut self) -> Option<Do> {
        self.file = None;
        self.press(Press::Ipa)
    }

    /// Hands `store` the release or the list.
    fn send(&mut self, what: What, store: Store) -> Option<Do> {
        let link = match what {
            What::Release => store.install_link(&self.release.as_ref()?.url),
            What::List => store.list_link(&self.list),
        };
        let Some(link) = link else {
            // No link can carry the address: as if the app were not there, so the .ipa is
            // offered.
            self.at = At::Missing(what, store);
            return None;
        };
        self.at = At::Sent(what, store);
        Some(Do::Open { link, copy: None })
    }

    /// The address LiveContainer is given for `what`.
    fn address(&self, what: What) -> Option<String> {
        match what {
            What::Release => self.release.as_ref().map(|r| r.url.clone()),
            What::List => Some(self.list.clone()),
        }
    }

    /// Inside LiveContainer: what to do there, with the address copied.
    fn steps(&mut self, what: What) -> Option<Do> {
        let address = self.address(what)?;
        self.at = At::Steps(what);
        Some(Do::Copy(address))
    }

    /// A button of the page that shows.
    pub fn press(&mut self, press: Press) -> Option<Do> {
        let inside = self.place.contained();
        match press {
            Press::Update if inside => return self.steps(What::Release),
            Press::Update => match self.store {
                Some(store) => return self.send(What::Release, store),
                None => self.at = At::Choose(What::Release),
            },
            Press::Other => {
                let what = match self.at {
                    At::Sent(what, _) | At::Missing(what, _) | At::Second(what) => what,
                    _ => What::Release,
                };
                self.at = At::Choose(what);
            }
            Press::List if inside => return self.steps(What::List),
            Press::List => self.at = At::Choose(What::List),
            Press::Tomorrow => {
                self.at = At::Shut;
                return Some(Do::Snooze);
            }
            Press::No | Press::Close => self.at = At::Shut,
            Press::Pick(store) => {
                let At::Choose(what) = self.at else {
                    return None;
                };
                if store == Store::LiveContainer && !inside {
                    self.at = At::Second(what);
                } else {
                    return self.send(what, store);
                }
            }
            Press::GoOn => {
                if let At::Second(what) = self.at {
                    return self.send(what, Store::LiveContainer);
                }
            }
            Press::Ipa => {
                self.release.as_ref()?;
                if let Some(file) = self.file.clone() {
                    self.at = At::Ready;
                    return Some(Do::Share(file));
                }
                self.at = At::Downloading;
                (self.done, self.total) = (0, 0);
                return Some(Do::Download);
            }
            Press::CopyLink => {
                self.at = At::Copied;
                return Some(Do::Copy(self.list.clone()));
            }
            Press::Back => self.at = At::Home,
            Press::Again => {
                if let At::Sent(what, store) | At::Missing(what, store) = self.at {
                    return self.send(what, store);
                }
            }
            Press::Share => return self.file.clone().map(Do::Share),
            Press::Stop => {
                self.at = At::Home;
                return Some(Do::StopDownload);
            }
            Press::Look => {
                self.look = Look::Going;
                return Some(Do::Look);
            }
            Press::Mods => {
                self.at = At::Shut;
                return Some(Do::Mods);
            }
            Press::Container => {
                if let At::Steps(what) = self.at {
                    let address = self.address(what)?;
                    let link = self.place.container_link(&address, what == What::List)?;
                    return Some(Do::Open {
                        link,
                        copy: Some(address),
                    });
                }
            }
        }
        None
    }

    /// What LiveContainer asks to replace.
    fn replace(&self) -> String {
        let there = match &self.place {
            Place::LiveContainer {
                folder: Some(folder),
                ..
            } => folder.as_str(),
            _ => "the one that is already there",
        };
        format!("choose {there}, not Install as new")
    }

    /// What shows, None while the card is shut.
    pub fn page(&self) -> Option<Page> {
        let page = match &self.at {
            At::Shut => return None,
            At::Home => self.home(),
            At::Choose(what) => self.choose(*what),
            At::Second(what) => second(*what),
            At::Sent(what, store) => self.sent(*what, *store),
            At::Missing(what, store) => missing(*what, *store),
            At::Steps(what) => self.container_steps(*what),
            At::Copied => Page::new("The update list's link is copied")
                .say("Paste it where your app adds a source or a repo. It then shows new versions of the game.")
                .main(Press::Back, "OK"),
            At::Downloading => self.downloading(),
            At::Ready => self.ready(),
            At::Unshared => Page::new("The share sheet did not open")
                .say("The download is not lost. Try again.")
                .main(Press::Share, "Try again")
                .row(&[(Press::Back, "Back"), (Press::Close, "Later")]),
            At::Failed(why) => Page::new("The update did not download")
                .say(why)
                .main(Press::Ipa, "Try again")
                .row(&[(Press::Back, "Back"), (Press::Close, "Later")]),
        };
        Some(page)
    }

    fn home(&self) -> Page {
        let name = &self.name;
        let away: &[(Press, &str)] = if self.asked {
            &[(Press::Tomorrow, "Tomorrow"), (Press::No, "No")]
        } else {
            &[(Press::Close, "Close")]
        };
        let Some(release) = &self.release else {
            return self.home_newest();
        };
        let page = Page::new(&format!("{name} {} is out", release.version));
        match self.kind {
            Kind::Mods => {
                return page
                    .say("This app has mods built in, so it updates with a new build of them: open Mods and tap Build. The normal release would take them out.")
                    .say(STAYS)
                    .main(Press::Mods, "Open Mods")
                    .row(away);
            }
            Kind::Fork => {
                return page
                    .say("This app was built in your own fork, so it updates there: on your fork's GitHub page tap Sync fork, then Update branch, and build the app again (Actions > ios > Run workflow, or your mods from Options > Mods).")
                    .say(STAYS)
                    .row(away);
            }
            Kind::Release => {}
        }
        let size = if release.size == 0 {
            String::new()
        } else {
            format!(" ({} MB)", mb(release.size))
        };
        let inside = self.place.contained();
        let (words, update) = match self.store {
            _ if inside => (
                format!("Update now? LiveContainer puts the new version{size} over this one."),
                "Update".to_owned(),
            ),
            Some(store) => (
                format!(
                    "Update now? {} downloads it{size} and installs it over this one.",
                    store.name()
                ),
                format!("Update with {}", store.name()),
            ),
            None => (
                format!(
                    "Update now? The app you installed the game with downloads it{size} and \
                     installs it over this one."
                ),
                "Update".to_owned(),
            ),
        };
        let mut row = Vec::new();
        if inside {
            row.push((Press::Ipa, "Get the IPA"));
        } else if self.store.is_some() {
            row.push((Press::Other, "Another way"));
        }
        if !self.asked {
            row.push((Press::List, "Update list"));
        }
        row.extend(away);
        page.say(&words)
            .say(STAYS)
            .main(Press::Update, &update)
            .row(&row)
    }

    /// The title's button, with no newer release known.
    fn home_newest(&self) -> Page {
        let page = Page::new(&format!("{} {}", self.name, self.version));
        let close = (Press::Close, "Close");
        match self.look {
            Look::Going => page.say("Looking for a newer version...").row(&[close]),
            Look::Failed => page
                .say("Could not look for a newer version. Check the internet connection.")
                .main(Press::Look, "Look again")
                .row(&[close]),
            Look::Done => {
                let page = page.say(
                    "This is the newest version. When a new one comes out, the game says so here, on the title screen.",
                );
                match self.kind {
                    Kind::Release => page
                        .say("The app you install the game with can tell you too, once it has the update list.")
                        .main(Press::List, "Add the update list")
                        .row(&[close]),
                    Kind::Mods => page
                        .say("This app has mods built in: it updates with a new build of them, in Options > Mods.")
                        .row(&[close]),
                    Kind::Fork => page
                        .say("This app was built in your own fork: it updates there.")
                        .row(&[close]),
                }
            }
        }
    }

    fn choose(&self, what: What) -> Page {
        let mut page = match what {
            What::Release => Page::new("Which app installs the update?").say(
                "Pick the app you installed the game with: it puts the update over it. Another one may add a second copy, without your worlds.",
            ),
            What::List => Page::new("Which app gets the update list?").say(
                "Pick the app you installed the game with. It then shows each new version, and installs it over the game.",
            ),
        };
        // Those on the phone first. Where iOS names none, none is marked: its word is all there
        // is, and a pick finds out.
        let mut stores: Vec<(Store, bool)> = Store::ALL.into_iter().zip(self.found).collect();
        stores.sort_by_key(|(_, found)| !found);
        page.choices = stores
            .into_iter()
            .map(|(store, found)| Choice {
                press: Press::Pick(store),
                label: store.name(),
                note: if found { "On this phone" } else { "" },
            })
            .collect();
        page.choices.push(match what {
            What::Release => Choice {
                press: Press::Ipa,
                label: "Get the IPA",
                note: "Save it, or share it to any app",
            },
            What::List => Choice {
                press: Press::CopyLink,
                label: "Copy the link",
                note: "For any other app",
            },
        });
        page.row(&[(Press::Back, "Back")])
    }

    fn sent(&self, what: What, store: Store) -> Page {
        let app = store.name();
        let again = format!("Open {app} again");
        let page = match what {
            What::Release => {
                let page = Page::new(&format!("{app} has the update"));
                let page = match store {
                    Store::SideStore => page
                        .say("It downloads the update and installs it over the game, which closes when it does. Say yes if it asks.")
                        .say("SideStore needs its VPN on, as when it refreshes your apps."),
                    Store::AltStore => page
                        .say("It downloads the update and installs it over the game, which closes when it does. Say yes if it asks.")
                        .say("AltStore needs your computer with AltServer near, as when it refreshes your apps."),
                    Store::FlareStore => page.say(
                        "It downloads the update. Sign and install it there, as you did the game: it goes over it.",
                    ),
                    Store::LiveContainer => {
                        page.say("It downloads the new version and puts it among its apps.")
                    }
                };
                page.say("Nothing happened? Open it again, or get the IPA and install that.")
            }
            What::List => {
                let page = Page::new(&format!("{app} has the update list"));
                match store {
                    Store::SideStore | Store::AltStore => page
                        .step(&format!("In {app}, add the source it shows."))
                        .step("Open Horizon PE in that source and tap its button (Get, Free or Install) once. It installs over the game, and your worlds stay.")
                        .step(&format!(
                            "From then on {app} shows each new version under My Apps."
                        )),
                    Store::FlareStore => page
                        .step("In FlareStore, add the repo it shows.")
                        .step("Each new version shows there. Install it over the game, and your worlds stay."),
                    Store::LiveContainer => page
                        .step("In LiveContainer, add the source it shows.")
                        .step("Each new version shows under Sources."),
                }
            }
        };
        let row: &[(Press, &str)] = match what {
            What::Release => &[
                (Press::Ipa, "Get the IPA"),
                (Press::Other, "Another app"),
                (Press::Close, "Done"),
            ],
            What::List => &[
                (Press::CopyLink, "Copy the link"),
                (Press::Other, "Another app"),
                (Press::Close, "Done"),
            ],
        };
        page.main(Press::Again, &again).row(row)
    }

    fn container_steps(&self, what: What) -> Page {
        let beside = matches!(self.place, Place::LiveContainer { beside: true, .. });
        let replace = self.replace();
        let page = match what {
            What::Release => Page::new("Update in LiveContainer"),
            What::List => Page::new("The update list in LiveContainer"),
        };
        let page = match (what, beside) {
            (What::Release, false) => page
                .say("LiveContainer can't change the game while it runs. The new version's link is copied.")
                .step("Tap Open LiveContainer and say yes. The game closes.")
                .step("In LiveContainer tap +, then Install from URL, and paste the link.")
                .step(&format!("When it asks, {replace}. {STAYS}")),
            (What::Release, true) => page
                .step("Tap Open LiveContainer. It downloads the new version.")
                .step(&format!("When it asks, {replace}. {STAYS}"))
                .step("If nothing happens there, tap +, then Install from URL, and paste the link: it is copied."),
            (What::List, false) => page
                .say("The list's link is copied.")
                .step("Tap Open LiveContainer and say yes. The game closes.")
                .step("In LiveContainer open Sources, tap +, paste the link and tap Add Source.")
                .step(&format!(
                    "Each new version shows there. When you install one, {replace}."
                )),
            (What::List, true) => page
                .step("Tap Open LiveContainer, and add the source it shows. If it shows none, open Sources, tap +, and paste the link: it is copied.")
                .step(&format!(
                    "Each new version shows there. When you install one, {replace}."
                )),
        };
        let page = page.main(Press::Container, "Open LiveContainer");
        match what {
            What::Release => page.row(&[
                (Press::Ipa, "Get the IPA"),
                (Press::Back, "Back"),
                (Press::Close, "Later"),
            ]),
            What::List => page.row(&[(Press::Back, "Back"), (Press::Close, "Done")]),
        }
    }

    fn version_out(&self) -> &str {
        self.release.as_ref().map_or("", |r| r.version.as_str())
    }

    fn downloading(&self) -> Page {
        let total = match (self.total, &self.release) {
            (0, Some(release)) => release.size,
            (total, _) => total,
        };
        let mut page = Page::new(&format!("Downloading {} {}", self.name, self.version_out()))
            .say(&if total == 0 {
                format!("{} MB", mb(self.done))
            } else {
                format!("{} of {} MB", mb(self.done.min(total)), mb(total))
            })
            .row(&[(Press::Stop, "Cancel")]);
        page.bar = Some(if total == 0 {
            0.0
        } else {
            (self.done as f32 / total as f32).clamp(0.0, 1.0)
        });
        page
    }

    fn ready(&self) -> Page {
        let page = Page::new(&format!("Install {} {}", self.name, self.version_out()));
        let page = if self.place.contained() {
            page.step("Pick Save to Files.")
                .step("Close the game and open LiveContainer. Tap +, then Install IPA File, and pick the file.")
                .step(&format!("When it asks, {}. {STAYS}", self.replace()))
        } else {
            page.say("Pick the app you installed the game with, or Save to Files and open the file from there. It goes over the game.")
                .say(STAYS)
        };
        page.main(Press::Share, "Open the share sheet")
            .row(&[(Press::Back, "Back"), (Press::Close, "Done")])
    }
}

/// LiveContainer, for a game that does not run in it.
fn second(what: What) -> Page {
    let page = Page::new("The game is not in LiveContainer")
        .say("It runs as an app of its own. LiveContainer would add a second copy, without your worlds.")
        .main(Press::Other, "Pick another app");
    match what {
        What::Release => page.row(&[
            (Press::Ipa, "Get the IPA"),
            (Press::GoOn, "Go on"),
            (Press::Close, "Later"),
        ]),
        What::List => page.row(&[(Press::GoOn, "Go on"), (Press::Close, "Later")]),
    }
}

/// iOS opened nothing.
fn missing(what: What, store: Store) -> Page {
    let app = store.name();
    let page = Page::new(&format!("{app} did not open"))
        .say("It may not be on this phone, or iOS was told not to open it.");
    let rest = [
        (Press::Again, "Try again"),
        (Press::Other, "Another app"),
        (Press::Close, "Later"),
    ];
    match what {
        What::Release => page
            .say("You can always get the IPA and install it as you did the game.")
            .main(Press::Ipa, "Get the IPA")
            .row(&rest),
        What::List => page
            .say("You can also copy the list's link and paste it in your app.")
            .main(Press::CopyLink, "Copy the link")
            .row(&rest),
    }
}

fn mb(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / 1_000_000.0)
}

impl Page {
    fn new(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            body: Vec::new(),
            steps: Vec::new(),
            bar: None,
            choices: Vec::new(),
            buttons: Vec::new(),
        }
    }

    fn say(mut self, words: &str) -> Self {
        self.body.push(words.to_owned());
        self
    }

    fn step(mut self, words: &str) -> Self {
        self.steps.push(words.to_owned());
        self
    }

    fn main(mut self, press: Press, label: &str) -> Self {
        self.buttons.push(vec![Button {
            press,
            label: label.to_owned(),
            main: true,
        }]);
        self
    }

    fn row(mut self, buttons: &[(Press, &str)]) -> Self {
        let button = |&(press, label): &(Press, &str)| Button {
            press,
            label: label.to_owned(),
            main: false,
        };
        self.buttons.push(buttons.iter().map(button).collect());
        self
    }
}

#[cfg(test)]
#[path = "update_card_tests.rs"]
pub(crate) mod tests;
