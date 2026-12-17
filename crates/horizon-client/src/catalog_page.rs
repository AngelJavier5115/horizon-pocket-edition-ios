//! Horizon PE: a catalog project's description as lines of plain text.
//!
//! The sources write Markdown (the registry's `description`, Modrinth's body). The catalog's
//! screen on a phone draws text and nothing else, so this keeps the words and their shape
//! (headings, paragraphs, list items) and drops the marks, the pictures and the HTML.
//!
//! And what a project's row says where its button is ([`row_state`]), and the colours of the
//! tag that names its kind ([`tag_colours`]).

/// What a row of the catalog's list, and its page's head, says where its button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// It is being installed now.
    Installing,
    /// Its file is in the game folder: it says Installed, and Remove is offered.
    Installed,
    /// A native mod compiled into this app (iOS) with no file in the game folder: it says
    /// Installed too, and there is nothing to remove.
    BuiltIn,
    /// It can be installed.
    Install,
}

/// Horizon PE: the kind of mod a tag on the Mods shelf names, on a row and on its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagKind {
    /// Blocks, items and recipes, installed and done.
    Content,
    /// A native mod, built into the app.
    Native,
    /// An older-format mod a build takes in about 5 minutes.
    Older,
    /// An older-format mod that needs the whole game built (30 to 60 minutes).
    OlderFull,
}

/// A tag's plate and ink, as the UI's colours. Dark ink on every plate, as each plate is light:
/// white on them (the older-mod and content tags until 1.1.2's tests) could hardly be read, the
/// older-mod one least. Every pair keeps its words readable, a contrast of 4.5 or more (WCAG's
/// rule for text): tested.
pub fn tag_colours(kind: TagKind) -> (u32, u32) {
    use crate::ui_theme::color;
    let plate = match kind {
        TagKind::Content => color::SUCCESS,
        TagKind::Native => color::ACCENT,
        TagKind::Older => color::MUTED,
        TagKind::OlderFull => color::DANGER,
    };
    (plate, color::ON_ACCENT)
}

/// A row's state. `on_shelf`: its file is in the game folder. `compiled_in`: it is a native mod
/// this app was built with. Either way the row says Installed: nobody is offered again what
/// the app already has.
pub fn row_state(installing: bool, on_shelf: bool, compiled_in: bool) -> RowState {
    if installing {
        RowState::Installing
    } else if on_shelf {
        RowState::Installed
    } else if compiled_in {
        RowState::BuiltIn
    } else {
        RowState::Install
    }
}

/// How far a mod is from done, by its own description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// Its author says that nothing of it shows in the game yet.
    NoEffect,
    /// Its author lists parts that are not made yet.
    Parts,
}

impl Unfinished {
    /// What the mod's page says above its description.
    pub fn note(self) -> &'static str {
        match self {
            Self::NoEffect => {
                "Its author says this mod has no effect in the game yet. Building it into your \
                 app changes nothing you can see or hear."
            }
            Self::Parts => {
                "Its author says parts of this mod are not made yet. Read what is missing in \
                 its description below before you build it."
            }
        }
    }
}

/// Whether a mod's own description says it is unfinished. Many of the catalog's mods are the
/// first parts of large ones, and each says which parts are missing under a heading of its own
/// ("Not yet ported", "Deviations and gaps", "Degradations", a ticked list with boxes left
/// empty); a few say that nothing calls their code yet. A player who builds one and sees nothing
/// change is told so before, in the author's own words below the note.
pub fn unfinished(description: &str) -> Option<Unfinished> {
    let text = description.to_lowercase();
    // Horizon PE: also a mod that says what it does "does not apply yet" (Continuity: "connected
    // and emissive textures do not apply yet"), which a heading alone said as "parts".
    if text.contains("players see no effect")
        || text.contains("nothing calls")
        || text.contains("do not apply yet")
        || text.contains("does not apply yet")
    {
        return Some(Unfinished::NoEffect);
    }
    let heads = [
        "not yet ported",
        "not ported yet",
        "deviations and gaps",
        "degradations",
        "tracked gap",
    ];
    let parts = text.lines().any(|line| {
        let line = line.trim_start_matches(|c: char| c == '#' || c == '*' || c.is_whitespace());
        heads.iter().any(|head| line.starts_with(head)) || line.starts_with("- [ ]")
    });
    parts.then_some(Unfinished::Parts)
}

