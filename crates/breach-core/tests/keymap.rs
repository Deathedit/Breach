use breach_core::keymap::{self, Domain, Keymap};

fn map(entries: &[(&str, &str)]) -> Keymap {
    entries
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn defaults_apply_until_a_domain_is_customised() {
    let m = Keymap::new();
    assert!(!keymap::is_custom(&m, Domain::Keyboard));
    let kb = keymap::bindings(&m, Domain::Keyboard);
    assert_eq!(kb.get("Cross").map(String::as_str), Some("J"));
    assert_eq!(kb.len(), keymap::DEFAULT_KEYBOARD.len());
    let pad = keymap::bindings(&m, Domain::Pad);
    assert_eq!(pad.get("GyroToggle").map(String::as_str), Some("Back"));
}

#[test]
fn binding_one_key_writes_the_whole_domain_and_moves_conflicts() {
    let mut m = Keymap::new();
    // J is Cross by default; binding it to Circle unbinds Cross.
    let moved = keymap::bind(&mut m, Domain::Keyboard, "Circle", "j");
    assert_eq!(moved, Some("Cross"));
    assert_eq!(m.get("Circle").map(String::as_str), Some("j"));
    assert!(!m.contains_key("Cross"));
    // Every other default is now explicit, because one entry replaces all defaults.
    assert_eq!(m.get("L1").map(String::as_str), Some("Q"));
    // The pad domain is untouched.
    assert!(!keymap::is_custom(&m, Domain::Pad));
    assert!(
        keymap::validate(&m).is_empty(),
        "{:?}",
        keymap::validate(&m)
    );
}

#[test]
fn right_modifiers_conflict_with_left_ones() {
    let mut m = Keymap::new();
    // L3 defaults to Left Shift.
    assert_eq!(
        keymap::bind(&mut m, Domain::Keyboard, "Cross", "Right Shift"),
        Some("L3")
    );
}

#[test]
fn pad_entries_use_the_prefix() {
    let mut m = Keymap::new();
    keymap::bind(&mut m, Domain::Pad, "Cross", "East");
    assert_eq!(m.get("Pad:Cross").map(String::as_str), Some("East"));
    assert!(!m.contains_key("Pad:Circle"), "East moved off Circle");
    assert_eq!(m.get("Pad:Square").map(String::as_str), Some("West"));
    assert!(keymap::validate(&m).is_empty());
}

#[test]
fn unbinding_everything_disables_and_reset_restores_defaults() {
    let mut m = Keymap::new();
    for (c, _) in keymap::DEFAULT_PAD {
        keymap::unbind(&mut m, Domain::Pad, c);
    }
    assert_eq!(m, map(&[("Pad", "Disabled")]));
    assert!(keymap::bindings(&m, Domain::Pad).is_empty());
    keymap::reset(&mut m, Domain::Pad);
    assert!(m.is_empty());
    keymap::set_disabled(&mut m, Domain::Keyboard, true);
    assert!(keymap::is_disabled(&m, Domain::Keyboard));
    // Binding again re-enables the domain with just that key.
    keymap::bind(&mut m, Domain::Keyboard, "Cross", "Space");
    assert_eq!(m, map(&[("Cross", "Space")]));
}

#[test]
fn validation_catches_what_aborts_the_emulator() {
    let bad = map(&[
        ("Jump", "Space"),
        ("Cross", "Escape"),
        ("Circle", "NoSuchKey"),
        ("Square", "Mouse:Side"),
        ("Pad:LeftStickUp", "DpadUp"),
        ("Pad:Triangle", "Y"),
        ("MouseSensitivity", "fast"),
        ("TouchParticleSkin", "Rainbow"),
    ]);
    let errors = keymap::validate(&bad);
    assert_eq!(errors.len(), 8, "{errors:#?}");

    let good = map(&[
        ("Cross", "Space"),
        ("Circle", "keypad enter"),
        ("Square", "Mouse:Left"),
        ("Triangle", ";"),
        ("Pad:Cross", "South"),
        ("Pad:TouchPadMode", "Misc1"),
        ("MouseSensitivity", "1.5"),
        ("TouchParticleSkin", "BlueNeon"),
        ("TouchCursorImage", "Off"),
    ]);
    assert!(
        keymap::validate(&good).is_empty(),
        "{:?}",
        keymap::validate(&good)
    );
    assert_eq!(
        keymap::validate(&map(&[("Keyboard", "Disabled"), ("Cross", "J")])).len(),
        1
    );
}
