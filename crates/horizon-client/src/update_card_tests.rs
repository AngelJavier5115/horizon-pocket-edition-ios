use super::*;
use crate::ios_releases::{EDITION, Edition};
use crate::store_links::{Signs, list_address};
use std::collections::{HashMap, HashSet};

pub(crate) const NAME: &str = "Horizon PE: Shared Worlds + Mods";
const IPA: &str = "https://github.com/shopifygav222/horizon-pocket-edition-ios/releases/download/v1.1.7/HorizonPE-1.1.7.ipa";

pub(crate) fn release() -> Update {
    Update {
        version: "1.1.7".into(),
        name: "HorizonPE-1.1.7.ipa".into(),
        url: IPA.into(),
        size: 56_123_456,
        sha256: Some("ab".repeat(32)),
    }
}

fn inside(beside: bool) -> Place {
    Place::of(Signs {
        contained: true,
        windowed: beside,
        scheme: None,
        folder: Some("dev.horizon.pocketedition_1766500000.app".into()),
    })
}

fn card(kind: Kind, place: Place) -> Card {
    Card::new(NAME, "1.1.6", kind, place, list_address(EDITION))
}

/// The card as it comes by itself on a new release.
fn asked(kind: Kind, place: Place) -> Card {
    let mut card = card(kind, place);
    card.looked(Ok(Some(release())), true);
    card
}

fn labels(card: &Card) -> Vec<String> {
    let page = card.page().unwrap();
    let choices = page.choices.iter().map(|c| c.label.to_owned());
    choices
        .chain(page.buttons.into_iter().flatten().map(|b| b.label))
        .collect()
}

/// Taps the button that says `label`.
fn tap(card: &mut Card, label: &str) -> Option<Do> {
    let page = card.page().expect("the card is open");
    let choice = page.choices.iter().find(|c| c.label == label);
    let button = page.buttons.iter().flatten().find(|b| b.label == label);
    let press = choice.map(|c| c.press).or(button.map(|b| b.press));
    card.press(press.unwrap_or_else(|| panic!("no {label} on {page:?}")))
}

fn open(link: &str) -> Option<Do> {
    Some(Do::Open {
        link: link.to_owned(),
        copy: None,
    })
}

#[test]
fn the_first_update_asks_which_app_and_the_next_one_is_a_tap() {
    let mut first = asked(Kind::Release, Place::App);
    assert_eq!(labels(&first), ["Update", "Tomorrow", "No"]);
    assert_eq!(tap(&mut first, "Update"), None);
    assert_eq!(
        labels(&first),
        [
            "SideStore",
            "AltStore",
            "FlareStore",
            "LiveContainer",
            "Get the IPA",
            "Back"
        ]
    );
    let link = format!("sidestore://install?url={IPA}");
    assert_eq!(tap(&mut first, "SideStore"), open(&link));
    assert!(first.page().unwrap().title.contains("SideStore"));
    assert_eq!(first.opened(true), Some(Do::Keep(Store::SideStore)));
    // It can be opened again, and is remembered once.
    assert_eq!(tap(&mut first, "Open SideStore again"), open(&link));
    assert_eq!(first.opened(true), None);
    tap(&mut first, "Done");
    assert!(!first.is_open());

    let mut next = card(Kind::Release, Place::App);
    next.stores(Some(Store::SideStore), [true, false, false, false]);
    next.looked(Ok(Some(release())), true);
    assert_eq!(
        labels(&next),
        ["Update with SideStore", "Another way", "Tomorrow", "No"]
    );
    assert_eq!(tap(&mut next, "Update with SideStore"), open(&link));
}

