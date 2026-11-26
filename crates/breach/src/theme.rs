//! Design tokens from the Breach canvas, fonts, and the egui style built from them.

use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};

// Colours -----------------------------------------------------------------

pub const BG: Color32 = Color32::from_rgb(0x07, 0x0B, 0x10);
pub const SURFACE: Color32 = Color32::from_rgb(0x0E, 0x15, 0x1D);
pub const RAISED: Color32 = Color32::from_rgb(0x12, 0x1B, 0x24);
/// Avatar disc and other quiet fills.
pub const AVATAR: Color32 = Color32::from_rgb(0x1E, 0x2A, 0x35);
/// Switch track when off.
pub const TRACK_OFF: Color32 = Color32::from_rgb(0x2A, 0x37, 0x43);

pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEE, 0xF3);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xC9, 0xD3, 0xDC);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0xA9, 0xB4, 0xBF);
pub const TEXT_SUBTLE: Color32 = Color32::from_rgb(0x86, 0x93, 0xA0);
pub const WHITE: Color32 = Color32::WHITE;

pub const ACCENT: Color32 = Color32::from_rgb(0x5C, 0xE1, 0xE6);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x04, 0x16, 0x1A);

pub const STATUS_IN_GAME: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
pub const STATUS_UNKNOWN: Color32 = Color32::from_rgb(0x86, 0x93, 0xA0);
// Not in the canvas (it only shows In game / Unknown); picked to read as a scale.
pub const STATUS_MAIN_MENU: Color32 = Color32::from_rgb(0xFF, 0xC5, 0x6E);
pub const STATUS_LOGO: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x6B);
pub const STATUS_NO_BOOT: Color32 = Color32::from_rgb(0xF8, 0x71, 0x71);

/// "Experimental" tag text (on 14 % alpha); used by the Settings editor in phase 4.
#[allow(dead_code)]
pub const EXPERIMENTAL: Color32 = Color32::from_rgb(0xFF, 0xC5, 0x6E);

pub const TROPHY_PLATINUM: Color32 = Color32::from_rgb(0x7C, 0xC4, 0xFF);
pub const TROPHY_GOLD: Color32 = Color32::from_rgb(0xF5, 0xC4, 0x51);
pub const TROPHY_SILVER: Color32 = Color32::from_rgb(0xC3, 0xCB, 0xD3);
pub const TROPHY_BRONZE: Color32 = Color32::from_rgb(0xD9, 0x92, 0x5F);

/// White at `pct` percent alpha (hairlines are 6–14 %).
pub fn white_a(pct: u8) -> Color32 {
    Color32::from_white_alpha((u16::from(pct.min(100)) * 255 / 100) as u8)
}

/// Background colour at `alpha` (0–1), for the backdrop fades.
pub fn bg_a(alpha: f32) -> Color32 {
    with_alpha(BG, alpha)
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn status_color(status: breach_core::compat::Status) -> Color32 {
    use breach_core::compat::Status;
    match status {
        Status::InGame => STATUS_IN_GAME,
        Status::MainMenu => STATUS_MAIN_MENU,
        Status::Logo => STATUS_LOGO,
        Status::DoesntBoot => STATUS_NO_BOOT,
        Status::Unknown => STATUS_UNKNOWN,
    }
}

// Radii and spacing ----------------------------------------------------------

pub const PILL: u8 = 255; // egui radii are u8; 255 is "fully round" for our sizes.
pub const CARD_RADIUS: u8 = 24;
pub const CARD_RADIUS_SMALL: u8 = 20;
pub const TILE_RADIUS: u8 = 16;

pub const GUTTER: f32 = 48.0;
pub const TOP_BAR_PAD: f32 = 24.0;
pub const PRIMARY_BUTTON_H: f32 = 58.0;
pub const CONTROL_H: f32 = 44.0;

pub const MIN_WINDOW: [f32; 2] = [1100.0, 700.0];
pub const DEFAULT_WINDOW: [f32; 2] = [1440.0, 900.0];

// Fonts ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
}

const FONTS: &[(&str, &[u8])] = &[
    (
        "inter-400",
        include_bytes!("../../../assets/fonts/Inter-400.ttf"),
    ),
    (
        "inter-500",
        include_bytes!("../../../assets/fonts/Inter-500.ttf"),
    ),
    (
        "inter-600",
        include_bytes!("../../../assets/fonts/Inter-600.ttf"),
    ),
    (
        "inter-700",
        include_bytes!("../../../assets/fonts/Inter-700.ttf"),
    ),
    (
        "sora-600",
        include_bytes!("../../../assets/fonts/Sora-600.ttf"),
    ),
    (
        "sora-700",
        include_bytes!("../../../assets/fonts/Sora-700.ttf"),
    ),
    (
        "sora-800",
        include_bytes!("../../../assets/fonts/Sora-800.ttf"),
    ),
];

fn family(name: &'static str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// Inter (UI text). Regular–Bold.
pub fn inter(size: f32, weight: Weight) -> FontId {
    let name = match weight {
        Weight::Regular => "inter-400",
        Weight::Medium => "inter-500",
        Weight::SemiBold => "inter-600",
        Weight::Bold | Weight::ExtraBold => "inter-700",
    };
    FontId::new(size, family(name))
}

/// Sora (headings). SemiBold–ExtraBold.
pub fn sora(size: f32, weight: Weight) -> FontId {
    let name = match weight {
        Weight::Regular | Weight::Medium | Weight::SemiBold => "sora-600",
        Weight::Bold => "sora-700",
        Weight::ExtraBold => "sora-800",
    };
    FontId::new(size, family(name))
}

pub fn install(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in FONTS {
        defs.font_data
            .insert((*name).to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![(*name).to_owned()];
        chain.extend(fallback.iter().cloned());
        defs.families.insert(family(name), chain);
    }
    if let Some(prop) = defs.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "inter-400".to_owned());
    }
    ctx.set_fonts(defs);

    ctx.all_styles_mut(|style| {
        use egui::{FontId as F, TextStyle};
        style.text_styles = [
            (TextStyle::Small, F::new(12.0, family("inter-400"))),
            (TextStyle::Body, F::new(14.0, family("inter-400"))),
            (TextStyle::Button, F::new(14.0, family("inter-600"))),
            (TextStyle::Heading, F::new(30.0, family("sora-700"))),
            (TextStyle::Monospace, F::new(12.5, FontFamily::Monospace)),
        ]
        .into();
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.extreme_bg_color = RAISED;
        v.faint_bg_color = SURFACE;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = with_alpha(ACCENT, 0.35);
        v.selection.stroke.color = ACCENT;
        v.text_cursor.stroke.color = ACCENT;
        v.window_stroke.color = white_a(7);
        v.widgets.noninteractive.bg_stroke.color = white_a(7);
        style.spacing.scroll.floating = true;
    });
}
