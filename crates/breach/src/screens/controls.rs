//! Controls: keyboard/mouse and gamepad bindings, written as `--keymap` entries.
//!
//! The keymap lives in `[global]` and is saved as soon as it changes. Binding a
//! key in a domain that still uses the emulator's defaults writes the whole
//! domain out first (see `breach_core::keymap`).

use std::time::Duration;

use breach_core::keymap::{self, Domain, Group};
use egui::{
    CursorIcon, Event, Key, PointerButton, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};

use crate::app::BreachApp;
use crate::screens::settings::{menu_item, popup_frame, select_pill, slider};
use crate::theme::{self, Weight};
use crate::widgets::{self, Pill, PillKind};

/// Waiting for a key, mouse button or pad button for `control`.
pub struct Capture {
    domain: Domain,
    control: &'static str,
    mods: egui::Modifiers,
}

pub struct ControlsState {
    tab: Domain,
    capture: Option<Capture>,
    gilrs: Option<gilrs::Gilrs>,
    gilrs_tried: bool,
}

impl Default for ControlsState {
    fn default() -> Self {
        Self {
            tab: Domain::Keyboard,
            capture: None,
            gilrs: None,
            gilrs_tried: false,
        }
    }
}

impl ControlsState {
    /// Drop a "press a key" prompt, e.g. when the screen closes under it.
    pub fn cancel_capture(&mut self) {
        self.capture = None;
    }

    pub fn show_pad_tab(&mut self) {
        self.tab = Domain::Pad;
    }

    fn gilrs(&mut self) -> Option<&mut gilrs::Gilrs> {
        if !self.gilrs_tried {
            self.gilrs_tried = true;
            // No force feedback: Breach never rumbles, and gilrs' rumble thread
            // keeps writing to a controller that was switched off (logging
            // ENODEV every tick) until its disconnect event is read.
            match gilrs::GilrsBuilder::new()
                .with_force_feedback(false)
                .build()
            {
                Ok(g) => self.gilrs = Some(g),
                Err(e) => tracing::warn!("gamepad support unavailable: {e}"),
            }
        }
        self.gilrs.as_mut()
    }

    /// Drain pad events; the first button press, if any, as an SDL source name.
    pub(crate) fn poll_pad(&mut self) -> Option<&'static str> {
        let g = self.gilrs()?;
        let mut pressed = None;
        while let Some(ev) = g.next_event() {
            if let gilrs::EventType::ButtonPressed(b, _) = ev.event
                && pressed.is_none()
            {
                pressed = pad_source(b);
            }
        }
        pressed
    }

    pub(crate) fn has_pad(&mut self) -> bool {
        self.gilrs().is_some_and(|g| g.gamepads().next().is_some())
    }

    fn pad_names(&mut self) -> Vec<String> {
        self.gilrs()
            .map(|g| g.gamepads().map(|(_, p)| p.name().to_owned()).collect())
            .unwrap_or_default()
    }
}

fn pad_source(b: gilrs::Button) -> Option<&'static str> {
    use gilrs::Button as B;
    Some(match b {
        B::South => "South",
        B::East => "East",
        B::North => "North",
        B::West => "West",
        B::LeftTrigger => "LeftShoulder",
        B::RightTrigger => "RightShoulder",
        B::LeftTrigger2 => "LeftTrigger",
        B::RightTrigger2 => "RightTrigger",
        B::Select => "Back",
        B::Start => "Start",
        B::Mode => "Guide",
        B::LeftThumb => "LeftStick",
        B::RightThumb => "RightStick",
        B::DPadUp => "DpadUp",
        B::DPadDown => "DpadDown",
        B::DPadLeft => "DpadLeft",
        B::DPadRight => "DpadRight",
        _ => return None,
    })
}

