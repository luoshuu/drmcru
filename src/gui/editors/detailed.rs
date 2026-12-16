use super::super::modals::modal_backdrop;
use super::super::shell::DrmcruShell;
use super::super::timing_visuals::{
    render_bandwidth_card, render_scanout_card, render_timing_diagram,
};
use super::{labeled_input, timing_matrix_row};
use crate::app::ModeKey;
use crate::app::editors::{EditorField, EditorMode, ManualTimingLock, ModalButton};
use crate::export::format_monitor_rule_for_mode;
use crate::timings::{TimingPreset, format_dtd_hex, format_modeline};
use crate::validation::{TimingWarningSeverity, validate_timing};
use crate::workspace::format_location;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const QUICK_PRESETS: [TimingPreset; 8] = [
    TimingPreset::Manual,
    TimingPreset::AutomaticPc,
    TimingPreset::AutomaticHdtv,
    TimingPreset::Exact,
    TimingPreset::ExactReduced,
    TimingPreset::CvtRbStandard,
    TimingPreset::CvtRb2Standard,
    TimingPreset::VerticalTotal,
];

impl DrmcruShell {
    pub(crate) fn render_detailed_editor_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.state.detailed_editor.as_ref()?;
        let (_, bindings) = self.editors.detailed.as_ref()?;

        let active_preset = editor.preset();
        let active_lock = editor.manual_lock();
        let can_revert = editor.can_revert();
        let is_edit_mode = matches!(
            editor.mode,
            EditorMode::Edit { .. } | EditorMode::EditCta { .. }
        );
        let source_note = editor.source_note().map(str::to_string);
        let error_text = editor.error.clone();
        let max_edid_hz = editor.max_refresh_for_clock_khz(655_350);
        let timing_result = editor.timing();
        let current_refresh = editor
            .requested_refresh_hz()
            .or_else(|| timing_result.as_ref().ok().and_then(|t| t.refresh_hz()))
            .unwrap_or(60.0);
        let h_pos = editor.h_sync_positive();
        let v_pos = editor.v_sync_positive();
        let interlaced = editor.interlaced();
        let location_label = match editor.mode {
            EditorMode::Add => "New editable DTD slot".to_string(),
            EditorMode::AddCta { extension_index } => {
                format!("New CTA-861 ext {extension_index} DTD slot")
            }
            EditorMode::Edit { location, .. } | EditorMode::EditCta { location, .. } => {
                format_location(location)
            }
        };
        let subtitle = match editor.mode {
            EditorMode::Add => "Add a new Detailed Timing Descriptor",
            EditorMode::AddCta { .. } => "Add a new CTA-861 Detailed Timing Descriptor",
            EditorMode::Edit { .. } => "Edit Detailed Timing Descriptor",
            EditorMode::EditCta { .. } => "Edit CTA-861 Detailed Timing Descriptor",
        };
        let selected_monitor = self.state.selected_monitor().cloned();
        let provenance_sources = timing_result
            .as_ref()
            .ok()
            .and_then(ModeKey::from_timing)
            .map(|key| self.state.mode_provenance(key).sources)
            .unwrap_or_default();

        let width_input = bindings.input_for(EditorField::Width).clone();
        let height_input = bindings.input_for(EditorField::Height).clone();
        let refresh_input = bindings.input_for(EditorField::Refresh).clone();
        let pclk_input = bindings.input_for(EditorField::PixelClock).clone();
        let hrate_input = bindings.input_for(EditorField::HRate).clone();
        let h_front_input = bindings.input_for(EditorField::HFront).clone();
        let h_sync_input = bindings.input_for(EditorField::HSync).clone();
        let h_back_input = bindings.input_for(EditorField::HBack).clone();
        let h_blank_input = bindings.input_for(EditorField::HBlanking).clone();
        let h_total_input = bindings.input_for(EditorField::HTotal).clone();
        let v_front_input = bindings.input_for(EditorField::VFront).clone();
        let v_sync_input = bindings.input_for(EditorField::VSync).clone();
        let v_back_input = bindings.input_for(EditorField::VBack).clone();
        let v_blank_input = bindings.input_for(EditorField::VBlanking).clone();
        let v_total_input = bindings.input_for(EditorField::VTotal).clone();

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
        let warning = theme.warning;
        let danger = theme.danger;
        let mono = theme.mono_font_family.clone();

