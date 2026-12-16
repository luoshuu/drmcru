use crate::models::TimingDescriptor;
use gpui_kit::component::{Theme, h_flex, v_flex};
use gpui_kit::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkFit {
    Fits10Bpc,
    Fits8BpcOnly,
    NeedsDsc,
    Needs420,
    Exceeds,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LinkStandardStatus {
    pub(crate) label: &'static str,
    pub(crate) fit: LinkFit,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BandwidthSummary {
    pub(crate) pixel_clock_mhz: f64,
    pub(crate) h_rate_khz: f64,
    pub(crate) gbps_8bpc: f64,
    pub(crate) gbps_10bpc: f64,
    pub(crate) blanking_overhead_pct: f64,
    pub(crate) links: Vec<LinkStandardStatus>,
}

struct LinkStandard {
    label: &'static str,
    capacity_gbps: f64,
    supports_dsc: bool,
    supports_420: bool,
}

/// Effective uncompressed RGB link payload capacities (after line coding).
const LINK_STANDARDS: [LinkStandard; 6] = [
    LinkStandard {
        label: "HDMI 1.4",
        capacity_gbps: 8.16,
        supports_dsc: false,
        supports_420: false,
    },
    LinkStandard {
        label: "HDMI 2.0",
        capacity_gbps: 14.40,
        supports_dsc: false,
        supports_420: true,
    },
    LinkStandard {
        label: "DP 1.2",
        capacity_gbps: 17.28,
        supports_dsc: false,
        supports_420: true,
    },
    LinkStandard {
        label: "DP 1.4",
        capacity_gbps: 25.92,
        supports_dsc: true,
        supports_420: true,
    },
    LinkStandard {
        label: "HDMI 2.1",
        capacity_gbps: 42.67,
        supports_dsc: true,
        supports_420: true,
    },
    LinkStandard {
        label: "DP 2.1",
        capacity_gbps: 77.37,
        supports_dsc: true,
        supports_420: true,
    },
];

pub(crate) fn compute_bandwidth_summary(timing: &TimingDescriptor) -> BandwidthSummary {
    let pixel_clock_mhz = f64::from(timing.pixel_clock_khz) / 1000.0;
    let h_rate_khz = timing.horizontal_rate_khz().unwrap_or_default();
    // Uncompressed RGB data rate: pixel_clock_hz * 3 channels * bpc / 1e9
    let gbps_8bpc = f64::from(timing.pixel_clock_khz) * 24.0 / 1_000_000.0;
    let gbps_10bpc = f64::from(timing.pixel_clock_khz) * 30.0 / 1_000_000.0;

    let total_pixels = f64::from(timing.h_total()) * f64::from(timing.v_total());
    let active_pixels = f64::from(timing.h_active) * f64::from(timing.v_active);
    let blanking_overhead_pct = if total_pixels > 0.0 {
        ((total_pixels - active_pixels) / total_pixels * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let links = LINK_STANDARDS
        .iter()
        .map(|std| {
            let fit = if gbps_10bpc <= std.capacity_gbps {
                LinkFit::Fits10Bpc
            } else if gbps_8bpc <= std.capacity_gbps {
                LinkFit::Fits8BpcOnly
            } else if std.supports_dsc && gbps_8bpc <= std.capacity_gbps * 3.0 {
                LinkFit::NeedsDsc
            } else if std.supports_420 && gbps_8bpc * 0.5 <= std.capacity_gbps {
                LinkFit::Needs420
            } else {
                LinkFit::Exceeds
            };
            LinkStandardStatus {
                label: std.label,
                fit,
            }
        })
        .collect();

    BandwidthSummary {
        pixel_clock_mhz,
        h_rate_khz,
        gbps_8bpc,
        gbps_10bpc,
        blanking_overhead_pct,
        links,
    }
}

/// Visual layout ratios for a 2D timing frame so thin CVT-RB porches stay clearly visible.
#[derive(Debug, Clone, Copy)]
struct DiagramLayout {
    h_active_frac: f32,
    h_front_frac: f32,
    h_sync_frac: f32,
    v_active_frac: f32,
    v_front_frac: f32,
    v_sync_frac: f32,
}

fn split_axis(
    active: u16,
    front: u16,
    sync: u16,
    back: u16,
    min_blank_frac: f32,
) -> (f32, f32, f32) {
    let blank_sum = f32::from(front) + f32::from(sync) + f32::from(back);
    if blank_sum <= 0.0 {
        return (1.0, 0.0, 0.0);
    }
    let total = f32::from(active) + blank_sum;
    if total <= 0.0 {
        return (1.0, 0.0, 0.0);
    }
    let raw_blank = blank_sum / total;
    let blank_frac = raw_blank.clamp(min_blank_frac, 0.42);
    let active_frac = 1.0 - blank_frac;

    // Keep each non-zero blanking segment readable.
    let raw_f = f32::from(front) / blank_sum;
    let raw_s = f32::from(sync) / blank_sum;
    let raw_b = f32::from(back) / blank_sum;
    let adj_f = if front > 0 { raw_f.max(0.16) } else { 0.0 };
    let adj_s = if sync > 0 { raw_s.max(0.18) } else { 0.0 };
    let adj_b = if back > 0 { raw_b.max(0.16) } else { 0.0 };
    let sum = (adj_f + adj_s + adj_b).max(1.0e-5);

    (
        active_frac,
        blank_frac * (adj_f / sum),
        blank_frac * (adj_s / sum),
    )
}

fn diagram_layout(timing: &TimingDescriptor) -> DiagramLayout {
    let (h_active_frac, h_front_frac, h_sync_frac) = split_axis(
        timing.h_active,
        timing.h_front_porch,
        timing.h_sync_width,
        timing.h_back_porch,
        0.26,
    );
    let (v_active_frac, v_front_frac, v_sync_frac) = split_axis(
        timing.v_active,
        timing.v_front_porch,
        timing.v_sync_width,
        timing.v_back_porch,
        0.28,
    );
    DiagramLayout {
        h_active_frac,
        h_front_frac,
        h_sync_frac,
        v_active_frac,
        v_front_frac,
        v_sync_frac,
    }
}

pub(crate) fn render_timing_diagram(
    timing: &TimingDescriptor,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let layout = diagram_layout(timing);
    let bg_color = theme.background;
    let border_color = theme.border;
    let active_fill = theme.primary.opacity(0.24);
    let active_border = theme.primary;
    let front_fill = theme.warning.opacity(0.28);
    let sync_fill = theme.success.opacity(0.42);
    let back_fill = theme.info.opacity(0.24);
    let corner_fill = theme.secondary.opacity(0.55);
    let fg = theme.foreground;
    let muted = theme.muted_foreground;
    let radius = theme.radius;
    let mono = theme.mono_font_family.clone();

    let h_sync_positive = timing.h_sync_positive;
    let v_sync_positive = timing.v_sync_positive;
    let h_pol = if h_sync_positive { "H+" } else { "H-" };
    let v_pol = if v_sync_positive { "V+" } else { "V-" };
    let scan = if timing.interlaced { "i" } else { "p" };
    let center_mode = format!("{}×{}{}", timing.h_active, timing.v_active, scan);
    let center_refresh = format!("{:.3} Hz", timing.refresh_hz().unwrap_or_default());

    let h_legend = format!(
        "H: {} active · {} fp · {} sync ({h_pol}) · {} bp = {} px",
        timing.h_active,
        timing.h_front_porch,
        timing.h_sync_width,
        timing.h_back_porch,
        timing.h_total()
    );
    let v_legend = format!(
        "V: {} active · {} fp · {} sync ({v_pol}) · {} bp = {} ln",
        timing.v_active,
        timing.v_front_porch,
        timing.v_sync_width,
        timing.v_back_porch,
        timing.v_total()
    );

    let diagram_canvas = canvas(
        move |_bounds, _window, _cx| (),
        move |bounds, _, window, _cx| {
            let x0 = bounds.origin.x;
            let y0 = bounds.origin.y;
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(0.0) || h <= px(0.0) {
                return;
            }

            let aw = w * layout.h_active_frac;
            let hfw = w * layout.h_front_frac;
            let hsw = w * layout.h_sync_frac;
            let hbw = (w - aw - hfw - hsw).max(px(0.0));

            let ah = h * layout.v_active_frac;
            let vfh = h * layout.v_front_frac;
            let vsh = h * layout.v_sync_frac;
            let vbh = (h - ah - vfh - vsh).max(px(0.0));

            // Frame background
            window.paint_quad(fill(bounds, bg_color));

            // Blanking intersection corner (bottom-right)
            window.paint_quad(fill(
                Bounds::new(point(x0 + aw, y0 + ah), size(w - aw, h - ah)),
                corner_fill,
            ));

            // Horizontal blanking bands (right of Active)
            window.paint_quad(fill(
                Bounds::new(point(x0 + aw, y0), size(hfw, ah)),
                front_fill,
            ));
            window.paint_quad(fill(
                Bounds::new(point(x0 + aw + hfw, y0), size(hsw, ah)),
                sync_fill,
            ));
            window.paint_quad(fill(
                Bounds::new(point(x0 + aw + hfw + hsw, y0), size(hbw, ah)),
                back_fill,
            ));

            // Vertical blanking bands (below Active)
            window.paint_quad(fill(
                Bounds::new(point(x0, y0 + ah), size(aw, vfh)),
                front_fill,
            ));
            window.paint_quad(fill(
                Bounds::new(point(x0, y0 + ah + vfh), size(aw, vsh)),
                sync_fill,
            ));
            window.paint_quad(fill(
                Bounds::new(point(x0, y0 + ah + vfh + vsh), size(aw, vbh)),
                back_fill,
            ));

            // Sync polarity pulse accent ticks along sync channels
            if ah > px(8.0) && hsw > px(0.0) {
                let h_sync_line_y = if h_sync_positive {
                    y0 + px(3.0)
                } else {
                    y0 + ah - px(5.0)
                };
                window.paint_quad(fill(
                    Bounds::new(point(x0 + aw + hfw, h_sync_line_y), size(hsw, px(2.0))),
                    theme_sync_stroke(sync_fill),
                ));
            }

            if aw > px(8.0) && vsh > px(0.0) {
                let v_sync_line_x = if v_sync_positive {
                    x0 + px(3.0)
                } else {
                    x0 + aw - px(5.0)
                };
                window.paint_quad(fill(
                    Bounds::new(point(v_sync_line_x, y0 + ah + vfh), size(px(2.0), vsh)),
                    theme_sync_stroke(sync_fill),
                ));
            }

            // Active area with crisp border
            window.paint_quad(quad(
                Bounds::new(point(x0, y0), size(aw, ah)),
                Corners::all(px(2.0)),
                active_fill,
                Edges::all(px(1.5)),
                active_border,
                BorderStyle::Solid,
            ));

            // Outer frame hairline
            window.paint_quad(outline(bounds, border_color, BorderStyle::Solid));
        },
    )
    .w_full()
    .h(px(156.0));

    v_flex()
        .w_full()
        .p(px(12.0))
        .gap(px(8.0))
        .rounded(radius)
        .border_1()
        .border_color(border_color)
        .bg(theme.group_box)
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child("SIGNAL TIMING FRAME"),
                )
                .child(
                    h_flex()
                        .gap(px(10.0))
                        .items_center()
                        .child(legend_dot("Active", active_border, muted))
                        .child(legend_dot("Front", theme.warning, muted))
                        .child(legend_dot("Sync", theme.success, muted))
                        .child(legend_dot("Back", theme.info, muted)),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(156.0))
                .rounded(px(4.0))
                .overflow_hidden()
                .child(diagram_canvas)
                .child(
                    // Overlay readout centered in the active video region
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(relative(layout.h_active_frac))
                        .h(relative(layout.v_active_frac))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(fg)
                                .child(center_mode),
                        )
                        .child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .text_color(muted)
                                .child(center_refresh),
                        ),
                ),
        )
        .child(
            v_flex()
                .gap(px(2.0))
                .font_family(mono)
                .text_xs()
                .text_color(muted)
                .child(h_legend)
                .child(v_legend),
        )
}