/// The emulator's (SDL) name for an egui key. `None` for keys it can't bind.
fn sdl_key(key: Key) -> Option<&'static str> {
    use Key as K;
    Some(match key {
        K::A => "A",
        K::B => "B",
        K::C => "C",
        K::D => "D",
        K::E => "E",
        K::F => "F",
        K::G => "G",
        K::H => "H",
        K::I => "I",
        K::J => "J",
        K::K => "K",
        K::L => "L",
        K::M => "M",
        K::N => "N",
        K::O => "O",
        K::P => "P",
        K::Q => "Q",
        K::R => "R",
        K::S => "S",
        K::T => "T",
        K::U => "U",
        K::V => "V",
        K::W => "W",
        K::X => "X",
        K::Y => "Y",
        K::Z => "Z",
        K::Num0 => "0",
        K::Num1 => "1",
        K::Num2 => "2",
        K::Num3 => "3",
        K::Num4 => "4",
        K::Num5 => "5",
        K::Num6 => "6",
        K::Num7 => "7",
        K::Num8 => "8",
        K::Num9 => "9",
        K::F1 => "F1",
        K::F2 => "F2",
        K::F3 => "F3",
        K::F4 => "F4",
        K::F5 => "F5",
        K::F6 => "F6",
        K::F7 => "F7",
        K::F8 => "F8",
        K::F9 => "F9",
        K::F10 => "F10",
        K::F11 => "F11",
        K::F12 => "F12",
        K::ArrowUp => "Up",
        K::ArrowDown => "Down",
        K::ArrowLeft => "Left",
        K::ArrowRight => "Right",
        K::Space => "Space",
        K::Enter => "Return",
        K::Backspace => "Backspace",
        K::Tab => "Tab",
        K::Insert => "Insert",
        K::Delete => "Delete",
        K::Home => "Home",
        K::End => "End",
        K::PageUp => "PageUp",
        K::PageDown => "PageDown",
        K::Minus => "-",
        K::Equals | K::Plus => "=",
        K::Comma => ",",
        K::Period => ".",
        K::Semicolon => ";",
        K::Slash => "/",
        K::Backslash => "\\",
        K::OpenBracket => "[",
        K::CloseBracket => "]",
        K::Backtick => "`",
        K::Quote => "'",
        _ => return None,
    })
}

/// How a stored input reads in the UI.
fn input_label(d: Domain, input: &str) -> String {
    match d {
        Domain::Pad => keymap::pad_source_label(input).to_owned(),
        Domain::Keyboard => match input {
            "Mouse:Left" => "Left click".into(),
            "Mouse:Right" => "Right click".into(),
            "Mouse:Middle" => "Middle click".into(),
            "Mouse:X1" => "Mouse 4".into(),
            "Mouse:X2" => "Mouse 5".into(),
            "Return" => "Enter".into(),
            "Left Shift" => "Shift".into(),
            "Left Ctrl" => "Ctrl".into(),
            "Left Alt" => "Alt".into(),
            "Left GUI" => "Super".into(),
            other if other.chars().count() == 1 => other.to_uppercase(),
            other => other.to_owned(),
        },
    }
}

/// Apply a binding, report a displaced control, save.
fn bind(app: &mut BreachApp, d: Domain, control: &'static str, input: &str) {
    let moved = keymap::bind(&mut app.config.global.keymap, d, control, input);
    if let Some(m) = moved {
        let label = keymap::control(m).map_or(m, |c| c.name);
        app.toast(format!(
            "{} moved from {label} to {control}",
            input_label(d, input)
        ));
    }
    changed(app);
}

fn changed(app: &mut BreachApp) {
    app.save_config();
    app.editor.sync_keymap(&app.config);
}