        let right_visuals = match &timing_result {
            Ok(timing) => {
                let diagram = render_timing_diagram(timing, theme);
                let bandwidth = render_bandwidth_card(timing, theme);
                let scanout = render_scanout_card(timing, theme);
                let warnings = validate_timing(timing);
                let modeline_str = format_modeline(timing);
                let hypr_rule = if let Some(monitor) = selected_monitor.as_ref() {
                    format_monitor_rule_for_mode(monitor, &timing.hyprland_mode())
                } else {
                    format!("monitor=DP-1,{},auto,1", timing.hyprland_mode())
                };
                let dtd_hex = format_dtd_hex(timing)
                    .unwrap_or_else(|| "Exceeds 18-byte EDID 1.4 DTD encoding limits".to_string());
                let provenance_summary = if provenance_sources.is_empty() {
                    location_label.clone()
                } else {
                    format!("{location_label} · {}", provenance_sources.join(", "))
                };
                let modeline_copy = modeline_str.clone();
                let hypr_copy = hypr_rule.clone();
                let details_card = v_flex()
                    .w_full()
                    .p(px(12.0))
                    .gap(px(6.0))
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
                                    .child("MODE DETAILS & EXPORT"),
                            )
                            .child(
                                h_flex()
                                    .gap(px(4.0))
                                    .child(
                                        Button::new("ed-copy-modeline")
                                            .ghost()
                                            .xsmall()
                                            .label("Copy Modeline")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    modeline_copy.clone(),
                                                ));
                                                this.state.status =
                                                    "Copied X11 Modeline to clipboard.".to_string();
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("ed-copy-hypr")
                                            .ghost()
                                            .xsmall()
                                            .label("Copy Hyprland Rule")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    hypr_copy.clone(),
                                                ));
                                                this.state.status =
                                                    "Copied Hyprland monitor rule to clipboard."
                                                        .to_string();
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    .child(div().text_xs().text_color(muted).child(provenance_summary))
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_xs()
                            .text_color(fg)
                            .child(format!("DTD: {dtd_hex}")),
                    );
                let validation_card = v_flex()
                    .w_full()
                    .p(px(12.0))
                    .gap(px(6.0))
                    .rounded(radius)
                    .border_1()
                    .border_color(if warnings.is_empty() {
                        success.opacity(0.45)
                    } else if warnings
                        .iter()
                        .any(|w| w.severity == TimingWarningSeverity::Error)
                    {
                        danger.opacity(0.6)
                    } else {
                        warning.opacity(0.6)
                    })
                    .bg(group_box)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if warnings.is_empty() {
                                success
                            } else if warnings
                                .iter()
                                .any(|w| w.severity == TimingWarningSeverity::Error)
                            {
                                danger
                            } else {
                                warning
                            })
                            .child(if warnings.is_empty() {
                                "✓ VALIDATION: NO ISSUES DETECTED".to_string()
                            } else {
                                format!("VALIDATION ({} ITEM(S))", warnings.len())
                            }),
                    )
                    .when(warnings.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child("Timing is within EDID 1.4 DTD limits."),
                        )
                    })
                    .children(warnings.into_iter().take(6).map(|item| {
                        let color = match item.severity {
                            TimingWarningSeverity::Error => danger,
                            TimingWarningSeverity::Warning => warning,
                        };
                        div().text_xs().text_color(color).child(format!(
                            "• {}: {}",
                            item.label(),
                            item.message
                        ))
                    }));

                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.0))
                    .child(diagram)
                    .child(bandwidth)
                    .child(scanout)
                    .child(validation_card)
                    .child(details_card)
            }
            Err(reason) => v_flex()
                .flex_1()
                .min_w_0()
                .p(px(16.0))
                .gap(px(8.0))
                .rounded(radius)
                .border_1()
                .border_color(danger)
                .bg(group_box)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(danger)
                        .child("Invalid Detailed Timing"),
                )
                .child(div().text_xs().text_color(fg).child(format!(
                    "{reason}. Adjust fields to restore a valid timing."
                ))),
        };

        let preset_chips = h_flex()
            .flex_wrap()
            .gap(px(4.0))
            .items_center()
            .child(
                Button::new("preset-prev")
                    .ghost()
                    .xsmall()
                    .label("◀")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_detailed_editor(None, window, cx, |ed| ed.cycle_preset(-1));
                    })),
            )
            .children(QUICK_PRESETS.into_iter().map(|preset| {
                let is_active = active_preset == preset;
                let btn = Button::new(ElementId::Name(
                    format!("preset-chip-{}", preset.label()).into(),
                ))
                .xsmall()
                .label(preset.label())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.update_detailed_editor(None, window, cx, |ed| ed.set_preset(preset));
                }));
                if is_active {
                    btn.primary()
                } else {
                    btn.ghost()
                }
            }))
            .child(
                Button::new("preset-next")
                    .ghost()
                    .xsmall()
                    .label("▶")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.update_detailed_editor(None, window, cx, |ed| ed.cycle_preset(1));
                    })),
            );

        let left_inputs = v_flex()
            .w(px(450.0))
            .flex_shrink_0()
            .gap(px(12.0))
            .child(
                v_flex()
                    .p(px(12.0))
                    .gap(px(8.0))
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(group_box)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted)
                            .child("ACTIVE RESOLUTION & CLOCKS"),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(labeled_input("H Active (px)", &width_input, muted))
                            .child(labeled_input("V Active (lines)", &height_input, muted))
                            .child(labeled_input("Refresh (Hz)", &refresh_input, muted)),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .child(labeled_input("Pixel Clock (kHz)", &pclk_input, muted))
                            .child(labeled_input("H Rate (kHz)", &hrate_input, muted)),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(4.0))
                            .items_center()
                            .child(div().text_xs().text_color(muted).child("Quick Hz:"))
                            .children(
                                [(-5.0, "-5"), (-1.0, "-1"), (1.0, "+1"), (5.0, "+5")]
                                    .into_iter()
                                    .map(|(delta, label)| {
                                        let target = (current_refresh + delta).max(1.0);
                                        Button::new(ElementId::Name(
                                            format!("hz-nudge-{label}").into(),
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .label(label)
                                        .on_click(
                                            cx.listener(move |this, _, window, cx| {
                                                this.update_detailed_editor(
                                                    None,
                                                    window,
                                                    cx,
                                                    |ed| {
                                                        ed.set_refresh_hz(target);
                                                    },
                                                );
                                            }),
                                        )
                                    }),
                            )
                            .when_some(max_edid_hz, |this, max_hz| {
                                this.child(
                                    Button::new("hz-max-655")
                                        .ghost()
                                        .xsmall()
                                        .label(format!("Max 655 MHz ({max_hz:.0} Hz)"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.update_detailed_editor(None, window, cx, |ed| {
                                                ed.set_refresh_hz(max_hz);
                                            });
                                        })),
                                )
                            }),
                    ),
            )
            .child(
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
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("MANUAL LOCK"),
                            )
                            .child(h_flex().gap(px(4.0)).children(
                                ManualTimingLock::ALL.into_iter().map(|lock| {
                                    let is_active = active_lock == lock;
                                    let btn = Button::new(ElementId::Name(
                                        format!("manual-lock-{}", lock.label()).into(),
                                    ))
                                    .xsmall()
                                    .label(lock.label())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                                            ed.set_manual_lock(lock);
                                        }
                                        cx.notify();
                                    }));
                                    if is_active {
                                        btn.primary()
                                    } else {
                                        btn.ghost()
                                    }
                                }),
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .w(px(95.0))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("TIMING"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("HORIZONTAL (px)"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("VERTICAL (lines)"),
                            ),
                    )
                    .child(timing_matrix_row(
                        "Front Porch",
                        &h_front_input,
                        &v_front_input,
                        muted,
                    ))
                    .child(timing_matrix_row(
                        "Sync Width",
                        &h_sync_input,
                        &v_sync_input,
                        muted,
                    ))
                    .child(timing_matrix_row(
                        "Back Porch",
                        &h_back_input,
                        &v_back_input,
                        muted,
                    ))
                    .child(timing_matrix_row(
                        "Blanking",
                        &h_blank_input,
                        &v_blank_input,
                        muted,
                    ))
                    .child(timing_matrix_row(
                        "Total",
                        &h_total_input,
                        &v_total_input,
                        muted,
                    )),
            )
            .child(
                h_flex()
                    .p(px(10.0))
                    .gap(px(8.0))
                    .items_center()
                    .justify_between()
                    .rounded(radius)
                    .border_1()
                    .border_color(border)
                    .bg(group_box)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted)
                            .child("SYNC & SCAN"),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .child(
                                Button::new("toggle-hpol")
                                    .small()
                                    .label(if h_pos { "H Sync: +" } else { "H Sync: −" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.update_detailed_editor(None, window, cx, |ed| {
                                            ed.toggle_field(EditorField::HPolarity);
                                        });
                                    })),
                            )
                            .child(
                                Button::new("toggle-vpol")
                                    .small()
                                    .label(if v_pos { "V Sync: +" } else { "V Sync: −" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.update_detailed_editor(None, window, cx, |ed| {
                                            ed.toggle_field(EditorField::VPolarity);
                                        });
                                    })),
                            )
                            .child(
                                Button::new("toggle-interlace")
                                    .small()
                                    .label(if interlaced {
                                        "Interlaced"
                                    } else {
                                        "Progressive"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.update_detailed_editor(None, window, cx, |ed| {
                                            ed.toggle_field(EditorField::Interlaced);
                                        });
                                    })),
                            ),
                    ),
            );

        Some(
            modal_backdrop(
                overlay,
                v_flex()
                    .w(px(1100.0))
                    .max_w_full()
                    .h(px(760.0))
                    .max_h_full()
                    .rounded(radius_lg)
                    .bg(popover)
                    .border_1()
                    .border_color(border)
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .justify_between()
                            .items_center()
                            .border_b_1()
                            .border_color(border)
                            .child(
                                v_flex()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_base()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(fg)
                                            .child("Detailed Resolution Editor"),
                                    )
                                    .child(div().text_xs().text_color(muted).child(subtitle)),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(
                                        Button::new("ed-copy-params")
                                            .small()
                                            .label("Copy")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                if let Some(timing) =
                                                    this.state.copy_detailed_editor_timing()
                                                {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(format_modeline(
                                                            &timing,
                                                        )),
                                                    );
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("ed-paste-params")
                                            .small()
                                            .label("Paste")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let sys_clip = cx
                                                    .read_from_clipboard()
                                                    .and_then(|item| item.text());
                                                if this
                                                    .state
                                                    .paste_into_detailed_editor(sys_clip.as_deref())
                                                    && let (Some(ed), Some((_, bindings))) = (
                                                        this.state.detailed_editor.as_ref(),
                                                        this.editors.detailed.as_ref(),
                                                    )
                                                {
                                                    bindings.sync_from_state(ed, None, window, cx);
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("ed-revert-params")
                                            .ghost()
                                            .small()
                                            .label("Revert")
                                            .disabled(!can_revert)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.update_detailed_editor(
                                                    None,
                                                    window,
                                                    cx,
                                                    |ed| ed.revert(),
                                                );
                                                this.state.status =
                                                    "Reverted editor fields to initial timing."
                                                        .to_string();
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono)
                                            .text_xs()
                                            .px(px(8.0))
                                            .py(px(4.0))
                                            .rounded(radius)
                                            .bg(group_box)
                                            .border_1()
                                            .border_color(border)
                                            .text_color(fg)
                                            .child(format!("Preset: {}", active_preset.label())),
                                    ),
                            ),
                    )
                    .when_some(source_note, |this, note| {
                        this.child(
                            div()
                                .px(px(18.0))
                                .py(px(7.0))
                                .border_b_1()
                                .border_color(border)
                                .bg(theme.info.opacity(0.14))
                                .text_xs()
                                .text_color(theme.info)
                                .child(note),
                        )
                    })
                    .when(!error_text.is_empty(), |this| {
                        this.child(
                            div()
                                .px(px(18.0))
                                .py(px(7.0))
                                .border_b_1()
                                .border_color(border)
                                .bg(danger.opacity(0.14))
                                .text_xs()
                                .text_color(danger)
                                .child(error_text),
                        )
                    })
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(8.0))
                            .gap(px(8.0))
                            .items_center()
                            .border_b_1()
                            .border_color(border)
                            .bg(group_box)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("TIMING PRESET"),
                            )
                            .child(preset_chips),
                    )
                    .child(
                        div()
                            .id("detailed-editor-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .p(px(16.0))
                            .child(
                                h_flex()
                                    .w_full()
                                    .gap(px(16.0))
                                    .items_start()
                                    .child(left_inputs)
                                    .child(right_visuals),
                            ),
                    )
                    .child(
                        h_flex()
                            .px(px(18.0))
                            .py(px(12.0))
                            .justify_between()
                            .items_center()
                            .border_t_1()
                            .border_color(border)
                            .child(div().text_xs().text_color(muted).child(
                                "Edits stay in the workspace until Export or Install/Update.",
                            ))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(
                                        Button::new("detailed-cancel")
                                            .ghost()
                                            .small()
                                            .label("Cancel")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state
                                                    .activate_modal_button(ModalButton::Cancel);
                                                cx.notify();
                                            })),
                                    )
                                    .when(is_edit_mode, |this| {
                                        this.child(
                                            Button::new("detailed-save-as-new")
                                                .small()
                                                .label("Save as New")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state.save_detailed_editor_as_new();
                                                    cx.notify();
                                                })),
                                        )
                                    })
                                    .child(
                                        Button::new("detailed-save")
                                            .primary()
                                            .small()
                                            .label("Save Timing")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state.activate_modal_button(ModalButton::Ok);
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }
}
