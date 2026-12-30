use super::*;

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// The one clamp rule, read from a file and typed into a field.
#[test]
fn every_number_is_rounded_to_its_step_then_set_to_the_nearest_limit_wherever_it_comes_from() {
    // key, given, expected (None: not a number, nothing is set)
    let table: &[(Key, f64, Option<f64>)] = &[
        (Key::FontSize, 5.0, Some(12.0)),
        (Key::FontSize, 12.0, Some(12.0)),
        (Key::FontSize, 16.5, Some(16.5)),
        (Key::FontSize, 16.54, Some(16.5)),
        (Key::FontSize, 28.0, Some(28.0)),
        (Key::FontSize, 40.0, Some(28.0)),
        (Key::FontSize, f64::INFINITY, Some(28.0)),
        (Key::FontSize, f64::NEG_INFINITY, Some(12.0)),
        (Key::FontSize, f64::NAN, None),
        (Key::LineHeight, 0.5, Some(1.2)),
        (Key::LineHeight, 1.2, Some(1.2)),
        (Key::LineHeight, 1.75, Some(1.75)),
        (Key::LineHeight, 1.754, Some(1.75)),
        (Key::LineHeight, 2.4, Some(2.4)),
        (Key::LineHeight, 9.0, Some(2.4)),
        (Key::LineHeight, f64::NAN, None),
        (Key::ColumnWidth, 10.0, Some(45.0)),
        (Key::ColumnWidth, 45.0, Some(45.0)),
        (Key::ColumnWidth, 66.4, Some(66.0)),
        (Key::ColumnWidth, 90.0, Some(90.0)),
        (Key::ColumnWidth, 200.0, Some(90.0)),
        (Key::ColumnWidth, f64::NAN, None),
        (Key::AutosaveDelay, 0.0, Some(1.0)),
        (Key::AutosaveDelay, 1.0, Some(1.0)),
        (Key::AutosaveDelay, 2.6, Some(3.0)),
        (Key::AutosaveDelay, 30.0, Some(30.0)),
        (Key::AutosaveDelay, 31.0, Some(30.0)),
        (Key::AutosaveDelay, f64::NAN, None),
        (Key::Theme, 3.0, None),
    ];
    for &(key, given, expected) in table {
        assert_eq!(key.clamp(given), expected, "{key:?} {given}");
        // In a file: a number that JSON can hold reads the same way.
        if given.is_finite() && key.range().is_some() {
            let raw = json(&format!("{{\"{}\": {given}}}", key.name()));
            let map = SettingsMap::parse(&raw).expect("a number in range or out of it reads");
            assert_eq!(
                map.get(key),
                expected.map(Value::Number).as_ref(),
                "{key:?}"
            );
        }
        // In a field.
        if given.is_finite() {
            assert_eq!(key.entry(&format!(" {given} ")), expected, "{key:?}");
        }
    }
    for text in ["", "abc", "inf", "NaN", "1,5"] {
        assert_eq!(Key::FontSize.entry(text), None, "{text:?}");
    }
}

#[test]
fn numbers_show_in_their_shortest_form() {
    assert_eq!(Key::FontSize.format(16.5), "16.5");
    assert_eq!(Key::LineHeight.format(1.75), "1.75");
    assert_eq!(Key::ColumnWidth.format(66.0), "66");
    assert_eq!(Key::AutosaveDelay.format(2.0), "2");
}