fn theme_sync_stroke(mut color: Hsla) -> Hsla {
    color.a = 0.95;
    color
}

fn legend_dot(label: &'static str, color: Hsla, text_color: Hsla) -> impl IntoElement + use<> {
    h_flex()
        .gap(px(4.0))
        .items_center()
        .child(div().size(px(7.0)).rounded_full().bg(color))
        .child(div().text_xs().text_color(text_color).child(label))
}

pub(crate) fn render_bandwidth_card(
    timing: &TimingDescriptor,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let summary = compute_bandwidth_summary(timing);
    let mono = theme.mono_font_family.clone();
    let fg = theme.foreground;
    let muted = theme.muted_foreground;
    let radius = theme.radius;
    let border = theme.border;
    let group_box = theme.group_box;
    let success = theme.success;
    let warning = theme.warning;
    let danger = theme.danger;

    let metrics_row = h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(12.0))
        .child(metric_cell(
            "PIXEL CLOCK",
            format!("{:.2} MHz", summary.pixel_clock_mhz),
            &mono,
            fg,
            muted,
        ))
        .child(metric_cell(
            "H RATE",
            format!("{:.2} kHz", summary.h_rate_khz),
            &mono,
            fg,
            muted,
        ))
        .child(metric_cell(
            "BLANKING",
            format!("{:.1}%", summary.blanking_overhead_pct),
            &mono,
            fg,
            muted,
        ))
        .child(metric_cell(
            "8 / 10 BPC",
            format!("{:.2} / {:.2} Gbps", summary.gbps_8bpc, summary.gbps_10bpc),
            &mono,
            fg,
            muted,
        ));

    let link_pills =
        h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(6.0))
            .children(summary.links.into_iter().map(|link| {
                let (bg, text, suffix) = match link.fit {
                    LinkFit::Fits10Bpc => (success.opacity(0.18), success, "✓"),
                    LinkFit::Fits8BpcOnly => (warning.opacity(0.20), warning, "8bpc"),
                    LinkFit::NeedsDsc => (warning.opacity(0.16), warning, "DSC"),
                    LinkFit::Needs420 => (warning.opacity(0.16), warning, "4:2:0"),
                    LinkFit::Exceeds => (danger.opacity(0.16), danger, "✗"),
                };
                div()
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded(radius)
                    .bg(bg)
                    .font_family(mono.clone())
                    .text_xs()
                    .text_color(text)
                    .child(format!("{} {suffix}", link.label))
            }));

    v_flex()
        .w_full()
        .p(px(12.0))
        .gap(px(8.0))
        .rounded(radius)
        .border_1()
        .border_color(border)
        .bg(group_box)
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child("BANDWIDTH & UNCOMPRESSED LINK FIT"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("✓ 10bpc · 8bpc · DSC/4:2:0"),
                ),
        )
        .child(metrics_row)
        .child(link_pills)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScanoutSummary {
    pub(crate) frame_time_ms: f64,
    pub(crate) active_scanout_ms: f64,
    pub(crate) vbi_window_ms: f64,
    pub(crate) vbi_pct: f64,
}

