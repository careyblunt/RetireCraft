//! What the hub screens share in their tests (docs/ui-style-guide.md §2): the hub's parts as the tree has them.

use crate::accounts::Got;
use crate::income::{ANNUITY_TILE, TILE};
use craft::egui::Rect;
use craft::egui::accesskit::Role as AccessRole;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;

/// The hub's parts as the tree has them: the timeline's panel, then each tile's panel by its title.
pub fn hub_parts(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    hub_parts_of(window, "When each starts and stops", &[TILE, ANNUITY_TILE])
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
