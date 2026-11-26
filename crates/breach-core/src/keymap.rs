//! `--keymap` entries: DualSense controls, host inputs, defaults and validation.
//!
//! Facts from KytyPS5 at b3d8c04 (`src/graphics/presentation/window/hostInput.cpp`,
//! `src/launcher/src/inputMappingDialog.cpp`); names only, no code.
//!
//! Each `--keymap` value is one entry, split at the first `=`:
//! - `Control=Input`: keyboard key (SDL key name, case-insensitive) or
//!   `Mouse:Left|Middle|Right|X1|X2`.
//! - `Pad:Control=Source`: host gamepad button (SDL gamepad button name).
//! - `Keyboard=Disabled`, `Pad=Disabled`, `MouseSensitivity=<0.1–5.0>`,
//!   `TouchParticleSkin=<skin>`, `TouchCursorImage=Off`.
//!
//! Any keyboard/mouse entry replaces *all* keyboard defaults, and any `Pad:` entry
//! replaces all gamepad defaults, so a customised domain must list every binding.
//! The emulator aborts on an unknown control, input or a reserved key, so
//! [`validate`] runs before launch.
//!
//! In [`Settings::keymap`](crate::config::Settings) the map key is the whole left
//! side (`Cross`, `Pad:Cross`, `Keyboard`, `MouseSensitivity`) and the value the
//! right side.

use std::collections::BTreeMap;

pub type Keymap = BTreeMap<String, String>;

/// Where a control may be bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub name: &'static str,
    pub label: &'static str,
    pub group: Group,
    /// May be bound to a host gamepad button (`Pad:` entries).
    pub pad: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Face,
    DPad,
    Shoulders,
    LeftStick,
    RightStick,
    Touchpad,
    System,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Face => "Face buttons",
            Group::DPad => "D-pad",
            Group::Shoulders => "Shoulders & triggers",
            Group::LeftStick => "Left stick",
            Group::RightStick => "Right stick",
            Group::Touchpad => "Touchpad",
            Group::System => "System",
        }
    }
}

const fn c(name: &'static str, label: &'static str, group: Group, pad: bool) -> Control {
    Control {
        name,
        label,
        group,
        pad,
    }
}

/// Every control name the emulator accepts, in display order.
pub const CONTROLS: &[Control] = &[
    c("Cross", "Cross", Group::Face, true),
    c("Circle", "Circle", Group::Face, true),
    c("Square", "Square", Group::Face, true),
    c("Triangle", "Triangle", Group::Face, true),
    c("Up", "Up", Group::DPad, true),
    c("Down", "Down", Group::DPad, true),
    c("Left", "Left", Group::DPad, true),
    c("Right", "Right", Group::DPad, true),
    c("L1", "L1", Group::Shoulders, true),
    c("R1", "R1", Group::Shoulders, true),
    c("L2", "L2", Group::Shoulders, true),
    c("R2", "R2", Group::Shoulders, true),
    c("L3", "L3 (press)", Group::LeftStick, true),
    c("LeftStickUp", "Up", Group::LeftStick, false),
    c("LeftStickDown", "Down", Group::LeftStick, false),
    c("LeftStickLeft", "Left", Group::LeftStick, false),
    c("LeftStickRight", "Right", Group::LeftStick, false),
    c("R3", "R3 (press)", Group::RightStick, true),
    c("RightStickUp", "Up", Group::RightStick, false),
    c("RightStickDown", "Down", Group::RightStick, false),
    c("RightStickLeft", "Left", Group::RightStick, false),
    c("RightStickRight", "Right", Group::RightStick, false),
    c("TouchPad", "Press (left)", Group::Touchpad, true),
    c("TouchPadRight", "Press (right)", Group::Touchpad, true),
    c("TouchPadSwipeUp", "Swipe up", Group::Touchpad, false),
    c("TouchPadSwipeDown", "Swipe down", Group::Touchpad, false),
    c("TouchPadSwipeLeft", "Swipe left", Group::Touchpad, false),
    c("TouchPadSwipeRight", "Swipe right", Group::Touchpad, false),
    c("TouchPadMode", "Mouse touchpad mode", Group::Touchpad, true),
    c("Options", "Options", Group::System, true),
    c("GyroToggle", "Gyro emulation", Group::System, true),
    c("SpeakerVolume", "Cycle speaker volume", Group::System, true),
    c("VibrationIntensity", "Cycle vibration", Group::System, true),
    c(
        "TriggerEffectIntensity",
        "Cycle trigger effects",
        Group::System,
        true,
    ),
];