/// Look for the captured input in this frame's events.
fn capture_keyboard(app: &mut BreachApp, ui: &Ui) {
    let Some(cap) = app.controls.capture.as_ref() else {
        return;
    };
    if cap.domain != Domain::Keyboard {
        return;
    }
    let (events, mods, mouse) = ui.input(|i| {
        let mouse = [
            (PointerButton::Secondary, "Mouse:Right"),
            (PointerButton::Middle, "Mouse:Middle"),
            (PointerButton::Extra1, "Mouse:X1"),
            (PointerButton::Extra2, "Mouse:X2"),
        ]
        .into_iter()
        .find(|(b, _)| i.pointer.button_pressed(*b))
        .map(|(_, n)| n);
        (i.events.clone(), i.modifiers, mouse)
    });
    let mut got: Option<String> = None;
    for ev in &events {
        if let Event::Key {
            key,
            pressed: true,
            repeat: false,
            ..
        } = ev
        {
            if *key == Key::Escape {
                app.controls.capture = None;
                return;
            }
            if let Some(name) = sdl_key(*key) {
                got = Some(name.to_owned());
                break;
            }
        }
    }
    if got.is_none() {
        got = events.iter().find_map(|ev| match ev {
            Event::Text(t) if t.chars().count() == 1 && !t.trim().is_empty() => Some(t.clone()),
            _ => None,
        });
    }
    if got.is_none() {
        let before = cap.mods;
        got = [
            (mods.shift && !before.shift, "Left Shift"),
            (mods.ctrl && !before.ctrl, "Left Ctrl"),
            (mods.alt && !before.alt, "Left Alt"),
            (mods.mac_cmd && !before.mac_cmd, "Left GUI"),
        ]
        .into_iter()
        .find(|(on, _)| *on)
        .map(|(_, n)| n.to_owned());
    }
    if got.is_none() {
        got = mouse.map(str::to_owned);
    }
    let Some(input) = got else {
        if let Some(c) = app.controls.capture.as_mut() {
            c.mods = mods;
        }
        return;
    };
    if keymap::RESERVED_KEYS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(&input))
    {
        app.toast(format!("{input} is an emulator hotkey; pick another key"));
        return;
    }
    let control = cap.control;
    app.controls.capture = None;
    bind(app, Domain::Keyboard, control, &input);
}

