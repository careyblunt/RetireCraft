//! What the hub screens share in their tests (docs/ui-style-guide.md §2): the hub's parts as the tree has them.

use crate::accounts::Got;
use crate::income::{ANNUITY_TILE, TILE};
use crate::pension_incomes::TILE as PENSION_TILE;
use craft::egui::Rect;
use craft::egui::accesskit::Role as AccessRole;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;
use retirecraft_ui::shell::View;

/// The hub's parts as the tree has them: the timeline's panel, then each tile's panel by its title.
pub fn hub_parts(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, "When each starts and stops", &[TILE, PENSION_TILE, ANNUITY_TILE])
}

/// A hub's parts as the tree has them: the output's panel, the group whose name starts with `output`, then each tile's
/// panel among `tiles`, by its title.
pub fn hub_parts_of(window: &Fixture, output: &str, tiles: &[&str]) -> Got<(Rect, Vec<(String, Rect)>)> {
    let tree = window.tree();
    let groups: Vec<(String, Rect)> = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .filter_map(|k| Some((tree.name_of(k)?.to_owned(), tree.bounds_of(k)?)))
        .collect();
    let panel = groups
        .iter()
        .find(|(name, _)| name.starts_with(output))
        .map(|(_, rect)| *rect)
        .ok_or_else(|| format!("the output's panel, {output}, is drawn"))?;
    let tiles = groups.into_iter().filter(|(name, _)| tiles.contains(&name.as_str())).collect();
    Ok((panel, tiles))
}

/// What the screen region named `screen` holds, read from the tree's parentage, not from what is in view: a part
/// scrolled out of sight, or with no name, is still the screen's. Groups with no name of their own (the scroll area,
/// the tile grid) are looked into; every other node is a part, by its role and name, in the tree's order.
pub fn screen_parts(window: &Fixture, screen: &str) -> Got<Vec<(Option<Role>, String)>> {
    let tree = window.tree();
    let region = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .find(|k| tree.name_of(*k) == Some(screen))
        .ok_or("the screen's region")?;
    let mut parts = Vec::new();
    let mut pending: Vec<_> = tree.seen_children_of(region).into_iter().rev().collect();
    while let Some(key) = pending.pop() {
        let role = tree.role_of(key);
        let name = tree.name_of(key).unwrap_or_default().to_owned();
        if role == Some(Role::Node(AccessRole::Group)) && name.is_empty() {
            pending.extend(tree.seen_children_of(key).into_iter().rev());
        } else {
            parts.push((role, name));
        }
    }
    Ok(parts)
}

/// Asserts that each of `tiles` is at least as wide as the tile grid promises, a dialog's least content wide
/// (`LeastWidth::Dialog`, `size.dialog.least`), in the theme the window is drawn with (#517): the in-view checks alone
/// passed while a lone tile shrank to a sliver.
#[track_caller]
pub fn tiles_at_least_the_grid_s_width(window: &Fixture, tiles: &[(String, Rect)]) {
    let tokens = (*craft::ui::runtime::env::Env::of_root(window.ctx()).tokens).clone();
    let least = craft::ui::contract::LeastWidth::Dialog.points(&tokens);
    assert!(!tiles.is_empty(), "tiles are drawn");
    for (name, tile) in tiles {
        assert!(tile.width() + 0.5 >= least, "{name} is at least {least} wide: {tile:?}");
    }
}

/// The tiles of each hub, by its view, as the UK sample shows them.
fn hubs() -> Vec<(View, Vec<&'static str>)> {
    vec![
        (View::Income, vec![TILE, PENSION_TILE, ANNUITY_TILE]),
        (View::Accounts, vec!["Add or change an account", "Record a balance", "Add or change contributions"]),
        (View::HomeAndDebts, vec!["Add or change a property", "Add or change a debt", "Record a value or balance"]),
        (View::Expenses, vec![crate::spending::TILE]),
        (View::SpendingRule, vec![crate::spending::RULE_TILE, crate::spending::SEARCH_TILE]),
        (View::Events, vec![crate::events::TILE]),
    ]
}

/// #517: every hub's tiles are at least as wide as the grid promises, a lone tile as well as a row of them, at the
/// reference window size, 1920×1080, and in narrower windows: before the grid took the width it is given, a wider window
/// made them narrower, to a sliver at 1920.
#[test]
fn every_hub_s_tiles_are_at_least_the_grid_s_width_however_wide_the_window() -> Got<()> {
    for (view, titles) in hubs() {
        let (_dir, model) = crate::accounts::uk_shell()?;
        let (mut window, _shell) = crate::accounts::window_over(model, view);
        for width in [1280.0, 1600.0, 1920.0] {
            window.window(craft::egui::vec2(width, 1080.0)).idle(6);
            let (_, tiles) = hub_parts_of(&window, "", &titles)?;
            assert_eq!(tiles.len(), titles.len(), "{view:?} at {width}: each tile is drawn: {tiles:?}");
            tiles_at_least_the_grid_s_width(&window, &tiles);
        }
    }
    Ok(())
}