pub fn control(name: &str) -> Option<&'static Control> {
    CONTROLS.iter().find(|c| c.name == name)
}

/// Host gamepad buttons (SDL gamepad button names), exact spelling.
pub const PAD_SOURCES: &[&str] = &[
    "South",
    "East",
    "West",
    "North",
    "Back",
    "Guide",
    "Start",
    "LeftStick",
    "RightStick",
    "LeftShoulder",
    "RightShoulder",
    "DpadUp",
    "DpadDown",
    "DpadLeft",
    "DpadRight",
    "Misc1",
    "RightPaddle1",
    "LeftPaddle1",
    "RightPaddle2",
    "LeftPaddle2",
    "Touchpad",
    "LeftTrigger",
    "RightTrigger",
];

/// Friendly name for a pad source, DualSense-style where it maps.
pub fn pad_source_label(source: &str) -> &str {
    match source {
        "South" => "Cross / A",
        "East" => "Circle / B",
        "West" => "Square / X",
        "North" => "Triangle / Y",
        "Back" => "Create / Back",
        "Guide" => "PS / Guide",
        "Start" => "Options / Start",
        "LeftStick" => "L3",
        "RightStick" => "R3",
        "LeftShoulder" => "L1 / LB",
        "RightShoulder" => "R1 / RB",
        "LeftTrigger" => "L2 / LT",
        "RightTrigger" => "R2 / RT",
        "DpadUp" => "D-pad up",
        "DpadDown" => "D-pad down",
        "DpadLeft" => "D-pad left",
        "DpadRight" => "D-pad right",
        "Misc1" => "Mute / Share",
        "Touchpad" => "Touchpad",
        other => other,
    }
}

pub const MOUSE_INPUTS: &[&str] = &[
    "Mouse:Left",
    "Mouse:Middle",
    "Mouse:Right",
    "Mouse:X1",
    "Mouse:X2",
];

/// Emulator hotkeys; binding them aborts the emulator.
pub const RESERVED_KEYS: &[&str] = &["Escape", "F1", "F2", "F7", "F8", "F11"];

/// Named keys the emulator's own launcher emits. Single printable characters
/// (`A`, `7`, `;`) are also accepted.
pub const NAMED_KEYS: &[&str] = &[
    "Space",
    "Return",
    "Backspace",
    "Tab",
    "Left Shift",
    "Left Ctrl",
    "Left Alt",
    "Left GUI",
    "Right Shift",
    "Right Ctrl",
    "Right Alt",
    "Right GUI",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Left",
    "Right",
    "Up",
    "Down",
    "CapsLock",
    "Numlock",
    "ScrollLock",
    "Pause",
    "PrintScreen",
    "F3",
    "F4",
    "F5",
    "F6",
    "F9",
    "F10",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "Keypad 0",
    "Keypad 1",
    "Keypad 2",
    "Keypad 3",
    "Keypad 4",
    "Keypad 5",
    "Keypad 6",
    "Keypad 7",
    "Keypad 8",
    "Keypad 9",
    "Keypad Enter",
    "Keypad /",
    "Keypad *",
    "Keypad -",
    "Keypad +",
    "Keypad .",
    "Keypad =",
    "Keypad ,",
];

pub const TOUCH_SKINS: &[&str] = &["Classic", "BlueNeon", "Monochrome", "Crimson", "RedBlue"];

pub const KEYBOARD_DISABLED: &str = "Keyboard";
pub const PAD_DISABLED: &str = "Pad";
pub const MOUSE_SENSITIVITY: &str = "MouseSensitivity";
pub const TOUCH_PARTICLE_SKIN: &str = "TouchParticleSkin";
pub const TOUCH_CURSOR_IMAGE: &str = "TouchCursorImage";
const SPECIAL: [&str; 5] = [
    KEYBOARD_DISABLED,
    PAD_DISABLED,
    MOUSE_SENSITIVITY,
    TOUCH_PARTICLE_SKIN,
    TOUCH_CURSOR_IMAGE,
];
pub const PAD_PREFIX: &str = "Pad:";