pub fn show(app: &mut BreachApp, ui: &mut Ui, area: Rect) {
    let p = ui.painter().clone();
    crate::screens::accent_wash(&p, area);
    let right = app.header(ui, area);
    app.profile_chip(ui, right.max.x, right.min.y);

    capture_keyboard(app, ui);
    if let Some(source) = app.controls.poll_pad()
        && let Some(cap) = app.controls.capture.as_ref()
        && cap.domain == Domain::Pad
    {
        let control = cap.control;
        app.controls.capture = None;
        egui::Popup::close_all(ui.ctx());
        bind(app, Domain::Pad, control, source);
    }
    // Keep polling the pad while this screen is up.
    ui.ctx()
        .request_repaint_after(Duration::from_millis(if app.controls.capture.is_some() {
            30
        } else {
            250
        }));

    let body = Rect::from_min_max(
        pos2(
            area.min.x + theme::GUTTER,
            right.max.y + theme::TOP_BAR_PAD + 8.0,
        ),
        pos2(area.max.x - theme::GUTTER, area.max.y - 24.0),
    );
    let h = widgets::text(
        &p,
        "Controls",
        theme::sora(44.0, Weight::ExtraBold),
        theme::TEXT,
        -0.03,
        None,
        None,
    );
    p.galley(body.min, h.clone(), theme::TEXT);
    let sub = widgets::text(
        &p,
        "DualSense bindings for every game. Changes apply the next time a game starts.",
        theme::inter(14.0, Weight::Regular),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    p.galley(
        pos2(body.min.x, body.min.y + h.size().y + 6.0),
        sub,
        theme::TEXT_MUTED,
    );

    // Tabs.
    let font = theme::inter(13.0, Weight::SemiBold);
    let tab = app.controls.tab;
    let mk = |label, on| {
        Pill::new(label, if on { PillKind::Light } else { PillKind::Ghost })
            .height(36.0)
            .pad(16.0, 16.0)
            .font(font.clone())
    };
    let kb = mk("Keyboard & mouse", tab == Domain::Keyboard);
    let pad = mk("Gamepad", tab == Domain::Pad);
    let w = kb.width(ui) + pad.width(ui) + 8.0;
    let seg = Rect::from_min_size(pos2(body.max.x - w, body.min.y + 8.0), vec2(w, 44.0));
    p.rect_filled(seg, theme::PILL, theme::white_a(6));
    let k = kb.show_at(ui, seg.min + vec2(4.0, 4.0));
    let g = pad.show_at(ui, pos2(k.rect.max.x, seg.min.y + 4.0));
    if k.clicked() {
        app.controls.tab = Domain::Keyboard;
        app.controls.capture = None;
    }
    if g.clicked() {
        app.controls.tab = Domain::Pad;
        app.controls.capture = None;
    }

    let card = Rect::from_min_max(pos2(body.min.x, body.min.y + h.size().y + 44.0), body.max);
    widgets::card(&p, card, theme::CARD_RADIUS);
    let d = app.controls.tab;
    let top = Rect::from_min_size(card.min, vec2(card.width(), 72.0));
    top_bar(app, ui, top, d);
    p.hline(
        card.x_range(),
        top.max.y,
        Stroke::new(1.0, theme::white_a(6)),
    );

    let footer_h = if d == Domain::Keyboard { 120.0 } else { 56.0 };
    let grid = Rect::from_min_max(
        pos2(card.min.x + 28.0, top.max.y + 12.0),
        pos2(card.max.x - 28.0, card.max.y - footer_h),
    );
    binding_grid(app, ui, grid, d);

    let foot = Rect::from_min_max(
        pos2(card.min.x + 28.0, card.max.y - footer_h),
        card.max - vec2(28.0, 0.0),
    );
    p.hline(
        card.x_range(),
        foot.min.y,
        Stroke::new(1.0, theme::white_a(6)),
    );
    if d == Domain::Keyboard {
        extras(
            app,
            ui,
            Rect::from_min_size(foot.min, vec2(foot.width(), 64.0)),
        );
    }
    let hot = widgets::text(
        &p,
        "Reserved by the emulator: Esc, F1 RenderDoc capture, F2 performance panel, F7 mouse as right stick, F8 keyboard player, F11 fullscreen.",
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        0.0,
        Some(foot.width()),
        None,
    );
    p.galley(
        pos2(foot.min.x, foot.max.y - 20.0 - hot.size().y),
        hot,
        theme::TEXT_SUBTLE,
    );
}

fn top_bar(app: &mut BreachApp, ui: &mut Ui, r: Rect, d: Domain) {
    let p = ui.painter().clone();
    let map = &app.config.global.keymap;
    let disabled = keymap::is_disabled(map, d);
    let custom = keymap::is_custom(map, d);
    let errors = keymap::validate(map);
    let (status, color) = if let Some(cap) = &app.controls.capture {
        let what = match cap.domain {
            Domain::Keyboard => {
                "Press a key or mouse button (click the button again for left click). Esc cancels."
            }
            Domain::Pad => "Press a button on your controller, or pick one from the list.",
        };
        let label = keymap::control(cap.control).map_or(cap.control, |c| c.name);
        (format!("Binding {label}: {what}"), theme::ACCENT)
    } else if let Some(e) = errors.first() {
        (
            format!("The emulator would reject: {e}"),
            theme::STATUS_NO_BOOT,
        )
    } else if disabled {
        (
            "Disabled: games get no input from this device".into(),
            theme::TEXT_MUTED,
        )
    } else if custom {
        ("Custom layout".into(), theme::TEXT)
    } else {
        ("KytyPS5's default layout".into(), theme::TEXT_MUTED)
    };
    let x = r.min.x + 28.0;
    let g = widgets::text_elided(
        &p,
        &status,
        theme::inter(14.0, Weight::SemiBold),
        color,
        r.width() - 420.0,
    );
    let line2 = match d {
        Domain::Keyboard => {
            "Right-click a binding to clear it. Each key drives one control.".to_owned()
        }
        Domain::Pad => {
            let names = app.controls.pad_names();
            if names.is_empty() {
                "No controller detected. Sticks always pass through unchanged.".to_owned()
            } else {
                format!(
                    "Connected: {}. Sticks pass through unchanged.",
                    names.join(", ")
                )
            }
        }
    };
    let g2 = widgets::text_elided(
        &p,
        &line2,
        theme::inter(12.0, Weight::Regular),
        theme::TEXT_SUBTLE,
        r.width() - 420.0,
    );
    let total = g.size().y + 4.0 + g2.size().y;
    let y = r.center().y - total / 2.0;
    p.galley(pos2(x, y), g.clone(), color);
    p.galley(pos2(x, y + g.size().y + 4.0), g2, theme::TEXT_SUBTLE);

    // Right: Restore defaults, enabled switch.
    let rx = r.max.x - 28.0;
    let mut enabled = !disabled;
    let sw = pos2(rx - 48.0, r.center().y - 14.0);
    let label = match d {
        Domain::Keyboard => "Keyboard enabled",
        Domain::Pad => "Gamepad enabled",
    };
    let toggled = widgets::switch(ui, sw, &mut enabled, label).changed();
    let lg = widgets::text(
        &p,
        "Enabled",
        theme::inter(13.0, Weight::Medium),
        theme::TEXT_MUTED,
        0.0,
        None,
        None,
    );
    let lx = sw.x - 10.0 - lg.size().x;
    p.galley(
        pos2(lx, r.center().y - lg.size().y / 2.0),
        lg,
        theme::TEXT_MUTED,
    );
    let restore = Pill::new("Restore defaults", PillKind::Secondary)
        .height(36.0)
        .pad(16.0, 16.0)
        .font(theme::inter(13.0, Weight::SemiBold))
        .enabled(custom);
    let bw = restore.width(ui);
    let restore_clicked = restore
        .show_at(ui, pos2(lx - 24.0 - bw, r.center().y - 18.0))
        .clicked();
    if toggled {
        app.controls.capture = None;
        keymap::set_disabled(&mut app.config.global.keymap, d, !enabled);
        changed(app);
    } else if restore_clicked {
        app.controls.capture = None;
        keymap::reset(&mut app.config.global.keymap, d);
        changed(app);
    }
}

/// A titled block of rows in the grid: one keymap group, or several merged.
struct Section {
    /// `None`: the first group's label.
    label: Option<&'static str>,
    groups: &'static [Group],
}

const fn one(g: &'static [Group]) -> Section {
    Section {
        label: None,
        groups: g,
    }
}

const KEYBOARD_COLUMNS: [&[Section]; 3] = [
    &[
        one(&[Group::Face]),
        one(&[Group::DPad]),
        one(&[Group::Shoulders]),
    ],
    &[one(&[Group::LeftStick]), one(&[Group::RightStick])],
    &[one(&[Group::Touchpad]), one(&[Group::System])],
];

/// On a pad only the stick presses can be rebound, so both sticks share a section
/// and the shoulders move over to even out the columns.
const PAD_COLUMNS: [&[Section]; 3] = [
    &[one(&[Group::Face]), one(&[Group::DPad])],
    &[
        one(&[Group::Shoulders]),
        Section {
            label: Some("Sticks"),
            groups: &[Group::LeftStick, Group::RightStick],
        },
    ],
    &[one(&[Group::Touchpad]), one(&[Group::System])],
];

impl Section {
    fn label(&self) -> &'static str {
        self.label
            .or_else(|| self.groups.first().map(|g| g.label()))
            .unwrap_or("")
    }
}
const ROW_H: f32 = 38.0;
const HEAD_H: f32 = 34.0;

