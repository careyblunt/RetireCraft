//! The accent palette (#411): a chart that opts in draws in tones of the theme's accent, not its data series, and holds
//! the same contrast minimums; a chart that doesn't keeps the data series.

use craft_theme::{Appearance, Contrast, Mode, Rgba, Size, TextSize, Tokens, builtins, contrast_ratio, over, resolve};
use retirecraft_charts::{
    ChartStyle, FanColours, LINE_CONTRAST, Palette, TEXT_CONTRAST, accent_tones, backdrops, fill_backdrops,
    least_contrast,
};

/// The app's accent seed (#359), as the app gives it to craft-theme.
const SEED: Rgba = Rgba::rgb(0x74, 0x09, 0xB1);

fn rgba(c: egui::Color32) -> Rgba {
    Rgba(c.to_srgba_unmultiplied())
}

fn appearance(mode: Mode, contrast: Contrast) -> Appearance {
    Appearance { mode, contrast, size: Size::Compact, text_size: TextSize::Small, reduced_motion: false }
}

/// The suite default theme's tokens in `mode`, with the app's accent seed.
fn seeded(mode: Mode) -> Tokens {
    let theme = builtins().iter().find(|t| t.id.as_str() == craft_theme::SUITE_DEFAULT).unwrap().with_accent(SEED);
    resolve(&theme, appearance(mode, Contrast::Standard), None).tokens
}

