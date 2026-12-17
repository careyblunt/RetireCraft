//! Headings in the accessibility tree (docs/07 §11.7 C9, AGENTS.md rule 21): where a heading's node sits.

use crate::uk::measured;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::vec2;
use craft::ui::contract::{Role, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::testing::Fixture;
use retirecraft_ui::outline;

/// The names of the window's nodes in the order a screen reader reads them.
pub fn reading_order(window: &Fixture) -> Vec<String> {
    let tree = window.tree();
    let mut names = Vec::new();
    let mut pending: Vec<_> = tree.root_key().into_iter().collect();
    while let Some(key) = pending.pop() {
        names.push(tree.name_of(key).unwrap_or_default().to_owned());
        pending.extend(tree.seen_children_of(key).into_iter().rev());
    }
    names
}

/// Each heading of the window in reading order: its name and its outline level (AccessKit's level, plus one).
pub fn headings_in_order(window: &Fixture) -> Vec<(String, Option<usize>)> {
    let tree = window.tree();
    let mut headings = Vec::new();
    let mut pending: Vec<_> = tree.root_key().into_iter().collect();
    while let Some(key) = pending.pop() {
        if tree.role_of(key) == Some(Role::Node(AccessRole::Heading)) {
            let name = tree.name_of(key).unwrap_or_default().to_owned();
            headings.push((name, tree.level_of(key).map(|level| level + 1)));
        }
        pending.extend(tree.seen_children_of(key).into_iter().rev());
    }
    headings
}

/// Where a heading in `headings` goes deeper than the one before it by more than one level: a level skipped.
pub fn skipped_levels(headings: &[(String, Option<usize>)]) -> Vec<String> {
    headings
        .iter()
        .zip(headings.iter().skip(1))
        .filter(|(before, after)| after.1.unwrap_or(0) > before.1.unwrap_or(0) + 1)
        .map(|(before, after)| format!("{before:?} then {after:?}"))
        .collect()
}

/// Where a heading of `headings` that sits inside the section headed `section`, one of `inside`, is not deeper than that
/// section (#323): each found, by the start of its name, or named as missing.
pub fn deeper_inside(headings: &[(String, Option<usize>)], section: &str, inside: &[&str]) -> Vec<String> {
    let level = |name: &str| headings.iter().find(|(n, _)| n.starts_with(name)).map(|(_, level)| level.unwrap_or(0));
    let Some(outer) = level(section) else { return vec![format!("no heading {section:?}")] };
    inside
        .iter()
        .filter_map(|name| match level(name) {
            None => Some(format!("no heading {name:?}")),
            Some(inner) if inner <= outer => Some(format!("{name:?} at {inner} is not under {section:?} at {outer}")),
            Some(_) => None,
        })
        .collect()
}

#[test]
fn a_heading_measured_before_it_is_drawn_is_one_node_in_its_place() {
    let mut window = Fixture::new(|ui| {
        measured(ui, |ui| {
            Stack::new().show(ui, |ui, _| {
                Text::new("Before").show(ui);
                outline::heading(ui, "Heading A");
                Text::new("Body").show(ui);
            });
        })
    });
    window.window(vec2(800.0, 600.0)).idle(3);
    let tree = window.tree();
    let headings: Vec<&str> = tree
        .with_role(Role::Node(AccessRole::Heading))
        .into_iter()
        .map(|k| tree.name_of(k).unwrap_or_default())
        .collect();
    assert_eq!(headings, ["Heading A"], "one heading, named by its text");
    let order = reading_order(&window);
    let at = |name: &str| order.iter().position(|n| n == name);
    let placed = [at("Before"), at("Heading A"), at("Body")];
    assert!(placed.iter().all(Option::is_some), "all in the tree: {order:?}");
    assert!(placed.windows(2).all(|w| w[0] < w[1]), "the heading is read between the text around it: {order:?}");
}
