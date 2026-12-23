// game-module-cfg: any(target_os = "android", target_os = "ios")
//! Android: the catalog, where a player finds and installs mods, resource packs and shader packs
//! without leaving the game. It opens from the Mods, Resource Packs and Shader Packs pages, on their
//! shelf. Searching, checking and installing are the desktop launcher's mod browser (the
//! `starling-catalog` crate); this is its screen. The list's pages and the finger on it are
//! `starling_catalog::list`, where they have tests.
//!
//! Horizon PE: the Mods shelf is loaded whole, and its categories, its search and its sorting work
//! on the phone as the player types (`horizon_client::catalog_shelves`); Modrinth's packs come a
//! page at a time, narrowed and sorted by Modrinth. The layout and the drawing that a desktop's
//! tests can check are `horizon_client::catalog_view`'s.
//!
//! Its Installed view lists everything in the shelf's folders, whatever put it there (the
//! catalog, the Files app, an import), with Remove; a native mod compiled into the app (iOS) is
//! listed too, and turns off instead.
use super::Game;
use horizon_client::android_control_theme as art;
use horizon_client::catalog_page::{Line, RowState, Unfinished, row_state, unfinished};
use horizon_client::catalog_shelves::{self as shelves, CATEGORIES, Facts, Group, Listing, Sort};
use horizon_client::catalog_view::{
    self as view, BODY_LINE, BODY_TEXT, Card, CardButton, Foot, Layout, SideRow, TAG_H, TITLE_TEXT,
    fitted, fitted_lines, pill, shown_part, tag, wrapped,
};
use horizon_client::{
    hud::HudBatch,
    ui_theme::{Face, Ui, color, ui_generation},
};
use starling_catalog::{
    Done, Narrow, Shelf,
    browser::{Kind, Project, details::Sort as PackSort, installed::Entry},
    list::{self, Ask, Feed, Roll, Tail},
};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use winit::event::{Touch, TouchPhase};

const SHELVES: [(Shelf, &str); 3] = [
    (Shelf::Mods, "Mods"),
    (Shelf::ResourcePacks, "Resource packs"),
    (Shelf::ShaderPacks, "Shader packs"),
];
/// The next page is asked for when the end of the list is this close to what shows.
const NEAR_END: f32 = 3.0 * view::CARD_H;
/// Android: what the screen leaves free while typing: the system's navigation bar comes back with
/// the keyboard, over the right edge in landscape, and takes the touches there. 48 dp, at most
/// this much of a phone's width.
const NAV_BAR_SHARE: f32 = 0.08;
/// The most characters a search takes.
const QUERY_CHARS: usize = 64;
/// The search runs once the typing has paused this long.
const TYPING_PAUSE: Duration = Duration::from_millis(400);
/// How often the open screen looks again at which files are in the game folder.
const FILE_CHECK: Duration = Duration::from_secs(2);
/// The panel that asks before a file is deleted, and its buttons.
const CONFIRM_W: f32 = 640.0;
const CONFIRM_BUTTON: [f32; 2] = [180.0, 70.0];
/// A picture's pixels at most, a side: sharp at a phone's density, small in the atlas.
const PICTURE_PX: u32 = 128;
/// Pictures fetched at once, and kept at most (each up to 64 KB).
const PICTURES_AT_ONCE: usize = 4;
const PICTURES_KEPT: usize = 120;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Close,
    Shelf(Shelf),
    Search,
    Clear,
    Everything,
    Retry,
    Install(usize),
    /// Asks to remove the row's project.
    Remove(usize),
    /// Answers the question: delete it, or leave it.
    ConfirmRemove,
    CancelRemove,
    /// Horizon PE: lists all of the shelf, what is installed of it, or one category.
    Pick(Pick),
    /// Horizon PE: sorts the Mods shelf, or one of Modrinth's.
    Sort(Sort),
    PackSort(Option<PackSort>),
    /// Asks to remove the Installed view's row.
    RemoveLocal(usize),
    /// Turns off the Installed view's row: a native mod compiled into the app.
    TurnOff(usize),
    /// Horizon PE: lists the Mods shelf's mods of one kind, or (again) all of them.
    Kinds(Kinds),
    /// Horizon PE: a search that found nothing in its category looks through all of the shelf.
    ShowAll,
    /// Horizon PE: puts away what an install said.
    Dismiss,
    /// Horizon PE: opens the row's own page, and leaves it.
    Details(usize),
    Back,
}

/// Horizon PE: which of the Mods shelf's mods the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kinds {
    #[default]
    All,
    /// Mods that change the game's code: each is built into the app before it plays.
    Native,
    /// Mods that only add content: they load as they are.
    Content,
    /// Horizon PE (iOS): the older-format mods, each with how long a build with it takes.
    Older,
}

/// The kinds the categories' column offers.
const KINDS: &[(Kinds, &str)] = if cfg!(target_os = "ios") {
    &[
        (Kinds::Native, "Native"),
        (Kinds::Older, "Older"),
        (Kinds::Content, "Content"),
    ]
} else {
    &[(Kinds::Native, "Native"), (Kinds::Content, "Content")]
};

impl Kinds {
    fn of(project: &Project) -> Self {
        if older_of(project).is_some() {
            Kinds::Older
        } else if starling_catalog::is_native_mod(project) {
            Kinds::Native
        } else {
            Kinds::Content
        }
    }

    fn lists(self, kind: Kinds) -> bool {
        self == Kinds::All || self == kind
    }
}

/// Horizon PE: what of the shelf the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pick {
    #[default]
    All,
    /// Everything in the shelf's folders, whatever put it there.
    Installed,
    /// One of the Mods shelf's `CATEGORIES`.
    Mods(usize),
    /// One of Modrinth's categories, by its name there.
    Packs(&'static str),
}

/// The categories of a shelf of Modrinth's packs.
fn pack_groups(shelf: Shelf) -> &'static [Group] {
    match shelf {
        Shelf::Mods => &[],
        Shelf::ResourcePacks => &shelves::PACK_GROUPS,
        Shelf::ShaderPacks => &shelves::SHADER_GROUPS,
    }
}

/// Horizon PE: an older-format mod this release builds into the iPhone's app, and how
/// (`mod_builds::older`); None for any other project, and off iOS.
fn older_of(project: &Project) -> Option<&'static horizon_client::mod_builds::Older> {
    if !cfg!(target_os = "ios") || !starling_catalog::is_native_mod(project) {
        return None;
    }
    horizon_client::mod_builds::older().get(&project.id)
}

/// Horizon PE: what an older-format mod's page says of it: how long a build with it takes.
fn older_note(older: &horizon_client::mod_builds::Older) -> String {
    use horizon_client::mod_builds::{FULL_MINUTES, USUAL_MINUTES};
    if older.full {
        format!(
            "Older-format mod that needs the whole game built: a build with it takes \
             {FULL_MINUTES} minutes, not about {USUAL_MINUTES}. After installing it, press Build \
             at the top of the Mods page."
        )
    } else {
        format!(
            "Older-format mod: it is built into the app like any native mod, in about \
             {USUAL_MINUTES} minutes. After installing it, press Build at the top of the Mods page."
        )
    }
}

/// What the Catalog tells of a mod beside what the registry's search gives.
struct Note {
    kind: Kinds,
    unfinished: Option<Unfinished>,
}

/// What a list was made for: made again only when something of it changed.
#[derive(PartialEq)]
struct MadeFor {
    rows: u64,
    shelf: Shelf,
    query: String,
    sort: Sort,
    pick: Pick,
    kinds: Kinds,
}

/// Horizon PE: the rows the list shows, by their places in the feed, in the order it shows them;
/// and of the Mods shelf how many each category and each of `KINDS` has.
#[derive(Default)]
struct Shown {
    rows: Vec<usize>,
    categories: [usize; CATEGORIES.len()],
    kinds: [usize; KINDS.len()],
}

/// The list as the player has narrowed and sorted it.
fn shown(card: &Catalog, shared: &Shared) -> Arc<Shown> {
    let made_for = MadeFor {
        rows: shared.changes,
        shelf: card.shelf,
        query: card.query.clone(),
        sort: card.sort,
        pick: card.pick,
        kinds: card.kinds,
    };
    let mut kept = card.shown_rows.borrow_mut();
    if let Some((_, shown)) = kept.as_ref().filter(|(of, _)| *of == made_for) {
        return shown.clone();
    }
    let shown = Arc::new(if card.shelf == Shelf::Mods {
        shown_mods(card, shared)
    } else {
        Shown {
            rows: (0..shared.feed.rows().len()).collect(),
            ..Shown::default()
        }
    });
    *kept = Some((made_for, shown.clone()));
    shown
}

fn shown_mods(card: &Catalog, shared: &Shared) -> Shown {
    let (listings, notes) = (&shared.listings, &shared.notes);
    let kind_is = |i: usize, kind: Kinds| notes.get(i).is_some_and(|note| kind.lists(note.kind));
    let picked = |listing: &Listing| match card.pick {
        Pick::Mods(category) => listing.categories.contains(&category),
        _ => true,
    };
    let mut shown = Shown {
        rows: shelves::order(listings, &card.query, card.sort, |i, listing| {
            kind_is(i, card.kinds) && picked(listing)
        }),
        ..Shown::default()
    };
    for (i, listing) in listings.iter().enumerate() {
        if kind_is(i, card.kinds) {
            for &category in &listing.categories {
                shown.categories[category] += 1;
            }
        }
        for (count, (kind, _)) in shown.kinds.iter_mut().zip(KINDS) {
            *count += usize::from(picked(listing) && kind_is(i, *kind));
        }
    }
    shown
}

/// Horizon PE: what kind of mod `project` is, as its row and its page say it: the word, its
/// plate's colour and its ink. None off the Mods shelf.
fn kind_tag(card: &Catalog, project: &Project) -> Option<(&'static str, u32, u32)> {
    if card.shelf != Shelf::Mods {
        return None;
    }
    use horizon_client::catalog_page::{TagKind, tag_colours};
    use horizon_client::mod_builds::{OLDER_FULL_TAG, OLDER_TAG};
    let (words, kind) = if let Some(older) = older_of(project) {
        // The build time, said on the row: the whole difference an older mod makes.
        if older.full {
            (OLDER_FULL_TAG, TagKind::OlderFull)
        } else {
            (OLDER_TAG, TagKind::Older)
        }
    } else if starling_catalog::is_native_mod(project) {
        ("NATIVE", TagKind::Native)
    } else {
        ("CONTENT", TagKind::Content)
    };
    let (plate, ink) = tag_colours(kind);
    Some((words, plate, ink))
}

/// Horizon PE: a project's own page, over the list: everything its row has no room for.
struct Page {
    project: Project,
    /// Its row in the list: what Install and Remove act on.
    index: usize,
    scroll: Roll,
}

/// How a line of a page is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Heading,
    Body,
    /// A list item's first line, with its dot, and its next ones.
    Item,
    ItemMore,
    /// What to know before installing.
    Caution,
    Muted,
    Gap,
}

/// The space a page's `Style::Gap` takes, the block its picture takes, and how far a list's
/// items stand in.
const PAGE_GAP: f32 = 14.0;
const PAGE_TOP: f32 = 122.0;
const PAGE_PICTURE: f32 = 100.0;
const ITEM_IN: f32 = 28.0;
/// Lines longer than this are hard to follow back.
const PAGE_W: f32 = 1100.0;

impl Style {
    fn face(self) -> (Face, f32) {
        match self {
            Style::Heading => (Face::Semibold, TITLE_TEXT),
            _ => (Face::Regular, BODY_TEXT),
        }
    }
    fn ink(self) -> u32 {
        match self {
            Style::Caution => color::ACCENT,
            Style::Muted => color::MUTED,
            _ => color::text(),
        }
    }
    fn height(self) -> f32 {
        match self {
            Style::Gap => PAGE_GAP,
            Style::Heading => 40.0,
            _ => BODY_LINE,
        }
    }
    fn indent(self) -> f32 {
        match self {
            Style::Item | Style::ItemMore => ITEM_IN,
            _ => 0.0,
        }
    }
}