/// The controls shown in a section. Stick directions and touchpad swipes have no
/// pad source (the sticks pass through as-is), so they only appear for the keyboard.
fn rows(sec: &Section, d: Domain) -> impl Iterator<Item = &'static keymap::Control> {
    keymap::CONTROLS
        .iter()
        .filter(move |c| sec.groups.contains(&c.group) && (d == Domain::Keyboard || c.pad))
}

fn binding_grid(app: &mut BreachApp, ui: &mut Ui, grid: Rect, d: Domain) {
    let bindings = keymap::bindings(&app.config.global.keymap, d);
    let disabled = keymap::is_disabled(&app.config.global.keymap, d);
    let gap = 36.0;
    let col_w = (grid.width() - gap * 2.0) / 3.0;
    let columns = match d {
        Domain::Keyboard => &KEYBOARD_COLUMNS,
        Domain::Pad => &PAD_COLUMNS,
    };
    let height = columns
        .iter()
        .map(|groups| {
            groups
                .iter()
                .map(|sec| HEAD_H + rows(sec, d).count() as f32 * ROW_H + 14.0)
                .sum::<f32>()
        })
        .fold(0.0, f32::max);
    let mut action: Option<(&'static str, Option<String>)> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(grid), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("controls-grid")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(vec2(grid.width(), height), Sense::hover());
                for (ci, sections) in columns.iter().enumerate() {
                    let x = area.min.x + ci as f32 * (col_w + gap);
                    let mut y = area.min.y;
                    for sec in *sections {
                        let p = ui.painter().clone();
                        let cap = widgets::caps_label(&p, sec.label());
                        p.galley(
                            pos2(x, y + HEAD_H - cap.size().y - 8.0),
                            cap,
                            theme::TEXT_SUBTLE,
                        );
                        y += HEAD_H;
                        for c in rows(sec, d) {
                            let r = Rect::from_min_size(pos2(x, y), vec2(col_w, ROW_H));
                            p.hline(
                                r.x_range(),
                                r.max.y - 0.5,
                                Stroke::new(1.0, theme::white_a(4)),
                            );
                            let lg = widgets::text_elided(
                                &p,
                                c.label,
                                theme::inter(14.0, Weight::Medium),
                                theme::TEXT_SECONDARY,
                                col_w - 170.0,
                            );
                            p.galley(
                                pos2(r.min.x, r.center().y - lg.size().y / 2.0),
                                lg,
                                theme::TEXT_SECONDARY,
                            );
                            let chip = Rect::from_min_max(
                                pos2(r.max.x - 150.0, r.center().y - 14.0),
                                pos2(r.max.x, r.center().y + 14.0),
                            );
                            if let Some(a) =
                                chip_ui(app, ui, chip, d, c.name, bindings.get(c.name), disabled)
                            {
                                action = Some((c.name, a));
                            }
                            y += ROW_H;
                        }
                        y += 14.0;
                    }
                }
            });
    });
    match action {
        Some((control, Some(input))) => bind(app, d, control, &input),
        Some((control, None)) => {
            keymap::unbind(&mut app.config.global.keymap, d, control);
            changed(app);
        }
        None => {}
    }
}

