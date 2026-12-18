//! Fill patterns on or off (#556): off, a fill is its colour alone, and so is its swatch and a stage's strip; on, every
//! chart looks as it did. A chart on the accent palette keeps its patterns either way, and a recorded period, drawn
//! hollow, keeps its pattern lines either way.

use craft_theme::Mode;
use egui::epaint::ClippedShape;
use egui::{Color32, Context, LayerId, Painter, RawInput, Rect, Shape, pos2};
use retirecraft_charts::{
    ChartStyle, Divider, LegendSwatch, Line, Overlay, Palette, Pattern, Series, StackedBar, Stage, paint_swatch,
};

use crate::series_charts::tokens;

/// The shapes `f` paints, in one egui pass.
fn painted(f: impl FnOnce(&Painter)) -> Vec<Shape> {
    let ctx = Context::default();
    let mut f = Some(f);
    let mut output = ctx.run_pass(RawInput::default(), |ctx| {
        let painter = Painter::new(ctx.clone(), LayerId::background(), Rect::EVERYTHING);
        if let Some(f) = f.take() {
            f(&painter);
        }
    });
    output.textures_delta.clear();
    output.shapes.into_iter().map(|ClippedShape { shape, .. }| shape).collect()
}

/// The pattern lines among `shapes` in `colour`: straight segments a hairline wide.
fn hatching(shapes: &[Shape], colour: Color32, style: &ChartStyle) -> usize {
    shapes
        .iter()
        .filter(|s| {
            matches!(s, Shape::LineSegment { stroke, .. } if stroke.color == colour && stroke.width == style.grid_width)
        })
        .count()
}

/// Whether a filled mesh among `shapes` has `colour`.
fn filled_with(shapes: &[Shape], colour: Color32) -> bool {
    shapes.iter().any(|s| matches!(s, Shape::Mesh(mesh) if mesh.vertices.iter().any(|v| v.color == colour)))
}

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(810.0, 420.0))
}

fn fmt(v: f64) -> String {
    format!("{v:.0}")
}

const LABELS: [&str; 4] = ["2026", "2027", "2028", "2029"];
const FIRST: [f64; 4] = [100.0, 120.0, 140.0, 160.0];
const SECOND: [f64; 4] = [300.0, 310.0, 320.0, 330.0];

/// Two layers piled as bars, painted in `style`.
fn bars(style: &ChartStyle, overlay: Overlay<'_>) -> Vec<Shape> {
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let series = [Series { label: "first", values: &FIRST }, Series { label: "second", values: &SECOND }];
    painted(|p| {
        StackedBar::new(&labels, &series).overlay(overlay).paint(p, rect(), style, &fmt, None);
    })
}

#[test]
fn with_patterns_off_two_layers_differ_by_colour_alone_and_with_them_on_by_pattern_too() {
    for mode in [Mode::Light, Mode::Dark] {
        let base = ChartStyle::from_tokens(&tokens(mode));
        let (on, off) = (base.clone().with_patterns(true), base.with_patterns(false));
        let (with, without) = (bars(&on, Overlay::default()), bars(&off, Overlay::default()));
        // Series 1 is the first to take a pattern with lines (series 0's is the fill alone).
        assert_ne!(on.fill_pattern(0), on.fill_pattern(1), "{mode:?}: on, the layers' patterns differ");
        assert!(hatching(&with, on.edge(1), &on) > 0, "{mode:?}: on, the second layer is hatched");
        for s in 0..2 {
            assert_eq!(hatching(&without, off.edge(s), &off), 0, "{mode:?}: off, layer {s} has no pattern lines");
            assert!(filled_with(&without, off.fill(s)), "{mode:?}: off, layer {s} keeps its fill");
        }
        assert_ne!(off.fill(0), off.fill(1), "{mode:?}: and the two fills differ in colour");
        assert_eq!(off.fill_pattern(0), off.fill_pattern(1), "{mode:?}: and in nothing else");
    }
}