/// A page's text as last wrapped: whose, how wide, and whether its description had come.
struct PageText {
    id: String,
    width: f32,
    loaded: bool,
    lines: Vec<(Style, String)>,
}

/// Horizon PE: what the page of a native mod says when it is compiled into this app.
fn built_in_note() -> &'static str {
    "Native mod: it is built into this app already, so there is nothing to install. To stop \
     it, turn it off in Options > Mods; the next build without it takes it out."
}

/// The projects whose rows say Installed: those with a file in the game folder `home`. iOS: but
/// for a native mod the catalog put there in a version too new to build
/// (`mod_builds::too_new`): its row offers Install, which puts the version that builds in its
/// place.
fn installed_here(home: &std::path::Path) -> HashSet<String> {
    #[cfg_attr(not(target_os = "ios"), allow(unused_mut))]
    let mut ids = starling_catalog::installed_projects(home);
    #[cfg(target_os = "ios")]
    {
        use starling_catalog::browser::installed::Installed;
        for entry in Installed::load(home).entries {
            if entry.file.starts_with(horizon_client::mod_list::NATIVE_DIR)
                && horizon_client::mod_builds::too_new(&entry.project, &entry.version).is_some()
                && !built_in(&entry.project)
            {
                ids.remove(&entry.project);
            }
        }
    }
    ids
}

/// Horizon PE: whether `project` is a native mod compiled into this app.
fn compiled_in(card: &Catalog, project: &Project) -> bool {
    starling_catalog::is_native_mod(project) && card.built.contains(&project.id)
}

/// Horizon PE: what `project`'s row and page say where its button is.
fn state_of(card: &Catalog, shared: &Shared, project: &Project) -> RowState {
    row_state(
        shared.installing.as_deref() == Some(project.title.as_str()),
        card.installed.contains(&project.id),
        compiled_in(card, project),
    )
}

/// What a mod's kind means for the player, on its page.
fn kind_note(native: bool) -> &'static str {
    if !native {
        "Content mod: it adds content and changes none of the game's code. It loads the next \
         time you start the game."
    } else if cfg!(target_os = "ios") {
        "Native mod: it changes the game's code, so it plays only once it is built into the \
         app. After installing it, press Build at the top of the Mods page."
    } else {
        "Native mod: it changes the game's code, so it plays only once it is compiled. After \
         installing it, press Compile on its row of the Mods page."
    }
}

/// `text` wrapped to `width` in `style`, added to `out`.
fn wrap_into(ui: &Ui<'_>, out: &mut Vec<(Style, String)>, style: Style, width: f32, text: &str) {
    let (face, size) = style.face();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut style = style;
    for line in wrapped(ui, face, size, width, &text) {
        out.push((style, line));
        if style == Style::Item {
            style = Style::ItemMore;
        }
    }
}

/// A page's text under its picture, wrapped to `width`: what kind of mod it is, what to know
/// before installing it, its description (its summary until that has come), its licence and
/// where its own page is.
fn page_lines(
    ui: &Ui<'_>,
    card: &Catalog,
    shared: &Shared,
    project: &Project,
    width: f32,
) -> Vec<(Style, String)> {
    let mut out = Vec::new();
    let gap = (Style::Gap, String::new());
    if card.shelf == Shelf::Mods {
        let note = if compiled_in(card, project) {
            built_in_note().to_owned()
        } else if let Some(older) = older_of(project) {
            older_note(older)
        } else {
            kind_note(starling_catalog::is_native_mod(project)).to_owned()
        };
        wrap_into(ui, &mut out, Style::Body, width, &note);
        out.push(gap.clone());
    }
    if let Some(caution) = starling_catalog::caution(project) {
        wrap_into(ui, &mut out, Style::Caution, width, &caution);
        out.push(gap.clone());
    }
    match shared.page.as_ref().filter(|(id, _)| *id == project.id) {
        Some((_, lines)) => {
            // Horizon PE: what it does comes first, unless the description says it itself.
            let summary = project.summary.trim();
            let says = |line: &Line| matches!(line, Line::Text(text) if text.contains(summary));
            if !lines.iter().any(says) {
                wrap_into(ui, &mut out, Style::Body, width, summary);
                out.push(gap.clone());
            }
            for line in lines {
                match line {
                    Line::Heading(text) => wrap_into(ui, &mut out, Style::Heading, width, text),
                    Line::Text(text) => wrap_into(ui, &mut out, Style::Body, width, text),
                    Line::Item(text) => {
                        wrap_into(ui, &mut out, Style::Item, width - ITEM_IN, text);
                    }
                    Line::Gap => out.push(gap.clone()),
                }
            }
        }
        None => {
            wrap_into(ui, &mut out, Style::Body, width, &project.summary);
            out.push(gap.clone());
            let wait = "Loading its description...";
            wrap_into(ui, &mut out, Style::Muted, width, wait);
        }
    }
    out.push(gap);
    let license = project.license.trim();
    if !license.is_empty() {
        let license = format!("License: {license}");
        wrap_into(ui, &mut out, Style::Muted, width, &license);
    }
    if !project.page.trim().is_empty() {
        let link = fitted(ui, Face::Regular, BODY_TEXT, width, &project.page);
        out.push((Style::Muted, link));
    }
    out
}

/// The version a project installs in (iOS: the one CI checked, which may not be the newest the
/// registry has), then the Minecraft versions its files are for: "Version 0.3.0 · For Minecraft
/// 1.21.4, 26.1".
fn versions_line(project: &Project) -> String {
    let mut parts = Vec::new();
    if let Some(version) = starling_catalog::pinned_version(project) {
        parts.push(format!("Version {version}"));
    }
    if !project.game_versions.is_empty() {
        parts.push(format!(
            "For Minecraft {}",
            project.game_versions.join(", ")
        ));
    }
    parts.join(" \u{b7} ")
}

/// Horizon PE: a project's page, in the list's place: its picture with what it is and who made
/// it, then its text (`page_lines`), which a finger scrolls. Its height goes to `card.page_h`.
fn draw_page(
    ui: &mut Ui<'_>,
    card: &Catalog,
    shared: &Shared,
    page: &Page,
    layout: &Layout,
    pictures: &mut Vec<(String, [f32; 4])>,
) {
    let project = &page.project;
    let [left, top, page_w, _] = layout.page();
    let bottom = layout.size[1];
    let scrolled = page.scroll.offset();
    let mut y = top + 8.0 - scrolled;
    let icon = project.icon.as_deref();
    let rect = [left, y, PAGE_PICTURE, PAGE_PICTURE];
    picture(ui, shared, icon, rect, &project.title, pictures);
    let text_x = left + PAGE_PICTURE + view::MARGIN;
    let text_w = page_w - PAGE_PICTURE - view::MARGIN;
    let tagged = match kind_tag(card, project) {
        Some(kind) => tag(ui, text_x, y + 15.0, kind) + 10.0,
        None => 0.0,
    };
    let meta = meta_line(project);
    let (face, muted) = (Face::Regular, color::MUTED);
    let meta = fitted(ui, face, BODY_TEXT, text_w - tagged, &meta);
    ui.text_line(
        face,
        BODY_TEXT,
        TAG_H,
        text_x + tagged,
        y + 15.0,
        muted,
        &meta,
    );
    let versions = versions_line(project);
    let versions = fitted(ui, face, BODY_TEXT, text_w, &versions);
    ui.text(face, BODY_TEXT, text_x, y + 54.0, muted, &versions);
    y += PAGE_TOP;

    let width = (page_w - 24.0).min(PAGE_W);
    let loaded = shared
        .page
        .as_ref()
        .is_some_and(|(id, _)| *id == project.id);
    let mut kept = card.page_text.borrow_mut();
    let fresh = kept
        .as_ref()
        .is_some_and(|t| t.id == project.id && t.width == width && t.loaded == loaded);
    if !fresh {
        *kept = Some(PageText {
            id: project.id.clone(),
            width,
            loaded,
            lines: page_lines(ui, card, shared, project, width),
        });
    }
    let lines = kept.as_ref().map_or(&[][..], |t| &t.lines[..]);
    for (style, text) in lines {
        let height = style.height();
        if *style != Style::Gap && y + height > top && y < bottom {
            let (face, size) = style.face();
            let x = left + style.indent();
            if *style == Style::Item {
                ui.text(face, size, x - 18.0, y, style.ink(), "\u{b7}");
            }
            ui.text(face, size, x, y, style.ink(), text);
        }
        y += height;
    }
    card.page_h.set(y + scrolled - top + view::MARGIN);
}

/// Horizon PE: a project's button: what it says, and what pressing it does. `index` is its place
/// in the feed.
fn button_of(state: RowState, index: usize) -> (CardButton<'static>, Option<Act>) {
    match state {
        RowState::Installing => (CardButton::Wait("Installing"), None),
        // Compiled into the app, or its file is there: taking it out is on its page.
        RowState::Installed | RowState::BuiltIn => (CardButton::Done("Installed"), None),
        RowState::Install => (CardButton::Add("Install"), Some(Act::Install(index))),
    }
}

/// A row's picture: on its way, its pixels, or none to be had (the lettered tile stays).
#[derive(Clone)]
enum Picture {
    Loading,
    Ready(Arc<(u32, u32, Vec<u8>)>),
    Missing,
}

/// Where a row's picture comes from.
enum PictureSource {
    /// A project's icon, by its URL (the browser's image cache keeps it on disk).
    Url(String),
    /// A resource pack's own `pack.png`, in its zip or folder.
    Pack(std::path::PathBuf),
    /// A project's icon, asked of its source by id: what the Installed view knows of a project.
    Project(starling_catalog::browser::SourceId, String),
}

/// `rgba` (`w` x `h`) no larger than [`PICTURE_PX`] a side, by nearest pixel (pack icons are
/// pixel art).
fn fit_picture(w: u32, h: u32, rgba: Vec<u8>) -> (u32, u32, Vec<u8>) {
    let longest = w.max(h);
    if longest <= PICTURE_PX || w == 0 || h == 0 {
        return (w, h, rgba);
    }
    let (nw, nh) = (
        (w * PICTURE_PX / longest).max(1),
        (h * PICTURE_PX / longest).max(1),
    );
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let at = (((y * h / nh) * w + x * w / nw) * 4) as usize;
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    (nw, nh, out)
}

/// A resource pack's `pack.png`: in its folder, or at the top of its zip.
fn pack_png(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read;
    if path.is_dir() {
        return std::fs::read(path.join("pack.png")).ok();
    }
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut entry = zip.by_name("pack.png").ok()?;
    if entry.size() > 4 << 20 {
        return None;
    }
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The picture of `source`, read on a worker thread.
fn read_picture(home: &std::path::Path, source: &PictureSource) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, rgba) = match source {
        PictureSource::Url(url) => {
            let path = starling_catalog::browser::images::fetch(home, url, PICTURE_PX).ok()?;
            horizon_client::hud::decode(&path).ok()?
        }
        PictureSource::Pack(path) => horizon_client::hud::decode_bytes(&pack_png(path)?).ok()?,
        PictureSource::Project(source, id) => {
            let url = starling_catalog::browser::source(*source)?
                .project(id)
                .ok()?
                .icon?;
            let path = starling_catalog::browser::images::fetch(home, &url, PICTURE_PX).ok()?;
            horizon_client::hud::decode(&path).ok()?
        }
    };
    Some(fit_picture(w, h, rgba))
}