/// The distance between two OKLCH hues, in degrees.
fn hue_distance(a: Rgba, b: Rgba) -> f64 {
    let d = (a.to_oklch().h - b.to_oklch().h).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// The surfaces a chart can be drawn on.
fn surfaces(t: &Tokens) -> [(&'static str, Rgba); 3] {
    [("background", t.color.surface.background), ("panel", t.color.surface.panel), ("chrome", t.color.surface.chrome)]
}

#[test]
fn the_accent_palette_s_marks_and_fills_take_the_accent_s_hue_not_the_data_series() {
    for mode in [Mode::Light, Mode::Dark] {
        let t = seeded(mode);
        let accent = t.color.accent.solid;
        let red = t.color.data.series[0];
        for (name, surface) in surfaces(&t) {
            let fan = FanColours::on_surface_in(&t, surface, Palette::Accent);
            let style = ChartStyle::on_surface_in(&t, surface, Palette::Accent);
            // A fill is judged as it shows: composited over the surface.
            let shown = |c: egui::Color32| over(rgba(c), surface);
            let mut marks = vec![
                ("fan band edge", rgba(fan.band_edge)),
                ("fan median", rgba(fan.median)),
                ("bar edge", rgba(style.edge(0))),
                ("bar fill", shown(style.fill(0))),
            ];
            marks.extend(fan.bands.iter().map(|b| ("fan band fill", shown(*b))));
            for (what, c) in marks {
                let (near, far) = (hue_distance(c, accent), hue_distance(c, red));
                assert!(
                    near < 20.0 && far > near,
                    "{mode:?} on {name}: {what} {} is {near:.0}° from the accent and {far:.0}° from the data red",
                    c.to_hex()
                );
            }
        }
    }
}

#[test]
fn the_strong_accent_goes_on_the_marks_where_it_holds_and_a_lighter_accent_tone_where_it_does_not() {
    for mode in [Mode::Light, Mode::Dark] {
        let t = seeded(mode);
        let surface = t.color.surface.background;
        let strong = t.color.accent.strong;
        let fan = FanColours::on_surface_in(&t, surface, Palette::Accent);
        let edge = rgba(fan.band_edge);
        if contrast_ratio(strong, surface) >= LINE_CONTRAST {
            assert_eq!(edge, strong, "{mode:?}: the strong accent holds on the surface, so the marks take it");
        } else {
            assert!(
                accent_tones(&t).contains(&edge),
                "{mode:?}: the marks take another accent tone, not {}",
                edge.to_hex()
            );
            assert!(
                edge.to_oklch().l > strong.to_oklch().l,
                "{mode:?}: the tone that replaces the strong accent on a dark surface is lighter"
            );
        }
        // The fills are tints: lighter on the surface than the marks over them stand out from.
        for fill in &fan.bands {
            assert!(contrast_ratio(over(rgba(*fill), surface), surface) < contrast_ratio(edge, surface));
        }
    }
}

#[test]
fn the_accent_palette_holds_its_contrast_in_every_built_in_theme_seeded_or_not() {
    let mut failures = Vec::new();
    for theme in builtins() {
        for def in [theme.clone(), theme.with_accent(SEED)] {
            for mode in [Mode::Light, Mode::Dark] {
                for contrast in [Contrast::Standard, Contrast::High] {
                    let t = resolve(&def, appearance(mode, contrast), None).tokens;
                    for (name, surface) in surfaces(&t) {
                        let who = format!("{} {mode:?} {contrast:?} on {name}", theme.id.as_str());
                        let fan = FanColours::on_surface_in(&t, surface, Palette::Accent);
                        let fills: Vec<Rgba> = fan.bands.iter().copied().map(rgba).collect();
                        let all = backdrops(surface, &fills);
                        let style = ChartStyle::on_surface_in(&t, surface, Palette::Accent);
                        let bar_fills: Vec<Rgba> = style.fills.iter().copied().map(rgba).collect();
                        let bar = fill_backdrops(surface, &bar_fills);
                        let marks = [
                            ("outer band edge", rgba(fan.band_edge), all.get(..2).unwrap_or(&all)),
                            ("inner band edge", rgba(fan.band_edge), all.get(1..).unwrap_or(&all)),
                            ("median", rgba(fan.median), &all[..]),
                            ("single line", rgba(fan.line), &all[..]),
                            ("year marker", rgba(fan.marker), &all[..]),
                            ("bar edge", rgba(style.edge(0)), &bar[..]),
                            ("bar marker", rgba(style.marker), &bar[..]),
                        ];
                        for (what, mark, under) in marks {
                            let least = least_contrast(mark, under);
                            if least < LINE_CONTRAST {
                                failures.push(format!("{who}: {what} {least:.2}"));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "marks below the minimum:\n{}", failures.join("\n"));
}

#[test]
fn the_accent_palette_leaves_the_chart_text_readable_in_light_and_dark() {
    for mode in [Mode::Light, Mode::Dark] {
        let t = seeded(mode);
        for (name, surface) in surfaces(&t) {
            let style = ChartStyle::on_surface_in(&t, surface, Palette::Accent);
            let text = contrast_ratio(rgba(style.text), surface);
            assert!(text >= TEXT_CONTRAST, "{mode:?} on {name}: chart text {text:.2}");
        }
    }
}

#[test]
fn charts_that_do_not_opt_in_keep_the_data_series() {
    for mode in [Mode::Light, Mode::Dark] {
        let t = seeded(mode);
        let data = t.color.data.series;
        let style = ChartStyle::from_tokens(&t);
        for (i, series) in data.iter().enumerate() {
            // Its channels as straight as egui's premultiplied colours let them be.
            let fill = rgba(style.fill(i));
            let near = fill.0.iter().zip(series.0).take(3).all(|(a, b)| a.abs_diff(b) <= 2);
            assert!(
                near,
                "{mode:?}: series {i}'s fill {} is a tint of data series {i} {}",
                fill.to_hex(),
                series.to_hex()
            );
        }
        let fan = FanColours::from_tokens(&t);
        let edge = rgba(fan.band_edge);
        assert!(data.contains(&edge), "{mode:?}: the fan's bands take a data series, not {}", edge.to_hex());
        assert!(hue_distance(edge, t.color.accent.solid) > 20.0, "{mode:?}: the default fan is not in the accent");
    }
}
