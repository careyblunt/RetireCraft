//! The fan's layout maps periods and values onto its plot, paints any input without panicking, and its colours hold the
//! contrast minimums in light and dark themes (standards/accessibility.md, "Seeing").

use craft_theme::{Appearance, Contrast, Mode, Rgba, Size, TextSize, builtins, contrast_ratio, resolve};
use egui::{Context, LayerId, Painter, RawInput, Rect, pos2};
use retirecraft_charts::{Band, ChartStyle, Fan, FanColours, LINE_CONTRAST, TEXT_CONTRAST, backdrops, least_contrast};

fn tokens(mode: Mode) -> craft_theme::Tokens {
    let appearance = Appearance {
        mode,
        contrast: Contrast::Standard,
        size: Size::Compact,
        text_size: TextSize::Small,
        reduced_motion: false,
    };
    let theme = builtins().iter().find(|t| t.id.as_str() == craft_theme::SUITE_DEFAULT).unwrap();
    resolve(theme, appearance, None).tokens
}

/// Runs `f` with a painter inside one egui pass, where fonts can measure text.
fn with_painter(f: impl FnOnce(&Painter)) {
    let ctx = Context::default();
    let mut f = Some(f);
    let mut output = ctx.run_pass(RawInput::default(), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), Rect::EVERYTHING);
        if let Some(f) = f.take() {
            f(&painter);
        }
    });
    // Nothing renders the font atlas here, so its upload is dropped on purpose.
    output.textures_delta.clear();
}

fn labels(n: usize) -> Vec<String> {
    (0..n).map(|i| (2026 + i).to_string()).collect()
}

#[test]
fn every_period_and_value_lands_inside_the_plot_in_order() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let names = labels(33);
    let line: Vec<f64> = (0..33).map(|i| 400_000.0 - 15_000.0 * f64::from(i)).collect();
    let fan = Fan::new(&names).line(&line);
    let rect = Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 320.0));
    with_painter(|painter| {
        let layout = fan.layout(painter, rect, &style, &|v| format!("{v:.0}"));
        assert!(rect.contains_rect(layout.plot), "{:?} in {rect:?}", layout.plot);
        assert_eq!(layout.x(0), layout.plot.left());
        assert_eq!(layout.x(32), layout.plot.right());
        for (i, value) in line.iter().enumerate() {
            assert_eq!(layout.index_at(layout.x(i)), Some(i), "the pointer finds the period it is over");
            let y = layout.y(*value);
            assert!(y >= layout.plot.top() - 0.01 && y <= layout.plot.bottom() + 0.01, "{value} at {y}");
        }
        assert!(layout.y(line[0]) < layout.y(line[32]), "a larger value is higher");
        assert!(
            layout.low <= 0.0 && layout.low <= line[32] && layout.high >= line[0],
            "zero and every value are in range"
        );
    });
}

#[test]
fn a_value_that_is_not_drawn_does_not_widen_the_axis() {
    let one = labels(3);
    let (low, high) = Fan::new(&one).line(&[1.0, 2.0, 3.0]).range();
    for huge in [1e300, -1e300, 1e101] {
        let bands = [Band { low: vec![1.0, huge, 1.0], high: vec![2.0, 2.0, huge] }];
        let line = [1.0, 2.0, 3.0];
        let with = Fan::new(&one).bands(&bands).median(&[huge, 2.0, 2.0]).line(&line).range();
        assert_eq!(with, (low, high), "{huge} is not drawn, so the range is that of the drawable data");
    }
}

#[test]
fn any_input_paints_without_panicking() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
    let colours = FanColours::from_tokens(&tokens(Mode::Dark));
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 200.0));
    let one = labels(1);
    let many = labels(5);
    let odd = vec![f64::NAN, f64::INFINITY, -1.0, 1e300, 0.0];
    let band = Band { low: vec![1.0, f64::NAN, 0.0], high: vec![2.0, 3.0] };
    with_painter(|painter| {
        let fmt = |v: f64| format!("{v}");
        let _ = Fan::new(&[]).paint(painter, rect, &style, &colours, &fmt, Some(0));
        let _ = Fan::new(&one).line(&[5.0]).paint(painter, rect, &style, &colours, &fmt, Some(3));
        let bands = [band.clone(), band.clone(), band.clone(), band.clone()];
        let _ =
            Fan::new(&many).bands(&bands).median(&odd).line(&odd).paint(painter, rect, &style, &colours, &fmt, Some(4));
        let (low, high) = Fan::new(&many).bands(&bands).median(&odd).line(&odd).range();
        assert!(
            low.is_finite() && high.is_finite() && low >= -1.0 && high <= 3.0,
            "an undrawable value leaves the range within the drawable data"
        );
        let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
        let _ = Fan::new(&many).line(&odd).paint(painter, tiny, &style, &colours, &fmt, None);
    });
    let hostile = [band];
    for fan in [Fan::new(&[]), Fan::new(&one).line(&[5.0]), Fan::new(&many).bands(&hostile).median(&odd).line(&odd)] {
        let _ = (fan.readout(0), fan.readout(9), fan.table(), fan.summary());
    }
}