/// A row's picture where there is none: a tile with the title's first letter, its colour the
/// title's own.
fn letter_tile(ui: &mut Ui<'_>, rect: [f32; 4], title: &str) {
    const LETTER: f32 = 38.0;
    const TILES: [u32; 6] = [0x5D9C3F, 0x3B7DD8, 0xC2622D, 0x8E5BC9, 0x2E9C8F, 0xB8456A];
    let pick = title.bytes().fold(0usize, |h, b| {
        h.wrapping_mul(31).wrapping_add(usize::from(b))
    });
    let tile = color::hex(TILES[pick % TILES.len()], 255);
    ui.rounded(rect[0], rect[1], rect[2], rect[3], 18.0, tile);
    let letter: String = title
        .chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
    let width = ui.measure(Face::Semibold, LETTER, &letter);
    ui.text(
        Face::Semibold,
        LETTER,
        rect[0] + (rect[2] - width) / 2.0,
        rect[1] + (rect[3] - LETTER * 1.45) / 2.0,
        color::WHITE,
        &letter,
    );
}

/// How many took a project, in words; none for one nobody counts.
fn downloads(project: &Project) -> String {
    match project.downloads {
        0 => String::new(),
        n @ 1..1_000 => format!("{n} downloads"),
        n @ 1_000..1_000_000 => format!("{:.0}K downloads", n as f64 / 1_000.0),
        n => format!("{:.1}M downloads", n as f64 / 1_000_000.0),
    }
}

/// `parts` with a dot between them, the empty ones left out.
fn dotted(parts: &[&str]) -> String {
    let said = parts.iter().filter(|part| !part.is_empty());
    said.copied().collect::<Vec<_>>().join(" \u{b7} ")
}

/// Who made it.
fn by(project: &Project) -> String {
    match project.author.trim() {
        "" => String::new(),
        author => format!("by {author}"),
    }
}

/// Who made a project and how many use it: "by Someone · 1.2M downloads · Modrinth".
fn meta_line(project: &Project) -> String {
    let source = project.source.label();
    dotted(&[&by(project), &downloads(project), source])
}

/// Something in a shelf's folders, as the Installed view lists it.
#[derive(Clone, Debug, PartialEq)]
struct Local {
    /// Its path from the game folder (`resourcepacks/Faithful.zip`); empty for a native mod
    /// compiled into the app, which has no file here.
    file: String,
    title: String,
    /// How large it is and where it is from, and what it does when the catalog knows it.
    meta: String,
    about: &'static str,
    /// The catalog's record of it, when the catalog installed it: removed through the catalog,
    /// whose list stays true.
    entry: Option<Entry>,
    /// The mod's id, for the Mods page and its list of what is on.
    mod_id: Option<String>,
    /// A native mod: on until turned off, and part of the next build on iOS.
    native: bool,
}

/// The native mods compiled into this app (iOS), by id and version.
#[cfg(target_os = "ios")]
fn built_in_mods() -> Vec<(String, String)> {
    super::native_builds_ios::built_mods()
}
#[cfg(not(target_os = "ios"))]
fn built_in_mods() -> Vec<(String, String)> {
    Vec::new()
}

/// Whether the native mod `id` is compiled into this app (iOS): a file removed or not, only the next
/// build takes it out.
fn built_in(id: &str) -> bool {
    built_in_mods().iter().any(|(built, _)| built == id)
}

/// What the question about removing says. A native mod compiled into the app leaves it only with
/// the next build, and turning it off is the way to stop it without one.
fn removal_note(native_id: Option<&str>) -> String {
    match native_id {
        Some(id) if built_in(id) => "It is compiled into this app: removing it turns it off now, \
            and it leaves the app with your next build (Options > Mods > Build on GitHub). Rather \
            not rebuild? Cancel, and turn it off in Options > Mods instead."
            .to_owned(),
        _ => "This deletes its file from your game folder. You can install it again from here."
            .to_owned(),
    }
}

/// What removing a native mod compiled into the app says once it is done.
fn removed_built_in(title: &str) -> String {
    format!(
        "{title} was removed and turned off. It stays in this app until your next build: \
         Options > Mods > Build on GitHub."
    )
}

/// A size in words.
fn size_words(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000).max(1)),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
    }
}

/// Whether `name` is something the player put in a shelf's folder, not a file of the game's own
/// (hidden ones, a shader pack's saved options, the catalog's bookkeeping).
fn listed_name(name: &str) -> bool {
    !name.starts_with('.') && !name.ends_with(".txt") && !name.ends_with(".partial")
}

/// Horizon PE: the name the catalog has for the mod `id`, and what it does.
fn known_as(id: Option<&str>) -> (Option<&'static str>, &'static str) {
    let line = id.and_then(shelves::shelved);
    let about = line.and_then(|line| line.about).unwrap_or_default();
    (line.and_then(|line| line.name), about)
}

/// Horizon PE: changes when anything in the shelf's folders does: their files are read again only
/// then, not each time they are looked at.
fn folders_mark(home: &std::path::Path, shelf: Shelf) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut mark = std::collections::hash_map::DefaultHasher::new();
    let mut add = |path: &std::path::Path| {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            (path, meta.len(), meta.modified().ok()).hash(&mut mark);
        }
    };
    // What the catalog installed is in its own list.
    add(&home.join("mod-browser.json"));
    for folder in shelf_folders(shelf) {
        let mut files: Vec<_> = std::fs::read_dir(home.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.path())
            .collect();
        files.sort();
        files.iter().for_each(|file| add(file));
    }
    mark.finish()
}

/// The folders in the game folder a shelf's things are in.
fn shelf_folders(shelf: Shelf) -> &'static [&'static str] {
    use horizon_client::mod_list::{DIR, NATIVE_DIR};
    match shelf {
        Shelf::Mods => &[DIR, NATIVE_DIR],
        Shelf::ResourcePacks => &["resourcepacks"],
        Shelf::ShaderPacks => &["shaderpacks"],
    }
}

/// What the shelf's folders in the game folder `home` hold, by title.
fn local_items(home: &std::path::Path, shelf: Shelf) -> Vec<Local> {
    use horizon_client::mod_list::{DIR, NATIVE_DIR};
    let catalog = starling_catalog::browser::installed::Installed::load(home).entries;
    let mut items = Vec::new();
    for folder in shelf_folders(shelf) {
        let Ok(dir) = std::fs::read_dir(home.join(folder)) else {
            continue;
        };
        for child in dir.flatten() {
            let name = child.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::symlink_metadata(child.path()) else {
                continue;
            };
            if !listed_name(&name) || meta.file_type().is_symlink() {
                continue;
            }
            let file = format!("{folder}/{name}");
            let entry = catalog.iter().find(|e| e.file == file).cloned();
            let path = child.path();
            let mut title = entry.as_ref().map_or_else(
                || {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                },
                |e| e.title.clone(),
            );
            let mut mod_id = None;
            let mut native = false;
            if *folder == NATIVE_DIR {
                // Either format a phone holds: Horizon's package, or the older bundle.
                let Some(bundle) = (name.ends_with(".hmod") || name.ends_with(".hnmod"))
                    .then(|| horizon_mod_package::index::native::Any::read(&path).ok())
                    .flatten()
                else {
                    continue;
                };
                if entry.is_none() {
                    title = format!("{} {}", bundle.id(), bundle.version());
                }
                mod_id = Some(bundle.id().to_owned());
                native = true;
            } else if *folder == DIR {
                match horizon_mod_package::Package::read(&path) {
                    Ok(package) => {
                        if entry.is_none() {
                            title =
                                format!("{} {}", package.manifest.name, package.manifest.version);
                        }
                        mod_id = Some(package.manifest.id);
                    }
                    Err(_) => mod_id = Some(title.clone()),
                }
            }
            let what = match (meta.is_dir(), native) {
                (_, true) => "Native mod".to_owned(),
                (true, false) => "Folder".to_owned(),
                (false, false) => size_words(meta.len()),
            };
            let from = if entry.is_some() {
                "from the catalog"
            } else {
                "added by you"
            };
            let (name, about) = known_as(mod_id.as_deref());
            items.push(Local {
                file,
                title: name.map_or(title, str::to_owned),
                meta: dotted(&[&what, from]),
                about,
                entry,
                mod_id,
                native,
            });
        }
    }
    if shelf == Shelf::Mods {
        for (id, version) in built_in_mods() {
            let listed = items
                .iter()
                .any(|i| i.native && i.mod_id.as_deref() == Some(id.as_str()));
            if !listed {
                let (name, about) = known_as(Some(&id));
                items.push(Local {
                    file: String::new(),
                    title: name.unwrap_or(&id).to_owned(),
                    meta: format!("Version {version}, built into this app"),
                    about,
                    entry: None,
                    mod_id: Some(id),
                    native: true,
                });
            }
        }
    }
    items.sort_by_key(|i| i.title.to_lowercase());
    items
}

/// Deletes `file` (a shelf's file or folder, from the game folder `home`): only a plain name
/// under one of the folders the Installed view reads, never through a link.
fn delete_local(home: &std::path::Path, file: &str) -> Result<(), String> {
    use horizon_client::mod_list::{DIR, NATIVE_DIR};
    let (folder, name) = file.split_once('/').ok_or("not a shelf's file")?;
    let known = [DIR, NATIVE_DIR, "resourcepacks", "shaderpacks"];
    if !known.contains(&folder) || name.is_empty() || name.contains(['/', '\\']) || name == ".." {
        return Err(format!("{file} is not a shelf's file"));
    }
    let path = home.join(folder).join(name);
    let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        std::fs::remove_dir_all(&path)
    } else {
        std::fs::remove_file(&path)
    }
    .map_err(|e| e.to_string())
}

#[derive(Default)]
struct Shared {
    /// The list: the searches' threads add to it.
    feed: Feed,
    /// Horizon PE: a number that changes with the feed's rows, and for each row of the Mods shelf
    /// what its categories, its search and its card go by.
    changes: u64,
    listings: Vec<Listing>,
    notes: Vec<Note>,
    /// The rows' pictures by their key (an icon's URL, `pack:<file>`), and how many are being
    /// fetched.
    pictures: HashMap<String, Picture>,
    fetching: usize,
    /// The title of what is being installed, what it says, and how far it is.
    installing: Option<String>,
    line: String,
    fraction: f32,
    finished: Option<(String, Result<Done, String>)>,
    /// Horizon PE: the description of the project whose page is open (its id, then its lines),
    /// once its source has answered.
    page: Option<(String, Vec<Line>)>,
}

impl Shared {
    /// Horizon PE: the feed has other rows now, the Mods shelf's (`mods`) or a pack shelf's.
    fn rows_changed(&mut self, mods: bool) {
        self.changes = self.changes.wrapping_add(1);
        self.listings.clear();
        self.notes.clear();
        if !mods {
            return;
        }
        let index = starling_catalog::browser::horizon::known_index();
        for project in self.feed.rows() {
            let entry = index.as_ref().and_then(|index| index.project(&project.id));
            let days = entry.into_iter().flat_map(|entry| entry.versions.iter());
            self.listings.push(Listing::new(&Facts {
                id: &project.id,
                name: &project.title,
                about: &project.summary,
                author: &project.author,
                downloads: project.downloads,
                published: days.map(|v| v.published.as_str()).min().unwrap_or_default(),
                categories: entry.map_or(&[][..], |entry| &entry.categories[..]),
                tags: entry.map_or(&[][..], |entry| &entry.tags[..]),
            }));
            self.notes.push(Note {
                kind: Kinds::of(project),
                unfinished: entry.and_then(|entry| unfinished(&entry.description)),
            });
        }
    }
}

/// Horizon PE: what a list was asked for: its pages go on with it, and the same is not asked
/// twice.
#[derive(Clone, PartialEq)]
struct Asked {
    shelf: Shelf,
    query: String,
    everything: bool,
    narrow: Narrow,
}

