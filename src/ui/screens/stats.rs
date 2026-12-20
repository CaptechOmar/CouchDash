//! Drawing pieces shared by the monitoring screens: stat tiles, bar and area charts, top lists
//! and the status pill.
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Ctx, theme::*, widgets};

/// A row of big-number tiles across the content width, starting at `y`.
pub fn tiles(r: &mut Renderer, y: f32, items: &[(String, &str, Color)]) {
    let n = items.len().max(1) as f32;
    let w = (content().w - (n - 1.) * 20.) / n;
    for (i, (value, label, color)) in items.iter().enumerate() {
        let rect = Rect::new(content().x + i as f32 * (w + 20.), y, w, 110.);
        r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
        widgets::fitted(
            r,
            rect.x + 26.,
            rect.y + 18.,
            value,
            H2,
            Weight::Semibold,
            *color,
            w - 40.,
        );
        widgets::fitted(
            r,
            rect.x + 26.,
            rect.y + 66.,
            label,
            SMALL,
            Weight::Regular,
            MUTED,
            w - 40.,
        );
    }
}

/// The rounded status pill in the top right corner. Returns its left edge.
pub fn pill(r: &mut Renderer, label: &str, color: Color) -> f32 {
    let pill_w = r.measure(label, BODY, Weight::Semibold) + 56.;
    let pill = Rect::new(content().right() - pill_w, TOP + 20., pill_w, 56.);
    r.rounded(pill, 28., color.alpha(0.18));
    r.rounded(Rect::new(pill.x + 20., pill.y + 22., 12., 12.), 6., color);
    widgets::text(
        r,
        pill.x + 42.,
        pill.y + 13.,
        label,
        BODY,
        Weight::Semibold,
        color,
    );
    pill.x
}

/// A small caption left of the pill (an API or app version).
pub fn caption(r: &mut Renderer, right: f32, text: &str) {
    widgets::text_right(
        r,
        right - 24.,
        TOP + 33.,
        text,
        SMALL,
        Weight::Regular,
        FAINT,
    );
}

/// A card listing the top `rows` names with their counts.
#[allow(clippy::too_many_arguments)]
pub fn top_list(
    r: &mut Renderer,
    ctx: &Ctx,
    rect: Rect,
    icon: &str,
    from: &str,
    title: &str,
    items: &[(String, i64)],
    rows: usize,
) {
    let body = widgets::card(r, ctx.icons, rect, icon, from, title);
    let step = ((rect.bottom() - body - 14.) / rows as f32).clamp(30., 44.);
    for (i, (name, count)) in items.iter().take(rows).enumerate() {
        let y = body - 6. + i as f32 * step;
        widgets::fitted(
            r,
            rect.x + 30.,
            y,
            name,
            SMALL,
            Weight::Regular,
            TEXT,
            rect.w - 190.,
        );
        widgets::text_right(
            r,
            rect.right() - 30.,
            y,
            &count.to_string(),
            SMALL,
            Weight::Semibold,
            MUTED,
        );
    }
    if items.is_empty() {
        widgets::text(
            r,
            rect.x + 30.,
            body - 6.,
            "Nothing yet",
            SMALL,
            Weight::Regular,
            FAINT,
        );
    }
}

/// How far a chart has grown in, 0 to 1: charts rise from the baseline when a screen opens.
pub fn grow(opened_at: f64, now: f64) -> f32 {
    let t = ((now - opened_at) / 0.6).clamp(0., 1.) as f32;
    1. - (1. - t).powi(3)
}

/// Bars of `(all, part)` with the part drawn in front, for example all queries and the blocked
/// share. `label` names the bars that get a caption underneath.
pub fn overlay_bars(
    r: &mut Renderer,
    area: Rect,
    data: &[(f64, f64)],
    colors: (Color, Color),
    grow: f32,
    label: impl Fn(usize) -> Option<String>,
) {
    if data.is_empty() {
        return;
    }
    let plot = Rect::new(area.x, area.y, area.w, area.h - 34.);
    let max = data.iter().map(|d| d.0).fold(1., f64::max) as f32;
    let slot = plot.w / data.len() as f32;
    r.fill(Rect::new(plot.x, plot.bottom(), plot.w, 1.), TRACK);
    let smooth = graph_smooth() && data.len() > 1;
    if smooth {
        let frac = |pick: fn(&(f64, f64)) -> f64| -> Vec<f64> {
            data.iter().map(|d| pick(d) / max as f64).collect()
        };
        smooth_line(
            r,
            plot,
            &frac(|d| d.0),
            slot / 2.,
            colors.0,
            grow,
            true,
            false,
        );
        smooth_line(
            r,
            plot,
            &frac(|d| d.1),
            slot / 2.,
            colors.1,
            grow,
            true,
            false,
        );
    }
    for (i, (all, part)) in data.iter().enumerate() {
        let x = plot.x + i as f32 * slot + slot * 0.18;
        let w = slot * 0.64;
        for (value, color) in [(*all, colors.0), (*part, colors.1)] {
            if smooth {
                break;
            }
            let h = plot.h * value as f32 / max * grow;
            if h > 0.5 {
                r.rounded(
                    Rect::new(x, plot.bottom() - h, w, h),
                    3f32.min(h / 2.),
                    color,
                );
            }
        }
        if let Some(text) = label(i) {
            widgets::text(r, x, plot.bottom() + 8., &text, 18., Weight::Regular, MUTED);
        }
    }
}