/// What makes a settings map unreadable, and what does not.
#[test]
fn a_known_key_of_the_wrong_kind_makes_the_whole_map_unreadable_and_nothing_else_does() {
    let damaged = [
        "[1, 2]",
        "\"text\"",
        r#"{"theme": "neon"}"#,
        r#"{"theme": 3}"#,
        r#"{"prose_font": ""}"#,
        r#"{"prose_font": 12}"#,
        r#"{"font_size": "big"}"#,
        r#"{"font_size": null}"#,
        r#"{"line_height": true}"#,
        r#"{"column_width": [66]}"#,
        r#"{"paragraph_style": "web-serial"}"#,
        r#"{"smart_typography": "yes"}"#,
        r#"{"autosave_delay": {}}"#,
        r#"{"formatting_toolbar": "ribbon"}"#,
        r#"{"formatting_toolbar": true}"#,
        r#"{"typewriter_centering": 1}"#,
    ];
    for text in damaged {
        assert!(SettingsMap::parse(&json(text)).is_err(), "{text}");
    }
    let readable = [
        ("null", 0),
        ("{}", 0),
        (r#"{"colour_of_the_sky": "blue"}"#, 0),
        (r#"{"font_size": 99}"#, 1),
        (r#"{"prose_font": "A Font Nobody Has"}"#, 1),
        (
            r#"{"theme": "sepia-dark", "paragraph_style": "book-indent"}"#,
            2,
        ),
        (
            r#"{"formatting_toolbar": "off", "typewriter_centering": true}"#,
            1,
        ),
        (r#"{"formatting_toolbar": false}"#, 1),
    ];
    for (text, shown) in readable {
        let map = SettingsMap::parse(&json(text)).expect(text);
        assert_eq!(map.shown_count(), shown, "{text}");
    }
}

#[test]
fn unknown_keys_and_the_keys_not_shown_yet_survive_a_write() {
    let raw = json(
        r#"{"colour_of_the_sky": {"at": "dusk"}, "formatting_toolbar": "bubble", "font_size": 20}"#,
    );
    let map = SettingsMap::parse(&raw).unwrap();
    assert_eq!(SettingsMap::parse(&map.to_json()).unwrap(), map);
    let written = map.to_json();
    assert_eq!(written["colour_of_the_sky"]["at"], "dusk");
    assert_eq!(written["formatting_toolbar"], "bubble");
    assert_eq!(written["font_size"], 20);
}

/// An override exists exactly when the story's map holds the key; the dot,
/// the count and the file agree because all three read the map.
#[test]
fn a_story_value_equal_to_the_global_one_is_no_override_and_a_global_change_never_edits_a_story() {
    let mut global = Settings::default();
    let mut story = SettingsMap::default();
    story.extra.insert("kept".into(), json("1"));
    // key, story value, still an override afterwards
    let table: &[(Key, Value, bool)] = &[
        (Key::Theme, Value::Theme(ThemeKey::SepiaDark), true),
        (Key::Theme, Value::Theme(ThemeKey::SlateDark), false),
        (Key::ProseFont, Value::Font("Inter".into()), true),
        (Key::ProseFont, Value::Font(DEFAULT_FONT.into()), false),
        (Key::FontSize, Value::Number(20.0), true),
        (Key::FontSize, Value::Number(16.5), false),
        (Key::LineHeight, Value::Number(2.0), true),
        (Key::ColumnWidth, Value::Number(60.0), true),
        (
            Key::ParagraphStyle,
            Value::Paragraph(ParagraphKey::BookIndent),
            true,
        ),
        (Key::SmartTypography, Value::Flag(false), true),
        (Key::AutosaveDelay, Value::Number(5.0), true),
        (Key::AutosaveDelay, Value::Number(2.0), false),
    ];
    for (key, value, kept) in table {
        story.set_override(*key, value.clone(), &global);
        assert_eq!(story.holds(*key), *kept, "{key:?} {value:?}");
    }
    let held: Vec<Key> = Key::SHOWN.into_iter().filter(|k| story.holds(*k)).collect();
    assert_eq!(story.shown_count(), held.len());
    assert_eq!(
        held,
        [
            Key::LineHeight,
            Key::ColumnWidth,
            Key::ParagraphStyle,
            Key::SmartTypography
        ]
    );
    // The global value changes to the story's: the story keeps its key.
    global.line_height = 2.0;
    assert!(story.holds(Key::LineHeight));
    // Resetting each one clears it; the last one leaves only the other keys.
    for key in held {
        story.remove(key);
    }
    assert_eq!(story.shown_count(), 0);
    assert!(!story.is_empty(), "the unknown key stays");
    story.extra.clear();
    assert!(story.is_empty());
}

#[test]
fn overlaying_a_story_on_the_global_values_changes_only_what_it_holds() {
    let global = Settings {
        font_size: 18.0,
        ..Settings::default()
    };
    let mut story = SettingsMap::default();
    story.insert(Key::Theme, Value::Theme(ThemeKey::WarmLight));
    let effective = global.overlaid(&story);
    assert_eq!(effective.theme, ThemeKey::WarmLight);
    assert_eq!(effective.font_size, 18.0);
    assert_eq!(effective.prose_font, DEFAULT_FONT);
    // A new install has the defaults.
    let fresh = Settings::default();
    assert_eq!(
        (
            fresh.font_size,
            fresh.line_height,
            fresh.column_width,
            fresh.autosave_delay
        ),
        (16.5, 1.75, 66.0, 2.0)
    );
}