/// The emulator's keyboard bindings when no keyboard entry is passed.
pub const DEFAULT_KEYBOARD: &[(&str, &str)] = &[
    ("Cross", "J"),
    ("Circle", "L"),
    ("Square", "K"),
    ("Triangle", "I"),
    ("Up", "Up"),
    ("Down", "Down"),
    ("Left", "Left"),
    ("Right", "Right"),
    ("L1", "Q"),
    ("R1", "E"),
    ("L2", "Z"),
    ("R2", "C"),
    ("L3", "Left Shift"),
    ("R3", "Left Ctrl"),
    ("Options", "Return"),
    ("TouchPad", "Backspace"),
    ("TouchPadRight", "Tab"),
    ("TouchPadMode", "F6"),
    ("LeftStickUp", "W"),
    ("LeftStickDown", "S"),
    ("LeftStickLeft", "A"),
    ("LeftStickRight", "D"),
    ("RightStickUp", "T"),
    ("RightStickDown", "G"),
    ("RightStickLeft", "F"),
    ("RightStickRight", "H"),
    ("SpeakerVolume", "1"),
    ("VibrationIntensity", "2"),
    ("TriggerEffectIntensity", "3"),
];

/// The emulator's gamepad bindings when no `Pad:` entry is passed.
pub const DEFAULT_PAD: &[(&str, &str)] = &[
    ("Cross", "South"),
    ("Circle", "East"),
    ("Square", "West"),
    ("Triangle", "North"),
    ("Options", "Start"),
    ("L3", "LeftStick"),
    ("R3", "RightStick"),
    ("L1", "LeftShoulder"),
    ("R1", "RightShoulder"),
    ("L2", "LeftTrigger"),
    ("R2", "RightTrigger"),
    ("Up", "DpadUp"),
    ("Down", "DpadDown"),
    ("Left", "DpadLeft"),
    ("Right", "DpadRight"),
    ("TouchPad", "Touchpad"),
    ("GyroToggle", "Back"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    Keyboard,
    Pad,
}

fn domain_of(key: &str) -> Option<Domain> {
    if key.starts_with(PAD_PREFIX) {
        Some(Domain::Pad)
    } else if control(key).is_some() {
        Some(Domain::Keyboard)
    } else {
        None
    }
}

/// Is this domain customised (any entry, or disabled)?
pub fn is_custom(map: &Keymap, d: Domain) -> bool {
    let disabled = match d {
        Domain::Keyboard => KEYBOARD_DISABLED,
        Domain::Pad => PAD_DISABLED,
    };
    map.contains_key(disabled) || map.keys().any(|k| domain_of(k) == Some(d))
}

pub fn is_disabled(map: &Keymap, d: Domain) -> bool {
    let key = match d {
        Domain::Keyboard => KEYBOARD_DISABLED,
        Domain::Pad => PAD_DISABLED,
    };
    map.get(key).is_some_and(|v| v == "Disabled")
}

fn map_key(d: Domain, control: &str) -> String {
    match d {
        Domain::Keyboard => control.to_owned(),
        Domain::Pad => format!("{PAD_PREFIX}{control}"),
    }
}

/// The bindings in effect for a domain: its entries if customised, else the
/// emulator's defaults. Control name → input.
pub fn bindings(map: &Keymap, d: Domain) -> BTreeMap<&'static str, String> {
    if is_disabled(map, d) {
        return BTreeMap::new();
    }
    let defaults = match d {
        Domain::Keyboard => DEFAULT_KEYBOARD,
        Domain::Pad => DEFAULT_PAD,
    };
    if !is_custom(map, d) {
        return defaults
            .iter()
            .map(|(c, i)| (*c, (*i).to_owned()))
            .collect();
    }
    CONTROLS
        .iter()
        .filter_map(|c| Some((c.name, map.get(&map_key(d, c.name))?.clone())))
        .collect()
}

/// Make a domain custom by writing its current bindings out explicitly.
fn materialise(map: &mut Keymap, d: Domain) {
    if is_custom(map, d) && !is_disabled(map, d) {
        return;
    }
    let current = if is_disabled(map, d) {
        BTreeMap::new()
    } else {
        bindings(map, d)
    };
    for (c, i) in current {
        map.insert(map_key(d, c), i);
    }
    map.remove(match d {
        Domain::Keyboard => KEYBOARD_DISABLED,
        Domain::Pad => PAD_DISABLED,
    });
}

/// Bind `control` to `input` in domain `d`. The emulator allows one input per
/// control and one control per input, so any other control on `input` is
/// unbound; its name is returned.
pub fn bind(map: &mut Keymap, d: Domain, control: &str, input: &str) -> Option<&'static str> {
    materialise(map, d);
    let same = |a: &str, b: &str| match d {
        Domain::Keyboard => normalise_key(a) == normalise_key(b),
        Domain::Pad => a == b,
    };
    let mut displaced = None;
    for c in CONTROLS {
        if c.name == control {
            continue;
        }
        let k = map_key(d, c.name);
        if map.get(&k).is_some_and(|v| same(v, input)) {
            map.remove(&k);
            displaced = Some(c.name);
        }
    }
    map.insert(map_key(d, control), input.to_owned());
    displaced
}