/// Every mark of the fan against every colour it is drawn over, as a list of what falls short of 3:1.
fn shortfalls(t: &craft_theme::Tokens, surface: Rgba) -> Vec<String> {
    let style = ChartStyle::on_surface(t, surface);
    let colours = FanColours::on_surface(t, surface);
    let rgba = |c: egui::Color32| Rgba(c.to_srgba_unmultiplied());
    let fills: Vec<Rgba> = colours.bands.iter().copied().map(rgba).collect();
    let all = backdrops(surface, &fills);
    // The outer edge lies between the surface and the outer fill; the inner edge between the two fills. The lines
    // and the marker cross all three.
    let marks = [
        ("outer band edge", rgba(colours.band_edge), all.get(..2).unwrap_or(&all)),
        ("inner band edge", rgba(colours.band_edge), all.get(1..).unwrap_or(&all)),
        ("median", rgba(colours.median), &all[..]),
        ("single line", rgba(colours.line), &all[..]),
        ("year marker", rgba(colours.marker), &all[..]),
    ];
    let mut out: Vec<String> = marks
        .iter()
        .filter_map(|(name, mark, under)| {
            let least = least_contrast(*mark, under);
            (least < LINE_CONTRAST).then(|| format!("{name} {least:.2}"))
        })
        .collect();
    // The axis text holds 4.5:1. Where it can't, it must at least be the best text token the theme has.
    let text = contrast_ratio(rgba(style.text), surface);
    let best =
        [t.color.text.normal, t.color.text.muted].iter().map(|c| contrast_ratio(*c, surface)).fold(0.0, f64::max);
    if text < TEXT_CONTRAST && text < best {
        out.push(format!("axis text {text:.2}, though a text token gives {best:.2}"));
    } else if text < TEXT_CONTRAST {
        out.push(format!("{AXIS_TEXT_SHORT} {text:.2}"));
    }
    out
}

const AXIS_TEXT_SHORT: &str = "axis text, best token short";

/// Where no text token of the theme reaches 4.5:1 on the surface, so the axis text can't either: theme, mode,
/// contrast and surface. Reported to craft-theme; a new case fails the test, and a fixed one must leave this list.
const TEXT_TOKEN_LIMITS: &[(&str, Mode, Contrast, &str)] = &[
    ("craft.solarized-dark", Mode::Light, Contrast::Standard, "panel"),
    ("craft.solarized-dark", Mode::Dark, Contrast::Standard, "panel"),
];

#[test]
fn every_mark_holds_its_contrast_over_each_fill_it_crosses_in_every_built_in_theme() {
    // On the window's background, where the shell body is, and on a panel; in every built-in theme, light and dark,
    // standard and high contrast. The fills are composited over the surface as the painter blends them.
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
                    let known = TEXT_TOKEN_LIMITS.contains(&(theme.id.as_str(), mode, contrast, name));
                    let shorts = shortfalls(&t, surface);
                    let limited = shorts.iter().any(|s| s.starts_with(AXIS_TEXT_SHORT));
                    if known && !limited {
                        failures.push(format!("{} {mode:?} {contrast:?} on {name}: listed as a text-token limit but passes; take it off the list", theme.id.as_str()));
                    }
                    for short in shorts.into_iter().filter(|s| !(known && s.starts_with(AXIS_TEXT_SHORT))) {
                        failures.push(format!("{} {mode:?} {contrast:?} on {name}: {short}", theme.id.as_str()));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "marks below the minimum:
{}",
        failures.join(
            "
"
        )
    );
}

fn sample() -> (Vec<String>, Vec<Band>, Vec<f64>, Vec<f64>) {
    let n = 6;
    let at = |k: f64| -> Vec<f64> { (0..n).map(|i| 100.0 + k * f64::from(i)).collect() };
    let bands = vec![Band { low: at(-20.0), high: at(40.0) }, Band { low: at(-8.0), high: at(15.0) }];
    (labels(n as usize), bands, at(2.0), at(1.0))
}

#[test]
fn a_readout_gives_the_inputs_values_at_its_period() {
    let (names, bands, median, line) = sample();
    let fan = Fan::new(&names).bands(&bands).median(&median).line(&line);
    for (i, name) in names.iter().enumerate() {
        let r = fan.readout(i).unwrap();
        assert_eq!(r.period, name);
        assert_eq!(r.bands.len(), bands.len());
        for (got, band) in r.bands.iter().zip(&bands) {
            assert_eq!((got.low, got.high), (Some(band.low[i]), Some(band.high[i])));
        }
        assert_eq!((r.median, r.line), (Some(median[i]), Some(line[i])));
    }
    assert!(fan.readout(fan.len()).is_none(), "nothing past the last period");
}

