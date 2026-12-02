//! The fan's layout maps periods and values onto its plot, paints any input without panicking, and its colours hold the
//! contrast minimums in light and dark themes (standards/accessibility.md, "Seeing").

use craft_theme::{Appearance, Contrast, Mode, Size, TextSize, builtins, contrast_ratio, resolve};
use egui::{Context, LayerId, Painter, RawInput, Rect, pos2};
use retirecraft_charts::{Band, Fan, FanStyle, LINE_CONTRAST};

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
    let style = FanStyle::from_tokens(&tokens(Mode::Light));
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
fn any_input_paints_without_panicking() {
    let style = FanStyle::from_tokens(&tokens(Mode::Dark));
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 200.0));
    let one = labels(1);
    let many = labels(5);
    let odd = vec![f64::NAN, f64::INFINITY, -1.0, 1e300, 0.0];
    let band = Band { low: vec![1.0, f64::NAN, 0.0], high: vec![2.0, 3.0] };
    with_painter(|painter| {
        let fmt = |v: f64| format!("{v}");
        let _ = Fan::new(&[]).paint(painter, rect, &style, &fmt, Some(0));
        let _ = Fan::new(&one).line(&[5.0]).paint(painter, rect, &style, &fmt, Some(3));
        let bands = [band.clone(), band.clone(), band.clone(), band];
        let _ = Fan::new(&many).bands(&bands).median(&odd).line(&odd).paint(painter, rect, &style, &fmt, Some(4));
        let tiny = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
        let _ = Fan::new(&many).line(&odd).paint(painter, tiny, &style, &fmt, None);
    });
}

#[test]
fn lines_and_band_edges_hold_their_contrast_on_the_surface_they_are_drawn_on_in_both_themes() {
    // On the window's background, where the shell body is, and on a panel, whose dark surface the first data series
    // misses: the style picks a series that holds 3:1 on the surface it is given.
    for mode in [Mode::Light, Mode::Dark] {
        let t = tokens(mode);
        for (name, surface) in [("background", t.color.surface.background), ("panel", t.color.surface.panel)] {
            let style = FanStyle::on_surface(&t, surface);
            let ratio = |c: egui::Color32| {
                let [r, g, b, a] = c.to_srgba_unmultiplied();
                contrast_ratio(craft_theme::Rgba([r, g, b, a]), surface)
            };
            assert!(ratio(style.text) >= 4.5, "{mode:?} {name}: axis text");
            assert!(ratio(style.line) >= LINE_CONTRAST, "{mode:?} {name}: the single line");
            assert!(ratio(style.median) >= LINE_CONTRAST, "{mode:?} {name}: the median");
            assert!(ratio(style.band_edge) >= LINE_CONTRAST, "{mode:?} {name}: the bands' edges");
            assert!(ratio(style.focus) >= LINE_CONTRAST, "{mode:?} {name}: the selected period's marker");
        }
    }
}