pub(crate) fn compute_scanout_summary(timing: &TimingDescriptor) -> ScanoutSummary {
    let refresh_hz = timing.refresh_hz().unwrap_or(0.0);
    let frame_time_ms = if refresh_hz > 0.0 {
        1000.0 / refresh_hz
    } else {
        0.0
    };
    let v_total = f64::from(timing.v_total()).max(1.0);
    let v_active_frac = (f64::from(timing.v_active) / v_total).clamp(0.0, 1.0);
    let v_blank_frac = (f64::from(timing.v_blanking) / v_total).clamp(0.0, 1.0);
    ScanoutSummary {
        frame_time_ms,
        active_scanout_ms: frame_time_ms * v_active_frac,
        vbi_window_ms: frame_time_ms * v_blank_frac,
        vbi_pct: v_blank_frac * 100.0,
    }
}

pub(crate) fn render_scanout_card(
    timing: &TimingDescriptor,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let summary = compute_scanout_summary(timing);
    let mono = theme.mono_font_family.clone();
    let fg = theme.foreground;
    let muted = theme.muted_foreground;
    let radius = theme.radius;
    let border = theme.border;
    let group_box = theme.group_box;
    let info = theme.info;
    let accent = theme.primary;
    let success = theme.success;
    let vbi_ratio = (summary.vbi_pct / 100.0).clamp(0.02, 0.98) as f32;
    let active_ratio = (1.0 - vbi_ratio).max(0.02);
    let is_qft = summary.vbi_pct >= 20.0;

    v_flex()
        .w_full()
        .p(px(12.0))
        .gap(px(8.0))
        .rounded(radius)
        .border_1()
        .border_color(border)
        .bg(group_box)
        .child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(muted)
                        .child("SCANOUT & VBI LATENCY"),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_xs()
                        .text_color(if is_qft { success } else { muted })
                        .child(if is_qft {
                            format!("QFT High-VBI ({:.1}%)", summary.vbi_pct)
                        } else {
                            format!("VBI {:.1}% of frame", summary.vbi_pct)
                        }),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .gap(px(12.0))
                .child(metric_cell(
                    if timing.interlaced {
                        "FIELD TIME"
                    } else {
                        "FRAME TIME"
                    },
                    format!("{:.2} ms", summary.frame_time_ms),
                    &mono,
                    fg,
                    muted,
                ))
                .child(metric_cell(
                    if timing.interlaced {
                        "ACTIVE FIELD"
                    } else {
                        "ACTIVE SCANOUT"
                    },
                    format!("{:.2} ms", summary.active_scanout_ms),
                    &mono,
                    fg,
                    muted,
                ))
                .child(metric_cell(
                    "VBI WINDOW",
                    format!("{:.2} ms", summary.vbi_window_ms),
                    &mono,
                    fg,
                    muted,
                )),
        )
        .child(
            h_flex()
                .w_full()
                .h(px(6.0))
                .gap(px(2.0))
                .rounded_full()
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(active_ratio))
                        .bg(accent.opacity(0.75)),
                )
                .child(div().h_full().w(relative(vbi_ratio)).bg(info.opacity(0.85))),
        )
}