#[derive(Default)]
pub(super) struct Catalog {
    shown: bool,
    /// Horizon PE (iOS): a native mod was added since the screen opened: closing it opens the
    /// Mods page, whose top has the build (`catalog_closed`).
    #[cfg(target_os = "ios")]
    native_added: bool,
    shelf: Shelf,
    query: String,
    /// The search box has the keyboard (text_mirror.rs), and when it last changed.
    typing: bool,
    typed_at: Option<Instant>,
    /// Resource packs: those made for other versions too.
    everything: bool,
    /// Horizon PE: what of the shelf the list shows, how it is sorted (the Mods shelf's and
    /// Modrinth's), and what the feed's rows were asked for.
    pick: Pick,
    sort: Sort,
    pack_sort: Option<PackSort>,
    asked: Option<Asked>,
    /// How far the list and the categories are scrolled, and the finger on the screen.
    list: Roll,
    side: Roll,
    /// The projects installed from here whose file is there, by id, and when that was looked at.
    installed: HashSet<String>,
    checked_at: Option<Instant>,
    /// Horizon PE (iOS): the native mods compiled into this app, by id. Their rows say Installed
    /// whether a file of theirs is in the game folder or not.
    built: HashSet<String>,
    /// The project the player was asked about removing: nothing else takes a touch meanwhile.
    removing: Option<Project>,
    /// What that question says (`removal_note`).
    removing_note: String,
    /// What the shelf's folders hold (the Installed view), as of `folders_mark`, and the one the
    /// player was asked about removing.
    local: Vec<Local>,
    local_mark: Option<(Shelf, u64)>,
    removing_local: Option<Local>,
    /// What the last install said, and whether it failed.
    notice: Option<(String, bool)>,
    shared: Arc<Mutex<Shared>>,
    /// The buttons as last drawn (UI units), with what each does.
    buttons: RefCell<Vec<([f32; 4], Act)>>,
    /// Horizon PE: which of the Mods shelf's mods the list shows.
    kinds: Kinds,
    /// Horizon PE: the list as last narrowed and sorted, and how the screen was last laid out.
    shown_rows: RefCell<Option<(MadeFor, Arc<Shown>)>>,
    layout: Cell<Option<Layout>>,
    /// Horizon PE: the project whose page is open over the list, that page's text as last
    /// wrapped, and how tall it was drawn.
    page: Option<Page>,
    page_text: RefCell<Option<PageText>>,
    page_h: Cell<f32>,
}

impl Catalog {
    /// Horizon PE: how many cards the list has.
    fn count(&self, shared: &Shared) -> usize {
        if self.pick == Pick::Installed {
            shown_local(self).len()
        } else {
            shown(self, shared).rows.len()
        }
    }
}

/// What to do next, after an install.
fn done_notice(done: Done, title: &str) -> String {
    match done {
        // iOS compiles it into the app on GitHub (native_builds_ios.rs), from the Mods page's top.
        Done::NativeMod if cfg!(target_os = "ios") => {
            format!("{title} is added. Build now to play it, or add more mods first.")
        }
        Done::NativeMod => {
            format!("{title} is in. Close this and press Compile on its row to play with it.")
        }
        Done::ContentMod => format!("{title} is in. It loads the next time you start the game."),
        Done::ResourcePack => format!("{title} is in. Turn it on in Options > Resource Packs."),
        Done::ShaderPack => format!("{title} is in. Choose it on the Shader Packs page."),
    }
}

/// Horizon PE: a mod is called and described as `shelves.txt` has it, where that says more than
/// the registry.
fn name_mod(project: &mut Project) {
    let Some(line) = shelves::shelved(&project.id) else {
        return;
    };
    if let Some(name) = line.name {
        name.clone_into(&mut project.title);
    }
    if let Some(about) = line.about {
        about.clone_into(&mut project.summary);
    }
}

/// What the last line says while a page is on its way.
fn loading_line(shelf: Shelf, first: bool) -> String {
    let what = things(shelf);
    if first {
        format!("Loading {what}...")
    } else {
        format!("Loading more {what}...")
    }
}

/// The question over everything while the player is asked about deleting a file, and its buttons
/// (they are all that takes a touch then).
fn draw_confirm(ui: &mut Ui<'_>, title: &str, body: &str, drawn: &mut Vec<([f32; 4], Act)>) {
    drawn.clear();
    let (w, h) = (ui.w, ui.h);
    ui.fill(0.0, 0.0, w, h, color::hex(0x00_00_00, 190));
    let width = CONFIRM_W.min(w - 2.0 * view::MARGIN);
    let inner = width - 48.0;
    let [button_w, button_h] = CONFIRM_BUTTON;
    let lines = fitted_lines(ui, Face::Regular, BODY_TEXT, inner, 6, body);
    // As tall as its lines need, the buttons under them.
    let height = (70.0 + lines.len() as f32 * BODY_LINE + 24.0 + button_h + 22.0).min(h - 16.0);
    let [x, y] = [(w - width) / 2.0, (h - height) / 2.0];
    ui.rounded(x, y, width, height, 18.0, color::bg());
    ui.rounded(x, y, width, height, 18.0, color::raised());
    let head = format!("Remove {title}?");
    let head = fitted(ui, Face::Semibold, TITLE_TEXT, inner, &head);
    ui.text(
        Face::Semibold,
        TITLE_TEXT,
        x + 24.0,
        y + 20.0,
        color::text(),
        &head,
    );
    let mut line_y = y + 70.0;
    for line in &lines {
        ui.text(
            Face::Regular,
            BODY_TEXT,
            x + 24.0,
            line_y,
            color::MUTED,
            line,
        );
        line_y += BODY_LINE;
    }
    let by = y + height - button_h - 22.0;
    let cancel = [x + width - button_w - 24.0, by, button_w, button_h];
    let remove = [cancel[0] - button_w - 12.0, by, button_w, button_h];
    pill(ui, remove, color::DANGER, color::text(), "Remove");
    drawn.push((remove, Act::ConfirmRemove));
    pill(ui, cancel, color::hover(), color::text(), "Cancel");
    drawn.push((cancel, Act::CancelRemove));
}

/// A search that failed: the log has what it said, the screen one plain sentence.
fn search_failed(raw: &str) -> String {
    log::warn!("Horizon: the catalog's search failed: {raw}");
    list::friendly(raw, "The list didn't load. Try again.")
}

/// An install that failed, the same way.
fn install_failed(title: &str, raw: &str) -> String {
    log::warn!("Horizon: the catalog could not install {title}: {raw}");
    list::friendly(raw, &format!("Couldn't install {title}. Try again."))
}

/// A removal that failed, the same way.
fn remove_failed(title: &str, raw: &str) -> String {
    log::warn!("Horizon: the catalog could not remove {title}: {raw}");
    list::friendly(raw, &format!("Couldn't remove {title}. Try again."))
}

/// A project's picture in `rect`: its pixels, drawn after the cards (`pictures`), or the lettered
/// tile now.
fn picture(
    ui: &mut Ui<'_>,
    shared: &Shared,
    key: Option<&str>,
    rect: [f32; 4],
    title: &str,
    pictures: &mut Vec<(String, [f32; 4])>,
) {
    match key.and_then(|k| shared.pictures.get(k).map(|p| (k, p))) {
        Some((k, Picture::Ready(_))) => {
            ui.rounded(rect[0], rect[1], rect[2], rect[3], 18.0, color::raised());
            pictures.push((k.to_owned(), rect));
        }
        _ => letter_tile(ui, rect, title),
    }
}

/// The part of the list a finger can reach, from top to bottom.
fn reach(layout: &Layout) -> [f32; 2] {
    let [_, top, _, height] = layout.list();
    [top, top + height]
}

/// The cards that show, and the list's last line.
fn draw_list(
    ui: &mut Ui<'_>,
    card: &Catalog,
    shared: &Shared,
    layout: &Layout,
    drawn: &mut Vec<([f32; 4], Act)>,
    pictures: &mut Vec<(String, [f32; 4])>,
) {
    let [top, bottom] = reach(layout);
    let feed = shared.feed.rows();
    let rows = &shown(card, shared).rows;
    let scrolled = card.list.offset();
    for at in layout.shown(scrolled, layout.below(), rows.len()) {
        let i = rows[at];
        let project = &feed[i];
        let rect = layout.card(at, scrolled);
        let mut tags: Vec<_> = kind_tag(card, project).into_iter().collect();
        // Horizon PE: what the mod's own author says of how far it is.
        match shared.notes.get(i).and_then(|note| note.unfinished) {
            Some(Unfinished::NoEffect) => {
                tags.push(("NO EFFECT YET", color::hover(), color::ACCENT));
            }
            Some(Unfinished::Parts) => tags.push(("UNFINISHED", color::hover(), color::muted())),
            None => {}
        }
        let took = downloads(project);
        let meta = dotted(&[&by(project), &took]);
        // What it is, or what to know before installing it.
        let caution = starling_catalog::caution(project);
        let (button, act) = button_of(state_of(card, shared, project), i);
        let button = view::draw_card(
            ui,
            rect,
            &Card {
                title: &project.title,
                tags: &tags,
                meta: &[&meta, &took],
                about: caution.as_deref().unwrap_or(&project.summary),
                caution: caution.is_some(),
                button,
            },
        );
        let icon = project.icon.as_deref();
        let at = view::card_picture(rect);
        picture(ui, shared, icon, at, &project.title, pictures);
        if let (Some(button), Some(act)) = (button, act)
            && let Some(part) = shown_part(button, top, bottom)
        {
            drawn.push((part, act));
        }
        // Horizon PE: a tap on the card, off its button (which is found first), opens its page.
        if let Some(part) = shown_part(rect, top, bottom) {
            drawn.push((part, Act::Details(i)));
        }
    }

    let end = layout.end(rows.len(), scrolled);
    if end[1] >= layout.size[1] {
        return;
    }
    let none = rows.is_empty();
    let narrowed = card.pick != Pick::All || card.kinds != Kinds::All;
    let query = card.query.trim();
    let (line, ink) = match shared.feed.tail() {
        Tail::Failed(why) => (why.clone(), color::text()),
        // Horizon PE: the Mods shelf comes whole: once its rows are there, that is all.
        Tail::Loading | Tail::More if card.shelf != Shelf::Mods || feed.is_empty() => {
            (loading_line(card.shelf, none), color::MUTED)
        }
        _ if none && query.is_empty() => ("Nothing here.".to_owned(), color::MUTED),
        _ if none => (format!("Nothing found for \"{query}\"."), color::MUTED),
        _ => ("That's all of them.".to_owned(), color::MUTED),
    };
    let button = match shared.feed.tail() {
        Tail::Failed(_) => Some(("Try again", Act::Retry)),
        Tail::Loading => None,
        _ => (none && narrowed).then_some(("Look in all", Act::ShowAll)),
    };
    draw_end(ui, end, [top, bottom], &line, ink, button, drawn);
}

/// The line at the end of the list, with a button if something can be done about what it says.
fn draw_end(
    ui: &mut Ui<'_>,
    [x, y, w, h]: [f32; 4],
    [top, bottom]: [f32; 2],
    line: &str,
    ink: u32,
    button: Option<(&str, Act)>,
    drawn: &mut Vec<([f32; 4], Act)>,
) {
    let mut room = w - 2.0 * view::MARGIN;
    if let Some((word, act)) = button {
        let width = view::pill_w(ui, word);
        let rect = [x + w - width, y + (h - 60.0) / 2.0, width, 60.0];
        pill(ui, rect, color::hover(), color::text(), word);
        if let Some(part) = shown_part(rect, top, bottom) {
            drawn.push((part, act));
        }
        room -= width;
    }
    let lines = fitted_lines(ui, Face::Regular, BODY_TEXT, room, 2, line);
    let mut line_y = y + (h - lines.len() as f32 * BODY_LINE) / 2.0;
    for line in &lines {
        ui.text(
            Face::Regular,
            BODY_TEXT,
            x + view::MARGIN,
            line_y,
            ink,
            line,
        );
        line_y += BODY_LINE;
    }
}

