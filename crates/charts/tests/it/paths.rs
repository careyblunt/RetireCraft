//! The paths chart: every path is drawn, one that ran short is dashed and marked at its period, the focused path is
//! drawn last and heavier, and a pointer finds the path nearest it.

use super::series_charts::{tokens, with_painter};
use craft_theme::Mode;
use egui::{Rect, pos2};
use retirecraft_charts::{ChartStyle, Dash, PathLine, Paths};

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| (2026 + i).to_string()).collect()
}

const LOW: [f64; 5] = [10.0, 6.0, 2.0, 0.0, 0.0];
const MIDDLE: [f64; 5] = [10.0, 12.0, 14.0, 16.0, 18.0];
const HIGH: [f64; 5] = [10.0, 20.0, 30.0, 40.0, 50.0];

fn lines() -> Vec<PathLine<'static>> {
    vec![
        PathLine { values: &LOW, short_at: Some(3) },
        PathLine { values: &MIDDLE, short_at: None },
        PathLine { values: &HIGH, short_at: None },
    ]
}

fn rect() -> Rect {
    Rect::from_min_max(pos2(10.0, 20.0), pos2(610.0, 320.0))
}

#[test]
fn every_path_is_drawn_and_only_the_one_that_ran_short_is_dashed_and_marked_at_its_period() {
    let labels = names(5);
    let lines = lines();
    with_painter(|painter| {
        let style = ChartStyle::from_tokens(&tokens(Mode::Light));
        let chart = Paths::new(&labels, &lines);
        let layout = chart.layout(painter, rect(), &style, &|v| v.to_string());
        let strokes = chart.strokes(&layout, &style);
        let mut drawn: Vec<usize> = strokes.iter().map(|s| s.path).collect();
        drawn.sort_unstable();
        assert_eq!(drawn, [0, 1, 2], "every path is drawn once");
        assert!(strokes.iter().all(|s| s.runs.iter().map(Vec::len).sum::<usize>() == 5), "a point for every period");
        for s in &strokes {
            let short = s.path == 0;
            assert_eq!(s.dash != Dash::Solid, short, "only the path that ran short is dashed");
            assert_eq!(s.mark.is_some(), short, "only the path that ran short is marked");
        }
        let marked = strokes.iter().find_map(|s| s.mark).unwrap();
        assert_eq!(marked.x, layout.x(3), "the mark is at the period it first ran short");
        assert_eq!(marked.y, layout.y(LOW[3]), "and on the path");
    });
}

#[test]
fn the_focused_path_is_drawn_last_and_heavier_than_the_rest() {
    let labels = names(5);
    let lines = lines();
    with_painter(|painter| {
        let style = ChartStyle::from_tokens(&tokens(Mode::Light));
        let chart = Paths::new(&labels, &lines).focused(Some(0));
        let layout = chart.layout(painter, rect(), &style, &|v| v.to_string());
        let strokes = chart.strokes(&layout, &style);
        assert_eq!(strokes.len(), 3, "focus leaves no path out and draws none twice");
        let last = strokes.last().unwrap();
        assert_eq!(last.path, 0);
        assert!(last.strong);
        assert!(strokes.iter().filter(|s| !s.strong).all(|s| s.width < last.width), "the rest are thinner");
        assert!(last.dash != Dash::Solid, "a focused path that ran short is still dashed");
    });
}

#[test]
fn a_pointer_finds_the_nearest_path_at_the_period_under_it() {
    let labels = names(5);
    let lines = lines();
    with_painter(|painter| {
        let style = ChartStyle::from_tokens(&tokens(Mode::Light));
        let chart = Paths::new(&labels, &lines);
        let layout = chart.layout(painter, rect(), &style, &|v| v.to_string());
        for (i, line) in lines.iter().enumerate() {
            let at = pos2(layout.x(2), layout.y(line.values[2]) + 1.0);
            assert_eq!(chart.nearest(&layout, at), Some((i, 2)));
        }
    });
}

#[test]
fn input_with_nothing_drawable_paints_without_panicking() {
    let labels = names(3);
    let nan = [f64::NAN, f64::INFINITY, 1.0];
    let lines = [PathLine { values: &nan, short_at: Some(9) }, PathLine { values: &[], short_at: Some(0) }];
    with_painter(|painter| {
        let style = ChartStyle::from_tokens(&tokens(Mode::Dark));
        for labels in [&labels[..], &[][..]] {
            let chart = Paths::new(labels, &lines).focused(Some(7));
            chart.paint(painter, rect(), &style, &|v| v.to_string(), Some(5));
        }
    });
}