#[test]
fn values_that_cannot_be_drawn_are_none_in_the_readout_and_the_table() {
    let names = labels(5);
    let odd = vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, 7.0];
    let short = Band { low: vec![1.0, 2.0], high: vec![3.0] };
    let bands = [short];
    let fan = Fan::new(&names).bands(&bands).median(&odd).line(&odd);
    let table = fan.table();
    for (i, row) in table.rows.iter().enumerate() {
        assert_eq!(fan.readout(i).as_ref(), Some(row), "the table is the readouts");
    }
    for i in 0..4 {
        let r = fan.readout(i).unwrap();
        assert_eq!((r.median, r.line), (None, None), "period {i}");
    }
    assert_eq!(fan.readout(4).unwrap().median, Some(7.0));
    let edges = |i: usize| fan.readout(i).unwrap().bands[0];
    assert_eq!((edges(0).low, edges(0).high), (Some(1.0), Some(3.0)));
    assert_eq!((edges(1).low, edges(1).high), (Some(2.0), None), "the high edge ran out");
    assert_eq!((edges(3).low, edges(3).high), (None, None), "a band shorter than the labels has no later values");
}

#[test]
fn the_table_has_a_row_a_period_and_columns_in_band_order() {
    let (names, bands, median, _) = sample();
    let fan = Fan::new(&names).bands(&bands).median(&median);
    let table = fan.table();
    assert_eq!(table.rows.len(), names.len());
    assert_eq!((table.bands, table.has_median, table.has_line), (2, true, false));
    for (i, (row, name)) in table.rows.iter().zip(&names).enumerate() {
        assert_eq!(row.period, name);
        assert_eq!(row.bands.len(), 2, "a pair of columns for each band, the outermost first");
        for (got, band) in row.bands.iter().zip(&bands) {
            assert_eq!((got.low, got.high), (Some(band.low[i]), Some(band.high[i])));
        }
        assert_eq!(row.median, Some(median[i]));
        assert!(row.line.is_none());
    }
}

#[test]
fn the_summary_follows_the_values_and_says_when_there_are_none() {
    let (names, bands, median, _) = sample();
    let s = Fan::new(&names).bands(&bands).median(&median).summary();
    assert_eq!((s.first_period, s.last_period), (Some(names[0].as_str()), names.last().map(String::as_str)));
    let m = s.median.unwrap();
    assert!(m.first < m.last, "the median rises over these periods");
    assert!(s.bands[0].low.lowest.unwrap().value <= s.bands[1].low.lowest.unwrap().value);

    let empty = Fan::new(&[]).summary();
    assert_eq!((empty.periods, empty.first_period, empty.bands.len()), (0, None, 0));
    let nan = vec![f64::NAN; 3];
    let names = labels(3);
    let hostile = [Band { low: nan.clone(), high: nan.clone() }];
    let s = Fan::new(&names).bands(&hostile).median(&nan).summary();
    assert_eq!(s.periods, 3);
    assert!(s.bands[0].low.first.is_none() && s.median.unwrap().highest.is_none(), "no numbers, said as none");
}

#[test]
fn a_fan_of_three_bands_holds_its_contrast_over_all_three_fills_and_its_fills_deepen_inward() {
    let rgba = |c: egui::Color32| Rgba(c.to_srgba_unmultiplied());
    let mut failures = Vec::new();
    for theme in builtins() {
        for mode in [Mode::Light, Mode::Dark] {
            let appearance = Appearance {
                mode,
                contrast: Contrast::Standard,
                size: Size::Compact,
                text_size: TextSize::Small,
                reduced_motion: false,
            };
            let t = resolve(theme, appearance, None).tokens;
            let surface = t.color.surface.background;
            let colours = FanColours::on_surface_with_bands(&t, surface, retirecraft_charts::Palette::Accent, 3);
            let fills: Vec<Rgba> = colours.bands.iter().copied().map(rgba).collect();
            if fills.len() != 3 {
                failures.push(format!("{} {mode:?}: {} fills for 3 bands", theme.id.as_str(), fills.len()));
                continue;
            }
            let alphas: Vec<u8> = fills.iter().map(|f| f.0[3]).collect();
            if !(alphas[0] <= alphas[1] && alphas[1] <= alphas[2]) {
                failures.push(format!("{} {mode:?}: fills do not deepen inward: {alphas:?}", theme.id.as_str()));
            }
            let under = backdrops(surface, &fills);
            for (name, mark) in [("median", colours.median), ("marker", colours.marker), ("line", colours.line)] {
                let least = least_contrast(rgba(mark), &under);
                if least < LINE_CONTRAST {
                    failures.push(format!("{} {mode:?}: {name} {least:.2} over three fills", theme.id.as_str()));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn two_bands_are_coloured_as_they_always_were() {
    let t = tokens(Mode::Light);
    let surface = t.color.surface.background;
    for palette in [retirecraft_charts::Palette::Data, retirecraft_charts::Palette::Accent] {
        assert_eq!(
            FanColours::on_surface_in(&t, surface, palette),
            FanColours::on_surface_with_bands(&t, surface, palette, 2)
        );
        assert_eq!(FanColours::on_surface_in(&t, surface, palette).bands.len(), 2);
    }
}
