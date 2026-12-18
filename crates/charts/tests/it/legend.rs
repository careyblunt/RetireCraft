//! A legend entry marked hidden (#536): it stays in the legend, told from a shown one by its shape, not its colour
//! alone: its swatch is emptied of its fill, and its name struck through.

use craft_theme::Mode;
use egui::epaint::ClippedShape;
use egui::{Color32, Context, LayerId, Painter, RawInput, Rect, Shape, pos2};
use retirecraft_charts::{ChartStyle, LegendSwatch, Line, Series, StackedBar, paint_swatch};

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

/// The filled meshes among `shapes`.
fn fills(shapes: &[Shape]) -> usize {
    shapes.iter().filter(|s| matches!(s, Shape::Mesh(_))).count()
}

/// The straight segments among `shapes` drawn in `colour`.
fn segments(shapes: &[Shape], colour: Color32) -> usize {
    shapes.iter().filter(|s| matches!(s, Shape::LineSegment { stroke, .. } if stroke.color == colour)).count()
}

const LABELS: [&str; 3] = ["2026", "2027", "2028"];

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(810.0, 420.0))
}

#[test]
fn a_hidden_entry_of_a_stacked_chart_loses_its_fill_and_is_struck_through() {
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    // The hidden layer holds no values, as the app gives it, so only its legend entry differs.
    let series = [Series { label: "savings", values: &[1.0, 2.0, 3.0] }, Series { label: "home", values: &[] }];
    let draw = |hidden: &[usize]| {
        painted(|p| {
            StackedBar::new(&labels, &series).hidden(hidden).paint(p, rect(), &style, &|v| format!("{v}"), None);
        })
    };
    let (shown, hidden) = (draw(&[]), draw(&[1]));
    assert!(fills(&hidden) < fills(&shown), "the hidden entry's swatch has no fill");
    assert!(segments(&hidden, style.text) > segments(&shown, style.text), "it is crossed and its name struck through");
}

#[test]
fn a_hidden_entry_of_a_line_chart_is_struck_through() {
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
    let series = [Series { label: "cut", values: &[0.1, 0.2, 0.0] }, Series { label: "paths", values: &[] }];
    let draw = |hidden: &[usize]| {
        painted(|p| {
            Line::new(&labels, &series).hidden(hidden).paint(p, rect(), &style, &|v| format!("{v}"), None);
        })
    };
    let (shown, hidden) = (draw(&[]), draw(&[1]));
    assert!(
        segments(&hidden, style.text) > segments(&shown, style.text),
        "its swatch is crossed and its name struck through"
    );
}

/// Whether a filled mesh among `shapes` has `colour`.
fn filled_with(shapes: &[Shape], colour: Color32) -> bool {
    shapes.iter().any(|s| matches!(s, Shape::Mesh(mesh) if mesh.vertices.iter().any(|v| v.color == colour)))
}

#[test]
fn a_chart_without_its_legend_paints_none_and_gives_the_plot_its_room() {
    let labels: Vec<String> = LABELS.iter().map(|l| (*l).to_owned()).collect();
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let series = [Series { label: "savings", values: &[1.0, 2.0, 3.0] }, Series { label: "home", values: &[2.0; 3] }];
    let fmt = |v: f64| format!("{v}");
    let with = StackedBar::new(&labels, &series);
    let without = with.without_legend();
    crate::series_charts::with_painter(|p| {
        let (a, b) = (with.layout(p, rect(), &style, &fmt), without.layout(p, rect(), &style, &fmt));
        assert!(b.plot.top() < a.plot.top(), "the plot rises into the legend's room");
    });
    // The legend's swatches are fills of their own beside the bars' fills.
    let shapes = |chart: StackedBar<'_>| {
        painted(|p| {
            chart.paint(p, rect(), &style, &fmt, None);
        })
    };
    assert!(fills(&shapes(without)) < fills(&shapes(with)), "no legend swatches are painted");
    let lines = Line::new(&labels, &series);
    crate::series_charts::with_painter(|p| {
        let a = lines.layout(p, rect(), &style, &fmt);
        let b = lines.without_legend().layout(p, rect(), &style, &fmt);
        assert!(b.plot.top() < a.plot.top(), "a line chart's plot rises too");
    });
}

#[test]
fn a_swatch_painted_alone_is_its_layer_s_and_a_hidden_one_has_no_fill() {
    let style = ChartStyle::from_tokens(&tokens(Mode::Light));
    let at = Rect::from_min_max(pos2(0.0, 0.0), pos2(24.0, 12.0));
    for i in 0..3 {
        let shown = painted(|p| paint_swatch(p, at, &style, LegendSwatch::Fill(i), false));
        assert!(filled_with(&shown, style.fill(i)), "series {i}'s swatch has its fill");
        let hidden = painted(|p| paint_swatch(p, at, &style, LegendSwatch::Fill(i), true));
        assert_eq!(fills(&hidden), 0, "hidden, it is emptied");
        assert!(segments(&hidden, style.text) > 0, "and crossed");
    }
}
