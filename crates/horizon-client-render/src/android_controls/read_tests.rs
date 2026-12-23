use super::*;
use crate::android_controls::{Control, Mode};
use serde_json::json;

fn goy() -> Settings {
    Settings {
        control_style: ControlStyle::GoyControl,
        button_scale: 1.3,
        custom_buttons: vec![CustomButton::new("key.keyboard.8".into(), 0)],
        ..Settings::default()
    }
}
fn file(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut value = serde_json::to_value(goy()).unwrap();
    change(&mut value);
    serde_json::to_vec(&value).unwrap()
}

/// Issue 43's two files: made from another launcher's layout, their `layouts` was one row with
/// the joystick's place in each mode.
#[test]
fn a_row_with_only_the_joystick_in_each_mode_is_read() {
    let mut stick = Placement::new(0.166, 0.438, 0.374);
    stick.opacity = 0.44;
    let bytes = file(|f| {
        f["layouts"] = json!([[stick, stick, stick]]);
        f.as_object_mut().unwrap().remove("button_visibility");
    });
    let read = read(&bytes).unwrap();
    let factory = Settings::default();
    for mode in Mode::ALL {
        let (row, own) = (read.layouts[mode.index()], factory.layouts[mode.index()]);
        assert_eq!(row[Control::Move as usize], stick);
        assert_eq!(row[1..], own[1..]);
    }
    assert_eq!((read.button_scale, read.custom_buttons.len()), (1.3, 1));
    assert_eq!(read.control_style, ControlStyle::GoyControl);
}

#[test]
fn a_row_for_every_mode_and_short_lists_are_read() {
    let mut row = Settings::default().layouts[0].to_vec();
    row.truncate(12);
    row[Control::Jump as usize].center = [0.7, 0.6];
    let read_with = |layouts: Value| {
        read(&file(|f| {
            f["layouts"] = layouts;
            f["button_visibility"] = json!([1, 2]);
        }))
        .unwrap()
    };
    let read_row = read_with(json!([row]));
    for row in read_row.layouts {
        assert_eq!(row[Control::Jump as usize].center, [0.7, 0.6]);
    }
    assert_eq!(read_row.button_visibility, [0; 20]);
    // Two modes given: the third is the game's own. No list at all: all three are.
    let two = read_with(json!([row, row]));
    assert_eq!(two.layouts[1][Control::Jump as usize].center, [0.7, 0.6]);
    assert_eq!(two.layouts[2], Settings::default().layouts[2]);
    assert_eq!(
        read_with(json!("none")).layouts,
        Settings::default().layouts
    );
}

#[test]
fn a_button_with_one_place_has_it_in_every_mode() {
    let place = Placement::new(0.4, 0.3, 0.2);
    let bytes = file(|f| f["custom_buttons"][0]["layouts"] = json!([place]));
    assert_eq!(read(&bytes).unwrap().custom_buttons[0].layouts, [place; 3]);
}

/// A file as the game wrote it goes through unchanged, with or without a byte-order mark.
#[test]
fn a_good_file_is_read_as_it_is() {
    let bytes = file(|_| {});
    assert_eq!(read(&bytes), Ok(goy()));
    assert_eq!(read(&[b"\xEF\xBB\xBF", &bytes[..]].concat()), Ok(goy()));
}

#[test]
fn a_file_that_cant_be_read_says_what_is_wrong_with_it() {
    let why = |bytes: &[u8]| read(bytes).unwrap_err();
    assert!(why(b"{\"mode\": ").contains("not complete"));
    assert!(why(b"[1, 2]").contains("not a controls layout"));
    let button = why(&file(|f| f["custom_buttons"][0]["key"] = json!(8)));
    assert!(button.starts_with("Custom button 1 "), "{button}");
    let mode = why(&file(|f| f["mode"] = json!("sideways")));
    assert!(mode.starts_with("\"mode\" "), "{mode}");
}

#[test]
fn skipped_files_are_named_with_the_reason_and_the_rest_are_listed() {
    let tmp = std::env::temp_dir().join(format!("horizon-skipped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let own = tmp.join("controls/goycontrol");
    goy().save_to(&own.join("good.json")).unwrap();
    goy().save_to(&tmp.join("controls/Good.json")).unwrap();
    goy().save_to(&tmp.join("controls/default.json")).unwrap();
    Settings::default()
        .save_to(&tmp.join("controls/other style.json"))
        .unwrap();
    std::fs::write(own.join("broken.json"), b"{").unwrap();
    std::fs::write(own.join("Pad.json.txt"), b"{}").unwrap();
    std::fs::write(own.join(".DS_Store"), b"").unwrap();
    let style = ControlStyle::GoyControl;
    let listed = Settings::list_presets(&tmp, style);
    let ids: Vec<_> = listed.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["default", "good"]);
    let skipped = Settings::skipped_presets(&tmp, style);
    let files: Vec<_> = skipped.iter().map(|s| s.file.as_str()).collect();
    let expected = ["broken.json", "default.json", "Good.json", "Pad.json.txt"];
    assert_eq!(files, expected, "{skipped:?}");
    assert!(skipped[3].why.contains(".json"));
    let _ = std::fs::remove_dir_all(&tmp);
}
