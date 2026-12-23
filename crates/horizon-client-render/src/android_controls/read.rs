//! Reading a layout file someone else made (issue 43): what is plain to put right is put right,
//! and for the rest it says why the game can't use the file, which was left out of the list
//! without a word.
use super::{ControlStyle, CustomButton, Settings, layout::Placement};
use serde_json::{Map, Value};

/// A layout file is a few hundred kilobytes at the most.
const MOST_BYTES: u64 = 8 * 1024 * 1024;

/// The settings in a layout file, or why it has none. A byte-order mark is dropped first: Notepad
/// and some chat apps write one, and `serde_json` takes a file with one for no JSON at all.
pub(super) fn read(bytes: &[u8]) -> Result<Settings, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if let Ok(settings) = serde_json::from_slice(bytes) {
        return Ok(settings);
    }
    let mut file = match serde_json::from_slice(bytes) {
        Ok(Value::Object(file)) => file,
        Ok(_) => return Err("This is not a controls layout.".into()),
        Err(e) => return Err(format!("The file is damaged or not complete ({e}).")),
    };
    mend(&mut file);
    if let Ok(settings) = serde_json::from_value(Value::Object(file.clone())) {
        return Ok(settings);
    }
    Err(why(file))
}

/// Puts right what a file from another tool gets wrong with only one thing it can mean.
fn mend(file: &mut Map<String, Value>) {
    let alone = |key: &str, value: &Value| {
        let one = Map::from_iter([(key.to_owned(), value.clone())]);
        serde_json::from_value::<Settings>(Value::Object(one))
    };
    if let Some(layouts) = file.get_mut("layouts")
        && alone("layouts", layouts).is_err()
    {
        *layouts = three_layouts(layouts);
    }
    // Which built-in buttons show: the game's own choice in place of a list it can't read.
    if (file.get("button_visibility")).is_some_and(|v| alone("button_visibility", v).is_err()) {
        file.remove("button_visibility");
    }
    // A button's place in each of the three modes: one alone is its place in all of them.
    for button in (file.get_mut("custom_buttons"))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if let Some(places) = button.get_mut("layouts").and_then(Value::as_array_mut)
            && let Some(first) = places.first().cloned()
        {
            places.resize(3, first);
        }
    }
}

/// The built-in controls' places in the three modes, from a list of another shape: each control
/// it places is where it says, and the rest where the game puts them. A lone row of three is the
/// joystick's place in each mode, as a custom button's list is; any other lone row is for all
/// three.
fn three_layouts(given: &Value) -> Value {
    let place = |v: &Value| serde_json::from_value::<Placement>(v.clone()).ok();
    let rows: Vec<Vec<Option<Placement>>> = (given.as_array().into_iter().flatten())
        .map(|row| row.as_array().into_iter().flatten().map(place).collect())
        .collect();
    let mut layouts = Settings::default().layouts;
    for (mode, out) in layouts.iter_mut().enumerate() {
        let row = match &rows[..] {
            [row] if row.len() == 3 => &row[mode..=mode],
            [row] => &row[..],
            _ => rows.get(mode).map_or(&[][..], |row| &row[..]),
        };
        for (out, given) in out.iter_mut().zip(row) {
            *out = given.unwrap_or(*out);
        }
    }
    serde_json::to_value(layouts).unwrap_or_default()
}

/// What in `file` the game can't read: the button, or the setting.
fn why(mut file: Map<String, Value>) -> String {
    if let Some(Value::Array(buttons)) = file.get("custom_buttons") {
        for (i, button) in buttons.iter().enumerate() {
            if let Err(e) = serde_json::from_value::<CustomButton>(button.clone()) {
                return format!("Custom button {} can't be read: {e}.", i + 1);
            }
        }
    }
    for (key, value) in std::mem::take(&mut file) {
        let one = Map::from_iter([(key.clone(), value)]);
        if let Err(e) = serde_json::from_value::<Settings>(Value::Object(one)) {
            return format!("\"{key}\" can't be read: {e}.");
        }
    }
    "The file can't be read.".into()
}

/// A file in the Controls folders that is in no list of layouts, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub file: String,
    pub why: String,
}

impl Settings {
    /// The files `list_presets` leaves out for `style`, by name, each with the reason: those in
    /// its own folder, and those put in the Controls folder itself. Called after it, which moves
    /// what is only in the wrong folder.
    pub fn skipped_presets(game_home: &std::path::Path, style: ControlStyle) -> Vec<Skipped> {
        let own = Self::system_dir(game_home, style);
        let mut out = Vec::new();
        for (dir, is_own) in [(own.clone(), true), (game_home.join("controls"), false)] {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                let lower = file.to_lowercase();
                if file.starts_with('.')
                    || !lower.contains(".json")
                    || !entry.file_type().is_ok_and(|t| t.is_file())
                {
                    continue;
                }
                let why = if let Some(stem) = file.strip_suffix(".json") {
                    let id = Self::sanitize_profile_name(stem);
                    if is_own && id == "default" {
                        continue;
                    }
                    match read_file(&entry.path()) {
                        Err(why) => Some(why),
                        // One for the other style is in that style's list.
                        Ok(read) if read.control_style != style && !is_own => None,
                        Ok(_) if id == "default" => {
                            Some("\"default\" is the game's own layout: rename the file.".into())
                        }
                        Ok(_) if !is_own || id != stem => {
                            Some("Another layout has this name: rename the file.".into())
                        }
                        Ok(_) => None,
                    }
                } else {
                    Some("The file's name has to end in .json.".into())
                };
                out.extend(why.map(|why| Skipped { file, why }));
            }
        }
        out.sort_by_key(|s| s.file.to_lowercase());
        out
    }
}

fn read_file(path: &std::path::Path) -> Result<Settings, String> {
    let bytes = match std::fs::metadata(path) {
        Ok(m) if m.len() > MOST_BYTES => return Err("The file is too big for a layout.".into()),
        _ => std::fs::read(path).map_err(|e| format!("The file can't be opened ({e})."))?,
    };
    read(&bytes)
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
