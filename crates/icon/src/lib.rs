//! The RetireCraft icon: an engraved tortoise on a purple ground (`images/Icon_Source_Image.png`,
//! generated and then reworked by hand by the project lead; ATTRIBUTION.md), with the rounded
//! corners the other Craft apps use. `cargo xtask icons` writes every icon file the packages need
//! from [`render`].
//!
//! Adapted from CashCraft's `crates/icon` (MIT OR Apache-2.0, used under MIT; ATTRIBUTION.md).

use std::fmt;
use std::io;

use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, ImageEncoder, ImageError, RgbaImage};

/// The master: 1024 x 1024, RGB, square, with no transparency.
const SOURCE: &[u8] = include_bytes!("../../../images/Icon_Source_Image.png");

/// The corner radius as a fraction of the tile's side: 56 px on the 256 px icons of
/// storytold/craft-launcher's `assets/nightly-icons` (a fit of a circular arc to the alpha of 17 of
/// the 18 icons; the 18th, deckcraft, has smaller corners), which is 224 px at 1024.
pub const CORNER_RADIUS: f32 = 7.0 / 32.0;

/// Apple's icon grid leaves 100 px of a 1024 px canvas empty on each side.
pub const APPLE_MARGIN: f32 = 100.0 / 1024.0;

/// The most a launcher catalog icon may weigh, in bytes (docs/07 §13.4).
pub const LAUNCHER_MAX_BYTES: usize = 256 * 1024;

/// The widest a launcher catalog icon may be, in pixels (docs/07 §13.4).
pub const LAUNCHER_MAX_PX: u32 = 512;

/// Why an icon could not be made.
#[derive(Debug)]
pub enum IconError {
    /// The artwork could not be read, or an image could not be encoded.
    Image(ImageError),
    /// No size of the launcher PNG fits the byte limit; `smallest` is what the smallest came to.
    TooLarge { smallest: usize, limit: usize },
    /// An `.icns` entry is too large for the format.
    Icns(io::Error),
}

impl fmt::Display for IconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Image(e) => write!(f, "image: {e}"),
            Self::TooLarge { smallest, limit } => {
                write!(f, "the smallest launcher PNG is {smallest} bytes, over the limit of {limit}")
            }
            Self::Icns(e) => write!(f, "icns: {e}"),
        }
    }
}

impl std::error::Error for IconError {}

impl From<ImageError> for IconError {
    fn from(e: ImageError) -> Self {
        Self::Image(e)
    }
}

/// The icon at `size` x `size`, the tile filling it, with transparent corners.
pub fn render(size: u32) -> Result<RgbaImage, IconError> {
    render_with_margin(size, 0.0)
}

/// The icon at `size` x `size` with a transparent border of `margin` times the side on every
/// side ([`APPLE_MARGIN`] for macOS). A master that cannot be read is an error.
pub fn render_with_margin(size: u32, margin: f32) -> Result<RgbaImage, IconError> {
    render_from(SOURCE, size, margin)
}

/// [`render_with_margin`] for the encoded image `source` in place of the master.
pub fn render_from(source: &[u8], size: u32, margin: f32) -> Result<RgbaImage, IconError> {
    let mut out = RgbaImage::new(size, size);
    let source = image::load_from_memory(source)?;
    let margin = margin.clamp(0.0, 0.45);
    let inner = ((size as f32) * (1.0 - 2.0 * margin)).round().max(1.0) as u32;
    let mut tile = imageops::resize(&source.to_rgba8(), inner, inner, FilterType::Lanczos3);
    round_corners(&mut tile);
    let off = i64::from((size - inner.min(size)) / 2);
    imageops::overlay(&mut out, &tile, off, off);
    Ok(out)
}

