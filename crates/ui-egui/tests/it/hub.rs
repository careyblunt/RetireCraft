//! What the hub screens share in their tests (docs/ui-style-guide.md §2): the hub's parts as the tree has them.

use crate::accounts::Got;
use crate::income::{ANNUITY_TILE, TILE};
use craft::egui::Rect;
use craft::egui::accesskit::Role as AccessRole;
use craft::ui::contract::Role;
use craft::ui::testing::Fixture;

/// The hub's parts as the tree has them: the timeline's panel, then each tile's panel by its title.
pub fn hub_parts(window: &Fixture) -> Got<(Rect, Vec<(String, Rect)>)> {
    let tree = window.tree();
    let groups: Vec<(String, Rect)> = tree
        .with_role(Role::Node(AccessRole::Group))
        .into_iter()
        .filter_map(|k| Some((tree.name_of(k)?.to_owned(), tree.bounds_of(k)?)))
        .collect();
    let timeline = groups
        .iter()
        .find(|(name, _)| name.starts_with("When each starts and stops"))
        .map(|(_, rect)| *rect)
        .ok_or("the timeline's panel is drawn")?;
    let tiles = groups.into_iter().filter(|(name, _)| [TILE, ANNUITY_TILE].contains(&name.as_str())).collect();
    Ok((timeline, tiles))
}