/// One binding button. Returns `Some(Some(input))` to bind, `Some(None)` to clear.
fn chip_ui(
    app: &mut BreachApp,
    ui: &mut Ui,
    chip: Rect,
    d: Domain,
    control: &'static str,
    current: Option<&String>,
    disabled: bool,
) -> Option<Option<String>> {
    let id = widgets::id_at(&format!("bind-{control}"), chip);
    let resp = ui.interact(chip, id, Sense::click());
    let capturing = app
        .controls
        .capture
        .as_ref()
        .is_some_and(|c| c.domain == d && c.control == control);
    let p = ui.painter();
    let (fill, stroke) = if capturing {
        (
            theme::with_alpha(theme::ACCENT, 0.12),
            Stroke::new(1.5, theme::ACCENT),
        )
    } else if resp.hovered() {
        (theme::white_a(8), Stroke::new(1.0, theme::white_a(20)))
    } else {
        (theme::white_a(4), Stroke::new(1.0, theme::white_a(10)))
    };
    p.rect(chip, theme::PILL, fill, stroke, StrokeKind::Inside);
    let (text, color) = if capturing {
        ("Press…".to_owned(), theme::ACCENT)
    } else {
        match current {
            Some(i) if !disabled => (input_label(d, i), theme::TEXT),
            _ => ("—".to_owned(), theme::TEXT_SUBTLE),
        }
    };
    let g = widgets::text_elided(
        p,
        &text,
        theme::inter(13.0, Weight::SemiBold),
        color,
        chip.width() - 20.0,
    );
    p.galley(chip.center() - g.size() / 2.0, g, color);
    let label = format!("{control}: {text}");
    resp.widget_info(move || {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label.clone())
    });
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);

    let mut out = None;
    if resp.secondary_clicked() && current.is_some() {
        app.controls.capture = None;
        return Some(None);
    }
    if resp.clicked() {
        if capturing && d == Domain::Keyboard {
            // A second click on the capturing button binds the left mouse button.
            app.controls.capture = None;
            return Some(Some("Mouse:Left".to_owned()));
        }
        app.controls.capture = Some(Capture {
            domain: d,
            control,
            mods: ui.input(|i| i.modifiers),
        });
    }
    if d == Domain::Pad {
        let popup_id = egui::Popup::default_response_id(&resp);
        egui::Popup::from_toggle_button_response(&resp)
            .frame(popup_frame())
            .width(220.0)
            .show(|ui| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for s in keymap::PAD_SOURCES {
                            if menu_item(
                                ui,
                                keymap::pad_source_label(s),
                                None,
                                current.is_some_and(|c| c == s),
                            ) {
                                out = Some(Some((*s).to_owned()));
                            }
                        }
                    });
            });
        if out.is_some() {
            egui::Popup::close_id(ui.ctx(), popup_id);
            app.controls.capture = None;
        } else if capturing && !egui::Popup::is_id_open(ui.ctx(), popup_id) && !resp.clicked() {
            app.controls.capture = None;
        }
    }
    out
}