/// Makes the corners of a square image transparent, with an antialiased edge.
fn round_corners(tile: &mut RgbaImage) {
    let side = tile.width() as f32;
    let r = side * CORNER_RADIUS;
    const SUB: u32 = 4;
    for (x, y, px) in tile.enumerate_pixels_mut() {
        let (x, y) = (x as f32, y as f32);
        // Pixels on a straight edge or in the middle are not near a corner's arc.
        if (x >= r && x + 1.0 <= side - r) || (y >= r && y + 1.0 <= side - r) {
            continue;
        }
        let mut inside = 0;
        for j in 0..SUB {
            for i in 0..SUB {
                let sx = x + (i as f32 + 0.5) / SUB as f32;
                let sy = y + (j as f32 + 0.5) / SUB as f32;
                let dx = sx - sx.clamp(r, side - r);
                let dy = sy - sy.clamp(r, side - r);
                if dx * dx + dy * dy <= r * r {
                    inside += 1;
                }
            }
        }
        px.0[3] = (f32::from(px.0[3]) * inside as f32 / (SUB * SUB) as f32).round() as u8;
    }
}

/// The icon as a PNG for the launcher catalog: the widest multiple of 32 px from 512 down to 256
/// that fits [`LAUNCHER_MAX_BYTES`]. If none fits, it is an error.
pub fn launcher_png() -> Result<Vec<u8>, IconError> {
    launcher_png_within(LAUNCHER_MAX_BYTES)
}

/// [`launcher_png`] with `limit` bytes in place of [`LAUNCHER_MAX_BYTES`].
pub fn launcher_png_within(limit: usize) -> Result<Vec<u8>, IconError> {
    let mut smallest = 0;
    for size in (8..=LAUNCHER_MAX_PX / 32).rev().map(|n| n * 32) {
        let bytes = png_bytes(&render(size)?)?;
        if bytes.len() <= limit {
            return Ok(bytes);
        }
        smallest = bytes.len();
    }
    Err(IconError::TooLarge { smallest, limit })
}

/// The macOS `.icns`: the slots from 16 to 1024 px and the 2x slots, with Apple's margin from
/// 128 px up, where it still leaves room for the drawing.
pub fn icns() -> Result<Vec<u8>, IconError> {
    let mut slots = Vec::new();
    for (kind, size) in [
        (*b"icp4", 16),
        (*b"icp5", 32),
        (*b"icp6", 64),
        (*b"ic07", 128),
        (*b"ic08", 256),
        (*b"ic09", 512),
        (*b"ic10", 1024),
        (*b"ic11", 32),
        (*b"ic12", 64),
        (*b"ic13", 256),
        (*b"ic14", 512),
    ] {
        let icon = render_with_margin(size, if size >= 128 { APPLE_MARGIN } else { 0.0 })?;
        slots.push((kind, png_bytes(&icon)?));
    }
    pack_icns(&slots).map_err(IconError::Icns)
}

/// `image` as PNG bytes, compressed as hard as the encoder allows.
pub fn png_bytes(image: &RgbaImage) -> Result<Vec<u8>, IconError> {
    let mut bytes = Vec::new();
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, PngFilter::Adaptive).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

/// Packs PNG images into a macOS `.icns`: each entry is a four-letter type (`icp4` 16 px, `icp5`
/// 32, `icp6` 64, `ic07` 128, `ic08` 256, `ic09` 512, `ic10` 1024, `ic11` to `ic14` the 2x slots
/// of 16 to 256) and its PNG data. Every length is big-endian and counts its own header.
pub fn pack_icns(entries: &[([u8; 4], Vec<u8>)]) -> io::Result<Vec<u8>> {
    let too_big = || io::Error::new(io::ErrorKind::InvalidData, "an .icns entry is too large");
    let mut body = Vec::new();
    for (kind, data) in entries {
        let len = u32::try_from(data.len() + 8).map_err(|_| too_big())?;
        body.extend_from_slice(kind);
        body.extend_from_slice(&len.to_be_bytes());
        body.extend_from_slice(data);
    }
    let total = u32::try_from(body.len() + 8).map_err(|_| too_big())?;
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}
