//! Horizon PE, iOS: the apps that install the game on a phone (SideStore, AltStore, FlareStore,
//! LiveContainer), and the links that hand them one of its releases or its update list
//! (packaging/ios/sources, one per edition).
//!
//! iOS lets no app install another: these do, and each takes a release by a link of its own. A
//! link carries nothing but a plain address of ours, so none needs its address encoded (FlareStore
//! reads it as it stands). Whether one opened is what iOS says of it; what the app then does
//! with it, no app is told.
use crate::ios_releases::{Edition, REPOSITORY};

/// An app that installs the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Store {
    SideStore,
    AltStore,
    FlareStore,
    LiveContainer,
}

impl Store {
    /// In the order they are offered.
    pub const ALL: [Self; 4] = [
        Self::SideStore,
        Self::AltStore,
        Self::FlareStore,
        Self::LiveContainer,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::SideStore => "SideStore",
            Self::AltStore => "AltStore",
            Self::FlareStore => "FlareStore",
            Self::LiveContainer => "LiveContainer",
        }
    }

    /// The scheme of its links, which `packaging/ios/GameInfo.plist` must name
    /// (`LSApplicationQueriesSchemes`) for iOS to say whether the app is on the phone.
    pub const fn scheme(self) -> &'static str {
        match self {
            Self::SideStore => "sidestore",
            Self::AltStore => "altstore",
            Self::FlareStore => "flarestore",
            Self::LiveContainer => "livecontainer",
        }
    }

    /// The one saved as `text` (its scheme).
    pub fn saved(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.scheme() == text.trim())
    }

    /// The link that has it install the .ipa at `address`; None when the address is not plain.
    pub fn install_link(self, address: &str) -> Option<String> {
        let scheme = self.scheme();
        plain(address).then(|| match self {
            Self::FlareStore => format!("{scheme}://downloadApp={address}"),
            _ => format!("{scheme}://install?url={address}"),
        })
    }

    /// The link that adds the update list at `address` to it; None when the address is not plain.
    pub fn list_link(self, address: &str) -> Option<String> {
        let scheme = self.scheme();
        plain(address).then(|| match self {
            Self::FlareStore => format!("{scheme}://addRepo={address}"),
            _ => format!("{scheme}://source?url={address}"),
        })
    }
}

/// An `https` address of letters, digits and `. _ - /` alone after its host: it means the same
/// inside another link as on its own.
pub fn plain(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();
    address.len() <= 500
        && !host.is_empty()
        && rest.len() > host.len() + 1
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
}

/// `edition`'s update list, on the branch the releases' own files are read from. An app made
/// on a work branch (`sync/...`: a test app) reads that branch's.
pub fn list_address(edition: Edition) -> String {
    list_address_of(edition, option_env!("HORIZON_IOS_BRANCH"))
}

fn list_address_of(edition: Edition, branch: Option<&str>) -> String {
    let branch = branch.filter(|b| b.starts_with("sync/")).unwrap_or("main");
    let suffix = edition.tag_suffix();
    format!(
        "https://raw.githubusercontent.com/{REPOSITORY}/{branch}/packaging/ios/sources/horizon-pe{suffix}.json"
    )
}

/// Where the game runs, which decides what can update it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// As an app of its own.
    #[default]
    App,
    /// Inside LiveContainer, one of the apps it holds.
    LiveContainer {
        /// The scheme of the LiveContainer it runs in (a second one has another).
        scheme: String,
        /// The name LiveContainer lists the game's folder by, which it asks to replace.
        folder: Option<String>,
        /// In a window beside LiveContainer's own screen, which goes on running.
        beside: bool,
    },
}

/// What the process says of itself, for [`Place::of`].
#[derive(Clone, Debug, Default)]
pub struct Signs {
    /// `LC_HOME_PATH` is set: LiveContainer sets it for the app it runs.
    pub contained: bool,
    /// `LP_HOME_PATH` is set: it does in a window of its own.
    pub windowed: bool,
    /// The scheme LiveContainer gives for itself, where it answers.
    pub scheme: Option<String>,
    /// The folder the app runs from.
    pub folder: Option<String>,
}