/// Remove a binding (the control stays unbound; the domain stays custom).
pub fn unbind(map: &mut Keymap, d: Domain, control: &str) {
    materialise(map, d);
    map.remove(&map_key(d, control));
    if !is_custom(map, d) {
        // Last binding gone: an empty custom domain is written as Disabled.
        map.insert(
            match d {
                Domain::Keyboard => KEYBOARD_DISABLED,
                Domain::Pad => PAD_DISABLED,
            }
            .to_owned(),
            "Disabled".to_owned(),
        );
    }
}

/// Drop every entry of a domain: back to the emulator's defaults.
pub fn reset(map: &mut Keymap, d: Domain) {
    map.retain(|k, _| domain_of(k) != Some(d));
    map.remove(match d {
        Domain::Keyboard => KEYBOARD_DISABLED,
        Domain::Pad => PAD_DISABLED,
    });
}

/// Turn a domain off (`Keyboard=Disabled` / `Pad=Disabled`) or back to defaults.
pub fn set_disabled(map: &mut Keymap, d: Domain, disabled: bool) {
    reset(map, d);
    if disabled {
        map.insert(
            match d {
                Domain::Keyboard => KEYBOARD_DISABLED,
                Domain::Pad => PAD_DISABLED,
            }
            .to_owned(),
            "Disabled".to_owned(),
        );
    }
}

/// Case-folded key name with right-side modifiers counted as left, as the
/// emulator compares them.
fn normalise_key(k: &str) -> String {
    let lower = k.trim().to_ascii_lowercase();
    match lower.strip_prefix("right ") {
        Some(m @ ("shift" | "ctrl" | "alt" | "gui")) => format!("left {m}"),
        _ => lower,
    }
}

fn valid_key(k: &str) -> bool {
    let n = normalise_key(k);
    let mut chars = k.chars();
    let single_printable = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_control() && !c.is_whitespace());
    single_printable || NAMED_KEYS.iter().any(|named| normalise_key(named) == n)
}

fn is_reserved(k: &str) -> bool {
    let n = normalise_key(k);
    RESERVED_KEYS.iter().any(|r| r.to_ascii_lowercase() == n)
}

/// Problems that would make the emulator refuse the keymap, one message each.
pub fn validate(map: &Keymap) -> Vec<String> {
    let mut errors = Vec::new();
    for (k, v) in map {
        let entry = format!("{k}={v}");
        if SPECIAL.contains(&k.as_str()) {
            let ok = match k.as_str() {
                KEYBOARD_DISABLED | PAD_DISABLED => v == "Disabled",
                MOUSE_SENSITIVITY => v.parse::<f32>().is_ok_and(f32::is_finite),
                TOUCH_PARTICLE_SKIN => TOUCH_SKINS.contains(&v.as_str()),
                TOUCH_CURSOR_IMAGE => v == "Off",
                _ => false,
            };
            if !ok {
                errors.push(format!("{entry}: unsupported value"));
            }
        } else if let Some(name) = k.strip_prefix(PAD_PREFIX) {
            match control(name) {
                None => errors.push(format!("{entry}: unknown control {name}")),
                Some(c) if !c.pad => {
                    errors.push(format!("{entry}: {name} can't be bound to a gamepad"))
                }
                Some(_) if !PAD_SOURCES.contains(&v.as_str()) => {
                    errors.push(format!("{entry}: unknown gamepad button {v}"))
                }
                Some(_) => {}
            }
        } else if control(k).is_none() {
            errors.push(format!("{entry}: unknown control {k}"));
        } else if v.starts_with("Mouse:") {
            if !MOUSE_INPUTS.contains(&v.as_str()) {
                errors.push(format!("{entry}: unknown mouse button"));
            }
        } else if is_reserved(v) {
            errors.push(format!("{entry}: {v} is an emulator hotkey"));
        } else if !valid_key(v) {
            errors.push(format!("{entry}: unknown key {v}"));
        }
    }
    for d in [Domain::Keyboard, Domain::Pad] {
        let disabled = is_disabled(map, d);
        if disabled && map.keys().any(|k| domain_of(k) == Some(d)) {
            let what = match d {
                Domain::Keyboard => "Keyboard",
                Domain::Pad => "Pad",
            };
            errors.push(format!("{what}=Disabled together with {what} bindings"));
        }
    }
    errors
}
