use super::super::modals::modal_backdrop;
use super::super::shell::DrmcruShell;
use super::labeled_input;
use crate::app::editors::{EditorField, ModalButton, StandardEditorMode};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

fn vrr_span_fractions(min_hz: u16, max_hz: u16) -> (f32, f32) {
    let scale_max = f32::from(max_hz.max(240));
    let left_frac = (f32::from(min_hz) / scale_max).clamp(0.0, 0.95);
    let max_width = (1.0 - left_frac).max(0.02);
    let width_frac =
        (f32::from(max_hz.saturating_sub(min_hz)).max(1.0) / scale_max).clamp(0.02, max_width);
    (left_frac, width_frac)
}

impl DrmcruShell {
    pub(crate) fn render_standard_editor_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.state.standard_editor.as_ref()?;
        let (_, bindings) = self.editors.standard.as_ref()?;
        let width_input = bindings.width.clone();
        let height_input = bindings.height.clone();
        let refresh_input = bindings.refresh.clone();
        let error_text = editor.error.clone();
        let timing_result = editor.timing();
        let subtitle = match editor.mode {
            StandardEditorMode::Add => "Add an EDID base-block standard timing slot".to_string(),
            StandardEditorMode::Edit { slot, .. } => {
                format!("Edit EDID base-block standard timing slot {}", slot + 1)
            }
        };

        let theme = cx.theme();
        let overlay = theme.overlay;
        let popover = theme.popover;
        let border = theme.border;
        let group_box = theme.group_box;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let radius = theme.radius;
        let radius_lg = theme.radius_lg;
        let success = theme.success;
        let danger = theme.danger;
        let mono = theme.mono_font_family.clone();

        let quick_modes: [(u16, u16, u16); 4] = [
            (1920, 1080, 60),
            (1600, 900, 60),
            (1280, 1024, 60),
            (1280, 720, 60),
        ];