impl Place {
    pub fn of(signs: Signs) -> Self {
        let Signs {
            contained,
            windowed,
            scheme,
            folder,
        } = signs;
        if !contained && !windowed && scheme.is_none() {
            return Self::App;
        }
        let beside = windowed || scheme.as_deref() == Some("liveprocess");
        let own = Store::LiveContainer.scheme();
        let word = |text: &str, also: &[u8]| {
            text.len() <= 100
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || also.contains(&b))
        };
        Self::LiveContainer {
            scheme: scheme
                .filter(|s| s.starts_with(own) && word(s, b""))
                .unwrap_or_else(|| own.to_owned()),
            folder: folder.filter(|f| f.ends_with(".app") && f.len() > 4 && word(f, b"._-")),
            beside,
        }
    }

    pub fn contained(&self) -> bool {
        matches!(self, Self::LiveContainer { .. })
    }

    /// The link that brings up the LiveContainer the game runs in. While the game runs it takes
    /// no release ("Please restart LiveContainer to install apps"), so this is all a link can
    /// do there: the player pastes the release's address. Beside the game its screen is up, and
    /// takes `address` itself (a release, or with `list` the update list).
    pub fn container_link(&self, address: &str, list: bool) -> Option<String> {
        let Self::LiveContainer { scheme, beside, .. } = self else {
            return None;
        };
        if !*beside {
            return Some(format!("{scheme}://livecontainer-launch?bundle-name=ui"));
        }
        let kind = if list { "source" } else { "install" };
        plain(address).then(|| format!("{scheme}://{kind}?url={address}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPA: &str = "https://github.com/shopifygav222/horizon-pocket-edition-ios/releases/download/v1.1.6-shared-worlds/HorizonPE-1.1.6-SharedWorlds.ipa";

    #[test]
    fn each_app_gets_the_release_by_its_own_link() {
        let link = |s: Store| s.install_link(IPA).unwrap();
        assert_eq!(
            link(Store::SideStore),
            format!("sidestore://install?url={IPA}")
        );
        assert_eq!(
            link(Store::AltStore),
            format!("altstore://install?url={IPA}")
        );
        assert_eq!(
            link(Store::FlareStore),
            format!("flarestore://downloadApp={IPA}")
        );
        assert_eq!(
            link(Store::LiveContainer),
            format!("livecontainer://install?url={IPA}")
        );
    }

    #[test]
    fn each_app_gets_the_update_list_by_its_own_link() {
        let list = list_address_of(Edition::Standard, None);
        let link = |s: Store| s.list_link(&list).unwrap();
        assert_eq!(
            link(Store::SideStore),
            format!("sidestore://source?url={list}")
        );
        assert_eq!(
            link(Store::AltStore),
            format!("altstore://source?url={list}")
        );
        assert_eq!(
            link(Store::FlareStore),
            format!("flarestore://addRepo={list}")
        );
        assert_eq!(
            link(Store::LiveContainer),
            format!("livecontainer://source?url={list}")
        );
    }

    /// An address that would read otherwise inside a link is handed to no app.
    #[test]
    fn only_a_plain_address_goes_into_a_link() {
        assert!(plain(IPA));
        for odd in [
            "",
            "https://",
            "https://github.com",
            "https://github.com/",
            "https:///x.ipa",
            "http://github.com/x.ipa",
            "https://github.com/a b.ipa",
            "https://github.com/x.ipa?token=1",
            "https://github.com/x.ipa#frag",
            "https://github.com/x&url=https://example.test/y.ipa",
            "https://github.com/x%20y.ipa",
            "https://me@github.com/x.ipa",
            "https://github.com:443/x.ipa",
            "https://github.com/\u{e9}.ipa",
        ] {
            assert!(!plain(odd), "{odd}");
            for store in Store::ALL {
                assert_eq!(store.install_link(odd), None, "{odd}");
                assert_eq!(store.list_link(odd), None, "{odd}");
            }
        }
        assert!(!plain(&format!("https://github.com/{}", "a".repeat(500))));
    }

    #[test]
    fn each_edition_has_its_own_update_list() {
        let at = "https://raw.githubusercontent.com/shopifygav222/horizon-pocket-edition-ios";
        let standard = list_address_of(Edition::Standard, Some("main"));
        assert_eq!(
            standard,
            format!("{at}/main/packaging/ios/sources/horizon-pe.json")
        );
        let shared = format!("{at}/main/packaging/ios/sources/horizon-pe-shared-worlds.json");
        // A release of any branch or tag reads the lists in one place.
        for branch in [None, Some("shared-worlds"), Some("v1.1.7-shared-worlds")] {
            assert_eq!(list_address_of(Edition::SharedWorlds, branch), shared);
        }
        // A test app reads the ones it is made with.
        let test = list_address_of(Edition::Standard, Some("sync/0.9.0"));
        assert_eq!(
            test,
            format!("{at}/sync/0.9.0/packaging/ios/sources/horizon-pe.json")
        );
        for address in [standard, shared, test] {
            assert!(plain(&address), "{address}");
        }
        assert!(plain(&list_address(crate::ios_releases::EDITION)));
    }

    /// iOS says whether an app is on the phone only for the schemes the app names.
    #[test]
    fn the_app_may_ask_ios_for_every_store() {
        let plist = include_str!("../../../packaging/ios/GameInfo.plist");
        let named = plist
            .split("<key>LSApplicationQueriesSchemes</key>")
            .nth(1)
            .and_then(|rest| rest.split("</array>").next())
            .unwrap();
        for store in Store::ALL {
            let line = format!("<string>{}</string>", store.scheme());
            assert!(named.contains(&line), "{line}");
        }
    }

    #[test]
    fn a_saved_choice_is_read_back() {
        for store in Store::ALL {
            assert_eq!(Store::saved(&format!("{}\n", store.scheme())), Some(store));
        }
        for odd in ["", "SideStore", "sidestore altstore", "none"] {
            assert_eq!(Store::saved(odd), None, "{odd}");
        }
    }

    #[test]
    fn the_game_knows_when_it_runs_inside_livecontainer() {
        assert_eq!(Place::of(Signs::default()), Place::App);
        // The folder every app has says nothing.
        let own = Signs {
            folder: Some("HorizonPE.app".into()),
            ..Signs::default()
        };
        assert_eq!(Place::of(own), Place::App);
        let inside = Place::of(Signs {
            contained: true,
            scheme: Some("livecontainer".into()),
            folder: Some("dev.horizon.pocketedition.app".into()),
            ..Signs::default()
        });
        assert_eq!(
            inside,
            Place::LiveContainer {
                scheme: "livecontainer".into(),
                folder: Some("dev.horizon.pocketedition.app".into()),
                beside: false,
            }
        );
        // Its screen is brought up; it takes no release while the game runs.
        assert_eq!(
            inside.container_link(IPA, false).as_deref(),
            Some("livecontainer://livecontainer-launch?bundle-name=ui")
        );
        // A second LiveContainer is brought up by its own scheme.
        let second = Place::of(Signs {
            contained: true,
            scheme: Some("livecontainer2".into()),
            ..Signs::default()
        });
        assert_eq!(
            second.container_link(IPA, true).as_deref(),
            Some("livecontainer2://livecontainer-launch?bundle-name=ui")
        );
        // In a window beside it, LiveContainer takes the address itself.
        for signs in [
            Signs {
                contained: true,
                windowed: true,
                ..Signs::default()
            },
            Signs {
                scheme: Some("liveprocess".into()),
                ..Signs::default()
            },
        ] {
            let beside = Place::of(signs);
            assert_eq!(
                beside.container_link(IPA, false),
                Some(format!("livecontainer://install?url={IPA}"))
            );
            assert_eq!(
                beside.container_link(IPA, true),
                Some(format!("livecontainer://source?url={IPA}"))
            );
            assert_eq!(beside.container_link("https://x.test/a b", false), None);
        }
        assert_eq!(Place::App.container_link(IPA, false), None);
        // What it says is shown and opened, so only plain words of it are.
        let odd = Place::of(Signs {
            contained: true,
            scheme: Some("livecontainer://x?y".into()),
            folder: Some("a b/../c.app".into()),
            ..Signs::default()
        });
        assert_eq!(
            odd,
            Place::LiveContainer {
                scheme: "livecontainer".into(),
                folder: None,
                beside: false,
            }
        );
    }
}