/// A description's lines with the note of an unfinished mod above them.
pub fn noted_lines(description: &str) -> Vec<Line> {
    let mut out = Vec::new();
    if let Some(unfinished) = unfinished(description) {
        out.push(Line::Heading("Unfinished".to_owned()));
        out.push(Line::Text(unfinished.note().to_owned()));
        out.push(Line::Gap);
    }
    out.extend(lines(description));
    out
}

/// One block of a description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Heading(String),
    Text(String),
    /// A list's item.
    Item(String),
    /// The space between two blocks.
    Gap,
}

/// `[label](target)` or `[label][reference]` whose `[` is at `open`: the label, and where the
/// text goes on after it.
fn link(chars: &[char], open: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    let mut close = None;
    for (i, c) in chars.iter().enumerate().skip(open) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let label: String = chars[open + 1..close].iter().collect();
    let (opening, closing) = match chars.get(close + 1)? {
        '(' => ('(', ')'),
        '[' => ('[', ']'),
        _ => return None,
    };
    let mut depth = 0;
    for (i, c) in chars.iter().enumerate().skip(close + 1) {
        if *c == opening {
            depth += 1;
        } else if *c == closing {
            depth -= 1;
            if depth == 0 {
                return Some((label, i + 1));
            }
        }
    }
    None
}

/// Where the HTML tag whose `<` is at `open` ends, if that is one (`<br>`, `</p>`, `<img ...>`).
fn tag_end(chars: &[char], open: usize) -> Option<usize> {
    let first = *chars.get(open + 1)?;
    if !(first.is_ascii_alphabetic() || first == '/' || first == '!') {
        return None;
    }
    let close = chars.iter().skip(open).position(|c| *c == '>')?;
    Some(open + close + 1)
}