#[test]
fn an_app_that_is_not_there_leaves_the_ipa() {
    let mut card = asked(Kind::Release, Place::App);
    tap(&mut card, "Update");
    assert!(tap(&mut card, "AltStore").is_some());
    assert_eq!(card.opened(false), None);
    let page = card.page().unwrap();
    assert_eq!(page.title, "AltStore did not open");
    assert_eq!(page.buttons[0][0].label, "Get the IPA");
    // Not remembered: the next update asks again.
    assert_eq!(card.store, None);
    assert_eq!(tap(&mut card, "Get the IPA"), Some(Do::Download));
    card.progressed(28_000_000, 56_000_000);
    let page = card.page().unwrap();
    assert_eq!((page.bar, page.body.len()), (Some(0.5), 1));
    assert_eq!(page.body[0], "28 of 56 MB");
    let file = || "HorizonPE-1.1.7.ipa".to_owned();
    assert_eq!(card.downloaded(Ok(file())), Some(Do::Share(file())));
    card.shared(true);
    assert_eq!(
        tap(&mut card, "Open the share sheet"),
        Some(Do::Share(file()))
    );
    card.shared(false);
    assert_eq!(card.page().unwrap().title, "The share sheet did not open");
    assert_eq!(tap(&mut card, "Try again"), Some(Do::Share(file())));
    card.shared(true);
    // Downloaded once, it is not downloaded again; gone, it is.
    tap(&mut card, "Back");
    tap(&mut card, "Update");
    assert_eq!(tap(&mut card, "Get the IPA"), Some(Do::Share(file())));
    assert_eq!(card.file_gone(), Some(Do::Download));
    assert_eq!(labels(&card), ["Cancel"]);
}

#[test]
fn a_download_that_fails_or_stops_can_be_tried_again() {
    let mut card = asked(Kind::Release, Place::App);
    tap(&mut card, "Update");
    tap(&mut card, "Get the IPA");
    assert_eq!(card.downloaded(Err("Why it failed.".into())), None);
    assert_eq!(card.page().unwrap().body, ["Why it failed."]);
    assert_eq!(tap(&mut card, "Try again"), Some(Do::Download));
    assert_eq!(tap(&mut card, "Cancel"), Some(Do::StopDownload));
    // The stopped download's own end is no news.
    assert_eq!(card.downloaded(Err("Cancelled.".into())), None);
    assert_eq!(labels(&card)[0], "Update");
}

/// The other app's answer comes late, when the player went on: nothing jumps under their finger.
#[test]
fn a_late_answer_changes_nothing() {
    let mut card = asked(Kind::Release, Place::App);
    tap(&mut card, "Update");
    tap(&mut card, "FlareStore");
    tap(&mut card, "Another app");
    let before = card.clone();
    assert_eq!(card.opened(false), None);
    assert_eq!(card.opened(true), None);
    card.shared(false);
    assert_eq!(card, before);
}

#[test]
fn livecontainer_outside_it_warns_of_a_second_copy() {
    let mut card = asked(Kind::Release, Place::App);
    tap(&mut card, "Update");
    assert_eq!(tap(&mut card, "LiveContainer"), None);
    let page = card.page().unwrap();
    assert_eq!(page.title, "The game is not in LiveContainer");
    assert_eq!(page.buttons[0][0].label, "Pick another app");
    let link = format!("livecontainer://install?url={IPA}");
    assert_eq!(tap(&mut card, "Go on"), open(&link));
    // A second copy is not how this one is updated from now on.
    assert_eq!(card.opened(true), None);
    assert_eq!(card.store, None);
}

#[test]
fn inside_livecontainer_the_card_says_how_with_the_link_copied() {
    for beside in [false, true] {
        let mut card = asked(Kind::Release, inside(beside));
        assert_eq!(labels(&card), ["Update", "Get the IPA", "Tomorrow", "No"]);
        assert_eq!(tap(&mut card, "Update"), Some(Do::Copy(IPA.into())));
        let page = card.page().unwrap();
        assert!((2..=3).contains(&page.steps.len()));
        let folder = "choose dev.horizon.pocketedition_1766500000.app, not Install as new";
        assert!(page.steps.iter().any(|s| s.contains(folder)));
        let link = if beside {
            format!("livecontainer://install?url={IPA}")
        } else {
            "livecontainer://livecontainer-launch?bundle-name=ui".into()
        };
        assert_eq!(
            tap(&mut card, "Open LiveContainer"),
            Some(Do::Open {
                link,
                copy: Some(IPA.into())
            })
        );
        // The game knows no other app there: a SideStore link opens LiveContainer's own.
        assert_eq!(card.opened(true), None);
        assert!(!labels(&card).iter().any(|l| l.contains("SideStore")));
    }
}

