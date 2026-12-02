//! The icon's tests: the shape of every size, the macOS margin, the launcher PNG and the `.icns`
//! container.

use retirecraft_icon::{
    APPLE_MARGIN, CORNER_RADIUS, LAUNCHER_MAX_BYTES, LAUNCHER_MAX_PX, launcher_png, pack_icns, png_bytes, render,
    render_with_margin,
};

const SIZES: [u32; 10] = [16, 24, 32, 48, 64, 128, 256, 512, 1024, 100];

fn alpha(img: &image::RgbaImage, x: u32, y: u32) -> u8 {
    img.get_pixel(x, y).0[3]
}

#[test]
fn every_size_has_transparent_corners_and_an_opaque_centre() {
    for size in SIZES {
        let icon = render(size);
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
    let icon = render(size);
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
    let framed = render_with_margin(1024, APPLE_MARGIN);
    let full = render(1024);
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
    let a = png_bytes(&render(16)).expect("encodes");
    let b = png_bytes(&render(32)).expect("encodes");
    let icns = pack_icns(&[(*b"icp4", a.clone()), (*b"icp5", b.clone())]).expect("packs");
    assert_eq!(&icns[..4], b"icns");
    let total = u32::from_be_bytes(icns[4..8].try_into().expect("four bytes")) as usize;
    assert_eq!(total, icns.len(), "the header counts the whole file");
    let first = u32::from_be_bytes(icns[12..16].try_into().expect("four bytes")) as usize;
    assert_eq!(first, a.len() + 8);
    assert_eq!(&icns[8 + first..8 + first + 4], b"icp5", "the second entry follows the first");
    assert_eq!(icns.len(), 8 + first + b.len() + 8);
}
