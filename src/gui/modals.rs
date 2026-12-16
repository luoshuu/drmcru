use super::shell::{CloseGuardModal, DrmcruShell};
use crate::app::editors::{ApplyOutcome, ModalButton, SystemOperation};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, Theme, h_flex, v_flex};
use gpui_kit::*;

pub(super) fn pill_badge(label: impl Into<SharedString>, bg: Hsla, fg: Hsla) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .whitespace_nowrap()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(bg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
}

pub(super) fn empty_table_notice(message: &'static str, theme: &Theme) -> Div {
    div()
        .w_full()
        .p(px(24.0))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(message)
}

pub(super) fn modal_backdrop(overlay_bg: Hsla, content: impl IntoElement) -> Div {
    div()
        .occlude()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(overlay_bg)
        .p(px(24.0))
        .child(content)
}

fn confirm_modal_card(
    title: &'static str,
    body: String,
    confirm_label: &'static str,
    cx: &mut Context<DrmcruShell>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    v_flex()
        .w(px(680.0))
        .max_w_full()
        .max_h(px(500.0))
        .max_h_full()
        .rounded(theme.radius_lg)
        .bg(theme.popover)
        .border_1()
        .border_color(theme.border)
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(theme.border)
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.foreground)
                .child(title),
        )
        .child(
            div()
                .id("confirm-modal-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .p(px(16.0))
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .text_color(theme.foreground)
                .child(body),
        )
        .child(
            h_flex()
                .px(px(16.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(theme.border)
                .justify_end()
                .gap(px(8.0))
                .child(
                    Button::new("modal-cancel")
                        .ghost()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.activate_modal_button(ModalButton::Cancel);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("modal-confirm")
                        .primary()
                        .small()
                        .label(confirm_label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.activate_modal_button(ModalButton::Ok);
                            cx.notify();
                        })),
                ),
        )
}

impl DrmcruShell {
    pub(super) fn render_modal_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay_bg = cx.theme().overlay;

        if let Some(guard) = self.close_guard {
            return Some(self.render_close_guard_modal(guard, overlay_bg, cx));
        }

        if self.state.applying_in_progress {
            return Some(self.render_applying_modal(overlay_bg, cx));
        }