#[test]
fn the_update_list_goes_to_an_app_or_is_copied() {
    let list = list_address(EDITION);
    let mut card = card(Kind::Release, Place::App);
    card.looked(Ok(None), true);
    assert!(!card.is_open());
    assert_eq!(card.show(), Some(Do::Look));
    card.looked(Ok(None), false);
    let page = card.page().unwrap();
    assert_eq!(page.title, format!("{NAME} 1.1.6"));
    assert_eq!(tap(&mut card, "Add the update list"), None);
    assert_eq!(
        tap(&mut card, "AltStore"),
        open(&format!("altstore://source?url={list}"))
    );
    assert_eq!(card.opened(true), Some(Do::Keep(Store::AltStore)));
    assert_eq!(card.page().unwrap().steps.len(), 3);
    tap(&mut card, "Another app");
    // It was the list that was going somewhere, and is.
    assert_eq!(tap(&mut card, "Copy the link"), Some(Do::Copy(list)));
    tap(&mut card, "OK");
    tap(&mut card, "Close");
    assert!(!card.is_open());
}

#[test]
fn the_stores_on_the_phone_come_first() {
    let mut card = asked(Kind::Release, Place::App);
    card.stores(None, [false, true, false, true]);
    tap(&mut card, "Update");
    let page = card.page().unwrap();
    let rows: Vec<_> = page.choices.iter().map(|c| (c.label, c.note)).collect();
    assert_eq!(
        rows[..4],
        [
            ("AltStore", "On this phone"),
            ("LiveContainer", "On this phone"),
            ("SideStore", ""),
            ("FlareStore", ""),
        ]
    );
    assert_eq!(rows[4].0, "Get the IPA");
}

/// The normal release would take the player's mods out, and a fork's app is built there.
#[test]
fn an_app_with_mods_or_from_a_fork_is_handed_no_release() {
    for place in [Place::App, inside(false)] {
        let mut mods = asked(Kind::Mods, place.clone());
        assert_eq!(labels(&mods), ["Open Mods", "Tomorrow", "No"]);
        assert_eq!(tap(&mut mods, "Open Mods"), Some(Do::Mods));
        assert!(!mods.is_open());
        assert_eq!(mods.newer().unwrap().version, "1.1.7");
        let fork = asked(Kind::Fork, place.clone());
        assert_eq!(labels(&fork), ["Tomorrow", "No"]);
        for kind in [Kind::Mods, Kind::Fork] {
            let mut newest = card(kind, place.clone());
            newest.looked(Ok(None), true);
            newest.show();
            newest.looked(Ok(None), false);
            assert_eq!(labels(&newest), ["Close"]);
        }
    }
}

#[test]
fn the_titles_button_looks_again_and_asks_nothing_twice() {
    let mut card = card(Kind::Release, Place::App);
    // The look at the start is still going.
    assert_eq!(card.show(), None);
    assert_eq!(
        card.page().unwrap().body,
        ["Looking for a newer version..."]
    );
    card.looked(Err(()), true);
    assert_eq!(tap(&mut card, "Look again"), Some(Do::Look));
    // Found while the card is open: it says so there, with a way out and no Tomorrow.
    card.looked(Ok(Some(release())), false);
    assert_eq!(labels(&card), ["Update", "Update list", "Close"]);
    tap(&mut card, "Close");
    assert_eq!(card.show(), None);
    assert!(card.is_open());
    // Put off until tomorrow, the release is still known to the button and the Mods page.
    let mut later = Card::new(
        "Horizon PE",
        "1.1.6",
        Kind::Release,
        Place::App,
        String::new(),
    );
    later.looked(Ok(Some(release())), false);
    assert!(!later.is_open());
    assert!(later.newer().is_some());
    let mut asked = asked(Kind::Release, Place::App);
    assert_eq!(tap(&mut asked, "Tomorrow"), Some(Do::Snooze));
    assert!(!asked.is_open());
}