        let quick_chips = h_flex()
            .gap(px(6.0))
            .flex_wrap()
            .children(quick_modes.into_iter().map(|(w, h, r)| {
                Button::new(ElementId::Name(format!("std-preset-{w}x{h}@{r}").into()))
                    .ghost()
                    .xsmall()
                    .label(format!("{w}×{h}@{r}"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(ed) = this.state.standard_editor.as_mut() {
                            ed.set_field_text(EditorField::Width, w.to_string());
                            ed.set_field_text(EditorField::Height, h.to_string());
                            ed.set_field_text(EditorField::Refresh, r.to_string());
                        }
                        if let (Some(ed), Some((_, bindings))) = (
                            this.state.standard_editor.as_ref(),
                            this.editors.standard.as_ref(),
                        ) {
                            bindings.sync_from_state(ed, window, cx);
                        }
                        cx.notify();
                    }))
            }));

        let preview = match timing_result {
            Ok(timing) => v_flex()
                .p(px(12.0))
                .gap(px(4.0))
                .rounded(radius)
                .border_1()
                .border_color(success.opacity(0.5))
                .bg(group_box)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(success)
                        .child("✓ ENCODABLE STANDARD TIMING"),
                )
                .child(
                    div()
                        .font_family(mono)
                        .text_xs()
                        .text_color(fg)
                        .child(format!(
                            "{}×{} @ {} Hz · Aspect {}",
                            timing.width,
                            timing.height,
                            timing.refresh_hz,
                            timing.aspect.label()
                        )),
                ),
            Err(reason) => v_flex()
                .p(px(12.0))
                .gap(px(4.0))
                .rounded(radius)
                .border_1()
                .border_color(danger.opacity(0.6))
                .bg(group_box)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(danger)
                        .child(format!("Not encodable: {reason}")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("Standard timings require width 256..2288 (divisible by 8), 16:9 / 16:10 / 4:3 / 5:4 aspect ratio, and 60..123 Hz."),
                ),
        };

        Some(
            modal_backdrop(
                overlay,
                v_flex()
                    .w(px(540.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded(radius_lg)
                    .bg(popover)
                    .border_1()
                    .border_color(border)
                    .child(
                        v_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .gap(px(2.0))
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(fg)
                                    .child("Standard Resolution Editor"),
                            )
                            .child(div().text_xs().text_color(muted).child(subtitle)),
                    )
                    .child(
                        v_flex()
                            .p(px(18.0))
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .gap(px(10.0))
                                    .child(labeled_input("Width (px)", &width_input, muted))
                                    .child(labeled_input("Height (px)", &height_input, muted))
                                    .child(labeled_input("Refresh (Hz)", &refresh_input, muted)),
                            )
                            .child(
                                v_flex()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(muted)
                                            .child("QUICK PRESETS"),
                                    )
                                    .child(quick_chips),
                            )
                            .child(preview)
                            .when(!error_text.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p(px(8.0))
                                        .rounded(radius)
                                        .bg(danger.opacity(0.14))
                                        .text_xs()
                                        .text_color(danger)
                                        .child(error_text),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .justify_end()
                            .gap(px(8.0))
                            .border_t_1()
                            .border_color(border)
                            .child(
                                Button::new("standard-cancel")
                                    .ghost()
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Cancel);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("standard-save")
                                    .primary()
                                    .small()
                                    .label("Save Standard Timing")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Ok);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }

    pub(crate) fn render_vrr_editor_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.state.vrr_editor.as_ref()?;
        let (_, bindings) = self.editors.vrr.as_ref()?;
        let min_input = bindings.min_hz.clone();
        let max_input = bindings.max_hz.clone();
        let min_parsed = editor.inputs[0].buffer.parse::<u16>().ok();
        let max_parsed = editor.inputs[1].buffer.parse::<u16>().ok();
        let error_text = editor.error.clone();

        let theme = cx.theme();
        let overlay = theme.overlay;
        let popover = theme.popover;
        let border = theme.border;
        let group_box = theme.group_box;
        let secondary = theme.secondary;
        let primary = theme.primary;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let radius = theme.radius;
        let radius_lg = theme.radius_lg;
        let danger = theme.danger;
        let mono = theme.mono_font_family.clone();

        let span_bar = match (min_parsed, max_parsed) {
            (Some(min_hz), Some(max_hz))
                if (1..=510).contains(&min_hz) && (min_hz..=510).contains(&max_hz) =>
            {
                let (left_frac, width_frac) = vrr_span_fractions(min_hz, max_hz);
                v_flex()
                    .p(px(12.0))
                    .gap(px(6.0))
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(group_box)
                    .child(
                        h_flex()
                            .justify_between()
                            .font_family(mono)
                            .text_xs()
                            .child(
                                div()
                                    .text_color(fg)
                                    .child(format!("VRR window: {min_hz}–{max_hz} Hz")),
                            )
                            .child(div().text_color(muted).child(format!(
                                "LFC ratio: {:.2}×",
                                f64::from(max_hz) / f64::from(min_hz)
                            ))),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(8.0))
                            .rounded_full()
                            .bg(secondary)
                            .overflow_hidden()
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(relative(left_frac))
                                    .w(relative(width_frac))
                                    .rounded_full()
                                    .bg(primary),
                            ),
                    )
                    .into_any_element()
            }
            _ => div()
                .p(px(10.0))
                .rounded(radius)
                .border_1()
                .border_color(danger.opacity(0.5))
                .bg(group_box)
                .text_xs()
                .text_color(danger)
                .child("Enter whole Hz between 1 and 510, with Minimum ≤ Maximum.")
                .into_any_element(),
        };

        Some(
            modal_backdrop(
                overlay,
                v_flex()
                    .w(px(480.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded(radius_lg)
                    .bg(popover)
                    .border_1()
                    .border_color(border)
                    .child(
                        v_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .gap(px(2.0))
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(fg)
                                    .child("VRR Range Limits"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("Edit the EDID 1.4 range-limits-only vertical refresh range (1–510 Hz)."),
                            ),
                    )
                    .child(
                        v_flex()
                            .p(px(18.0))
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .gap(px(12.0))
                                    .child(labeled_input("Minimum Hz", &min_input, muted))
                                    .child(labeled_input("Maximum Hz", &max_input, muted)),
                            )
                            .child(span_bar)
                            .when(!error_text.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_xs()
                                        .text_color(danger)
                                        .child(error_text),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .justify_end()
                            .gap(px(8.0))
                            .border_t_1()
                            .border_color(border)
                            .child(
                                Button::new("vrr-cancel")
                                    .ghost()
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Cancel);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("vrr-save")
                                    .primary()
                                    .small()
                                    .label("Save VRR Range")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Ok);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }

    pub(crate) fn render_import_dialog_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let _dialog = self.state.import_dialog.as_ref()?;
        let (_, bindings) = self.editors.import.as_ref()?;
        let path_input = bindings.path.clone();

        let theme = cx.theme();
        let overlay = theme.overlay;
        let popover = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let radius_lg = theme.radius_lg;

        Some(
            modal_backdrop(
                overlay,
                v_flex()
                    .w(px(540.0))
                    .max_w_full()
                    .max_h_full()
                    .rounded(radius_lg)
                    .bg(popover)
                    .border_1()
                    .border_color(border)
                    .child(
                        v_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .gap(px(2.0))
                            .border_b_1()
                            .border_color(border)
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(fg)
                                    .child("Import Raw EDID"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("Enter a path to a raw EDID binary (.bin / .edid)."),
                            ),
                    )
                    .child(v_flex().p(px(18.0)).gap(px(10.0)).child(labeled_input(
                        "EDID File Path",
                        &path_input,
                        muted,
                    )))
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .justify_end()
                            .gap(px(8.0))
                            .border_t_1()
                            .border_color(border)
                            .child(
                                Button::new("import-cancel")
                                    .ghost()
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Cancel);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("import-apply")
                                    .primary()
                                    .small()
                                    .label("Import")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_modal_button(ModalButton::Ok);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::vrr_span_fractions;

    #[test]
    fn vrr_span_fractions_never_panics_across_full_range() {
        for (min_hz, max_hz) in [(1, 510), (48, 144), (240, 240), (505, 510), (510, 510)] {
            let (left, width) = vrr_span_fractions(min_hz, max_hz);
            assert!((0.0..=0.95).contains(&left));
            assert!(width >= 0.02);
            assert!(left + width <= 1.0001);
        }
    }
}