/// The words of `text` without Markdown's marks: a link is its label, an image and a tag are
/// nothing, and the stars, backticks and doubled underscores of emphasis go.
fn inline(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '!'
            && chars.get(i + 1) == Some(&'[')
            && let Some((_, after)) = link(&chars, i + 1)
        {
            i = after;
            continue;
        }
        if c == '['
            && let Some((label, after)) = link(&chars, i)
        {
            out.push_str(&inline(&label));
            i = after;
            continue;
        }
        if c == '<'
            && let Some(after) = tag_end(&chars, i)
        {
            i = after;
            continue;
        }
        let doubled = chars.get(i + 1) == Some(&c) || (i > 0 && chars[i - 1] == c);
        match c {
            '*' | '`' => {}
            '_' | '~' if doubled => {}
            _ => out.push(c),
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A heading's words, when `line` is one (`## Words`).
fn heading(line: &str) -> Option<&str> {
    let words = line.trim_start_matches('#');
    let marks = line.len() - words.len();
    ((1..=6).contains(&marks) && words.starts_with(' '))
        .then(|| words.trim().trim_end_matches('#').trim_end())
}

/// A list item's words, when `line` starts one (`- words`, `3. words`).
fn list_item(line: &str) -> Option<&str> {
    for mark in ["- ", "* ", "+ "] {
        if let Some(words) = line.strip_prefix(mark) {
            return Some(words.trim_start());
        }
    }
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if number.len() == line.len() {
        return None;
    }
    number
        .strip_prefix(". ")
        .or_else(|| number.strip_prefix(") "))
        .map(str::trim_start)
}

/// A line that only draws a rule (`---`), or a table's line under its head (`|---|:--|`).
fn rule(line: &str) -> bool {
    let marks = line.chars().filter(|c| "-*_".contains(*c)).count();
    marks >= 3 && line.chars().all(|c| "-*_|: ".contains(c))
}

/// What is gathered of the block being read.
#[derive(Default)]
struct Block {
    text: String,
    item: bool,
}

fn gap(out: &mut Vec<Line>) {
    if out.last().is_some_and(|last| *last != Line::Gap) {
        out.push(Line::Gap);
    }
}

fn flush(block: &mut Block, out: &mut Vec<Line>) {
    let Block { text, item } = std::mem::take(block);
    let raw = text.trim();
    let words = inline(raw);
    if words.is_empty() {
        return;
    }
    // A paragraph that is one bold phrase is a heading in all but name.
    let bold = raw.len() > 4
        && raw.starts_with("**")
        && raw.ends_with("**")
        && !raw[2..raw.len() - 2].contains("**");
    out.push(if item {
        Line::Item(words)
    } else if bold {
        Line::Heading(words)
    } else {
        Line::Text(words)
    });
}

/// `markdown` as the blocks to draw, one after the other.
pub fn lines(markdown: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut block = Block::default();
    let mut fenced = false;
    for raw in markdown.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            flush(&mut block, &mut out);
            fenced = !fenced;
            continue;
        }
        if fenced {
            // Code is shown as it is written.
            if !line.is_empty() {
                out.push(Line::Text(raw.trim_end().to_owned()));
            }
            continue;
        }
        if line.is_empty() || rule(line) {
            flush(&mut block, &mut out);
            // The line under a table's head parts nothing.
            if !line.contains('|') {
                gap(&mut out);
            }
        } else if let Some(words) = heading(line) {
            flush(&mut block, &mut out);
            gap(&mut out);
            let words = inline(words);
            if !words.is_empty() {
                out.push(Line::Heading(words));
            }
        } else if let Some(words) = list_item(line) {
            flush(&mut block, &mut out);
            block = Block {
                text: words.to_owned(),
                item: true,
            };
        } else if line.starts_with('|') {
            // A table's row: its cells side by side.
            flush(&mut block, &mut out);
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(inline)
                .filter(|cell| !cell.is_empty())
                .collect();
            if !cells.is_empty() {
                out.push(Line::Text(cells.join(" \u{b7} ")));
            }
        } else {
            // The next line of the paragraph or the item being read.
            if !block.text.is_empty() {
                block.text.push(' ');
            }
            block
                .text
                .push_str(line.trim_start_matches('>').trim_start());
        }
    }
    flush(&mut block, &mut out);
    if out.last() == Some(&Line::Gap) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tag_tests {
    use super::{TagKind, tag_colours};

    /// The relative luminance of a UI colour (`0xAABBGGRR`), as WCAG reckons it.
    fn luminance(colour: u32) -> f64 {
        let channel = |shift: u32| {
            let v = f64::from((colour >> shift) & 0xff) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_kinds_tag_can_be_read_on_its_plate() {
        use TagKind::*;
        for kind in [Content, Native, Older, OlderFull] {
            let (plate, ink) = tag_colours(kind);
            let seen = contrast(plate, ink);
            assert!(seen >= 4.5, "{kind:?}: {seen:.2}");
        }
        // White on the older-mod tag's plate, as 1.1.2's first tests had it, could not be read.
        let (plate, _) = tag_colours(Older);
        assert!(contrast(plate, crate::ui_theme::color::WHITE) < 2.0);
        // Each kind has its own plate.
        let plates: std::collections::BTreeSet<u32> = [Content, Native, Older, OlderFull]
            .into_iter()
            .map(|kind| tag_colours(kind).0)
            .collect();
        assert_eq!(plates.len(), 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Line::{Gap, Heading, Item, Text};

    fn text(words: &str) -> Line {
        Text(words.to_owned())
    }
    fn item(words: &str) -> Line {
        Item(words.to_owned())
    }
    fn head(words: &str) -> Line {
        Heading(words.to_owned())
    }

    #[test]
    fn a_registry_description_keeps_its_words_and_shape() {
        let found = lines(
            "A port of [Enhanced](https://m.com/mod/x) 1.8, made by\n\
             [CreativeMD](https://github.com/CreativeMD).\n\
             \n\
             **What it draws**\n\
             \n\
             - **Blood when hurt.** The damage picks\n  the splat.\n\
             - Second\n",
        );
        let wanted = [
            text("A port of Enhanced 1.8, made by CreativeMD."),
            Gap,
            head("What it draws"),
            Gap,
            item("Blood when hurt. The damage picks the splat."),
            item("Second"),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn headings_rules_and_numbered_lists() {
        let found = lines("# Title\n## Sub ##\n1. One\n2) Two\n\n---\nEnd\n\n");
        let wanted = [
            head("Title"),
            Gap,
            head("Sub"),
            item("One"),
            item("Two"),
            Gap,
            text("End"),
        ];
        assert_eq!(found, wanted);
    }

    #[test]
    fn pictures_and_html_are_dropped_and_the_words_stay() {
        let source = "![shot](a.png)\n\n<p align=\"center\">Hi <b>there</b></p> 2 < 3";
        let found = lines(source);
        assert_eq!(found, [text("Hi there 2 < 3")]);
        let found = lines("[![badge](b.svg)](https://x) [Docs][d] [plain]");
        assert_eq!(found, [text("Docs [plain]")]);
    }

    #[test]
    fn emphasis_goes_and_names_with_underscores_stay() {
        let found = lines("use `my_mod_id` and __bold__ *soft* ~~gone~~\n> quoted");
        assert_eq!(found, [text("use my_mod_id and bold soft gone quoted")]);
    }

    #[test]
    fn code_and_tables_are_shown_line_by_line() {
        let source = "```toml\nkey = \"H\"\n```\n| Key | Does |\n|---|---|\n| H | Opens |";
        let found = lines(source);
        let wanted = [
            text("key = \"H\""),
            text("Key \u{b7} Does"),
            text("H \u{b7} Opens"),
        ];
        assert_eq!(found, wanted);
        assert!(lines("").is_empty());
        assert!(lines("\n\n  \n").is_empty());
    }

    #[test]
    fn a_mod_says_it_is_unfinished_in_its_authors_own_words() {
        // The registry's ports, as they are written.
        let port = "A port.\n\n**Implemented so far**\n\n- A.\n\n**Not yet ported**\n\n- x\n";
        assert_eq!(unfinished(port), Some(Unfinished::Parts));
        let gaps = "## Not yet ported / deviations\n- x";
        assert_eq!(unfinished(gaps), Some(Unfinished::Parts));
        let slices = "## Status\n- [x] Slice 1\n- [ ] Slice 2";
        assert_eq!(unfinished(slices), Some(Unfinished::Parts));
        // Sound Physics Remastered's own words.
        let silent = "## Degradations\n- Nothing calls the physics yet, so players see no effect.";
        assert_eq!(unfinished(silent), Some(Unfinished::NoEffect));
        // Continuity's: a tracked gap that leaves everything it does off.
        let wrap = "## Tracked gap\n\nThe quad wrap runs in the model-bake pass, so models bake \
                    un-wrapped and connected/emissive textures do not apply yet.";
        assert_eq!(unfinished(wrap), Some(Unfinished::NoEffect));
        // A finished mod, and words that only sound alike.
        let done = "Hold the key to zoom. Not yet ported to Fabric? It is.";
        assert_eq!(unfinished(done), None);
        let setting = "Higher values would have no effect and are not offered.";
        assert_eq!(unfinished(setting), None);
        assert_eq!(unfinished(""), None);

        let noted = noted_lines(port);
        assert_eq!(noted[0], head("Unfinished"));
        assert_eq!(noted[1], text(Unfinished::Parts.note()));
        assert_eq!(noted[2], Gap);
        assert_eq!(noted[3..], lines(port)[..]);
        assert_eq!(noted_lines(done), lines(done));
    }

    #[test]
    fn a_mod_built_into_the_app_says_installed_and_is_not_offered_again() {
        assert_eq!(row_state(false, false, false), RowState::Install);
        // Compiled into the app, no file in the game folder: Installed, nothing to remove.
        assert_eq!(row_state(false, false, true), RowState::BuiltIn);
        // Its file is here, compiled in or not: Installed, with Remove.
        assert_eq!(row_state(false, true, false), RowState::Installed);
        assert_eq!(row_state(false, true, true), RowState::Installed);
        // While it installs, that is what its row says.
        assert_eq!(row_state(true, false, false), RowState::Installing);
        assert_eq!(row_state(true, false, true), RowState::Installing);
    }
}