/// Every page there is, in every place and kind of app: each reached by its buttons, whatever the
/// phone answers.
pub(crate) fn every_card() -> Vec<Card> {
    let mut found: HashMap<String, Card> = HashMap::new();
    let mut to_do = Vec::new();
    for kind in [Kind::Release, Kind::Mods, Kind::Fork] {
        for place in [Place::App, inside(false), inside(true)] {
            to_do.push(asked(kind, place.clone()));
            for answer in [Ok(None), Err(()), Ok(Some(release()))] {
                let mut shown = card(kind, place.clone());
                shown.show();
                to_do.push(shown.clone());
                shown.looked(answer, false);
                to_do.push(shown);
            }
        }
    }
    while let Some(card) = to_do.pop() {
        let Some(page) = card.page() else {
            continue;
        };
        if found.insert(format!("{card:?}"), card.clone()).is_some() {
            continue;
        }
        let presses = (page.choices.iter().map(|c| c.press))
            .chain(page.buttons.iter().flatten().map(|b| b.press));
        for press in presses {
            let mut next = card.clone();
            let asks = next.press(press);
            to_do.push(next.clone());
            // Each answer the phone can give.
            for ok in [true, false] {
                let mut answered = next.clone();
                match &asks {
                    Some(Do::Open { .. }) => {
                        answered.opened(ok);
                    }
                    Some(Do::Share(_)) => answered.shared(ok),
                    Some(Do::Download) => {
                        let file = "HorizonPE-1.1.7.ipa".to_owned();
                        answered.downloaded(if ok {
                            Ok(file)
                        } else {
                            Err("The download came out damaged.".into())
                        });
                    }
                    Some(Do::Look) => {
                        answered.looked(if ok { Ok(None) } else { Err(()) }, false);
                    }
                    _ => {}
                }
                to_do.push(answered);
            }
        }
    }
    found.into_values().collect()
}

/// No page is a dead end, none says a thing twice, and none asks for what can't be done.
#[test]
fn every_page_has_a_way_out_and_every_button_works() {
    let cards = every_card();
    let pages: HashSet<_> = cards.iter().map(|c| c.page().unwrap().title).collect();
    assert!(pages.len() > 20, "{pages:?}");
    for card in &cards {
        let page = card.page().unwrap();
        let mut seen = HashSet::new();
        for label in labels(card) {
            assert!(seen.insert(label.clone()), "{label} twice: {page:?}");
        }
        assert!(!page.body.is_empty() || !page.steps.is_empty(), "{page:?}");
        let words = page.body.iter().chain(&page.steps).chain([&page.title]);
        for said in words {
            assert!(!said.is_empty() && !said.contains("  "), "{said:?}");
            assert!(said.is_ascii(), "{said}");
        }
        for row in &page.buttons {
            assert!((1..=4).contains(&row.len()), "{page:?}");
        }
        // Each button does something: another page, or a thing asked of the phone.
        let presses = (page.choices.iter().map(|c| c.press))
            .chain(page.buttons.iter().flatten().map(|b| b.press));
        for press in presses {
            let mut next = card.clone();
            let asks = next.press(press);
            assert!(asks.is_some() || next != *card, "{press:?} on {page:?}");
            if let Some(Do::Open { link, .. }) = asks {
                assert!(link.contains("://") && link.is_ascii() && !link.contains(' '));
            }
        }
        // Shut in at most three taps of the buttons that lead back.
        let mut leaving = card.clone();
        for _ in 0..3 {
            let Some(page) = leaving.page() else {
                break;
            };
            let out = [Press::Close, Press::No, Press::Back, Press::Stop];
            let buttons: Vec<_> = page.buttons.iter().flatten().map(|b| b.press).collect();
            let press = out.into_iter().find(|p| buttons.contains(p));
            leaving.press(press.unwrap_or_else(|| panic!("no way out of {page:?}")));
        }
        assert!(!leaving.is_open(), "{page:?}");
        // Wherever an app did not take the release, the .ipa is there to get.
        if let At::Sent(What::Release, _)
        | At::Missing(What::Release, _)
        | At::Second(What::Release) = card.at
        {
            assert!(labels(card).iter().any(|l| l == "Get the IPA"), "{page:?}");
        }
    }
}

/// A release at an address no link can carry is still there as its .ipa.
#[test]
fn an_address_no_link_can_carry_leaves_the_ipa() {
    let mut card = card(Kind::Release, Place::App);
    let mut odd = release();
    odd.url = "https://github.com/x.ipa?token=1".into();
    card.looked(Ok(Some(odd)), true);
    tap(&mut card, "Update");
    assert_eq!(tap(&mut card, "SideStore"), None);
    assert_eq!(tap(&mut card, "Get the IPA"), Some(Do::Download));
}

#[test]
fn the_name_is_the_editions() {
    let card = Card::new(
        Edition::Standard.name(),
        "1.1.6",
        Kind::Release,
        Place::App,
        String::new(),
    );
    assert_eq!(card.name, "Horizon PE");
}
