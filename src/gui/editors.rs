use super::shell::DrmcruShell;
use super::timing_visuals::{render_bandwidth_card, render_scanout_card, render_timing_diagram};
use crate::app::ModeKey;
use crate::app::editors::{
    EditorField, EditorMode, ManualTimingLock, ModalButton, StandardEditorMode,
};
use crate::timings::{TimingPreset, format_dtd_hex, format_modeline};
use crate::validation::{TimingWarningSeverity, validate_timing};
use crate::workspace::format_location;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const DETAILED_TEXT_FIELDS: [EditorField; 15] = [
    EditorField::Width,
    EditorField::Height,
    EditorField::Refresh,
    EditorField::PixelClock,
    EditorField::HRate,
    EditorField::HFront,
    EditorField::HSync,
    EditorField::HBack,
    EditorField::HBlanking,
    EditorField::HTotal,
    EditorField::VFront,
    EditorField::VSync,
    EditorField::VBack,
    EditorField::VBlanking,
    EditorField::VTotal,
];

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

#[derive(Default)]
pub(crate) struct GuiEditorBindings {
    pub(crate) detailed: Option<DetailedBindings>,
    pub(crate) standard: Option<StandardBindings>,
    pub(crate) vrr: Option<VrrBindings>,
    pub(crate) import: Option<ImportBindings>,
}

pub(crate) struct DetailedBindings {
    fields: [(EditorField, Entity<InputState>); 15],
    _subscriptions: Vec<Subscription>,
}

impl DetailedBindings {
    pub(crate) fn input_for(&self, field: EditorField) -> &Entity<InputState> {
        &self
            .fields
            .iter()
            .find(|(candidate, _)| *candidate == field)
            .expect("detailed editor text field exists")
            .1
    }

    pub(crate) fn sync_from_state(
        &self,
        editor: &crate::app::editors::DetailedResolutionEditor,
        skip: Option<EditorField>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (field, entity) in &self.fields {
            if Some(*field) == skip {
                continue;
            }
            let expected = editor.input(*field).buffer.as_str();
            if entity.read(cx).value().as_ref() != expected {
                let value = expected.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                });
            }
        }
    }
}

pub(crate) struct StandardBindings {
    pub(crate) width: Entity<InputState>,
    pub(crate) height: Entity<InputState>,
    pub(crate) refresh: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl StandardBindings {
    pub(crate) fn sync_from_state(
        &self,
        editor: &crate::app::editors::StandardResolutionEditor,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (field, entity) in [
            (EditorField::Width, &self.width),
            (EditorField::Height, &self.height),
            (EditorField::Refresh, &self.refresh),
        ] {
            let expected = editor.input(field).buffer.as_str();
            if entity.read(cx).value().as_ref() != expected {
                let value = expected.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                });
            }
        }
    }
}