fn metric_cell(
    label: &'static str,
    value: String,
    mono: &SharedString,
    fg: Hsla,
    muted: Hsla,
) -> impl IntoElement + use<> {
    v_flex()
        .flex_1()
        .min_w(px(95.0))
        .gap(px(2.0))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(muted)
                .child(label),
        )
        .child(
            div()
                .font_family(mono.clone())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(value),
        )
}

#[cfg(test)]
mod tests {
    use super::{LinkFit, compute_bandwidth_summary, diagram_layout};
    use crate::timings::{CvtRequest, cvt_reduced_blanking};

    #[test]
    fn computes_bandwidth_and_link_fit_tiers() {
        // 1080p @ 60 Hz CVT-RB (~138.5 MHz -> ~3.32 Gbps 8bpc, fits HDMI 1.4+)
        let fhd = cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let summary = compute_bandwidth_summary(&fhd);
        assert!(summary.gbps_8bpc > 3.0 && summary.gbps_8bpc < 4.0);
        assert_eq!(summary.links[0].fit, LinkFit::Fits10Bpc);

        // 2560x1440 @ 240 Hz (~970+ MHz -> >23 Gbps 8bpc, exceeds HDMI 2.0/DP 1.2)
        let qhd_high = cvt_reduced_blanking(CvtRequest {
            width: 2560,
            height: 1440,
            refresh_hz: 240.0,
            interlaced: false,
        })
        .unwrap();
        let high_summary = compute_bandwidth_summary(&qhd_high);
        assert_eq!(high_summary.links[0].fit, LinkFit::Exceeds);
        assert_eq!(high_summary.links[1].fit, LinkFit::Needs420);
        assert_eq!(high_summary.links[2].fit, LinkFit::Needs420);
        assert_eq!(high_summary.links[3].fit, LinkFit::Fits8BpcOnly);
        assert_eq!(high_summary.links[4].fit, LinkFit::Fits10Bpc);
    }