/// The places in `local` of what the Installed view shows: what matches the search.
fn shown_local(card: &Catalog) -> Vec<usize> {
    let query = card.query.trim().to_lowercase();
    let says = |text: &str| text.to_lowercase().contains(&query);
    let matches = |item: &Local| {
        says(&item.title) || says(item.about) || item.mod_id.as_deref().is_some_and(says)
    };
    (0..card.local.len())
        .filter(|&i| query.is_empty() || matches(&card.local[i]))
        .collect()
}

/// What the catalog installed shows the catalog's own icon; a resource pack added by hand its
/// `pack.png`; another mod its registry project's icon, by its id; a shader pack added by hand has
/// none (its tile).
fn local_picture(item: &Local, home: &std::path::Path) -> Option<(String, PictureSource)> {
    use starling_catalog::browser::SourceId;
    if let Some(entry) = &item.entry {
        let key = format!("project:{}:{}", entry.source.label(), entry.project);
        return Some((
            key,
            PictureSource::Project(entry.source, entry.project.clone()),
        ));
    }
    if item.file.starts_with("resourcepacks/") {
        let key = format!("pack:{}", item.file);
        return Some((key, PictureSource::Pack(home.join(&item.file))));
    }
    let id = item.mod_id.as_ref()?;
    let key = format!("project:{}:{id}", SourceId::Horizon.label());
    Some((key, PictureSource::Project(SourceId::Horizon, id.clone())))
}

/// [`local_picture`]'s key, which is all drawing needs.
fn local_picture_key(item: &Local) -> Option<String> {
    local_picture(item, std::path::Path::new("")).map(|(key, _)| key)
}

/// The Installed view: each thing in the shelf's folders, with Remove (or Turn off).
fn draw_local_list(
    ui: &mut Ui<'_>,
    card: &Catalog,
    shared: &Shared,
    layout: &Layout,
    drawn: &mut Vec<([f32; 4], Act)>,
    pictures: &mut Vec<(String, [f32; 4])>,
) {
    let [top, bottom] = reach(layout);
    let rows = shown_local(card);
    let scrolled = card.list.offset();
    for at in layout.shown(scrolled, layout.below(), rows.len()) {
        let index = rows[at];
        let item = &card.local[index];
        let rect = layout.card(at, scrolled);
        let (word, act) = if item.file.is_empty() {
            ("Turn off", Act::TurnOff(index))
        } else {
            ("Remove", Act::RemoveLocal(index))
        };
        let button = view::draw_card(
            ui,
            rect,
            &Card {
                title: &item.title,
                tags: &[],
                meta: &[&item.meta],
                about: item.about,
                caution: false,
                button: CardButton::Plain(word),
            },
        );
        let key = local_picture_key(item);
        let at = view::card_picture(rect);
        picture(ui, shared, key.as_deref(), at, &item.title, pictures);
        if let Some(part) = button.and_then(|rect| shown_part(rect, top, bottom)) {
            drawn.push((part, act));
        }
    }
    let end = layout.end(rows.len(), scrolled);
    let line = if !rows.is_empty() {
        "That's everything installed here."
    } else if card.local.is_empty() {
        "Nothing installed here yet."
    } else {
        "Nothing installed matches."
    };
    if end[1] < layout.size[1] {
        draw_end(ui, end, [top, bottom], line, color::MUTED, None, drawn);
    }
}

/// The word for a shelf's things.
fn things(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Mods => "mods",
        Shelf::ResourcePacks => "resource packs",
        Shelf::ShaderPacks => "shader packs",
    }
}

/// Horizon PE: the categories' column: each row, and what a tap on it does.
fn side_rows(card: &Catalog, shared: &Shared) -> Vec<(SideRow<'static>, Option<Act>)> {
    let title = |name| (SideRow::Title(name), None);
    let pick = |name, count, pick: Pick| {
        let picked = card.pick == pick;
        let row = SideRow::Row {
            name,
            count,
            picked,
        };
        (row, Some(Act::Pick(pick)))
    };
    let mods = card.shelf == Shelf::Mods;
    let loaded = shared.listings.len();
    let all = match card.shelf {
        Shelf::Mods => "All mods",
        Shelf::ResourcePacks | Shelf::ShaderPacks => "All packs",
    };
    let mut rows = vec![
        pick(all, (mods && loaded > 0).then_some(loaded), Pick::All),
        pick("Installed", Some(card.local.len()), Pick::Installed),
    ];
    if mods {
        let shown = shown(card, shared);
        rows.push(title("CATEGORIES"));
        for (i, category) in CATEGORIES.iter().enumerate() {
            let count = (loaded > 0).then_some(shown.categories[i]);
            rows.push(pick(category.name, count, Pick::Mods(i)));
        }
        rows.push(title("TYPE"));
        for (&(kind, name), count) in KINDS.iter().zip(shown.kinds) {
            let row = SideRow::Row {
                name,
                count: (loaded > 0).then_some(count),
                picked: card.kinds == kind,
            };
            rows.push((row, Some(Act::Kinds(kind))));
        }
    }
    for (heading, categories) in pack_groups(card.shelf) {
        rows.push(title(*heading));
        for &(key, name) in *categories {
            rows.push(pick(name, None, Pick::Packs(key)));
        }
    }
    rows
}

/// Horizon PE: what the list is of, and how many it has.
fn heading(card: &Catalog, shared: &Shared) -> (String, String) {
    let name = match card.pick {
        Pick::All if !card.query.trim().is_empty() => "Search".to_owned(),
        Pick::All => format!("All {}", things(card.shelf)),
        Pick::Installed => "Installed".to_owned(),
        Pick::Mods(i) => CATEGORIES[i].name.to_owned(),
        Pick::Packs(key) => (pack_groups(card.shelf).iter())
            .flat_map(|(_, categories)| categories.iter())
            .find(|(own, _)| *own == key)
            .map_or(key, |(_, name)| *name)
            .to_owned(),
    };
    let count = match card.pick {
        Pick::Installed => shown_local(card).len(),
        _ if card.shelf == Shelf::Mods && !shared.listings.is_empty() => {
            shown(card, shared).rows.len()
        }
        // Modrinth's lists come a page at a time: how long they are, nobody has said yet.
        _ => return (name, String::new()),
    };
    let kind = KINDS.iter().find(|(kind, _)| *kind == card.kinds);
    let kind = kind.filter(|_| card.shelf == Shelf::Mods && card.pick != Pick::Installed);
    let kind = kind.map_or(String::new(), |(_, name)| {
        format!("{} ", name.to_lowercase())
    });
    let what = things(card.shelf);
    let what = if count == 1 {
        &what[..what.len() - 1]
    } else {
        what
    };
    (name, format!("{count} {kind}{what}"))
}

/// Horizon PE: how the list can be sorted, and on the resource packs' shelf whether it has those
/// of other game versions too: each word, whether it is on, and what a tap does.
fn choices(card: &Catalog) -> Vec<(&'static str, bool, Act)> {
    if card.pick == Pick::Installed {
        return Vec::new();
    }
    if card.shelf == Shelf::Mods {
        return [
            (Sort::Popular, "Popular"),
            (Sort::Newest, "Newest"),
            (Sort::Name, "A to Z"),
        ]
        .map(|(sort, name)| (name, card.sort == sort, Act::Sort(sort)))
        .to_vec();
    }
    let mut out = Vec::new();
    if card.shelf == Shelf::ResourcePacks {
        out.push(("Other versions", card.everything, Act::Everything));
    }
    for (sort, name) in [
        (None, "Popular"),
        (Some(PackSort::Newest), "Newest"),
        (Some(PackSort::Updated), "Updated"),
    ] {
        out.push((name, card.pack_sort == sort, Act::PackSort(sort)));
    }
    out
}

/// Horizon PE: a finger on the title screen's Catalog button (own_skin.rs draws it, as the
/// menu's other buttons): lifting on it opens the catalog.
#[cfg(target_os = "ios")]
impl Game<'_> {
    /// True when the button took the touch.
    pub(super) fn title_catalog_touch(&mut self, touch: &Touch) -> bool {
        let b = self.interface_batch(self.touch_size());
        let [ox, oy] = self.interface_origin();
        let at = (
            touch.location.x as f32 / b.scale - ox,
            touch.location.y as f32 / b.scale - oy,
        );
        if self.catalog.shown || !self.title_catalog_at(at) {
            return false;
        }
        if touch.phase == TouchPhase::Ended {
            self.press_title_catalog();
        }
        true
    }
}