#[test]
fn a_swatch_follows_the_setting() {
    let base = ChartStyle::from_tokens(&tokens(Mode::Light));
    let swatch = Rect::from_min_max(pos2(10.0, 10.0), pos2(40.0, 30.0));
    let paint = |style: &ChartStyle| painted(|p| paint_swatch(p, swatch, style, LegendSwatch::Fill(1), false));
    let on = base.clone().with_patterns(true);
    let off = base.with_patterns(false);
    assert!(hatching(&paint(&on), on.edge(1), &on) > 0, "on, the swatch shows the layer's pattern");
    let plain = paint(&off);
    assert_eq!(hatching(&plain, off.edge(1), &off), 0, "off, the swatch has none, as the bar has none");
    assert!(filled_with(&plain, off.fill(1)), "and keeps the layer's fill");
}

#[test]
fn a_chart_on_the_accent_palette_keeps_its_patterns_with_the_setting_off() {
    let tokens = tokens(Mode::Light);
    let style =
        ChartStyle::on_surface_in(&tokens, tokens.color.surface.background, Palette::Accent).with_patterns(false);
    assert_eq!(style.fill(0), style.fill(1), "the accent palette gives its series one colour");
    assert_ne!(style.fill_pattern(0), style.fill_pattern(1), "so they are still told apart by pattern");
    assert!(hatching(&bars(&style, Overlay::default()), style.edge(1), &style) > 0, "and the pattern is painted");
}

#[test]
fn a_recorded_period_stays_hollow_with_its_pattern_lines_whatever_the_setting() {
    let off = ChartStyle::from_tokens(&tokens(Mode::Light)).with_patterns(false);
    let overlay = Overlay { divider: Some(Divider { at: 2, label: "Today" }), ..Overlay::default() };
    let split = bars(&off, overlay);
    assert!(hatching(&split, off.edge(1), &off) > 0, "the recorded bars keep the lines that show them hollow");
    assert!(hatching(&bars(&off, Overlay::default()), off.edge(1), &off) == 0, "the projected ones have none");
    assert_eq!(off.pattern(1), Pattern::ALL[1], "the series keeps its own pattern for that");
}

#[test]
fn a_stage_strip_is_hatched_with_patterns_on_and_a_plain_fill_with_them_off() {
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let series = [Series { label: "s", values: &FIRST }];
    let stages = [Stage { label: "Working", first: 0, last: 2 }];
    let base = ChartStyle::from_tokens(&tokens(Mode::Light));
    let paint = |style: &ChartStyle| {
        painted(|p| {
            Line::new(&labels, &series).overlay(Overlay { stages: &stages, ..Overlay::default() }).paint(
                p,
                rect(),
                style,
                &fmt,
                None,
            );
        })
    };
    let on = base.clone().with_patterns(true);
    let off = base.with_patterns(false);
    let plain_fill = |shapes: &[Shape], style: &ChartStyle| {
        shapes.iter().any(|s| matches!(s, Shape::Rect(r) if r.fill == style.grid))
    };
    let hatched = paint(&on);
    assert!(hatching(&hatched, on.rule, &on) > 0, "on, the strip is hatched");
    assert!(!plain_fill(&hatched, &on), "and not filled");
    let plain = paint(&off);
    assert_eq!(hatching(&plain, off.rule, &off), 0, "off, the strip has no pattern lines");
    assert!(plain_fill(&plain, &off), "but a plain fill");
}

#[test]
fn with_patterns_off_a_series_whose_colour_repeats_keeps_a_pattern_so_no_two_look_the_same() {
    let off = ChartStyle::from_tokens(&tokens(Mode::Light)).with_patterns(false);
    let colours = off.fills.len();
    let n = colours * 2 + 3;
    assert!(off.colours_repeat(n) && !off.colours_repeat(colours), "past the last colour, colours repeat");
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b) = ((off.fill(i), off.fill_pattern(i)), (off.fill(j), off.fill_pattern(j)));
            assert_ne!(a, b, "series {i} and {j} differ in colour or pattern (#201)");
        }
    }
    // Painted: the first series past the last colour is hatched in the colour it shares with series 0, which has none.
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let values: Vec<Vec<f64>> = (0..=colours).map(|_| FIRST.to_vec()).collect();
    let names: Vec<String> = (0..=colours).map(|i| format!("s{i}")).collect();
    let series: Vec<Series<'_>> = names.iter().zip(&values).map(|(label, values)| Series { label, values }).collect();
    let shapes = painted(|p| {
        StackedBar::new(&labels, &series).paint(p, rect(), &off, &fmt, None);
    });
    assert!(hatching(&shapes, off.edge(colours), &off) > 0, "the repeated colour's layer is hatched");
}