fn extras(app: &mut BreachApp, ui: &mut Ui, r: Rect) {
    let p = ui.painter().clone();
    let col = (r.width() - 72.0) / 3.0;
    let label = |x: f32, s: &str| {
        let g = widgets::text(
            &p,
            s,
            theme::inter(14.0, Weight::Medium),
            theme::TEXT,
            0.0,
            None,
            None,
        );
        p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, theme::TEXT);
    };
    let map = &mut app.config.global.keymap;
    let mut dirty = false;

    // Mouse sensitivity (0.1–5.0, default 1.0).
    label(r.min.x, "Mouse sensitivity");
    let current = map
        .get(keymap::MOUSE_SENSITIVITY)
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(1.0);
    let mut tenths = (current * 10.0).round() as i64;
    let sr = Rect::from_min_max(
        pos2(r.min.x + col - 210.0, r.min.y),
        pos2(r.min.x + col, r.max.y),
    );
    if slider(
        ui,
        sr,
        &mut tenths,
        1,
        50,
        |v| format!("{:.1}×", v as f32 / 10.0),
        "Mouse sensitivity",
    ) {
        if tenths == 10 {
            map.remove(keymap::MOUSE_SENSITIVITY);
        } else {
            map.insert(
                keymap::MOUSE_SENSITIVITY.into(),
                format!("{:.1}", tenths as f32 / 10.0),
            );
        }
        dirty = true;
    }

    // Touch particle skin.
    let x2 = r.min.x + col + 36.0;
    label(x2, "Touch effect");
    let skin = map
        .get(keymap::TOUCH_PARTICLE_SKIN)
        .cloned()
        .unwrap_or_else(|| "Classic".into());
    let pr = Rect::from_min_max(
        pos2(x2 + col - 170.0, r.center().y - 18.0),
        pos2(x2 + col, r.center().y + 18.0),
    );
    let resp = select_pill(ui, pr, &skin, "Touch effect");
    let mut picked = None;
    egui::Popup::from_toggle_button_response(&resp)
        .frame(popup_frame())
        .width(pr.width())
        .show(|ui| {
            for s in keymap::TOUCH_SKINS {
                if menu_item(ui, s, None, skin == *s) {
                    picked = Some(*s);
                }
            }
        });
    if let Some(s) = picked {
        if s == "Classic" {
            map.remove(keymap::TOUCH_PARTICLE_SKIN);
        } else {
            map.insert(keymap::TOUCH_PARTICLE_SKIN.into(), s.into());
        }
        egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        dirty = true;
    }

    // Touch cursor image.
    let x3 = x2 + col + 36.0;
    label(x3, "Touch cursor");
    let mut on = !map.contains_key(keymap::TOUCH_CURSOR_IMAGE);
    if widgets::switch(
        ui,
        pos2(x3 + col - 48.0, r.center().y - 14.0),
        &mut on,
        "Touch cursor",
    )
    .changed()
    {
        if on {
            map.remove(keymap::TOUCH_CURSOR_IMAGE);
        } else {
            map.insert(keymap::TOUCH_CURSOR_IMAGE.into(), "Off".into());
        }
        dirty = true;
    }
    if dirty {
        changed(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key the capture can produce must be accepted by the emulator
    /// (or be one of its reserved hotkeys, which the capture refuses).
    #[test]
    fn captured_keys_validate() {
        for key in Key::ALL {
            let Some(name) = sdl_key(*key) else { continue };
            if keymap::RESERVED_KEYS.contains(&name) {
                continue;
            }
            let mut m = keymap::Keymap::new();
            m.insert("Cross".into(), name.into());
            assert!(keymap::validate(&m).is_empty(), "{name}");
        }
        for (_, name) in [
            ("", "Left Shift"),
            ("", "Left Ctrl"),
            ("", "Left Alt"),
            ("", "Left GUI"),
        ] {
            let mut m = keymap::Keymap::new();
            m.insert("Cross".into(), name.into());
            assert!(keymap::validate(&m).is_empty(), "{name}");
        }
    }
}