/// Side by side bars, one series per colour, for values that are not parts of each other.
pub fn grouped_bars(
    r: &mut Renderer,
    area: Rect,
    series: &[(Color, Vec<f64>)],
    grow: f32,
    label: impl Fn(usize) -> Option<String>,
) {
    let len = series.iter().map(|s| s.1.len()).max().unwrap_or(0);
    if len == 0 {
        return;
    }
    let plot = Rect::new(area.x, area.y, area.w, area.h - 34.);
    let max = series
        .iter()
        .flat_map(|s| s.1.iter().copied())
        .fold(1., f64::max) as f32;
    let slot = plot.w / len as f32;
    let each = slot * 0.8 / series.len() as f32;
    r.fill(Rect::new(plot.x, plot.bottom(), plot.w, 1.), TRACK);
    let smooth = graph_smooth() && len > 1;
    if smooth {
        for (color, values) in series {
            let frac: Vec<f64> = (0..len)
                .map(|i| values.get(i).copied().unwrap_or(0.) / max as f64)
                .collect();
            smooth_line(r, plot, &frac, slot / 2., *color, grow, true, false);
        }
    }
    for i in 0..len {
        let x = plot.x + i as f32 * slot + slot * 0.1;
        for (n, (color, values)) in series.iter().enumerate() {
            if smooth {
                break;
            }
            let h = plot.h * values.get(i).copied().unwrap_or(0.) as f32 / max * grow;
            if h > 0.5 {
                r.rounded(
                    Rect::new(x + n as f32 * each, plot.bottom() - h, each - 1., h),
                    2f32.min(h / 2.),
                    *color,
                );
            }
        }
        if let Some(text) = label(i) {
            widgets::text(r, x, plot.bottom() + 8., &text, 18., Weight::Regular, MUTED);
        }
    }
}

/// A filled area of thin columns for a rolling history, scaled to `max` (or its own peak when
/// `max` is `None`).
pub fn area_chart(r: &mut Renderer, area: Rect, values: &[f64], max: Option<f64>, color: Color) {
    r.fill(Rect::new(area.x, area.bottom(), area.w, 1.), TRACK);
    if values.is_empty() {
        return;
    }
    let max = max.unwrap_or_else(|| values.iter().copied().fold(1., f64::max)) as f32;
    if graph_smooth() && values.len() > 1 {
        let frac: Vec<f64> = values.iter().map(|v| v / max.max(1.) as f64).collect();
        smooth_line(r, area, &frac, 0., color, 1., true, false);
        return;
    }
    let slot = area.w / values.len().max(2) as f32;
    let start = area.right() - slot * values.len() as f32;
    for (i, v) in values.iter().enumerate() {
        let h = (area.h * (*v as f32 / max.max(1.)).clamp(0., 1.)).max(2.);
        r.fill(
            Rect::new(
                start + i as f32 * slot,
                area.bottom() - h,
                (slot - 1.).max(1.),
                h,
            ),
            color.alpha(0.75),
        );
    }
}

/// Points of a smooth curve through `pts` (x ascending), one about every `step` pixels. The curve
/// never goes above or below the points around it, so a flat stretch stays flat.
pub fn smooth_points(pts: &[(f32, f32)], step: f32) -> Vec<(f32, f32)> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let n = pts.len();
    let slope = |i: usize| -> f32 {
        if i == 0 || i == n - 1 {
            return 0.;
        }
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        // A peak or a dip keeps a flat tangent, which stops the curve from overshooting.
        if (b.1 - a.1) * (c.1 - b.1) <= 0. {
            return 0.;
        }
        (c.1 - a.1) / (c.0 - a.0).max(0.001)
    };
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let (p0, p1) = (pts[i], pts[i + 1]);
        let width = (p1.0 - p0.0).max(0.001);
        let (m0, m1) = (slope(i) * width, slope(i + 1) * width);
        let steps = (width / step).ceil().max(1.) as usize;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2. * t3 - 3. * t2 + 1.) * p0.1
                + (t3 - 2. * t2 + t) * m0
                + (-2. * t3 + 3. * t2) * p1.1
                + (t3 - t2) * m1;
            out.push((p0.0 + t * width, y));
        }
    }
    out.push(pts[n - 1]);
    out
}

