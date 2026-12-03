//! The charts' colours hold the contrast minimums in every built-in theme, light and dark (standards/accessibility.md,
//! "Seeing"), and series differ by more than colour.

use craft_theme::{Appearance, Contrast, Mode, Rgba, Size, TextSize, builtins, contrast_ratio, resolve};
use retirecraft_charts::{ChartStyle, LINE_CONTRAST, TEXT_CONTRAST, fill_backdrops, least_contrast};

fn rgba(c: egui::Color32) -> Rgba {
    Rgba(c.to_srgba_unmultiplied())
}

#[test]
fn every_mark_holds_its_contrast_over_each_fill_it_can_lie_on_in_every_built_in_theme() {
    let mut failures = Vec::new();
    for theme in builtins() {
        for mode in [Mode::Light, Mode::Dark] {
            for contrast in [Contrast::Standard, Contrast::High] {
                let appearance = Appearance {
                    mode,
                    contrast,
                    size: Size::Compact,
                    text_size: TextSize::Small,
                    reduced_motion: false,
                };
                let t = resolve(theme, appearance, None).tokens;
                for (name, surface) in [("background", t.color.surface.background), ("panel", t.color.surface.panel)] {
                    let who = format!("{} {mode:?} {contrast:?} on {name}", theme.id.as_str());
                    let style = ChartStyle::on_surface(&t, surface);
                    let fills: Vec<Rgba> = style.fills.iter().copied().map(rgba).collect();
                    let under = fill_backdrops(surface, &fills);
                    let mut check = |what: String, mark: egui::Color32, over: &[Rgba]| {
                        let least = least_contrast(rgba(mark), over);
                        if least < LINE_CONTRAST {
                            failures.push(format!("{who}: {what} {least:.2}"));
                        }
                    };
                    assert!(style.edges.len() >= 8, "a style has an edge for each of eight series");
                    assert!(style.edges.len() >= 8, "a style has an edge for each of eight series");
                    for i in 0..style.edges.len() {
                        check(format!("series {i} edge"), style.edge(i), &under);
                        check(format!("series {i} line"), style.line(i), &[surface]);
                    }
                    check("marker".into(), style.marker, &under);
                    // Text holds 4.5:1 unless no text token of the theme can.
                    let text = contrast_ratio(rgba(style.text), surface);
                    let best = [t.color.text.normal, t.color.text.muted]
                        .iter()
                        .map(|c| contrast_ratio(*c, surface))
                        .fold(0.0, f64::max);
                    if text + 1e-9 < best.min(TEXT_CONTRAST) {
                        failures.push(format!("{who}: text {text:.2}, though a token gives {best:.2}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "marks below the minimum:\n{}", failures.join("\n"));
}

#[test]
fn the_first_eight_series_each_differ_by_pattern_and_by_dash_with_marker() {
    let t = crate::series_charts::tokens(Mode::Light);
    let style = ChartStyle::from_tokens(&t);
    let patterns: std::collections::HashSet<_> = (0..8).map(|i| style.pattern(i)).collect();
    let strokes: std::collections::HashSet<_> = (0..8).map(|i| (style.dash_of(i), style.marker_of(i))).collect();
    assert_eq!(patterns.len(), 8);
    assert_eq!(strokes.len(), 8);
}