pub(crate) struct VrrBindings {
    pub(crate) min_hz: Entity<InputState>,
    pub(crate) max_hz: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(crate) struct ImportBindings {
    pub(crate) path: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl DrmcruShell {
    pub(crate) fn sync_editor_bindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Detailed editor
        if let Some(editor) = self.state.detailed_editor.as_ref() {
            if self.editors.detailed.is_none() {
                let mut subscriptions = Vec::with_capacity(DETAILED_TEXT_FIELDS.len());
                let fields = DETAILED_TEXT_FIELDS.map(|field| {
                    let initial = editor.input(field).buffer.clone();
                    let entity = cx.new(|cx| InputState::new(window, cx).default_value(initial));
                    let sub = cx.subscribe_in(
                        &entity,
                        window,
                        move |this, input, event: &InputEvent, window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                if let Some(ed) = this.state.detailed_editor.as_mut() {
                                    ed.set_field_text(field, value);
                                }
                                if let (Some(ed), Some(bindings)) = (
                                    this.state.detailed_editor.as_ref(),
                                    this.editors.detailed.as_ref(),
                                ) {
                                    bindings.sync_from_state(ed, Some(field), window, cx);
                                }
                                cx.notify();
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_detailed_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    );
                    subscriptions.push(sub);
                    (field, entity)
                });
                self.editors.detailed = Some(DetailedBindings {
                    fields,
                    _subscriptions: subscriptions,
                });
            }
        } else {
            self.editors.detailed = None;
        }

        // Standard editor
        if let Some(editor) = self.state.standard_editor.as_ref() {
            if self.editors.standard.is_none() {
                let width_val = editor.input(EditorField::Width).buffer.clone();
                let height_val = editor.input(EditorField::Height).buffer.clone();
                let refresh_val = editor.input(EditorField::Refresh).buffer.clone();
                let width = cx.new(|cx| InputState::new(window, cx).default_value(width_val));
                let height = cx.new(|cx| InputState::new(window, cx).default_value(height_val));
                let refresh = cx.new(|cx| InputState::new(window, cx).default_value(refresh_val));

                let mut subscriptions = Vec::with_capacity(3);
                for (field, entity) in [
                    (EditorField::Width, &width),
                    (EditorField::Height, &height),
                    (EditorField::Refresh, &refresh),
                ] {
                    subscriptions.push(cx.subscribe_in(
                        entity,
                        window,
                        move |this, input, event: &InputEvent, _window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                if let Some(ed) = this.state.standard_editor.as_mut() {
                                    ed.set_field_text(field, value);
                                }
                                cx.notify();
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_standard_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    ));
                }
                self.editors.standard = Some(StandardBindings {
                    width,
                    height,
                    refresh,
                    _subscriptions: subscriptions,
                });
            }
        } else {
            self.editors.standard = None;
        }

        // VRR editor
        if let Some(editor) = self.state.vrr_editor.as_ref() {
            if self.editors.vrr.is_none() {
                let min_val = editor.inputs[0].buffer.clone();
                let max_val = editor.inputs[1].buffer.clone();
                let min_hz = cx.new(|cx| InputState::new(window, cx).default_value(min_val));
                let max_hz = cx.new(|cx| InputState::new(window, cx).default_value(max_val));
                let mut subscriptions = Vec::with_capacity(2);
                for (index, entity) in [(0usize, &min_hz), (1usize, &max_hz)] {
                    subscriptions.push(cx.subscribe_in(
                        entity,
                        window,
                        move |this, input, event: &InputEvent, _window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                if let Some(ed) = this.state.vrr_editor.as_mut() {
                                    ed.inputs[index].set(value);
                                    ed.error.clear();
                                }
                                cx.notify();
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_vrr_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    ));
                }
                self.editors.vrr = Some(VrrBindings {
                    min_hz,
                    max_hz,
                    _subscriptions: subscriptions,
                });
            }
        } else {
            self.editors.vrr = None;
        }

        // Fallback import path dialog
        if let Some(dialog) = self.state.import_dialog.as_ref() {
            if self.editors.import.is_none() {
                let initial = dialog.path.buffer.clone();
                let path = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(initial)
                        .placeholder("/path/to/edid.bin")
                });
                let sub = cx.subscribe_in(
                    &path,
                    window,
                    |this, input, event: &InputEvent, _window, cx| match event {
                        InputEvent::Change => {
                            let value = input.read(cx).value().to_string();
                            if let Some(dialog) = this.state.import_dialog.as_mut() {
                                dialog.path.set(value);
                            }
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => {
                            this.state.apply_import_dialog();
                            cx.notify();
                        }
                        _ => {}
                    },
                );
                self.editors.import = Some(ImportBindings {
                    path,
                    _subscriptions: vec![sub],
                });
            }
        } else {
            self.editors.import = None;
        }
    }

    pub(crate) fn render_detailed_editor_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.state.detailed_editor.as_ref()?;
        let bindings = self.editors.detailed.as_ref()?;