/// A continuous line with a soft fill under it. `values` are fractions (0 to 1) of the height;
/// the first sits `inset` pixels from the left edge of `area` and the last the same from the
/// right. `dots` marks every value.
#[allow(clippy::too_many_arguments)]
pub fn smooth_line(
    r: &mut Renderer,
    area: Rect,
    values: &[f64],
    inset: f32,
    color: Color,
    grow: f32,
    fill: bool,
    dots: bool,
) {
    if values.len() < 2 {
        return;
    }
    let step = (area.w - 2. * inset) / (values.len() - 1) as f32;
    let pts: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let h = area.h * (*v as f32).clamp(0., 1.) * grow.clamp(0., 1.);
            (area.x + inset + i as f32 * step, area.bottom() - h)
        })
        .collect();
    let curve = smooth_points(&pts, 2.);
    for pair in curve.windows(2) {
        let (x, y) = pair[0];
        if fill {
            // Columns snap to whole pixels and meet exactly, so the fill has no seams.
            let (left, right) = (x.round(), pair[1].0.round());
            let top = y.min(area.bottom());
            if right > left {
                r.gradient(
                    Rect::new(left, top, right - left, area.bottom() - top),
                    0.,
                    color.alpha(0.26),
                    color.alpha(0.02),
                );
            }
        }
    }
    r.polyline(&curve, 3.5, color);
    if dots {
        for (x, y) in &pts {
            r.rounded(Rect::new(x - 5., y - 5., 10., 10.), 5., color);
        }
    }
}

/// A ring split into coloured parts (`parts` are fractions that add up to at most 1), starting
/// at the top and going clockwise, over a full ring of `track` colour.
pub fn donut(
    r: &mut Renderer,
    centre: (f32, f32),
    radius: f32,
    thick: f32,
    track: Color,
    parts: &[(f64, Color)],
) {
    let steps = ((radius * std::f32::consts::TAU) / 2.5).ceil().max(60.) as usize;
    let mut edges = Vec::new();
    let mut total = 0.;
    for (fraction, color) in parts {
        total += fraction.max(0.);
        edges.push((total.min(1.), *color));
    }
    let mid = radius - thick / 2.;
    // The whole track first, so the coloured part sits cleanly on top of it.
    for k in 0..steps {
        let a =
            (k as f32 + 0.5) / steps as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = (centre.0 + mid * a.cos(), centre.1 + mid * a.sin());
        r.rounded(
            Rect::new(x - thick / 2., y - thick / 2., thick, thick),
            thick / 2.,
            track,
        );
    }
    for k in 0..steps {
        let f = (k as f64 + 0.5) / steps as f64;
        let Some((_, color)) = edges.iter().find(|(end, _)| f < *end) else {
            continue;
        };
        let color = *color;
        let a = f as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = (centre.0 + mid * a.cos(), centre.1 + mid * a.sin());
        r.rounded(
            Rect::new(x - thick / 2., y - thick / 2., thick, thick),
            thick / 2.,
            color,
        );
    }
}

/// One labelled gauge: the name on the left, a bar, and the reading on the right.
#[allow(clippy::too_many_arguments)]
pub fn gauge_row(
    r: &mut Renderer,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    fraction: f64,
    value: &str,
    color: Color,
) {
    let label_w = (w * 0.3).min(260.);
    gauge_row_sized(r, x, y, w, (label_w, 150.), label, fraction, value, color);
}

/// Like `gauge_row`, with the widths of the name and the reading (`widths`) set by the caller so
/// the bar can sit right up against the reading.
#[allow(clippy::too_many_arguments)]
pub fn gauge_row_sized(
    r: &mut Renderer,
    x: f32,
    y: f32,
    w: f32,
    widths: (f32, f32),
    label: &str,
    fraction: f64,
    value: &str,
    color: Color,
) {
    let (label_w, value_w) = widths;
    widgets::fitted(r, x, y, label, SMALL, Weight::Regular, MUTED, label_w);
    let bar = Rect::new(
        x + label_w + 16.,
        y + 8.,
        (w - label_w - value_w - 32.).max(20.),
        14.,
    );
    r.rounded(bar, bar.h / 2., TRACK);
    let fill = (bar.w * fraction.clamp(0., 1.) as f32).max(if fraction > 0. { bar.h } else { 0. });
    if fill > 0. {
        r.rounded(Rect::new(bar.x, bar.y, fill, bar.h), bar.h / 2., color);
    }
    widgets::text_right(r, x + w, y, value, SMALL, Weight::Semibold, TEXT);
}

#[cfg(test)]
mod tests {
    use super::{grow, smooth_points};

    #[test]
    fn smooth_curves_stay_between_their_points() {
        let pts = [
            (0., 100.),
            (50., 20.),
            (100., 20.),
            (150., 90.),
            (200., 10.),
        ];
        let curve = smooth_points(&pts, 2.);
        assert!(curve.len() > 50);
        assert!(curve.windows(2).all(|w| w[0].0 < w[1].0), "left to right");
        assert!(curve.iter().all(|(_, y)| (10. ..=100.).contains(y)));
        // The flat stretch between the two equal points stays level.
        assert!(
            curve
                .iter()
                .filter(|(x, _)| (50. ..=100.).contains(x))
                .all(|(_, y)| (*y - 20.).abs() < 6.)
        );
        assert_eq!(curve.last(), Some(&(200., 10.)));
    }

    #[test]
    fn charts_grow_in_with_easing() {
        assert_eq!(grow(0., 0.), 0.);
        assert_eq!(grow(0., 1.), 1.);
        let half = grow(0., 0.3);
        assert!(
            half > 0.5 && half < 1.,
            "ease-out is ahead of linear: {half}"
        );
    }
}