    #[test]
    fn non_dsc_links_never_report_dsc_and_zero_blanking_collapses() {
        let mut zero_blank = cvt_reduced_blanking(CvtRequest {
            width: 3840,
            height: 2160,
            refresh_hz: 120.0,
            interlaced: false,
        })
        .unwrap();
        let summary = compute_bandwidth_summary(&zero_blank);
        assert_eq!(summary.links[0].fit, LinkFit::Exceeds);
        assert_eq!(summary.links[1].fit, LinkFit::Needs420);
        assert_eq!(summary.links[2].fit, LinkFit::Needs420);
        assert_eq!(summary.links[3].fit, LinkFit::NeedsDsc);

        zero_blank.h_front_porch = 0;
        zero_blank.h_sync_width = 0;
        zero_blank.h_back_porch = 0;
        zero_blank.v_front_porch = 0;
        zero_blank.v_sync_width = 0;
        zero_blank.v_back_porch = 0;
        let layout = diagram_layout(&zero_blank);
        assert_eq!(layout.h_active_frac, 1.0);
        assert_eq!(layout.h_front_frac, 0.0);
        assert_eq!(layout.v_active_frac, 1.0);
        assert_eq!(layout.v_sync_frac, 0.0);
    }

    #[test]
    fn interlaced_scanout_computes_field_timing() {
        let mut interlaced = cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        interlaced.interlaced = true;
        let scanout = super::compute_scanout_summary(&interlaced);
        assert!(scanout.frame_time_ms > 0.0);
        assert!(scanout.active_scanout_ms + scanout.vbi_window_ms > 0.0);
    }

