use super::modals::pill_badge;
use super::shell::DrmcruShell;
use crate::app::GlobalAction;
use crate::models::ConnectorStatus;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

impl DrmcruShell {
    pub(super) fn render_header(
        &self,
        viewport_width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let monitor = self.state.selected_monitor();
        let has_monitor = monitor.is_some();
        let blocking = self.has_blocking_overlay();
        let connector = monitor
            .map(|m| m.connector.clone())
            .unwrap_or_else(|| "No monitor".to_string());
        let live_mode = self.state.selected_live_mode_label();
        let override_label = self
            .state
            .selected_override_status()
            .map(|status| status.short_label())
            .unwrap_or("not installed");
        let override_active = self.state.selected_override_present();
        let has_unsaved = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.has_unsaved_edits());
        let theme_button_label = if viewport_width < px(760.0) {
            self.theme_label.clone()
        } else {
            format!("Theme: {}", self.theme_label)
        };

        let right_actions = h_flex()
            .flex_shrink_0()
            .gap(px(8.0))
            .items_center()
            .child(
                Button::new("open-details")
                    .ghost()
                    .small()
                    .label("Details")
                    .disabled(!has_monitor || blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_selected_details();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("refresh-monitors")
                    .ghost()
                    .small()
                    .label("Refresh")
                    .disabled(self.demo_mode || blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.request_refresh_monitors(cx);
                    })),
            );

        #[cfg(feature = "tui")]
        let right_actions = {
            let is_tui = self.default_frontend == crate::cli::FrontendPreference::Tui;
            let frontend_button_label = if viewport_width < px(860.0) {
                if is_tui { "TUI" } else { "GUI" }
            } else if is_tui {
                "Default: TUI"
            } else {
                "Default: GUI"
            };
            right_actions.child(
                Button::new("toggle-default-frontend")
                    .ghost()
                    .small()
                    .label(frontend_button_label)
                    .disabled(blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_default_frontend(cx);
                    })),
            )
        };

        let right_actions = right_actions
            .child(
                Button::new("cycle-theme")
                    .ghost()
                    .small()
                    .label(theme_button_label)
                    .disabled(blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cycle_theme(cx);
                    })),
            )
            .child(
                Button::new("open-help")
                    .ghost()
                    .small()
                    .label("Help")
                    .disabled(blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.open_gui_help_dialog();
                        cx.notify();
                    })),
            );

        h_flex()
            .w_full()
            .h(px(54.0))
            .flex_shrink_0()
            .overflow_hidden()
            .px(px(16.0))
            .gap(px(12.0))
            .items_center()
            .justify_between()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.title_bar_border)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap(px(10.0))
                    .items_center()
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.foreground)
                            .child("drmcru"),
                    )
                    .when(self.demo_mode, |this| {
                        this.child(pill_badge("DEMO", theme.warning, theme.warning_foreground))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .h(px(16.0))
                            .w(px(1.0))
                            .bg(theme.border),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .font_family(theme.mono_font_family.clone())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(connector),
                    )
                    .child(pill_badge(
                        live_mode,
                        theme.secondary,
                        theme.secondary_foreground,
                    ))
                    .child(pill_badge(
                        format!("EDID: {override_label}"),
                        if override_active {
                            theme.info.opacity(0.2)
                        } else {
                            theme.secondary
                        },
                        if override_active {
                            theme.info
                        } else {
                            theme.muted_foreground
                        },
                    ))
                    .when(has_unsaved, |this| {
                        this.child(pill_badge(
                            "Modified",
                            theme.warning.opacity(0.2),
                            theme.warning,
                        ))
                    }),
            )
            .child(right_actions)
    }

    pub(super) fn render_sidebar(
        &self,
        viewport_width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let monitor_count = self.state.monitors.len();
        let selected_index = self.state.selected_monitor;
        let blocking = self.has_blocking_overlay();
        let sidebar_width = if viewport_width < px(860.0) {
            px(216.0)
        } else {
            px(276.0)
        };

        let monitor_cards = self
            .state
            .monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| {
                let selected = index == selected_index;
                let connected = monitor.status == ConnectorStatus::Connected;
                let override_present = self
                    .state
                    .override_statuses
                    .get(index)
                    .is_some_and(|status| status.has_any_override());
                let modified = self
                    .state
                    .workspaces
                    .get(index)
                    .and_then(Option::as_ref)
                    .is_some_and(|workspace| workspace.has_unsaved_edits());
                let live_mode = monitor
                    .hyprland
                    .as_ref()
                    .and_then(|hypr| {
                        Some(format!(
                            "{}×{} @ {:.2} Hz",
                            hypr.active_width?, hypr.active_height?, hypr.refresh_hz?
                        ))
                    })
                    .unwrap_or_else(|| "No active Hyprland mode".to_string());
                let display_name = monitor
                    .edid
                    .as_ref()
                    .and_then(|edid| edid.monitor_name.clone())
                    .or_else(|| {
                        monitor
                            .hyprland
                            .as_ref()
                            .map(|hypr| hypr.description.clone())
                            .filter(|desc| !desc.is_empty())
                    })
                    .or_else(|| {
                        monitor
                            .edid
                            .as_ref()
                            .and_then(|edid| edid.manufacturer_id.clone())
                    })
                    .unwrap_or_else(|| "Unknown display".to_string());

                div()
                    .id(ElementId::Name(format!("monitor-card-{index}").into()))
                    .w_full()
                    .p(px(10.0))
                    .rounded(theme.radius)
                    .border_1()
                    .when(!blocking, |this| this.cursor_pointer())
                    .border_color(if selected {
                        theme.list_active_border
                    } else {
                        theme.border
                    })
                    .bg(if selected {
                        theme.sidebar_accent
                    } else {
                        theme.group_box
                    })
                    .when(!blocking, |this| {
                        this.hover(|style| style.bg(theme.list_hover))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.has_blocking_overlay() {
                            return;
                        }
                        this.state.select_monitor(index);
                        this.state.focus = this.active_tab.focus_area();
                        cx.notify();
                    }))
                    .child(
                        v_flex()
                            .gap(px(4.0))
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .gap(px(6.0))
                                            .items_center()
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .size(px(8.0))
                                                    .rounded_full()
                                                    .bg(if connected {
                                                        theme.success
                                                    } else {
                                                        theme.muted_foreground
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme.sidebar_foreground)
                                                    .child(monitor.connector.clone()),
                                            ),
                                    )
                                    .child(
                                        h_flex()
                                            .flex_shrink_0()
                                            .gap(px(4.0))
                                            .when(modified, |this| {
                                                this.child(pill_badge(
                                                    "Mod",
                                                    theme.warning.opacity(0.22),
                                                    theme.warning,
                                                ))
                                            })
                                            .when(override_present, |this| {
                                                this.child(pill_badge(
                                                    "EDID",
                                                    theme.info.opacity(0.22),
                                                    theme.info,
                                                ))
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.foreground)
                                    .child(display_name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(live_mode),
                            ),
                    )
            })
            .collect::<Vec<_>>();

        let slot_summary = self
            .state
            .selected_workspace()
            .and_then(|workspace| workspace.slot_summary().ok());

        v_flex()
            .w(sidebar_width)
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                h_flex()
                    .px(px(14.0))
                    .py(px(10.0))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.sidebar_border)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child("DISPLAYS"),
                    )
                    .child(
                        div()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{monitor_count}")),
                    ),
            )
            .child(
                div()
                    .id("monitor-sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .p(px(10.0))
                    .child(
                        v_flex()
                            .gap(px(8.0))
                            .when(monitor_cards.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p(px(12.0))
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child("No DRM connectors found."),
                                )
                            })
                            .children(monitor_cards),
                    ),
            )
            .when_some(slot_summary, |this, summary| {
                let base_total = summary.base_dtd_used + summary.base_dtd_free;
                let cta_total = summary.cta_dtd_used + summary.cta_dtd_free;
                this.child(
                    v_flex()
                        .p(px(12.0))
                        .gap(px(8.0))
                        .border_t_1()
                        .border_color(theme.sidebar_border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child("EDID SLOT BUDGET"),
                        )
                        .child(render_slot_bar(
                            "Base DTDs",
                            summary.base_dtd_used,
                            base_total,
                            theme,
                        ))
                        .child(render_slot_bar(
                            "Standard Timings",
                            summary.standard_used,
                            summary.standard_used + summary.standard_free,
                            theme,
                        ))
                        .child(render_slot_bar(
                            "CTA-861 DTDs",
                            summary.cta_dtd_used,
                            cta_total,
                            theme,
                        )),
                )
            })
    }

    pub(super) fn render_footer(
        &self,
        viewport_width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let install_label = if self.state.selected_override_present() {
            "Update EDID"
        } else {
            "Install EDID"
        };
        let has_monitor = self.state.selected_monitor().is_some();
        let disabled = !has_monitor || self.has_blocking_overlay();
        let status_text = self.state.status.replace('\n', " ");
        let shortcut_hint = if viewport_width >= px(1020.0) {
            "Double-click Edit · Drag to reorder · Ctrl+Z/Y Undo/Redo · Ctrl+C/V Modeline · ? Help"
        } else if viewport_width >= px(760.0) {
            "Drag reorder · Ctrl+Z/Y · Ctrl+C/V · ? Help"
        } else {
            "? Help"
        };

        v_flex()
            .w_full()
            .flex_shrink_0()
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.status_bar_border)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .px(px(16.0))
                    .py(px(10.0))
                    .gap(px(8.0))
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(6.0))
                            .items_center()
                            .child(
                                Button::new("global-vrr")
                                    .small()
                                    .label("VRR Range")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::VrrRange);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-import")
                                    .small()
                                    .label("Import")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_portal_import(cx);
                                    })),
                            )
                            .child(
                                Button::new("global-export")
                                    .small()
                                    .label("Export")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_portal_export(cx);
                                    })),
                            )
                            .child(
                                Button::new("global-switch")
                                    .small()
                                    .label("Switch Mode")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::SwitchMode);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-verify")
                                    .small()
                                    .label("Verify")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::VerifyMode);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                Button::new("global-uninstall")
                                    .danger()
                                    .outline()
                                    .small()
                                    .label("Uninstall")
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::Uninstall);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-install")
                                    .primary()
                                    .small()
                                    .label(install_label)
                                    .disabled(disabled)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::Install);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(px(28.0))
                    .overflow_hidden()
                    .px(px(16.0))
                    .gap(px(12.0))
                    .justify_between()
                    .items_center()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.foreground)
                            .child(status_text),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(shortcut_hint),
                    ),
            )
    }
}

fn render_slot_bar(
    label: &'static str,
    used: usize,
    total: usize,
    theme: &Theme,
) -> impl IntoElement {
    let ratio = if total == 0 {
        0.0
    } else {
        (used as f32 / total as f32).clamp(0.0, 1.0)
    };
    let bar_color = if total > 0 && used >= total {
        theme.danger
    } else if ratio >= 0.75 {
        theme.warning
    } else {
        theme.progress_bar
    };

    v_flex()
        .gap(px(3.0))
        .child(
            h_flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(theme.foreground).child(label))
                .child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(format!("{used}/{total}")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(6.0))
                .rounded_full()
                .bg(theme.secondary)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(ratio))
                        .rounded_full()
                        .bg(bar_color),
                ),
        )
}