        let active_preset = editor.preset();
        let active_lock = editor.manual_lock();
        let can_revert = editor.can_revert();
        let is_edit_mode = matches!(
            editor.mode,
            EditorMode::Edit { .. } | EditorMode::EditCta { .. }
        );
        let source_note = editor.source_note().map(str::to_string);
        let max_edid_hz = editor.max_refresh_for_clock_khz(655_350);
        let current_refresh = editor
            .timing()
            .ok()
            .and_then(|timing| timing.refresh_hz())
            .unwrap_or(60.0);
        let h_pos = editor.h_sync_positive();
        let v_pos = editor.v_sync_positive();
        let interlaced = editor.interlaced();
        let timing_result = editor.timing();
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
        let selected_connector = self
            .state
            .selected_monitor()
            .map(|monitor| monitor.connector.clone())
            .unwrap_or_else(|| "DP-1".to_string());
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
                let hypr_rule = format!(
                    "monitor={selected_connector},{},auto,1",
                    timing.hyprland_mode()
                );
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
                            .text_color(if warnings.is_empty() { success } else { muted })
                            .child(if warnings.is_empty() {
                                "✓ VALID EDID DETAILED TIMING"
                            } else {
                                "TIMING VALIDATION"
                            }),
                    )
                    .when(warnings.is_empty(), |this| {
                        this.child(
                            div()
                                .font_family(mono.clone())
                                .text_xs()
                                .text_color(muted)
                                .child(format!(
                                    "Mode {} fits within EDID 1.4 DTD encoding limits.",
                                    timing.hyprland_mode()
                                )),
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
                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                            ed.cycle_preset(-1);
                        }
                        if let (Some(ed), Some(bindings)) = (
                            this.state.detailed_editor.as_ref(),
                            this.editors.detailed.as_ref(),
                        ) {
                            bindings.sync_from_state(ed, None, window, cx);
                        }
                        cx.notify();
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
                    if let Some(ed) = this.state.detailed_editor.as_mut() {
                        ed.set_preset(preset);
                    }
                    if let (Some(ed), Some(bindings)) = (
                        this.state.detailed_editor.as_ref(),
                        this.editors.detailed.as_ref(),
                    ) {
                        bindings.sync_from_state(ed, None, window, cx);
                    }
                    cx.notify();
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
                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                            ed.cycle_preset(1);
                        }
                        if let (Some(ed), Some(bindings)) = (
                            this.state.detailed_editor.as_ref(),
                            this.editors.detailed.as_ref(),
                        ) {
                            bindings.sync_from_state(ed, None, window, cx);
                        }
                        cx.notify();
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
                                                if let Some(ed) =
                                                    this.state.detailed_editor.as_mut()
                                                {
                                                    ed.set_refresh_hz(target);
                                                }
                                                if let (Some(ed), Some(bindings)) = (
                                                    this.state.detailed_editor.as_ref(),
                                                    this.editors.detailed.as_ref(),
                                                ) {
                                                    bindings.sync_from_state(ed, None, window, cx);
                                                }
                                                cx.notify();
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
                                            if let Some(ed) = this.state.detailed_editor.as_mut() {
                                                ed.set_refresh_hz(max_hz);
                                            }
                                            if let (Some(ed), Some(bindings)) = (
                                                this.state.detailed_editor.as_ref(),
                                                this.editors.detailed.as_ref(),
                                            ) {
                                                bindings.sync_from_state(ed, None, window, cx);
                                            }
                                            cx.notify();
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
                                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                                            ed.toggle_field(EditorField::HPolarity);
                                        }
                                        if let (Some(ed), Some(bindings)) = (
                                            this.state.detailed_editor.as_ref(),
                                            this.editors.detailed.as_ref(),
                                        ) {
                                            bindings.sync_from_state(ed, None, window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("toggle-vpol")
                                    .small()
                                    .label(if v_pos { "V Sync: +" } else { "V Sync: −" })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                                            ed.toggle_field(EditorField::VPolarity);
                                        }
                                        if let (Some(ed), Some(bindings)) = (
                                            this.state.detailed_editor.as_ref(),
                                            this.editors.detailed.as_ref(),
                                        ) {
                                            bindings.sync_from_state(ed, None, window, cx);
                                        }
                                        cx.notify();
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
                                        if let Some(ed) = this.state.detailed_editor.as_mut() {
                                            ed.toggle_field(EditorField::Interlaced);
                                        }
                                        if let (Some(ed), Some(bindings)) = (
                                            this.state.detailed_editor.as_ref(),
                                            this.editors.detailed.as_ref(),
                                        ) {
                                            bindings.sync_from_state(ed, None, window, cx);
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            );

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(overlay)
                .p(px(20.0))
                .child(
                    v_flex()
                        .w(px(1100.0))
                        .max_w_full()
                        .max_h(px(760.0))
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
                                                            ClipboardItem::new_string(
                                                                format_modeline(&timing),
                                                            ),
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
                                                    if this.state.paste_into_detailed_editor(
                                                        sys_clip.as_deref(),
                                                    ) && let (Some(ed), Some(bindings)) = (
                                                        this.state.detailed_editor.as_ref(),
                                                        this.editors.detailed.as_ref(),
                                                    ) {
                                                        bindings
                                                            .sync_from_state(ed, None, window, cx);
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
                                                    if let Some(ed) =
                                                        this.state.detailed_editor.as_mut()
                                                    {
                                                        ed.revert();
                                                    }
                                                    if let (Some(ed), Some(bindings)) = (
                                                        this.state.detailed_editor.as_ref(),
                                                        this.editors.detailed.as_ref(),
                                                    ) {
                                                        bindings
                                                            .sync_from_state(ed, None, window, cx);
                                                    }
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
                                                .child(format!(
                                                    "Preset: {}",
                                                    active_preset.label()
                                                )),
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
                                                    this.state
                                                        .activate_modal_button(ModalButton::Ok);
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn render_standard_editor_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let editor = self.state.standard_editor.as_ref()?;
        let bindings = self.editors.standard.as_ref()?;
        let width_input = bindings.width.clone();
        let height_input = bindings.height.clone();
        let refresh_input = bindings.refresh.clone();
        let timing_result = editor.timing();
        let subtitle = match editor.mode {
            StandardEditorMode::Add => "Add an EDID base-block standard timing slot",
            StandardEditorMode::Edit { slot, .. } => {
                if slot > 0 {
                    "Edit an existing EDID base-block standard timing slot"
                } else {
                    "Edit EDID base-block standard timing"
                }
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
                        if let (Some(ed), Some(bindings)) = (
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
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(overlay)
                .p(px(24.0))
                .child(
                    v_flex()
                        .w(px(540.0))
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
                                        .child(labeled_input(
                                            "Refresh (Hz)",
                                            &refresh_input,
                                            muted,
                                        )),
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
                                .child(preview),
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
        let bindings = self.editors.vrr.as_ref()?;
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
                let scale_max = f32::from(max_hz.max(240));
                let left_frac = (f32::from(min_hz) / scale_max).clamp(0.0, 0.98);
                let width_frac =
                    (f32::from(max_hz - min_hz).max(1.0) / scale_max).clamp(0.02, 1.0 - left_frac);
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
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(overlay)
                .p(px(24.0))
                .child(
                    v_flex()
                        .w(px(480.0))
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
        let bindings = self.editors.import.as_ref()?;
        let path_input = bindings.path.clone();

        let theme = cx.theme();
        let overlay = theme.overlay;
        let popover = theme.popover;
        let border = theme.border;
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let radius_lg = theme.radius_lg;

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(overlay)
                .p(px(24.0))
                .child(
                    v_flex()
                        .w(px(540.0))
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

fn labeled_input(
    label: &'static str,
    state: &Entity<InputState>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .child(div().text_xs().text_color(muted).child(label))
        .child(Input::new(state).small())
}

fn timing_matrix_row(
    label: &'static str,
    h_state: &Entity<InputState>,
    v_state: &Entity<InputState>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    h_flex()
        .gap(px(8.0))
        .items_center()
        .child(div().w(px(95.0)).text_xs().text_color(muted).child(label))
        .child(div().flex_1().min_w_0().child(Input::new(h_state).small()))
        .child(div().flex_1().min_w_0().child(Input::new(v_state).small()))
}