        if let Some(dialog) = self.state.details_dialog.as_ref() {
            let theme = cx.theme();
            let full_text = dialog.lines.join("\n");
            let copy_text = full_text.clone();
            return Some(
                modal_backdrop(
                    overlay_bg,
                    v_flex()
                        .w(px(760.0))
                        .max_w_full()
                        .max_h(px(560.0))
                        .max_h_full()
                        .rounded(theme.radius_lg)
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .px(px(16.0))
                                .py(px(12.0))
                                .justify_between()
                                .items_center()
                                .border_b_1()
                                .border_color(theme.border)
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(dialog.title.clone()),
                                )
                                .child(
                                    h_flex()
                                        .gap(px(6.0))
                                        .child(
                                            Button::new("details-copy")
                                                .ghost()
                                                .small()
                                                .label("Copy")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            copy_text.clone(),
                                                        ),
                                                    );
                                                    this.state.status =
                                                        "Copied details to clipboard.".to_string();
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("details-close")
                                                .primary()
                                                .small()
                                                .label("Close")
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.state
                                                        .activate_modal_button(ModalButton::Ok);
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("details-modal-scroll")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .p(px(16.0))
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(full_text),
                        ),
                )
                .into_any_element(),
            );
        }

        if let Some(dialog) = self.state.export_confirm_dialog.as_ref() {
            let body = dialog
                .issues
                .iter()
                .map(|issue| format!("• {issue}"))
                .collect::<Vec<_>>()
                .join("\n");
            let card =
                confirm_modal_card("Export Validation Warnings", body, "Continue Export", cx);
            return Some(modal_backdrop(overlay_bg, card).into_any_element());
        }

        if let Some(dialog) = self.state.export_dialog.as_ref() {
            return Some(self.render_export_dialog_modal(dialog, overlay_bg, cx));
        }

        if let Some(dialog) = self.state.apply_confirm_dialog.as_ref() {
            let (title, confirm_label) = match dialog.operation {
                SystemOperation::Install => ("Install Custom EDID", "Install"),
                SystemOperation::Update => ("Update Custom EDID", "Update"),
                SystemOperation::Uninstall => ("Uninstall Custom EDID", "Uninstall"),
            };
            let body = dialog.summary_lines.join("\n");
            let card = confirm_modal_card(title, body, confirm_label, cx);
            return Some(modal_backdrop(overlay_bg, card).into_any_element());
        }

        if let Some(dialog) = self.state.apply_result_dialog.as_ref() {
            return Some(self.render_apply_result_modal(dialog, overlay_bg, cx));
        }

        if let Some(modal) = self.render_detailed_editor_modal(cx) {
            return Some(modal);
        }
        if let Some(modal) = self.render_standard_editor_modal(cx) {
            return Some(modal);
        }
        if let Some(modal) = self.render_vrr_editor_modal(cx) {
            return Some(modal);
        }
        if let Some(modal) = self.render_import_dialog_modal(cx) {
            return Some(modal);
        }

        None
    }

    fn render_close_guard_modal(
        &self,
        guard: CloseGuardModal,
        overlay_bg: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let connectors = self.state.dirty_monitor_connectors();
        let list = if connectors.is_empty() {
            "the current workspace".to_string()
        } else {
            connectors.join(", ")
        };

        let (title, body, cancel_label, confirm_label, border_color) = match guard {
            CloseGuardModal::UnsavedChanges => (
                "Discard Unsaved EDID Changes?",
                format!(
                    "You have unapplied edits on {list}. Closing drmcru now will discard them unless you Export or Apply first."
                ),
                "Keep Editing",
                "Discard & Quit",
                theme.warning,
            ),
            CloseGuardModal::RefreshUnsavedChanges => (
                "Discard Unsaved EDID Changes?",
                format!(
                    "You have unapplied edits on {list}. Refreshing monitors will discard them unless you Export or Apply first."
                ),
                "Keep Editing",
                "Discard & Refresh",
                theme.warning,
            ),
            CloseGuardModal::ApplyInProgress => (
                "System Action In Progress",
                "A privileged pkexec EDID install/uninstall transaction is still running. Waiting for initramfs and bootloader verification to finish is strongly recommended so you can see the result."
                    .to_string(),
                "Keep Waiting",
                "Quit Anyway",
                theme.danger,
            ),
        };

        modal_backdrop(
            overlay_bg,
            v_flex()
                .w(px(500.0))
                .max_w_full()
                .max_h_full()
                .p(px(18.0))
                .gap(px(14.0))
                .rounded(theme.radius_lg)
                .bg(theme.popover)
                .border_1()
                .border_color(border_color)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child(title),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(body),
                )
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            Button::new("close-guard-cancel")
                                .ghost()
                                .small()
                                .label(cancel_label)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_guard = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("close-guard-confirm")
                                .danger()
                                .small()
                                .label(confirm_label)
                                .on_click(cx.listener(move |this, _, _, cx| match guard {
                                    CloseGuardModal::RefreshUnsavedChanges => {
                                        this.close_guard = None;
                                        this.perform_refresh_monitors(cx);
                                    }
                                    CloseGuardModal::UnsavedChanges
                                    | CloseGuardModal::ApplyInProgress => {
                                        this.confirm_force_quit(cx);
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
    }

    fn render_applying_modal(&self, overlay_bg: Hsla, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let label = match self
            .state
            .applying_operation
            .unwrap_or(SystemOperation::Install)
        {
            SystemOperation::Install => "Installing custom EDID...",
            SystemOperation::Update => "Updating custom EDID...",
            SystemOperation::Uninstall => "Uninstalling custom EDID...",
        };
        modal_backdrop(
            overlay_bg,
            v_flex()
                .w(px(460.0))
                .max_w_full()
                .max_h_full()
                .p(px(20.0))
                .gap(px(12.0))
                .rounded(theme.radius_lg)
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(Spinner::new().color(theme.primary))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.foreground)
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Authenticate in the polkit prompt and wait for initramfs/bootloader verification to finish."),
                ),
        )
        .into_any_element()
    }

    fn render_export_dialog_modal(
        &self,
        dialog: &crate::app::editors::ExportDialog,
        overlay_bg: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let kernel_param = dialog.kernel_parameter.clone();
        let hypr_rule = dialog.hyprland_rule.clone();
        modal_backdrop(
            overlay_bg,
            v_flex()
                .w(px(700.0))
                .max_w_full()
                .max_h_full()
                .p(px(18.0))
                .gap(px(12.0))
                .rounded(theme.radius_lg)
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.foreground)
                        .child("Exported Custom EDID"),
                )
                .child(
                    v_flex()
                        .gap(px(6.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("EDID binary: {}", dialog.path))
                        .child(format!("Instructions: {}", dialog.instructions_path)),
                )
                .child(
                    v_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Kernel parameter"),
                        )
                        .child(
                            div()
                                .p(px(8.0))
                                .rounded(theme.radius)
                                .bg(theme.background)
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(kernel_param.clone()),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.foreground)
                                .child("Hyprland monitor rule"),
                        )
                        .child(
                            div()
                                .p(px(8.0))
                                .rounded(theme.radius)
                                .bg(theme.background)
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(hypr_rule.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            Button::new("export-copy-kernel")
                                .small()
                                .label("Copy Kernel Param")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        kernel_param.clone(),
                                    ));
                                    this.state.status =
                                        "Copied kernel parameter to clipboard.".to_string();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("export-copy-rule")
                                .small()
                                .label("Copy Hyprland Rule")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        hypr_rule.clone(),
                                    ));
                                    this.state.status =
                                        "Copied Hyprland monitor rule to clipboard.".to_string();
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("export-close")
                                .primary()
                                .small()
                                .label("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.activate_modal_button(ModalButton::Ok);
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
    }

    fn render_apply_result_modal(
        &self,
        dialog: &crate::app::editors::ApplyResultDialog,
        overlay_bg: Hsla,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let operation = match dialog.operation {
            SystemOperation::Install => "Install",
            SystemOperation::Update => "Update",
            SystemOperation::Uninstall => "Uninstall",
        };
        let (outcome_label, border_color, banner_text) = match dialog.outcome {
            ApplyOutcome::Succeeded => (
                "Success",
                theme.success,
                format!("{operation} completed and verified."),
            ),
            ApplyOutcome::Failed => (
                "Failed",
                theme.danger,
                format!("{operation} failed. Review the transaction log below."),
            ),
            ApplyOutcome::Cancelled => (
                "Cancelled",
                theme.warning,
                format!("{operation} was cancelled before completion."),
            ),
        };
        let title = format!("{operation} EDID — {outcome_label}");
        modal_backdrop(
            overlay_bg,
            v_flex()
                .w(px(720.0))
                .max_w_full()
                .max_h(px(520.0))
                .max_h_full()
                .rounded(theme.radius_lg)
                .bg(theme.popover)
                .border_1()
                .border_color(border_color)
                .child(
                    h_flex()
                        .px(px(16.0))
                        .py(px(12.0))
                        .justify_between()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(title),
                                )
                                .child(pill_badge(
                                    outcome_label,
                                    border_color.opacity(0.18),
                                    border_color,
                                )),
                        )
                        .child(
                            Button::new("apply-result-close")
                                .primary()
                                .small()
                                .label("Close")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.activate_modal_button(ModalButton::Ok);
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(8.0))
                        .bg(border_color.opacity(0.10))
                        .border_b_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_color(border_color)
                        .child(banner_text),
                )
                .child(
                    div()
                        .id("apply-result-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .p(px(16.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.foreground)
                        .child(dialog.output.clone()),
                ),
        )
        .into_any_element()
    }
}