impl Game<'_> {
    /// A page's Catalog button: the screen, on that page's shelf.
    pub(super) fn open_catalog_on(&mut self, shelf: Shelf) {
        self.catalog.shelf = shelf;
        self.open_catalog();
    }

    /// The screen, on the shelf it was on.
    pub(super) fn open_catalog(&mut self) {
        starling_catalog::set_game_home(Self::game_dir());
        let card = &mut self.catalog;
        card.shown = true;
        card.notice = None;
        card.page = None;
        // Horizon PE: it opens on all of the shelf, whatever was looked for last.
        card.query.clear();
        card.typed_at = None;
        card.pick = Pick::All;
        card.kinds = Kinds::All;
        card.side.reset();
        #[cfg(target_os = "ios")]
        {
            card.native_added = false;
        }
        card.installed = installed_here(&Self::game_dir());
        card.built = built_in_mods().into_iter().map(|(id, _)| id).collect();
        // A picture that could not be had last time is asked for again.
        card.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pictures
            .retain(|_, p| !matches!(p, Picture::Missing));
        card.asked = None;
        self.catalog_search();
    }

    /// Android's Back while the screen is open: it answers the question about a deletion with no,
    /// or else closes the screen and nothing under it. False when the screen isn't open.
    pub(super) fn catalog_back(&mut self) -> bool {
        let card = &mut self.catalog;
        if !card.shown {
            return false;
        }
        if card.removing.take().is_none() && card.removing_local.take().is_none() {
            // Horizon PE: a project's page closes before the screen does.
            if card.page.take().is_none() {
                card.shown = false;
                card.typing = false;
                #[cfg(target_os = "ios")]
                self.catalog_closed();
            }
        }
        true
    }

    /// Horizon PE (iOS): the screen has just closed. A native mod plays only once it is built
    /// into the app, so if one was added while the screen was open the Mods page opens now, its
    /// top having the build. Until then the player goes on looking for mods.
    #[cfg(target_os = "ios")]
    fn catalog_closed(&mut self) {
        if std::mem::take(&mut self.catalog.native_added) {
            self.open_options_at(self.title.is_some(), horizon_client::options_ui::Page::Mods);
        }
    }

    /// Horizon PE: opens the page of the list's row `index`, and asks its source for its
    /// description on a thread of its own (the summary shows until it comes, and stays if it
    /// does not).
    fn catalog_open_page(&mut self, index: usize) {
        let card = &mut self.catalog;
        let shared = card.shared.clone();
        let project = {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(project) = s.feed.rows().get(index).cloned() else {
                return;
            };
            s.page = None;
            project
        };
        card.typing = false;
        card.page_text.replace(None);
        card.page = Some(Page {
            project: project.clone(),
            index,
            scroll: Roll::default(),
        });
        let summary = horizon_client::catalog_page::lines(&project.summary);
        let id = project.id.clone();
        let worker = shared.clone();
        let started = std::thread::Builder::new()
            .name("catalog page".into())
            .spawn(move || {
                let body = starling_catalog::browser::source(project.source)
                    .and_then(|source| source.details(&project).ok())
                    .map(|details| details.body)
                    .filter(|body| !body.trim().is_empty())
                    .unwrap_or_else(|| project.summary.clone());
                // Horizon PE: with the note of a mod whose author says it is unfinished.
                let lines = horizon_client::catalog_page::noted_lines(&body);
                let mut s = worker.lock().unwrap_or_else(PoisonError::into_inner);
                s.page = Some((project.id, lines));
            });
        if started.is_err() {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.page = Some((id, summary));
        }
    }

    /// Which rows say Installed: those whose file is in the game folder right now, and what the
    /// Installed view lists.
    fn refresh_installed(&mut self) {
        let home = Self::game_dir();
        self.catalog.installed = installed_here(&home);
        let shelf = self.catalog.shelf;
        let mark = Some((shelf, folders_mark(&home, shelf)));
        if self.catalog.local_mark != mark {
            self.catalog.local = local_items(&home, shelf);
            self.catalog.local_mark = mark;
        }
        self.catalog.checked_at = Some(Instant::now());
    }

    /// Removes what the player agreed to remove from the Installed view: through the catalog when
    /// it installed it, else the file itself. A native mod also turns off, so one compiled into
    /// the app stops too and leaves with its next build.
    fn remove_local(&mut self, item: Local) {
        let busy = self
            .catalog
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .installing
            .is_some();
        if busy {
            self.catalog.notice = Some(("Wait for the install to finish first.".to_owned(), true));
            return;
        }
        let home = Self::game_dir();
        let removed = match &item.entry {
            Some(entry) => {
                starling_catalog::browser::installed::remove(&home, &entry.project).map(|_| ())
            }
            None => delete_local(&home, &item.file),
        };
        if let Err(e) = removed {
            self.catalog.notice = Some((remove_failed(&item.title, &e), true));
            self.refresh_installed();
            return;
        }
        let mut said = format!("{} was removed.", item.title);
        match self.catalog.shelf {
            Shelf::Mods => {
                if item.native
                    && let Some(id) = &item.mod_id
                {
                    self.settings.mods.disabled.insert(id.clone());
                    self.settings.mods.save(&Self::game_dir());
                    if built_in(id) {
                        said = removed_built_in(&item.title);
                    }
                } else {
                    said.push_str(" It's gone the next time the game starts.");
                }
                self.refresh_mods_page(item.mod_id.as_deref());
            }
            Shelf::ResourcePacks => {
                let infos = self.resource_pack_infos();
                self.ui.options.update_pack_infos(infos);
            }
            Shelf::ShaderPacks => self.after_shader_pack_removed(&item.file),
        }
        self.catalog.notice = Some((said, false));
        self.refresh_installed();
    }

    /// The Installed view's Turn off: a native mod compiled into the app stops now, and the
    /// Mods page offers the build without it.
    fn turn_off_local(&mut self, item: &Local) {
        let Some(id) = &item.mod_id else {
            return;
        };
        self.settings.mods.disabled.insert(id.clone());
        self.settings.mods.save(&Self::game_dir());
        self.refresh_mods_page(None);
        self.catalog.notice = Some((
            format!(
                "{} is off. It stays in the app until a build without it.",
                item.title
            ),
            false,
        ));
        self.refresh_installed();
    }

    /// While the screen is open, looks again now and then: a file the player deleted by hand
    /// (from the phone's file manager) puts its row back to Install.
    fn catalog_check_files(&mut self) {
        let card = &self.catalog;
        if card.shown && card.checked_at.is_none_or(|at| at.elapsed() >= FILE_CHECK) {
            self.refresh_installed();
        }
    }

    /// The Mods page shows what the folder holds now, not what it held at the start. `gone` is a
    /// mod just removed, which is no longer on.
    fn refresh_mods_page(&mut self, gone: Option<&str>) {
        let on = horizon_client::mod_list::ModList::load(&Self::game_dir()).enabled;
        let enabled = &mut self.settings.mods.enabled;
        enabled.extend(on);
        if let Some(id) = gone {
            enabled.remove(id);
        }
        self.start_mods();
    }

    /// A row's Remove: asks first, since a deleted file can't come back.
    fn catalog_ask_remove(&mut self, index: usize) {
        let project = self
            .catalog
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .feed
            .rows()
            .get(index)
            .cloned();
        // A native mod's id, from what the catalog installed for the project.
        let native_id = project.as_ref().and_then(|p| {
            let installed =
                starling_catalog::browser::installed::Installed::load(&Self::game_dir());
            let entry = installed.lookup(&p.id)?;
            entry
                .file
                .starts_with(horizon_client::mod_list::NATIVE_DIR)
                .then(|| starling_catalog::mod_id(entry))
                .flatten()
        });
        self.catalog.removing_note = removal_note(native_id.as_deref());
        self.catalog.removing = project;
    }

    /// Deletes what the player agreed to delete, and tidies the pages that listed it.
    fn catalog_remove(&mut self, project: Project) {
        let busy = self
            .catalog
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .installing
            .is_some();
        if busy {
            self.catalog.notice = Some(("Wait for the install to finish first.".to_owned(), true));
            return;
        }
        let title = project.title.clone();
        self.catalog.notice = Some(
            match starling_catalog::remove(&Self::game_dir(), &project) {
                Ok(entry) => {
                    self.after_removal(&entry);
                    let native = entry
                        .file
                        .starts_with(horizon_client::mod_list::NATIVE_DIR)
                        .then(|| starling_catalog::mod_id(&entry))
                        .flatten();
                    match native.filter(|id| built_in(id)) {
                        Some(id) => {
                            self.settings.mods.disabled.insert(id);
                            self.settings.mods.save(&Self::game_dir());
                            self.refresh_mods_page(None);
                            (removed_built_in(&title), false)
                        }
                        None => (format!("{title} was removed."), false),
                    }
                }
                Err(e) => (remove_failed(&title, &e), true),
            },
        );
        self.refresh_installed();
    }

    /// The page that listed a removed file lists what is left. A shader pack that was on goes off
    /// the way the Shader Packs page turns its pack off.
    fn after_removal(&mut self, entry: &Entry) {
        match entry.kind {
            Kind::Shader => self.after_shader_pack_removed(&entry.file),
            Kind::ResourcePack => {
                let infos = self.resource_pack_infos();
                self.ui.options.update_pack_infos(infos);
            }
            _ => {
                let id = starling_catalog::mod_id(entry);
                self.refresh_mods_page(id.as_deref());
            }
        }
    }

    /// `file` is `shaderpacks/<name>`: the list is read again, and if that pack was the one on, none is.
    fn after_shader_pack_removed(&mut self, file: &str) {
        let name = file.rsplit('/').next().unwrap_or(file);
        if self.settings.horizon.shader_pack == name {
            self.settings.horizon.shader_pack.clear();
            self.settings.horizon.shader_profile.clear();
            self.settings.save(&Self::options_path());
        }
        if self.settings.horizon.last_shader_pack == name {
            self.settings.horizon.last_shader_pack.clear();
            self.settings.save(&Self::options_path());
        }
        self.settings.shader_packs =
            horizon_client::shader_pack_list::scan(&Self::shader_packs_dir());
    }

    /// The catalog is open (over whatever was there).
    #[cfg(target_os = "ios")]
    pub(super) fn catalog_open(&self) -> bool {
        self.catalog.shown
    }

    /// Whether the keyboard types in the search box (`text_context`).
    pub(super) fn catalog_typing(&self) -> bool {
        self.catalog.shown && self.catalog.typing
    }

    pub(super) fn catalog_query(&self) -> &str {
        &self.catalog.query
    }

    pub(super) fn catalog_type(&mut self, text: &str) {
        let card = &mut self.catalog;
        let fresh = card.query.is_empty();
        let room = QUERY_CHARS.saturating_sub(card.query.chars().count());
        card.query
            .extend(text.chars().filter(|c| !c.is_control()).take(room));
        // Horizon PE: a search begins in all of the shelf, whichever category was open: a mod is
        // found wherever it is filed. A category picked while searching narrows it again.
        if fresh && card.pick != Pick::Installed {
            card.pick = Pick::All;
            card.kinds = Kinds::All;
        }
        self.catalog_typed();
    }

    pub(super) fn catalog_backspace(&mut self) {
        self.catalog.query.pop();
        self.catalog_typed();
    }

    /// The search box says something else: what is on the phone is searched now, Modrinth once
    /// the typing pauses.
    fn catalog_typed(&mut self) {
        let card = &mut self.catalog;
        card.list.reset();
        let here = card.shelf == Shelf::Mods || card.pick == Pick::Installed;
        card.typed_at = (!here).then(Instant::now);
    }

    /// The keyboard's action key: the search now, and the keyboard away.
    pub(super) fn catalog_submit(&mut self) {
        self.catalog.typing = false;
        self.catalog.typed_at = None;
        self.catalog_search();
    }

    /// The list for the shelf, the category and the search as they are, from its top. Its first
    /// page is asked for unless the feed has those rows already: the Mods shelf has all of its
    /// own, and the Installed view reads the folders.
    fn catalog_search(&mut self) {
        self.refresh_installed();
        let card = &mut self.catalog;
        card.list.reset();
        if card.pick == Pick::Installed {
            return;
        }
        let mods = card.shelf == Shelf::Mods;
        let asked = Asked {
            shelf: card.shelf,
            query: if mods {
                String::new()
            } else {
                card.query.trim().to_owned()
            },
            everything: card.everything && !mods,
            narrow: if mods {
                Narrow::default()
            } else {
                Narrow {
                    category: match card.pick {
                        Pick::Packs(key) => Some(key),
                        _ => None,
                    },
                    sort: card.pack_sort,
                }
            },
        };
        let ask = {
            let mut shared = card.shared.lock().unwrap_or_else(PoisonError::into_inner);
            let failed = matches!(shared.feed.tail(), Tail::Failed(_));
            if card.asked.as_ref() == Some(&asked) && !failed {
                return;
            }
            let ask = shared.feed.restart();
            shared.rows_changed(false);
            ask
        };
        card.asked = Some(asked);
        self.catalog_ask(ask);
    }

    /// Asks for a page on its own thread; its answer adds to the list when it comes.
    fn catalog_ask(&self, ask: Ask) {
        let card = &self.catalog;
        let shared = card.shared.clone();
        let worker = shared.clone();
        let Some(asked) = card.asked.clone() else {
            return;
        };
        let started = std::thread::Builder::new()
            .name("catalog search".into())
            .spawn(move || {
                let shelf = asked.shelf;
                // The native mods Compile v2 can't play on this build are left off the shelf.
                #[cfg(target_os = "android")]
                if shelf == Shelf::Mods {
                    starling_catalog::hide_native_mods(
                        horizon_client::starling_store::catalog_hidden()
                            .iter()
                            .cloned(),
                    );
                }
                // iOS: only the native mods this engine is known to build into the app are on
                // the shelf (horizon_client::mod_builds).
                #[cfg(target_os = "ios")]
                if shelf == Shelf::Mods {
                    // The older-format mods this release builds, which the registry lists no
                    // more, join its index with entries of their own.
                    starling_catalog::add_projects(&horizon_client::mod_builds::older_catalog());
                    let checked = horizon_client::mod_builds::buildable();
                    starling_catalog::only_native_mods(
                        checked
                            .keys()
                            .chain(horizon_client::mod_builds::older().keys())
                            .cloned(),
                    );
                    // And only the content mods without code: one with WebAssembly can't run
                    // in an iPhone app (horizon_client::mod_builds::runnable_content).
                    let content = horizon_client::mod_builds::runnable_content();
                    if let Some(content) = content {
                        starling_catalog::only_content_mods(content.keys().cloned());
                    }
                    // Each of them installs in the version CI checked, not in a newer one the
                    // registry may have by now, which nobody has compiled or opened; one whose
                    // checked version is gone from the registry is not offered at all.
                    starling_catalog::pin_versions(
                        checked
                            .iter()
                            .chain(content.into_iter().flatten())
                            .map(|(id, version)| (id.clone(), version.clone())),
                    );
                }
                // Horizon PE: the Mods shelf comes whole, so its first page is its last.
                let mods = shelf == Shelf::Mods;
                let found = if mods && ask.offset > 0 {
                    Ok(Vec::new())
                } else {
                    let limit = if mods { usize::MAX } else { list::PAGE };
                    let Asked {
                        query,
                        everything,
                        narrow,
                        ..
                    } = &asked;
                    starling_catalog::search_in(
                        shelf,
                        query,
                        *everything,
                        *narrow,
                        ask.offset,
                        limit,
                    )
                    .map_err(|e| search_failed(&e))
                };
                let named = found.map(|mut found| {
                    if mods {
                        found.iter_mut().for_each(name_mod);
                    }
                    found
                });
                let mut shared = worker.lock().unwrap_or_else(PoisonError::into_inner);
                // An answer for a shelf the player has left since changes nothing of this one's.
                if shared.feed.answer(ask, named) {
                    shared.rows_changed(mods);
                }
            });
        if let Err(e) = started {
            shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .feed
                .answer(
                    ask,
                    Err(search_failed(&format!("The search didn't start: {e}"))),
                );
        }
    }

    /// How far down the list (or the page open over it) and the categories can be scrolled.
    fn catalog_ends(&self) -> [f32; 2] {
        let card = &self.catalog;
        // Nothing is anywhere before the screen was first drawn.
        let Some(layout) = card.layout.get() else {
            return [0.0; 2];
        };
        let shared = card.shared.lock().unwrap_or_else(PoisonError::into_inner);
        let list = if card.page.is_some() {
            // Horizon PE: an open page is what scrolls, as tall as it was last drawn.
            card.page_h.get() - layout.page()[3]
        } else {
            layout.content_h(card.count(&shared)) - layout.list()[3]
        };
        let side: Vec<_> = side_rows(card, &shared)
            .iter()
            .map(|(row, _)| *row)
            .collect();
        [list, view::side_h(&side) - layout.side()[3]]
    }

    /// Asks for the pictures of the rows that show and the next few, a few at a time, each on its
    /// own thread; once many are kept, the ones far from the rows that show go.
    fn catalog_pictures(&mut self) {
        let home = Self::game_dir();
        let card = &self.catalog;
        let Some(layout) = card.layout.get() else {
            return;
        };
        let ahead = layout.below() + 2.0 * view::CARD_H;
        let cards = |count| layout.shown(card.list.offset(), ahead, count);
        let wanted: Vec<(String, PictureSource)> = if let Some(page) = &card.page {
            // Horizon PE: an open page shows its project's picture and no other.
            let icon = page.project.icon.clone();
            icon.map(|url| (url.clone(), PictureSource::Url(url)))
                .into_iter()
                .collect()
        } else if card.pick == Pick::Installed {
            let rows = shown_local(card);
            cards(rows.len())
                .filter_map(|at| local_picture(&card.local[rows[at]], &home))
                .collect()
        } else {
            let shared = card.shared.lock().unwrap_or_else(PoisonError::into_inner);
            let rows = &shown(card, &shared).rows;
            cards(rows.len())
                .filter_map(|at| {
                    let url = shared.feed.rows()[rows[at]].icon.clone()?;
                    Some((url.clone(), PictureSource::Url(url)))
                })
                .collect()
        };
        let mut shared = card.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if shared.pictures.len() > PICTURES_KEPT {
            let keep: HashSet<&str> = wanted.iter().map(|(k, _)| k.as_str()).collect();
            shared
                .pictures
                .retain(|k, p| keep.contains(k.as_str()) || matches!(p, Picture::Loading));
        }
        for (key, source) in wanted {
            if shared.fetching >= PICTURES_AT_ONCE {
                break;
            }
            if shared.pictures.contains_key(&key) {
                continue;
            }
            shared.pictures.insert(key.clone(), Picture::Loading);
            shared.fetching += 1;
            let worker = card.shared.clone();
            let home = home.clone();
            let named = key.clone();
            let started = std::thread::Builder::new()
                .name("catalog picture".into())
                .spawn(move || {
                    let got = read_picture(&home, &source);
                    let mut s = worker.lock().unwrap_or_else(PoisonError::into_inner);
                    s.fetching = s.fetching.saturating_sub(1);
                    let picture = got.map_or(Picture::Missing, |p| Picture::Ready(Arc::new(p)));
                    s.pictures.insert(named, picture);
                });
            if started.is_err() {
                shared.fetching = shared.fetching.saturating_sub(1);
                shared.pictures.insert(key, Picture::Missing);
            }
        }
    }

    /// While the screen is open: what a finger threw glides on, everything stays inside its ends,
    /// and the list's next page is asked for once the end is near.
    fn catalog_keep_up(&mut self) {
        let [most, side_most] = self.catalog_ends();
        let now = Instant::now();
        let card = &mut self.catalog;
        card.side.step(side_most, now);
        // Horizon PE: an open page keeps inside its own ends, and the list waits under it.
        if let Some(page) = card.page.as_mut() {
            page.scroll.step(most, now);
            return;
        }
        card.list.step(most, now);
        if card.pick == Pick::Installed || card.list.offset() + NEAR_END < most {
            return;
        }
        let ask = card
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .feed
            .next();
        if let Some(ask) = ask {
            self.catalog_ask(ask);
        }
    }

    /// What came since the last frame: a pause in the typing, the keyboard put away, an install
    /// that ended (it goes on with the screen closed).
    pub(super) fn poll_catalog(&mut self) {
        if self.catalog.typing && self.keyboard_put_away("catalog") {
            self.catalog.typing = false;
        }
        // Horizon PE: a new list would take the open page's row from under it.
        if self.catalog.page.is_none()
            && self
                .catalog
                .typed_at
                .is_some_and(|at| at.elapsed() >= TYPING_PAUSE)
        {
            self.catalog.typed_at = None;
            self.catalog.notice = None;
            self.catalog_search();
        }
        if self.catalog.shown {
            self.catalog_keep_up();
            self.catalog_pictures();
        }
        self.catalog_check_files();
        let finished = self
            .catalog
            .shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .finished
            .take();
        let Some((title, result)) = finished else {
            return;
        };
        self.catalog.notice = Some(match result {
            Ok(done) => {
                match done {
                    Done::NativeMod => {
                        self.list_new_native_mods();
                        // Horizon PE (iOS): the Mods page opens when the screen closes.
                        #[cfg(target_os = "ios")]
                        {
                            self.catalog.native_added = true;
                        }
                    }
                    Done::ShaderPack => {
                        self.settings.shader_packs =
                            horizon_client::shader_pack_list::scan(&Self::shader_packs_dir());
                    }
                    // The Resource Packs page lists what was read when Options opened, and its
                    // folder watcher only sees what changes with the page open. A selection
                    // made on the page and not yet applied stays.
                    Done::ResourcePack => {
                        let infos = self.resource_pack_infos();
                        self.ui.options.update_pack_infos(infos);
                    }
                    // The Mods page lists what was found when the game started.
                    Done::ContentMod => self.refresh_mods_page(None),
                }
                self.refresh_installed();
                (done_notice(done, &title), false)
            }
            Err(e) => (install_failed(&title, &e), true),
        });
    }

    fn catalog_install(&mut self, index: usize) {
        let card = &mut self.catalog;
        let shared = card.shared.clone();
        let worker = shared.clone();
        let project = {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            if s.installing.is_some() {
                return;
            }
            let Some(project) = s.feed.rows().get(index).cloned() else {
                return;
            };
            s.installing = Some(project.title.clone());
            s.line = project.title.clone();
            s.fraction = 0.0;
            project
        };
        card.notice = None;
        let everything = card.everything;
        let home = Self::game_dir();
        let title = project.title.clone();
        let started = std::thread::Builder::new()
            .name("catalog install".into())
            .spawn(move || {
                let progress = |line: &str, fraction: f32| {
                    let mut s = worker.lock().unwrap_or_else(PoisonError::into_inner);
                    line.clone_into(&mut s.line);
                    s.fraction = fraction;
                };
                // However it ends, the screen stops saying Installing: nothing else can install
                // while it does.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    starling_catalog::install(&project, everything, &home, &progress)
                }))
                .unwrap_or_else(|_| Err(format!("Installing {} stopped.", project.title)));
                let mut s = worker.lock().unwrap_or_else(PoisonError::into_inner);
                s.installing = None;
                s.finished = Some((project.title, result));
            });
        if let Err(e) = started {
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.installing = None;
            let why = format!("Installing {title} didn't start: {e}");
            s.finished = Some((title, Err(why)));
        }
    }

    /// The screen, over everything else while it is open.
    pub(super) fn draw_catalog(&self, batch: &mut HudBatch) {
        if !self.catalog.shown {
            return;
        }
        // Horizon PE: letters and pictures share one region of the atlas. When it ran out of room
        // on the way, what was drawn before that has other pixels now: the screen is drawn again.
        let atlas = &self.gui.atlas;
        let (first, generation) = (batch.vertices.len(), ui_generation(atlas));
        self.draw_catalog_once(batch);
        if ui_generation(atlas) != generation {
            batch.vertices.truncate(first);
            self.draw_catalog_once(batch);
        }
    }

    /// Horizon PE: where everything stands in a frame like `batch`: clear of the notch, with
    /// room under the list while something is said there.
    fn catalog_layout(&self, batch: &HudBatch, said: bool) -> Layout {
        let card = &self.catalog;
        let pixels = [batch.width, batch.height].map(|side| side * batch.scale);
        let units = view::density(pixels[0], pixels[1]);
        let size = pixels.map(|side| side / units);
        let mut insets = super::hud_room::menu_margins(batch, &self.settings, false)
            .map(|side| side * batch.scale / units);
        if cfg!(target_os = "android") && card.typing {
            insets[2] += size[0] * NAV_BAR_SHARE;
        }
        Layout::new(size, insets, said)
    }

    fn draw_catalog_once(&self, batch: &mut HudBatch) {
        let card = &self.catalog;
        let atlas = &self.gui.atlas;
        let shared = card.shared.lock().unwrap_or_else(PoisonError::into_inner);
        let said = shared.installing.is_some() || card.notice.is_some();
        let layout = self.catalog_layout(batch, said);
        card.layout.set(Some(layout));
        let mut drawn = Vec::new();
        let mut pictures = Vec::new();
        let off = (-1.0, -1.0);
        let [w, h] = layout.size;

        let mut ui = Ui::new(atlas, batch, off);
        view::fit(&mut ui);
        ui.fill(0.0, 0.0, w, h, color::bg());
        if let Some(page) = &card.page {
            draw_page(&mut ui, card, &shared, page, &layout, &mut pictures);
        } else {
            let rows = side_rows(card, &shared);
            let side: Vec<_> = rows.iter().map(|(row, _)| *row).collect();
            for (at, rect) in view::draw_side(&mut ui, &layout, &side, card.side.offset()) {
                drawn.extend(rows[at].1.map(|act| (rect, act)));
            }
            if card.pick == Pick::Installed {
                draw_local_list(&mut ui, card, &shared, &layout, &mut drawn, &mut pictures);
            } else {
                draw_list(&mut ui, card, &shared, &layout, &mut drawn, &mut pictures);
            }
        }
        ui.finish();

        // The cards' pictures, in the list's band: Horizon Android's toolkit draws images, in the
        // same units and the same atlas space as this screen's.
        let mut art = art::Ui::new(atlas, batch, off);
        view::fit_art(&mut art);
        let top = if card.page.is_some() {
            layout.page()[1]
        } else {
            layout.list()[1]
        };
        art.set_clip(Some([0.0, top, w, h - top]));
        for (key, [x, y, pw, ph]) in &pictures {
            let Some(Picture::Ready(pixels)) = shared.pictures.get(key) else {
                continue;
            };
            let (iw, ih, rgba) = &**pixels;
            // Fitted in its square, its shape kept.
            let scale = (pw / *iw as f32).min(ph / *ih as f32);
            let (dw, dh) = (*iw as f32 * scale, *ih as f32 * scale);
            let (x, y) = (x + (pw - dw) / 2.0, y + (ph - dh) / 2.0);
            art.image(key, *iw, *ih, rgba, x, y, dw, dh);
        }
        art.finish();

        // What the cards and the categories go under.
        let mut ui = Ui::new(atlas, batch, off);
        view::fit(&mut ui);
        let mut head = view::Head::default();
        let mut page_head = view::PageHead::default();
        if let Some(page) = &card.page {
            let state = state_of(card, &shared, &page.project);
            let (said, button, act) = match state {
                RowState::Installed => {
                    let remove = Some(Act::Remove(page.index));
                    ("Installed", CardButton::Plain("Remove"), remove)
                }
                _ => {
                    let (button, act) = button_of(state, page.index);
                    ("", button, act)
                }
            };
            let title = &page.project.title;
            page_head = view::draw_page_head(&mut ui, &layout, title, said, button);
            drawn.push((page_head.back, Act::Back));
            drawn.extend(page_head.button.zip(act));
            let scrolled = page.scroll.offset();
            view::draw_thumb(&mut ui, layout.page(), card.page_h.get(), scrolled);
        } else {
            self.draw_catalog_head(&mut ui, &shared, &layout, &mut head, &mut drawn);
            let content = layout.content_h(card.count(&shared));
            view::draw_thumb(&mut ui, layout.list(), content, card.list.offset());
        }
        let foot = self.draw_catalog_foot(&mut ui, &shared, &layout, &mut drawn);
        ui.finish();

        let mut art = art::Ui::new(atlas, batch, off);
        view::fit_art(&mut art);
        if card.page.is_some() {
            view::draw_page_icons(&mut art, &page_head);
        } else {
            view::draw_head_icons(&mut art, &head);
        }
        view::draw_foot_icons(&mut art, &foot);
        art.finish();

        if card.removing.is_some() || card.removing_local.is_some() {
            let title = match (&card.removing, &card.removing_local) {
                (Some(project), _) => &project.title,
                (None, Some(item)) => &item.title,
                (None, None) => "",
            };
            let mut ui = Ui::new(atlas, batch, off);
            view::fit(&mut ui);
            draw_confirm(&mut ui, title, &card.removing_note, &mut drawn);
            ui.finish();
        }
        *card.buttons.borrow_mut() = drawn;
    }

    /// The bar along the top, and the line over the list.
    fn draw_catalog_head(
        &self,
        ui: &mut Ui<'_>,
        shared: &Shared,
        layout: &Layout,
        head: &mut view::Head,
        drawn: &mut Vec<([f32; 4], Act)>,
    ) {
        let card = &self.catalog;
        let open = SHELVES.iter().position(|(shelf, _)| *shelf == card.shelf);
        let search = view::Search {
            text: &card.query,
            hint: match (card.pick, card.shelf) {
                (Pick::Installed, _) => "Search what's installed",
                (_, Shelf::Mods) => "Search all mods",
                (_, Shelf::ResourcePacks) => "Search resource packs",
                (_, Shelf::ShaderPacks) => "Search shader packs",
            },
            typing: card.typing,
        };
        let names = SHELVES.map(|(_, name)| name);
        *head = view::draw_head(ui, layout, &names, open.unwrap_or_default(), search);
        for (rect, (shelf, _)) in head.shelves.iter().zip(SHELVES) {
            drawn.push((*rect, Act::Shelf(shelf)));
        }
        // The cross is found before the box it stands in.
        drawn.extend(head.clear.map(|rect| (rect, Act::Clear)));
        drawn.push((head.search, Act::Search));
        drawn.push((head.close, Act::Close));

        let choices = choices(card);
        let words: Vec<_> = choices.iter().map(|(name, on, _)| (*name, *on)).collect();
        let (title, note) = heading(card, shared);
        let rects = view::draw_sub(ui, layout, &title, &note, &words);
        for (rect, (_, _, act)) in rects.into_iter().zip(choices) {
            drawn.push((rect, act));
        }
    }

    /// What an install or a removal says, under the list.
    fn draw_catalog_foot(
        &self,
        ui: &mut Ui<'_>,
        shared: &Shared,
        layout: &Layout,
        drawn: &mut Vec<([f32; 4], Act)>,
    ) -> view::FootParts {
        let card = &self.catalog;
        // Horizon PE (iOS): a native mod waits for its build: closing the screen opens the Mods
        // page, whose top has it.
        #[cfg(target_os = "ios")]
        let next = card.native_added.then_some("Build now");
        #[cfg(not(target_os = "ios"))]
        let next = None;
        let foot = if shared.installing.is_some() {
            Foot::Progress {
                line: &shared.line,
                done: shared.fraction,
            }
        } else if let Some((text, failed)) = &card.notice {
            Foot::Said {
                text,
                failed: *failed,
                next: next.filter(|_| !failed),
            }
        } else {
            return view::FootParts::default();
        };
        let parts = view::draw_foot(ui, layout, card.page.is_some(), foot);
        drawn.extend(parts.next.map(|rect| (rect, Act::Close)));
        drawn.extend(parts.dismiss.map(|rect| (rect, Act::Dismiss)));
        parts
    }

    /// Horizon PE: a wheel (a mouse's, or the virtual mouse's two fingers) scrolls the list,
    /// or the page open over it, as a finger's drag does. False while the catalog is shut.
    #[cfg(target_os = "ios")]
    pub(super) fn catalog_wheel(&mut self, delta: &winit::event::MouseScrollDelta) -> bool {
        if !self.catalog.shown {
            return false;
        }
        let [w, h] = self.touch_size();
        let d = view::density(w as f32, h as f32);
        let down = match delta {
            winit::event::MouseScrollDelta::LineDelta(_, y) => -y * 40.0,
            winit::event::MouseScrollDelta::PixelDelta(p) => -(p.y as f32) / d,
        };
        let [most, side_most] = self.catalog_ends();
        // Horizon PE: beside the list the wheel turns the categories.
        let scale = self.interface_batch([w, h]).scale;
        let x = self.interface_window_point(self.cursor, scale).x as f32 / d;
        let card = &mut self.catalog;
        let beside = |layout: Layout| x < layout.list()[0];
        match card.page.as_mut() {
            Some(page) => page.scroll.turn(down, most),
            None if card.layout.get().is_some_and(beside) => card.side.turn(down, side_most),
            None => card.list.turn(down, most),
        }
        true
    }

    /// While the screen is open it takes every touch. A finger that moves scrolls the list; one
    /// that lifts where it came down acts on the button there.
    pub(super) fn catalog_touch(&mut self, touch: &Touch) -> bool {
        if !self.catalog.shown {
            return false;
        }
        let Some(layout) = self.catalog.layout.get() else {
            return true;
        };
        let [w, h] = self.touch_size();
        let d = view::density(w as f32, h as f32);
        let at = [touch.location.x as f32 / d, touch.location.y as f32 / d];
        let [most, side_most] = self.catalog_ends();
        let now = Instant::now();
        let card = &mut self.catalog;
        let asking = card.removing.is_some() || card.removing_local.is_some();
        let within = |[x, y, w, h]: [f32; 4]| {
            !asking && at[0] >= x && at[0] < x + w && at[1] >= y && at[1] < y + h
        };
        // Horizon PE: a finger scrolls what it came down on: an open page, else the categories or
        // the list.
        let tapped = match (touch.phase, card.page.as_mut()) {
            (TouchPhase::Started, Some(page)) => {
                page.scroll.press(touch.id, at, within(layout.page()));
                None
            }
            (TouchPhase::Started, None) if within(layout.side()) => {
                card.side.press(touch.id, at, true);
                None
            }
            (TouchPhase::Started, None) => {
                card.list.press(touch.id, at, within(layout.list()));
                None
            }
            (TouchPhase::Moved, Some(page)) => {
                page.scroll.moved(touch.id, at, most, now);
                None
            }
            (TouchPhase::Moved, None) => {
                let side = card.side.moved(touch.id, at, side_most, now);
                if card.list.moved(touch.id, at, most, now) || side {
                    // The keyboard covers half of what the player is looking through.
                    card.typing = false;
                }
                None
            }
            (TouchPhase::Ended, Some(page)) => page.scroll.lift(touch.id, at, most, now),
            (TouchPhase::Ended, None) => (card.side.lift(touch.id, at, side_most, now))
                .or_else(|| card.list.lift(touch.id, at, most, now)),
            (TouchPhase::Cancelled, page) => {
                card.side.cancel(touch.id);
                card.list.cancel(touch.id);
                if let Some(page) = page {
                    page.scroll.cancel(touch.id);
                }
                None
            }
        };
        let Some(at) = tapped else {
            return true;
        };
        let act = card
            .buttons
            .borrow()
            .iter()
            .find(|(r, _)| {
                at[0] >= r[0] && at[0] <= r[0] + r[2] && at[1] >= r[1] && at[1] <= r[1] + r[3]
            })
            .map(|(_, act)| *act);
        // A tap anywhere else leaves the search box; what was typed still runs.
        if !matches!(act, Some(Act::Search | Act::Clear)) {
            card.typing = false;
        }
        let Some(act) = act else {
            return true;
        };
        match act {
            Act::Close => {
                card.shown = false;
                #[cfg(target_os = "ios")]
                self.catalog_closed();
            }
            Act::Shelf(shelf) => {
                card.shelf = shelf;
                card.typed_at = None;
                card.notice = None;
                card.pick = Pick::All;
                card.kinds = Kinds::All;
                card.side.reset();
                self.catalog_search();
            }
            Act::Search => card.typing = true,
            Act::Clear => {
                card.query.clear();
                card.typed_at = None;
                self.catalog_search();
            }
            Act::Everything => {
                card.everything = !card.everything;
                self.catalog_search();
            }
            Act::Retry => {
                let ask = card
                    .shared
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .feed
                    .retry();
                if let Some(ask) = ask {
                    self.catalog_ask(ask);
                }
            }
            Act::Install(index) => self.catalog_install(index),
            Act::Remove(index) => self.catalog_ask_remove(index),
            Act::ConfirmRemove => {
                if let Some(project) = card.removing.take() {
                    self.catalog_remove(project);
                } else if let Some(item) = card.removing_local.take() {
                    self.remove_local(item);
                }
            }
            Act::CancelRemove => {
                card.removing = None;
                card.removing_local = None;
            }
            Act::Pick(pick) => {
                card.pick = pick;
                if pick == Pick::All {
                    card.kinds = Kinds::All;
                }
                card.typed_at = None;
                self.catalog_search();
            }
            Act::Sort(sort) => {
                card.sort = sort;
                card.list.reset();
            }
            Act::PackSort(sort) => {
                card.pack_sort = sort;
                self.catalog_search();
            }
            Act::ShowAll => {
                card.pick = Pick::All;
                card.kinds = Kinds::All;
                self.catalog_search();
            }
            Act::Dismiss => card.notice = None,
            Act::RemoveLocal(index) => {
                let item = card.local.get(index).cloned();
                let native_id = item
                    .as_ref()
                    .filter(|i| i.native)
                    .and_then(|i| i.mod_id.as_deref());
                card.removing_note = removal_note(native_id);
                card.removing_local = item;
            }
            Act::TurnOff(index) => {
                if let Some(item) = card.local.get(index).cloned() {
                    self.turn_off_local(&item);
                }
            }
            Act::Kinds(kinds) => {
                card.kinds = if card.kinds == kinds {
                    Kinds::All
                } else {
                    kinds
                };
                if card.pick == Pick::Installed {
                    card.pick = Pick::All;
                }
                self.catalog_search();
            }
            Act::Details(index) => self.catalog_open_page(index),
            Act::Back => card.page = None,
        }
        true
    }
}
