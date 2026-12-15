//! The pieces hubs share (docs/ui-style-guide.md §3, #455): the grid of task tiles.

use craft::behavior::IconId;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Rect, vec2};
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ui::screens::task::{TaskTile, TileStatus, tile_grid};

/// Three tiles whose descriptions differ in length, so their own heights differ.
fn tiles() -> Vec<TaskTile> {
    let tile = |title: &str, description: &str| TaskTile {
        icon: IconId::new("layers"),
        title: title.to_owned(),
        description: description.to_owned(),
        status: TileStatus::Nothing,
    };
    vec![
        tile("Add or change a short thing", "One line."),
        tile(
            "Add or change a long thing",
            "A description long enough to wrap over several lines in a tile, so that this tile's own height is more \
             than the others': its words go on, and on, past the width of one line, and then past another, and then \
             past another again.",
        ),
        tile("Add or change a third thing", "One line too."),
    ]
}

/// The bounds of each tile, by its title: a tile is a group named by its title.
fn tile_bounds(window: &Fixture, tiles: &[TaskTile]) -> Vec<Rect> {
    let tree = window.tree();
    tiles
        .iter()
        .filter_map(|tile| {
            tree.keys()
                .into_iter()
                .filter(|k| {
                    tree.name_of(*k) == Some(tile.title.as_str())
                        && tree.role_of(*k) == Some(Role::Node(AccessRole::Group))
                })
                .find_map(|k| tree.bounds_of(k))
        })
        .collect()
}

#[test]
fn the_tiles_of_a_row_are_as_high_as_the_tallest_and_a_narrow_window_wraps_them() {
    let shown = tiles();
    let drawn = shown.clone();
    let mut window = Fixture::new(move |ui| {
        tile_grid(ui, "test.tiles", &drawn, None);
    });
    window.window(vec2(1280.0, 720.0)).idle(6);
    let wide = tile_bounds(&window, &shown);
    assert_eq!(wide.len(), shown.len(), "each tile is a group named by its title: {wide:?}");
    let first = wide[0];
    for (tile, rect) in shown.iter().zip(&wide) {
        assert!((rect.top() - first.top()).abs() < 0.5, "{} is in the first row: {wide:?}", tile.title);
        assert!((rect.bottom() - first.bottom()).abs() < 0.5, "{} is as high as the tallest: {wide:?}", tile.title);
    }
    // Too narrow for two side by side: one under another, in reading order, each its own height.
    window.window(vec2(480.0, 1400.0)).idle(6);
    let narrow = tile_bounds(&window, &shown);
    assert_eq!(narrow.len(), shown.len());
    assert!(narrow.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "they wrap into a column: {narrow:?}");
    assert!(narrow[1].height() > narrow[0].height() + 1.0, "a tile alone in its row keeps its own height: {narrow:?}");
}
