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
//! Every page is to be understood at a glance (the owner's word, 2026-12-24): a title that says
//! it all, a line or two or up to three short steps, one button that stands out, plain words.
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
    /// Add the game to an app as a source.
    List,
    /// Not today.
    NotNow,
    Close,
    Pick(Store),
    /// The release's .ipa itself.
    Ipa,
    CopyLink,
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
    /// The .ipa's name, downloaded since the app started.
    file: Option<String>,
    done: u64,
    total: u64,
}

const STAYS: &str = "Your worlds and settings stay.";
/// What LiveContainer asks before it installs: the game that is there, by its folder's name in
/// red, or a new copy.
const REPLACE: &str = "When it asks, tap the name in red, not Install as new.";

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
                    }
                }
            }
            Err(()) => self.look = Look::Failed,
        }
    }

    /// Whether iOS opened the last [`Do::Open`]'s link. An app that did is the one remembered.
    pub fn opened(&mut self, ok: bool) -> Option<Do> {
        let At::Sent(what, store) = self.at else {
            return None;
        };
        if !ok {
            self.at = At::Missing(what, store);
            return None;
        }
        (self.store != Some(store)).then(|| {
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
                    At::Missing(what, _) | At::Second(what) => what,
                    _ => What::Release,
                };
                self.at = At::Choose(what);
            }
            Press::List if inside => return self.steps(What::List),
            Press::List => self.at = At::Choose(What::List),
            Press::NotNow => {
                self.at = At::Shut;
                return Some(Do::Snooze);
            }
            Press::Close => self.at = At::Shut,
            Press::Pick(store) => {
                let At::Choose(what) = self.at else {
                    return None;
                };
                if store != Store::LiveContainer {
                    return self.send(what, store);
                }
                // The game does not run in it: it would add a second copy, without the worlds.
                self.at = At::Second(what);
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

    /// What shows, None while the card is shut.
    pub fn page(&self) -> Option<Page> {
        let page = match &self.at {
            At::Shut => return None,
            At::Home => self.home(),
            At::Choose(what) => self.choose(*what),
            At::Second(_) => Page::new("You're not using LiveContainer")
                .say("This Horizon PE was installed with another app. Pick that one, so your worlds stay.")
                .main(Press::Other, "Pick another app")
                .row(&[(Press::Close, "Close")]),
            At::Sent(what, store) => sent(*what, *store),
            At::Missing(what, store) => missing(*what, *store),
            At::Steps(what) => self.container_steps(*what),
            At::Copied => Page::new("Link copied")
                .say("In your app, add a source and paste the link.")
                .main(Press::Close, "OK"),
            At::Downloading => self.downloading(),
            At::Ready => self.ready(),
            At::Unshared => Page::new("That didn't open")
                .say("The update is downloaded. Try again.")
                .main(Press::Share, "Try again")
                .row(&[(Press::Close, "Close")]),
            At::Failed(why) => Page::new("Download failed")
                .say(why)
                .main(Press::Ipa, "Try again")
                .row(&[(Press::Close, "Close")]),
        };
        Some(page)
    }

    fn home(&self) -> Page {
        let Some(release) = &self.release else {
            return self.home_newest();
        };
        let page = Page::new(&format!("Update {} is out", release.version));
        match (self.kind, self.store) {
            (Kind::Mods, _) => page
                .say("This app has your own mods in it. Open Mods and tap Build: you get the update and keep them.")
                .main(Press::Mods, "Open Mods")
                .row(&[(Press::NotNow, "Not now")]),
            (Kind::Fork, _) => page
                .say("You built this app in your own GitHub fork. Sync the fork there, then build the app again.")
                .main(Press::NotNow, "OK"),
            (Kind::Release, Some(store)) if !self.place.contained() => page
                .say(&format!("{} installs it for you. {STAYS}", store.name()))
                .main(Press::Update, "Update")
                .row(&[(Press::Other, "Other options"), (Press::NotNow, "Not now")]),
            (Kind::Release, _) => page
                .say(STAYS)
                .main(Press::Update, "Update")
                .row(&[(Press::NotNow, "Not now")]),
        }
    }

    /// The title's button, with no newer release known.
    fn home_newest(&self) -> Page {
        let close = (Press::Close, "Close");
        match self.look {
            Look::Going => Page::new("Checking for updates...")
                .say(&format!("You have {}.", self.version))
                .row(&[close]),
            Look::Failed => Page::new("Couldn't check for updates")
                .say("Check your internet, then try again.")
                .main(Press::Look, "Try again")
                .row(&[close]),
            Look::Done => {
                let page = Page::new("You're up to date")
                    .say(&format!("{} {} is the newest.", self.name, self.version));
                if self.kind != Kind::Release {
                    return page.main(Press::Close, "OK");
                }
                page.say(
                    "Your sideloading app can show updates too. Add Horizon PE to it as a source.",
                )
                .main(Press::Close, "OK")
                .row(&[(Press::List, "Add as a source")])
            }
        }
    }

    fn choose(&self, what: What) -> Page {
        let mut page = Page::new("How did you install Horizon PE?").say(match what {
            What::Release => "Pick the same app. That keeps your worlds.",
            What::List => "Pick the same app. It will show new versions by itself.",
        });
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
        let (press, label) = match what {
            What::Release => (Press::Ipa, "Download the IPA"),
            What::List => (Press::CopyLink, "Copy the link"),
        };
        page.choices.push(Choice {
            press,
            label,
            note: "For any other app",
        });
        page.row(&[(Press::Back, "Back")])
    }

    fn container_steps(&self, what: What) -> Page {
        let beside = matches!(self.place, Place::LiveContainer { beside: true, .. });
        let page = match what {
            What::Release => Page::new("Update in LiveContainer"),
            What::List => Page::new("Add the source in LiveContainer"),
        };
        let page = match (what, beside) {
            (What::Release, false) => page
                .step("Tap Open LiveContainer. If it asks, say yes.")
                .step("Tap +, then Install from URL. Paste the link (already copied).")
                .step(REPLACE),
            (What::Release, true) => page
                .step("Tap Open LiveContainer. It downloads the update.")
                .step(REPLACE)
                .step("Nothing there? Tap +, then Install from URL, and paste."),
            (What::List, false) => page
                .step("Tap Open LiveContainer. If it asks, say yes.")
                .step("Open Sources and tap +. Paste the link (already copied).")
                .step("Tap Add Source. New versions then show up there."),
            (What::List, true) => page
                .step("Tap Open LiveContainer. Add the source it shows.")
                .step("Nothing there? Open Sources, tap +, and paste."),
        };
        let page = page.main(Press::Container, "Open LiveContainer");
        match what {
            What::Release => page.row(&[(Press::Ipa, "Download the IPA"), (Press::Close, "Close")]),
            What::List => page.row(&[(Press::Close, "Close")]),
        }
    }

    fn downloading(&self) -> Page {
        let total = match (self.total, &self.release) {
            (0, Some(release)) => release.size,
            (total, _) => total,
        };
        let mut page = Page::new("Downloading the update")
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
        let page = Page::new("The update is downloaded");
        let page = if self.place.contained() {
            page.step("Tap Share the IPA, then Save to Files.")
                .step("Open LiveContainer. Tap +, then Install IPA File, and pick it.")
                .step(REPLACE)
        } else {
            page.say("Send it to the app you installed Horizon PE with, or save it to Files.")
        };
        page.main(Press::Share, "Share the IPA")
            .row(&[(Press::Close, "Done")])
    }
}

/// `store` opened with it: what is left to do there.
fn sent(what: What, store: Store) -> Page {
    let app = store.name();
    let page = Page::new(&format!("Finish in {app}"));
    let page = match (what, store) {
        (What::Release, Store::SideStore) => {
            page.say("If it asks, say yes. SideStore's VPN must be on.")
        }
        (What::Release, Store::AltStore) => {
            page.say("If it asks, say yes. AltServer must be running on your computer.")
        }
        (What::Release, _) => page.say("Install it there, like the first time."),
        (What::List, Store::SideStore | Store::AltStore) => page
            .say(&format!(
                "Do this once. {app} then shows updates in My Apps."
            ))
            .step("Add the source it shows.")
            .step("Open Horizon PE there and install it. Your worlds stay."),
        (What::List, _) => page.say("Add the source it shows. New versions then show up there."),
    };
    let (page, other) = match what {
        What::Release => (
            page.say("Didn't work? Download the IPA instead."),
            (Press::Ipa, "Download the IPA"),
        ),
        What::List => (page, (Press::CopyLink, "Copy the link")),
    };
    page.main(Press::Again, &format!("Open {app} again"))
        .row(&[other, (Press::Close, "Done")])
}

/// iOS opened nothing.
fn missing(what: What, store: Store) -> Page {
    let page = Page::new(&format!("{} didn't open", store.name()));
    let page = match what {
        What::Release => page
            .say("Is it on this phone? You can also download the IPA and install it yourself.")
            .main(Press::Ipa, "Download the IPA"),
        What::List => page
            .say("Is it on this phone? You can also copy the link and add it yourself.")
            .main(Press::CopyLink, "Copy the link"),
    };
    page.row(&[
        (Press::Again, "Try again"),
        (Press::Other, "Another app"),
        (Press::Close, "Close"),
    ])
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
