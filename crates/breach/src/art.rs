//! Cover and backdrop images, decoded and blurred off the UI thread.

use std::path::PathBuf;

use breach_core::library::Game;
use egui::ColorImage;
use image::imageops::FilterType;

/// Decoded images for one game, ready to upload as textures.
pub struct DecodedArt {
    pub key: PathBuf,
    pub cover: Option<ColorImage>,
    pub backdrop: Option<ColorImage>,
}

const COVER_MAX: u32 = 512;
const BACKDROP_W: u32 = 96;

fn to_color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

fn decode_png(bytes: &[u8]) -> Option<image::RgbaImage> {
    match image::load_from_memory_with_format(bytes, image::ImageFormat::Png) {
        Ok(img) => Some(img.to_rgba8()),
        Err(e) => {
            tracing::warn!("could not decode game art: {e}");
            None
        }
    }
}

/// Decode `icon0.png` for the cover, and blur `pic0.png` (or the icon) for the backdrop.
pub fn decode(game: &Game) -> DecodedArt {
    let icon = game.icon_png.as_deref().and_then(decode_png);
    let cover = icon.as_ref().map(|img| {
        if img.width() > COVER_MAX || img.height() > COVER_MAX {
            to_color_image(&image::imageops::resize(
                img,
                COVER_MAX,
                COVER_MAX,
                FilterType::Lanczos3,
            ))
        } else {
            to_color_image(img)
        }
    });

    let source = game.backdrop_png.as_deref().and_then(decode_png).or(icon);
    let backdrop = source.map(|img| {
        let h = ((BACKDROP_W as f32) * img.height() as f32 / img.width().max(1) as f32)
            .round()
            .max(1.0) as u32;
        let small = image::imageops::resize(&img, BACKDROP_W, h, FilterType::Triangle);
        to_color_image(&image::imageops::blur(&small, 4.0))
    });

    DecodedArt {
        key: game.path.clone(),
        cover,
        backdrop,
    }
}