    #[test]
    fn diagram_layout_keeps_blanking_regions_visible() {
        let timing = cvt_reduced_blanking(CvtRequest {
            width: 2560,
            height: 1440,
            refresh_hz: 144.0,
            interlaced: false,
        })
        .unwrap();
        let layout = diagram_layout(&timing);
        let h_back_frac = 1.0 - layout.h_active_frac - layout.h_front_frac - layout.h_sync_frac;
        let v_back_frac = 1.0 - layout.v_active_frac - layout.v_front_frac - layout.v_sync_frac;
        assert!(layout.h_front_frac > 0.03);
        assert!(layout.h_sync_frac > 0.03);
        assert!(h_back_frac > 0.03);
        assert!(v_back_frac > 0.03);
    }

    #[test]
    fn scanout_summary_splits_frame_time_into_active_and_vbi() {
        let timing = cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 240.0,
            interlaced: false,
        })
        .unwrap();
        let scanout = super::compute_scanout_summary(&timing);
        assert!((scanout.frame_time_ms - 4.166).abs() < 0.05);
        assert!(
            ((scanout.active_scanout_ms + scanout.vbi_window_ms) - scanout.frame_time_ms).abs()
                < 0.001
        );
        assert!(scanout.active_scanout_ms > scanout.vbi_window_ms);
        assert!(scanout.vbi_pct > 0.0 && scanout.vbi_pct < 25.0);
    }
}
