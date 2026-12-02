//! The icon's tests: the shape of every size, the macOS margin, the launcher PNG and the `.icns`
//! container.

use retirecraft_icon::{
    APPLE_MARGIN, CORNER_RADIUS, IconError, LAUNCHER_MAX_BYTES, LAUNCHER_MAX_PX, icns, launcher_png,
    launcher_png_within, pack_icns, png_bytes, render, render_from, render_with_margin,
};

const SIZES: [u32; 10] = [16, 24, 32, 48, 64, 128, 256, 512, 1024, 100];

fn alpha(img: &image::RgbaImage, x: u32, y: u32) -> u8 {
    img.get_pixel(x, y).0[3]
}

#[test]
fn every_size_has_transparent_corners_and_an_opaque_centre() {
    for size in SIZES {
        let icon = render(size).expect("renders");
        assert_eq!(icon.dimensions(), (size, size));
        let last = size - 1;
        for (x, y) in [(0, 0), (last, 0), (0, last), (last, last)] {
            assert_eq!(alpha(&icon, x, y), 0, "{size} px: corner ({x}, {y}) is transparent");
        }
        assert_eq!(alpha(&icon, size / 2, size / 2), 255, "{size} px: the centre is opaque");
        // The straight edges are not rounded: the tortoise's shell touches the left one.
        assert_eq!(alpha(&icon, 0, size / 2), 255, "{size} px: the left edge is opaque at mid height");
        assert_eq!(alpha(&icon, size / 2, 0), 255, "{size} px: the top edge is opaque at mid width");
    }
}

#[test]
fn the_corner_follows_the_radius() {
    let size = 1024;
    let icon = render(size).expect("renders");
    let r = size as f32 * CORNER_RADIUS;
    // Along the diagonal the arc is r * (1 - 1/sqrt 2) in from the corner.
    let inset = r * (1.0 - std::f32::consts::FRAC_1_SQRT_2);
    let before = (inset - 3.0) as u32;
    let after = (inset + 3.0) as u32;
    assert_eq!(alpha(&icon, before, before), 0, "outside the arc");
    assert_eq!(alpha(&icon, after, after), 255, "inside the arc");
}

#[test]
fn the_margin_is_empty_and_the_tile_shrinks_into_it() {
    let framed = render_with_margin(1024, APPLE_MARGIN).expect("renders");
    let full = render(1024).expect("renders");
    assert_eq!(alpha(&framed, 50, 512), 0, "the margin is transparent");
    assert_eq!(alpha(&framed, 512, 512), 255);
    assert_eq!(alpha(&framed, 512, 512 - 400), 255, "inside the tile");
    let opaque = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[3] == 255).count();
    assert!(opaque(&framed) < opaque(&full), "the framed tile is smaller");
}

#[test]
fn the_launcher_png_is_within_its_limits() {
    let bytes = launcher_png().expect("the launcher PNG encodes");
    assert!(bytes.len() <= LAUNCHER_MAX_BYTES, "{} bytes", bytes.len());
    let img = image::load_from_memory(&bytes).expect("it decodes").to_rgba8();
    assert!(img.width() <= LAUNCHER_MAX_PX && img.height() <= LAUNCHER_MAX_PX);
    assert_eq!(alpha(&img, 0, 0), 0, "it keeps the transparent corners");
}

#[test]
fn the_icns_lengths_add_up() {
    let a = png_bytes(&render(16).expect("renders")).expect("encodes");
    let b = png_bytes(&render(32).expect("renders")).expect("encodes");
    let icns = pack_icns(&[(*b"icp4", a.clone()), (*b"icp5", b.clone())]).expect("packs");
    assert_eq!(&icns[..4], b"icns");
    let total = u32::from_be_bytes(icns[4..8].try_into().expect("four bytes")) as usize;
    assert_eq!(total, icns.len(), "the header counts the whole file");
    let first = u32::from_be_bytes(icns[12..16].try_into().expect("four bytes")) as usize;
    assert_eq!(first, a.len() + 8);
    assert_eq!(&icns[8 + first..8 + first + 4], b"icp5", "the second entry follows the first");
    assert_eq!(icns.len(), 8 + first + b.len() + 8);
}

#[test]
fn an_unreadable_master_is_an_error_not_a_blank_icon() {
    let result = render_from(b"not an image", 64, 0.0);
    assert!(matches!(result, Err(IconError::Image(_))));
}

#[test]
fn a_launcher_png_over_the_limit_is_an_error() {
    let fits = launcher_png().expect("the real limit is met");
    assert!(matches!(launcher_png_within(1), Err(IconError::TooLarge { limit: 1, .. })));
    assert!(launcher_png_within(fits.len()).is_ok(), "a limit it meets passes");
}

#[test]
fn every_icns_slot_holds_a_png_of_the_size_its_type_names() {
    let file = icns().expect("packs");
    let total = u32::from_be_bytes(file[4..8].try_into().expect("four bytes")) as usize;
    assert_eq!(total, file.len());
    // The format's types: 16 px, then each next one twice as wide; the four retina types are
    // the 2x of 16, 32, 128 and 256 px.
    let plain = ["icp4", "icp5", "icp6", "ic07", "ic08", "ic09", "ic10"];
    let retina = [("ic11", "icp4"), ("ic12", "icp5"), ("ic13", "ic07"), ("ic14", "ic08")];
    let width_of_plain = |kind: &str| plain.iter().position(|k| *k == kind).map(|i| 16u32 << i);
    let mut at = 8;
    let mut count = 0;
    while at < file.len() {
        let kind = std::str::from_utf8(&file[at..at + 4]).expect("an OSType");
        let len = u32::from_be_bytes(file[at + 4..at + 8].try_into().expect("four bytes")) as usize;
        let img = image::load_from_memory(&file[at + 8..at + len]).expect("a PNG");
        let expected = width_of_plain(kind)
            .or_else(|| {
                let (_, base) = retina.iter().find(|(k, _)| *k == kind)?;
                width_of_plain(base).map(|w| w * 2)
            })
            .expect("a type the format knows");
        assert_eq!((img.width(), img.height()), (expected, expected), "{kind}");
        at += len;
        count += 1;
    }
    assert_eq!(at, file.len());
    assert!(count > 0);
}
