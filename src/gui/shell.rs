use super::editors::GuiEditorBindings;
use super::theme;
use crate::app::editors::{ApplyOutcome, ModalButton, SystemOperation};
use crate::app::{
    AppState, ExtensionRow, FocusArea, GlobalAction, ModeKey, ResolutionSection, SectionAction,
};
use crate::cli::ThemePreference;
use crate::discovery;
use crate::export::custom_edid_file_name;
use crate::models::{ConnectorStatus, CtaVideoDescriptor, Monitor};
use crate::timings::{format_modeline, parse_modeline};
use crate::workspace::format_location;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeTab {
    Detailed,
    Standard,
    Extension,
    Established,
}

impl ModeTab {
    fn focus_area(self) -> FocusArea {
        match self {
            Self::Detailed => FocusArea::Detailed,
            Self::Standard => FocusArea::Standard,
            Self::Extension => FocusArea::Extension,
            Self::Established => FocusArea::Established,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseGuardModal {
    UnsavedChanges,
    ApplyInProgress,
}

pub(crate) struct DrmcruShell {
    pub(crate) state: AppState,
    pub(crate) editors: GuiEditorBindings,
    active_tab: ModeTab,
    demo_mode: bool,
    theme_preference: ThemePreference,
    theme_label: String,
    close_guard: Option<CloseGuardModal>,
    allow_immediate_close: bool,
    focus_handle: FocusHandle,
}

impl DrmcruShell {
    pub(crate) fn new(
        monitors: Vec<Monitor>,
        demo_mode: bool,
        theme_preference: ThemePreference,
        theme_label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_window, cx| {
            weak.update(cx, |shell, cx| shell.request_close(cx))
                .unwrap_or(true)
        });
        Self {
            state: AppState::new(monitors),
            editors: GuiEditorBindings::default(),
            active_tab: ModeTab::Detailed,
            demo_mode,
            theme_preference,
            theme_label,
            close_guard: None,
            allow_immediate_close: false,
            focus_handle,
        }
    }

    pub(crate) fn request_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.allow_immediate_close {
            return true;
        }
        if self.state.applying_in_progress {
            self.close_guard = Some(CloseGuardModal::ApplyInProgress);
            cx.notify();
            return false;
        }
        if !self.state.dirty_monitor_connectors().is_empty() {
            self.close_guard = Some(CloseGuardModal::UnsavedChanges);
            cx.notify();
            return false;
        }
        true
    }

    fn confirm_force_quit(&mut self, cx: &mut Context<Self>) {
        self.allow_immediate_close = true;
        self.close_guard = None;
        cx.quit();
    }

    pub(crate) fn theme_preference(&self) -> ThemePreference {
        self.theme_preference
    }

    pub(crate) fn set_theme_label(&mut self, label: String, cx: &mut Context<Self>) {
        self.theme_label = label;
        cx.notify();
    }

    pub(crate) fn poll_background_tasks(&mut self, cx: &mut Context<Self>) {
        let was_applying = self.state.applying_in_progress;
        self.state.poll_install_result();
        if was_applying && !self.state.applying_in_progress {
            if self.close_guard == Some(CloseGuardModal::ApplyInProgress) {
                self.close_guard = None;
            }
            cx.notify();
        }
    }

    fn set_tab(&mut self, tab: ModeTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.state.focus = tab.focus_area();
        cx.notify();
    }

    fn cycle_theme(&mut self, cx: &mut Context<Self>) {
        self.theme_preference = match self.theme_preference {
            ThemePreference::Auto => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::Light,
            ThemePreference::Light => ThemePreference::Auto,
        };
        let resolved = theme::apply_theme(self.theme_preference, cx);
        self.theme_label = resolved.source_label;
        self.state.status = format!("Theme switched to {}.", self.theme_label);
        cx.refresh_windows();
        cx.notify();
    }

    fn refresh_monitors(&mut self, cx: &mut Context<Self>) {
        if self.demo_mode {
            self.state.status = "Demo mode uses synthetic displays.".to_string();
            cx.notify();
            return;
        }
        let previous_connector = self
            .state
            .selected_monitor()
            .map(|monitor| monitor.connector.clone());
        match discovery::discover_monitors() {
            Ok(monitors) => {
                let mut next = AppState::new(monitors);
                if let Some(connector) = previous_connector
                    && let Some(index) = next
                        .monitors
                        .iter()
                        .position(|monitor| monitor.connector == connector)
                {
                    next.select_monitor(index);
                }
                next.focus = self.active_tab.focus_area();
                next.status = format!("Refreshed {} monitor(s).", next.monitors.len());
                self.state = next;
            }
            Err(error) => {
                self.state.status = format!("Monitor refresh failed: {error}");
            }
        }
        cx.notify();
    }

    fn start_portal_import(&mut self, cx: &mut Context<Self>) {
        if self.state.selected_monitor().is_none() {
            self.state.status =
                "Import failed: no monitor selected; an imported EDID needs a monitor workspace."
                    .to_string();
            cx.notify();
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Raw EDID Binary".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |shell, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            shell.state.import_edid_from_path(&path);
                        } else {
                            shell.state.status = "Import cancelled.".to_string();
                        }
                    }
                    Ok(Ok(None)) => {
                        shell.state.status = "Import cancelled.".to_string();
                    }
                    Ok(Err(_)) | Err(_) => {
                        // Portal unavailable; fall back to manual path input modal.
                        shell.state.open_import_dialog();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_portal_export(&mut self, cx: &mut Context<Self>) {
        let Some(connector) = self.state.preflight_export_connector() else {
            cx.notify();
            return;
        };
        let default_dir = default_export_dir();
        let suggested_name = custom_edid_file_name(&connector);
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&suggested_name));
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |shell, cx| {
                match result {
                    Ok(Ok(Some(chosen_path))) => {
                        let dir = chosen_path
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .map(PathBuf::from)
                            .unwrap_or(default_dir);
                        shell.state.export_selected_monitor_to_dir(Some(dir));
                    }
                    Ok(Ok(None)) => {
                        shell.state.status = "Export cancelled.".to_string();
                    }
                    Ok(Err(_)) | Err(_) => {
                        // Portal unavailable; export directly to the default writable folder.
                        shell
                            .state
                            .export_selected_monitor_to_dir(Some(default_dir));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control;
        let shift = event.keystroke.modifiers.shift;

        if ctrl && matches!(key, "q" | "Q") {
            if self.request_close(cx) {
                cx.quit();
            }
            return;
        }

        if key == "escape" && self.close_guard.is_some() {
            self.close_guard = None;
            cx.notify();
            return;
        }

        if self.close_guard.is_some() || self.state.applying_in_progress {
            return;
        }

        if key == "escape" {
            if self.state.details_dialog.is_some() {
                self.state.details_dialog = None;
                self.state.status = "Details closed.".to_string();
                cx.notify();
                return;
            }
            if self.state.modal_open() {
                self.state.activate_modal_button(ModalButton::Cancel);
                cx.notify();
                return;
            }
        }

        if self.state.modal_open() {
            return;
        }

        if ctrl {
            match key {
                "z" | "Z" if shift => {
                    self.state.redo_workspace();
                    cx.notify();
                    return;
                }
                "z" | "Z" => {
                    self.state.undo_workspace();
                    cx.notify();
                    return;
                }
                "y" | "Y" => {
                    self.state.redo_workspace();
                    cx.notify();
                    return;
                }
                "c" | "C" => {
                    self.copy_selected_row_with_system_clipboard(cx);
                    return;
                }
                "v" | "V" => {
                    self.paste_row_from_clipboard(cx);
                    return;
                }
                _ => {}
            }
        }

        match key {
            "1" => self.set_tab(ModeTab::Detailed, cx),
            "2" => self.set_tab(ModeTab::Standard, cx),
            "3" => self.set_tab(ModeTab::Extension, cx),
            "4" => self.set_tab(ModeTab::Established, cx),
            "j" | "down" => {
                self.state.focus = self.active_tab.focus_area();
                self.state.move_selection(1);
                cx.notify();
            }
            "k" | "up" => {
                self.state.focus = self.active_tab.focus_area();
                self.state.move_selection(-1);
                cx.notify();
            }
            "enter" => {
                self.state.focus = self.active_tab.focus_area();
                match self.active_tab {
                    ModeTab::Established => {
                        if let Some(index) = self.state.selected_established {
                            self.state.open_editor_for_established_row(index);
                        }
                    }
                    ModeTab::Extension => {
                        if let Some(index) = self.state.selected_extension {
                            self.state.open_editor_for_extension_row(index);
                        }
                    }
                    _ => self.state.activate_focused(),
                }
                cx.notify();
            }
            "?" | "f1" => {
                self.state.open_help_dialog();
                cx.notify();
            }
            "f5" => self.refresh_monitors(cx),
            _ => {}
        }
    }

    fn copy_selected_row_with_system_clipboard(&mut self, cx: &mut Context<Self>) {
        match self.active_tab {
            ModeTab::Detailed => {
                self.state
                    .activate_section_action(ResolutionSection::Detailed, SectionAction::Copy);
            }
            ModeTab::Extension => {
                self.state
                    .activate_section_action(ResolutionSection::Extension, SectionAction::Copy);
            }
            _ => return,
        }
        if let Some(timing) = self.state.detailed_clipboard.as_ref() {
            cx.write_to_clipboard(ClipboardItem::new_string(format_modeline(timing)));
        }
        cx.notify();
    }

    fn paste_row_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
            && let Ok(timing) = parse_modeline(&text)
        {
            self.state.detailed_clipboard = Some(timing);
        }
        self.state.focus = self.active_tab.focus_area();
        self.state.paste_detailed_as_new();
        cx.notify();
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let monitor = self.state.selected_monitor();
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
        let has_changes = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.has_changes());
        let theme_button_label = format!("Theme: {}", self.theme_label);

        h_flex()
            .w_full()
            .h(px(54.0))
            .px(px(16.0))
            .gap(px(12.0))
            .items_center()
            .justify_between()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.title_bar_border)
            .child(
                h_flex()
                    .gap(px(10.0))
                    .items_center()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.foreground)
                            .child("drmcru"),
                    )
                    .when(self.demo_mode, |this| {
                        this.child(pill_badge("DEMO", theme.warning, theme.warning_foreground))
                    })
                    .child(div().h(px(16.0)).w(px(1.0)).bg(theme.border))
                    .child(
                        div()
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
                    .when(has_changes, |this| {
                        this.child(pill_badge(
                            "Modified",
                            theme.warning.opacity(0.2),
                            theme.warning,
                        ))
                    }),
            )
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        Button::new("refresh-monitors")
                            .ghost()
                            .small()
                            .label("Refresh")
                            .disabled(self.demo_mode)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_monitors(cx);
                            })),
                    )
                    .child(
                        Button::new("cycle-theme")
                            .ghost()
                            .small()
                            .label(theme_button_label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cycle_theme(cx);
                            })),
                    )
                    .child(
                        Button::new("open-help")
                            .ghost()
                            .small()
                            .label("Help")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.open_help_dialog();
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let monitor_count = self.state.monitors.len();
        let selected_index = self.state.selected_monitor;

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
                    .is_some_and(|workspace| workspace.has_changes());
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
                    .cursor_pointer()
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
                    .hover(|style| style.bg(theme.list_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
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
                                            .gap(px(6.0))
                                            .items_center()
                                            .child(div().size(px(8.0)).rounded_full().bg(
                                                if connected {
                                                    theme.success
                                                } else {
                                                    theme.muted_foreground
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .font_family(theme.mono_font_family.clone())
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme.sidebar_foreground)
                                                    .child(monitor.connector.clone()),
                                            ),
                                    )
                                    .child(
                                        h_flex()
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
                                    .text_xs()
                                    .text_color(theme.foreground)
                                    .child(display_name),
                            )
                            .child(
                                div()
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
            .w(px(276.0))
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

    fn render_main_pane(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let provenance = self.state.mode_provenance_map();

        let detailed_count = self.state.working_dtds().len();
        let standard_count = self.state.working_standard_timings().len();
        let extension_count = self.state.working_extension_rows().len();
        let established_count = self
            .state
            .selected_edid()
            .map(|edid| edid.established_timings.len())
            .unwrap_or(0);

        let tabs = [
            (ModeTab::Detailed, "Detailed", detailed_count),
            (ModeTab::Standard, "Standard", standard_count),
            (ModeTab::Extension, "Extensions", extension_count),
            (ModeTab::Established, "Established", established_count),
        ];

        let tab_border = theme.border;
        let tab_primary = theme.primary;
        let tab_fg = theme.foreground;
        let tab_muted_fg = theme.muted_foreground;
        let tab_secondary = theme.secondary;
        let tab_radius = theme.radius;
        let tab_mono = theme.mono_font_family.clone();

        let tab_bar = h_flex()
            .w_full()
            .px(px(16.0))
            .pt(px(10.0))
            .gap(px(6.0))
            .border_b_1()
            .border_color(tab_border)
            .children(tabs.into_iter().map(|(tab, label, count)| {
                let active = self.active_tab == tab;
                div()
                    .id(ElementId::Name(format!("mode-tab-{label}").into()))
                    .px(px(12.0))
                    .py(px(8.0))
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(if active {
                        tab_primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { tab_fg } else { tab_muted_fg })
                    .hover(move |style| style.text_color(tab_fg))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_tab(tab, cx);
                    }))
                    .child(
                        h_flex().gap(px(6.0)).items_center().child(label).child(
                            div()
                                .font_family(tab_mono.clone())
                                .text_xs()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(tab_radius)
                                .bg(tab_secondary)
                                .text_color(tab_muted_fg)
                                .child(format!("{count}")),
                        ),
                    )
            }));

        let validation_issues = self
            .state
            .selected_workspace()
            .map(|workspace| workspace.validate())
            .unwrap_or_default();
        let diff_lines = self
            .state
            .selected_workspace()
            .filter(|workspace| workspace.has_changes())
            .map(|workspace| workspace.diff_summary())
            .unwrap_or_default();

        let toolbar = self.render_section_toolbar(cx);
        let table_content = match self.active_tab {
            ModeTab::Detailed => self
                .render_detailed_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Standard => self
                .render_standard_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Extension => self
                .render_extension_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Established => self
                .render_established_table(&provenance, cx)
                .into_any_element(),
        };

        let theme = cx.theme();
        let bg = theme.background;
        let border = theme.border;
        let group_box = theme.group_box;
        let danger = theme.danger;
        let warning = theme.warning;
        let mono_font = theme.mono_font_family.clone();

        v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(bg)
            .child(tab_bar)
            .child(toolbar)
            .child(
                div()
                    .id("mode-table-scroll")
                    .flex_1()
                    .w_full()
                    .overflow_y_scrollbar()
                    .px(px(16.0))
                    .py(px(10.0))
                    .child(table_content),
            )
            .when(
                !validation_issues.is_empty() || !diff_lines.is_empty(),
                |this| {
                    this.child(
                        v_flex()
                            .px(px(16.0))
                            .py(px(8.0))
                            .gap(px(4.0))
                            .border_t_1()
                            .border_color(border)
                            .bg(group_box)
                            .children(validation_issues.into_iter().take(2).map(|issue| {
                                div()
                                    .text_xs()
                                    .text_color(danger)
                                    .child(format!("Validation error: {}", issue.message))
                            }))
                            .children(diff_lines.into_iter().take(2).map(|line| {
                                div()
                                    .font_family(mono_font.clone())
                                    .text_xs()
                                    .text_color(warning)
                                    .child(format!("Pending change: {line}"))
                            })),
                    )
                },
            )
    }

    fn render_section_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let has_workspace = self.state.selected_workspace().is_some();
        let has_clipboard = self.state.detailed_clipboard.is_some();
        let has_changes = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.has_changes());
        let can_undo = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.can_undo());
        let can_redo = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.can_redo());

        let mut bar = h_flex()
            .w_full()
            .px(px(16.0))
            .py(px(8.0))
            .gap(px(6.0))
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.group_box);

        let left = match self.active_tab {
            ModeTab::Detailed => {
                let selected = self.state.selected_detailed.is_some();
                let count = self.state.working_dtds().len();
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        Button::new("dtd-add")
                            .primary()
                            .small()
                            .label("Add")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::Add,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dtd-edit")
                            .small()
                            .label("Edit")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::Edit,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dtd-copy")
                            .small()
                            .label("Copy")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_selected_row_with_system_clipboard(cx);
                            })),
                    )
                    .child(
                        Button::new("dtd-paste")
                            .small()
                            .label("Paste")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.paste_row_from_clipboard(cx);
                            })),
                    )
                    .child(
                        Button::new("dtd-up")
                            .small()
                            .label("Up")
                            .disabled(!selected || count < 2)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::MoveUp,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dtd-down")
                            .small()
                            .label("Down")
                            .disabled(!selected || count < 2)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::MoveDown,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dtd-delete")
                            .danger()
                            .outline()
                            .small()
                            .label("Delete")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::Delete,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("dtd-delete-all")
                            .ghost()
                            .small()
                            .label("Delete All")
                            .disabled(count == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Detailed,
                                    SectionAction::DeleteAll,
                                );
                                cx.notify();
                            })),
                    )
            }
            ModeTab::Standard => {
                let selected = self.state.selected_standard.is_some();
                let count = self.state.working_standard_timings().len();
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        Button::new("std-add")
                            .primary()
                            .small()
                            .label("Add")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Standard,
                                    SectionAction::Add,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("std-edit")
                            .small()
                            .label("Edit")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Standard,
                                    SectionAction::Edit,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("std-delete")
                            .danger()
                            .outline()
                            .small()
                            .label("Delete")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Standard,
                                    SectionAction::Delete,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("std-delete-all")
                            .ghost()
                            .small()
                            .label("Delete All")
                            .disabled(count == 0)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Standard,
                                    SectionAction::DeleteAll,
                                );
                                cx.notify();
                            })),
                    )
            }
            ModeTab::Extension => {
                let selected = self.state.selected_extension.is_some();
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .child(
                        Button::new("ext-add")
                            .primary()
                            .small()
                            .label("Add CTA DTD")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Extension,
                                    SectionAction::Add,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("ext-edit")
                            .small()
                            .label("Edit")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Extension,
                                    SectionAction::Edit,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("ext-copy")
                            .small()
                            .label("Copy")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_selected_row_with_system_clipboard(cx);
                            })),
                    )
                    .child(
                        Button::new("ext-paste")
                            .small()
                            .label("Paste")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.paste_row_from_clipboard(cx);
                            })),
                    )
                    .child(
                        Button::new("ext-delete")
                            .danger()
                            .outline()
                            .small()
                            .label("Delete")
                            .disabled(!selected)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Extension,
                                    SectionAction::Delete,
                                );
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("ext-delete-all")
                            .ghost()
                            .small()
                            .label("Clear CTA DTDs")
                            .disabled(!has_workspace)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.activate_section_action(
                                    ResolutionSection::Extension,
                                    SectionAction::DeleteAll,
                                );
                                cx.notify();
                            })),
                    )
            }
            ModeTab::Established => {
                let selected = self.state.selected_established;
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        Button::new("est-clone")
                            .primary()
                            .small()
                            .label("Customize as DTD")
                            .disabled(!has_workspace || selected.is_none())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(index) = this.state.selected_established {
                                    this.state.open_editor_for_established_row(index);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(div().text_xs().text_color(theme.muted_foreground).child(
                        "Double-click any mode to edit or clone as a custom Detailed Timing",
                    ))
            }
        };

        let _ = has_clipboard;

        let right = h_flex()
            .gap(px(6.0))
            .items_center()
            .child(
                Button::new("workspace-undo")
                    .ghost()
                    .small()
                    .label("Undo")
                    .disabled(!can_undo)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.undo_workspace();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("workspace-redo")
                    .ghost()
                    .small()
                    .label("Redo")
                    .disabled(!can_redo)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.redo_workspace();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("reset-workspace")
                    .ghost()
                    .small()
                    .label("Reset")
                    .disabled(!has_changes)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.reset_workspace();
                        cx.notify();
                    })),
            );

        bar = bar.child(left).child(right);
        bar
    }

    fn render_detailed_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_dtds();

        if rows.is_empty() {
            return empty_table_notice(
                "No detailed timings in this EDID workspace. Click Add to create a custom resolution.",
                theme,
            )
            .into_any_element();
        }

        let header = h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .rounded_t(theme.radius)
            .bg(theme.list_head)
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(div().w(px(210.0)).child("MODE"))
            .child(div().w(px(125.0)).child("PIXEL CLOCK"))
            .child(div().w(px(130.0)).child("H × V TOTAL"))
            .child(div().w(px(80.0)).child("SYNC"))
            .child(div().flex_1().child("LOCATION"));

        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_detailed == Some(index);
            let pclk_mhz = f64::from(row.timing.pixel_clock_khz) / 1000.0;
            let totals = format!("{} × {}", row.timing.h_total(), row.timing.v_total());
            let sync = format!(
                "H{} V{}{}",
                if row.timing.h_sync_positive { "+" } else { "-" },
                if row.timing.v_sync_positive { "+" } else { "-" },
                if row.timing.interlaced { " i" } else { "" }
            );
            let source_count = ModeKey::from_timing(&row.timing)
                .and_then(|key| provenance.get(&key))
                .map_or(0, Vec::len);

            h_flex()
                .id(ElementId::Name(format!("detailed-row-{index}").into()))
                .w_full()
                .px(px(12.0))
                .py(px(9.0))
                .items_center()
                .cursor_pointer()
                .border_b_1()
                .border_color(theme.border)
                .bg(if selected {
                    theme.list_active
                } else if index % 2 == 1 {
                    theme.list_even
                } else {
                    theme.colors.list
                })
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.state.selected_detailed = Some(index);
                    this.state.focus = FocusArea::Detailed;
                    if event.click_count() >= 2 {
                        this.state.edit_selected_detailed();
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(210.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_sm()
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(theme.foreground)
                        .child(row.timing.hyprland_mode()),
                )
                .child(
                    div()
                        .w(px(125.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("{pclk_mhz:.2} MHz")),
                )
                .child(
                    div()
                        .w(px(130.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(totals),
                )
                .child(
                    div()
                        .w(px(80.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(sync),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(format_location(row.location)),
                        )
                        .when(source_count > 1, |this| {
                            this.child(pill_badge(
                                format!("{source_count} sources"),
                                theme.info.opacity(0.18),
                                theme.info,
                            ))
                        }),
                )
        });

        v_flex()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }

    fn render_standard_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_standard_timings();

        if rows.is_empty() {
            return empty_table_notice("No standard timings in this EDID base block.", theme)
                .into_any_element();
        }

        let header = h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .bg(theme.list_head)
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(div().w(px(90.0)).child("SLOT"))
            .child(div().w(px(210.0)).child("MODE"))
            .child(div().w(px(110.0)).child("ASPECT"))
            .child(div().flex_1().child("PROVENANCE"));

        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_standard == Some(index);
            let key = ModeKey::new(
                row.timing.width,
                row.timing.height,
                f64::from(row.timing.refresh_hz),
                false,
            );
            let source_count = provenance.get(&key).map_or(0, Vec::len);

            h_flex()
                .id(ElementId::Name(format!("standard-row-{index}").into()))
                .w_full()
                .px(px(12.0))
                .py(px(9.0))
                .items_center()
                .cursor_pointer()
                .border_b_1()
                .border_color(theme.border)
                .bg(if selected {
                    theme.list_active
                } else if index % 2 == 1 {
                    theme.list_even
                } else {
                    theme.colors.list
                })
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.state.selected_standard = Some(index);
                    this.state.focus = FocusArea::Standard;
                    if event.click_count() >= 2 {
                        this.state.edit_selected_standard();
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(90.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("Slot {}", row.slot)),
                )
                .child(
                    div()
                        .w(px(210.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_sm()
                        .text_color(theme.foreground)
                        .child(format!(
                            "{}×{} @ {} Hz",
                            row.timing.width, row.timing.height, row.timing.refresh_hz
                        )),
                )
                .child(
                    div()
                        .w(px(110.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(row.timing.aspect.label()),
                )
                .child(h_flex().flex_1().when(source_count > 1, |this| {
                    this.child(pill_badge(
                        format!("{source_count} sources"),
                        theme.info.opacity(0.18),
                        theme.info,
                    ))
                }))
        });

        v_flex()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }

    fn render_extension_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_extension_rows();

        let block_cards = self
            .state
            .selected_edid()
            .map(|edid| {
                let mut cards = Vec::new();
                for cta in &edid.cta_blocks {
                    cards.push(
                        h_flex()
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.group_box)
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_xs()
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "CTA-861 Ext {} rev {} · {} DTDs used, {} free",
                                        cta.extension_index,
                                        cta.revision,
                                        cta.detailed_timings.len(),
                                        cta.available_dtd_slots
                                    )),
                            )
                            .child(pill_badge(
                                if cta.checksum_valid {
                                    "checksum ok"
                                } else {
                                    "checksum bad"
                                },
                                if cta.checksum_valid {
                                    theme.success.opacity(0.18)
                                } else {
                                    theme.danger.opacity(0.22)
                                },
                                if cta.checksum_valid {
                                    theme.success
                                } else {
                                    theme.danger
                                },
                            )),
                    );
                }
                for displayid in &edid.displayid_blocks {
                    cards.push(
                        h_flex()
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.group_box)
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .font_family(theme.mono_font_family.clone())
                                    .text_xs()
                                    .text_color(theme.foreground)
                                    .child(format!(
                                        "DisplayID Ext {} v{}.{} · {} Type I DTDs (read-only)",
                                        displayid.extension_index,
                                        displayid.version_major,
                                        displayid.version_minor,
                                        displayid.detailed_timings.len()
                                    )),
                            )
                            .child(pill_badge(
                                if displayid.checksum_valid {
                                    "checksum ok"
                                } else {
                                    "checksum bad"
                                },
                                if displayid.checksum_valid {
                                    theme.success.opacity(0.18)
                                } else {
                                    theme.danger.opacity(0.22)
                                },
                                if displayid.checksum_valid {
                                    theme.success
                                } else {
                                    theme.danger
                                },
                            )),
                    );
                }
                cards
            })
            .unwrap_or_default();

        if rows.is_empty() && block_cards.is_empty() {
            return empty_table_notice("No CTA-861 or DisplayID extension blocks found.", theme)
                .into_any_element();
        }

        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_extension == Some(index);
            let (kind, primary, secondary, source_count) = match row {
                ExtensionRow::Video {
                    extension_index,
                    descriptor,
                } => {
                    let count = match &descriptor {
                        CtaVideoDescriptor::Known(mode) => provenance
                            .get(&ModeKey::new(
                                mode.width,
                                mode.height,
                                mode.refresh_hz(),
                                mode.interlaced,
                            ))
                            .map_or(0, Vec::len),
                        CtaVideoDescriptor::Unknown { .. } => 0,
                    };
                    (
                        format!("CTA ext {extension_index} VIC"),
                        descriptor.label(),
                        "Read-only CTA video block".to_string(),
                        count,
                    )
                }
                ExtensionRow::Dtd(slot) => {
                    let (mode, count) = if let Some(timing) = &slot.timing {
                        (
                            timing.hyprland_mode(),
                            ModeKey::from_timing(timing)
                                .and_then(|key| provenance.get(&key))
                                .map_or(0, Vec::len),
                        )
                    } else if slot.occupied_unknown {
                        ("[occupied unknown DTD]".to_string(), 0)
                    } else {
                        ("[free DTD slot]".to_string(), 0)
                    };
                    (
                        format!("CTA DTD {}.{}", slot.extension_index, slot.slot),
                        mode,
                        if slot.checksum_valid {
                            "Editable slot".to_string()
                        } else {
                            "Checksum invalid".to_string()
                        },
                        count,
                    )
                }
                ExtensionRow::DisplayIdDtd(row) => {
                    let count = ModeKey::from_timing(&row.timing)
                        .and_then(|key| provenance.get(&key))
                        .map_or(0, Vec::len);
                    (
                        format!("DisplayID {}.{}", row.extension_index, row.descriptor_index),
                        row.timing.hyprland_mode(),
                        if row.preferred {
                            "Read-only · Preferred".to_string()
                        } else {
                            "Read-only (Copy to DTD)".to_string()
                        },
                        count,
                    )
                }
            };

            h_flex()
                .id(ElementId::Name(format!("extension-row-{index}").into()))
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .items_center()
                .cursor_pointer()
                .border_b_1()
                .border_color(theme.border)
                .bg(if selected {
                    theme.list_active
                } else if index % 2 == 1 {
                    theme.list_even
                } else {
                    theme.colors.list
                })
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.state.selected_extension = Some(index);
                    this.state.focus = FocusArea::Extension;
                    if event.click_count() >= 2 {
                        this.state.open_editor_for_extension_row(index);
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(155.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(kind),
                )
                .child(
                    div()
                        .w(px(230.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_sm()
                        .text_color(theme.foreground)
                        .child(primary),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .gap(px(8.0))
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(secondary),
                        )
                        .when(source_count > 1, |this| {
                            this.child(pill_badge(
                                format!("{source_count} sources"),
                                theme.info.opacity(0.18),
                                theme.info,
                            ))
                        }),
                )
        });

        v_flex()
            .w_full()
            .gap(px(10.0))
            .children(block_cards)
            .child(
                v_flex()
                    .w_full()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .children(items),
            )
            .into_any_element()
    }

    fn render_established_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let timings = self
            .state
            .selected_edid()
            .map(|edid| edid.established_timings.clone())
            .unwrap_or_default();

        if timings.is_empty() {
            return empty_table_notice("No established timings advertised by this EDID.", theme)
                .into_any_element();
        }

        let header = h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .bg(theme.list_head)
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(div().w(px(180.0)).child("RESOLUTION"))
            .child(div().w(px(120.0)).child("REFRESH"))
            .child(div().flex_1().child("PROVENANCE"));

        let items = timings.into_iter().enumerate().map(|(index, timing)| {
            let selected = self.state.selected_established == Some(index);
            let key = ModeKey::new(
                timing.width,
                timing.height,
                f64::from(timing.refresh_hz),
                timing.interlaced,
            );
            let source_count = provenance.get(&key).map_or(0, Vec::len);

            h_flex()
                .id(ElementId::Name(format!("established-row-{index}").into()))
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .items_center()
                .cursor_pointer()
                .border_b_1()
                .border_color(theme.border)
                .bg(if selected {
                    theme.list_active
                } else if index % 2 == 1 {
                    theme.list_even
                } else {
                    theme.colors.list
                })
                .hover(|style| style.bg(theme.list_hover))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.state.selected_established = Some(index);
                    this.state.focus = FocusArea::Established;
                    if event.click_count() >= 2 {
                        this.state.open_editor_for_established_row(index);
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(180.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_sm()
                        .text_color(theme.foreground)
                        .child(format!(
                            "{}×{}{}",
                            timing.width,
                            timing.height,
                            if timing.interlaced { "i" } else { "" }
                        )),
                )
                .child(
                    div()
                        .w(px(120.0))
                        .font_family(theme.mono_font_family.clone())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(format!("{} Hz", timing.refresh_hz)),
                )
                .child(h_flex().flex_1().when(source_count > 1, |this| {
                    this.child(pill_badge(
                        format!("{source_count} sources"),
                        theme.info.opacity(0.18),
                        theme.info,
                    ))
                }))
        });

        v_flex()
            .w_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let install_label = if self.state.selected_override_present() {
            "Update EDID"
        } else {
            "Install EDID"
        };
        let has_monitor = self.state.selected_monitor().is_some();

        v_flex()
            .w_full()
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.status_bar_border)
            .child(
                h_flex()
                    .w_full()
                    .px(px(16.0))
                    .py(px(10.0))
                    .gap(px(8.0))
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(
                                Button::new("global-vrr")
                                    .small()
                                    .label("VRR Range")
                                    .disabled(!has_monitor)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::VrrRange);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-import")
                                    .small()
                                    .label("Import")
                                    .disabled(!has_monitor)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_portal_import(cx);
                                    })),
                            )
                            .child(
                                Button::new("global-export")
                                    .small()
                                    .label("Export")
                                    .disabled(!has_monitor)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_portal_export(cx);
                                    })),
                            )
                            .child(
                                Button::new("global-switch")
                                    .small()
                                    .label("Switch Mode")
                                    .disabled(!has_monitor)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::SwitchMode);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("global-verify")
                                    .small()
                                    .label("Verify")
                                    .disabled(!has_monitor)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.activate_global_action(GlobalAction::VerifyMode);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                Button::new("global-uninstall")
                                    .danger()
                                    .outline()
                                    .small()
                                    .label("Uninstall")
                                    .disabled(!has_monitor)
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
                                    .disabled(!has_monitor)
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
                    .px(px(16.0))
                    .py(px(6.0))
                    .justify_between()
                    .items_center()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.foreground)
                            .child(self.state.status.clone()),
                    )
                    .child(
                        div()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("Double-click Edit · Ctrl+Z/Y Undo/Redo · Ctrl+C/V Modeline · ? Help"),
                    ),
            )
    }

    fn render_modal_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let overlay_bg = cx.theme().overlay;

        if let Some(guard) = self.close_guard {
            let theme = cx.theme();
            let (title, body, cancel_label, confirm_label, border_color) = match guard {
                CloseGuardModal::UnsavedChanges => {
                    let connectors = self.state.dirty_monitor_connectors();
                    let list = if connectors.is_empty() {
                        "the current workspace".to_string()
                    } else {
                        connectors.join(", ")
                    };
                    (
                        "Discard Unsaved EDID Changes?",
                        format!(
                            "You have unapplied edits on {list}. Closing drmcru now will discard them unless you Export or Apply first."
                        ),
                        "Keep Editing",
                        "Discard & Quit",
                        theme.warning,
                    )
                }
                CloseGuardModal::ApplyInProgress => (
                    "System Action In Progress",
                    "A privileged pkexec EDID install/uninstall transaction is still running. Waiting for initramfs and bootloader verification to finish is strongly recommended so you can see the result."
                        .to_string(),
                    "Keep Waiting",
                    "Quit Anyway",
                    theme.danger,
                ),
            };
            return Some(
                modal_backdrop(
                    overlay_bg,
                    v_flex()
                        .w(px(500.0))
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
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_force_quit(cx);
                                        })),
                                ),
                        ),
                )
                .into_any_element(),
            );
        }

        if self.state.applying_in_progress {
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
            return Some(
                modal_backdrop(
                    overlay_bg,
                    v_flex()
                        .w(px(460.0))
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
                .into_any_element(),
            );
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
                        .max_h(px(560.0))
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
            let theme = cx.theme();
            let kernel_param = dialog.kernel_parameter.clone();
            let hypr_rule = dialog.hyprland_rule.clone();
            return Some(
                modal_backdrop(
                    overlay_bg,
                    v_flex()
                        .w(px(700.0))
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
                                                "Copied Hyprland monitor rule to clipboard."
                                                    .to_string();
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
                .into_any_element(),
            );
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
            let theme = cx.theme();
            let operation = match dialog.operation {
                SystemOperation::Install => "Install",
                SystemOperation::Update => "Update",
                SystemOperation::Uninstall => "Uninstall",
            };
            let title = format!(
                "{operation} EDID — {}",
                match dialog.outcome {
                    ApplyOutcome::Succeeded => "Success",
                    ApplyOutcome::Failed => "Failed",
                    ApplyOutcome::Cancelled => "Cancelled",
                }
            );
            let border_color = match dialog.outcome {
                ApplyOutcome::Succeeded => theme.success,
                ApplyOutcome::Failed => theme.danger,
                ApplyOutcome::Cancelled => theme.warning,
            };
            return Some(
                modal_backdrop(
                    overlay_bg,
                    v_flex()
                        .w(px(720.0))
                        .max_h(px(520.0))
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
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme.foreground)
                                        .child(title),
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
                                .id("apply-result-scroll")
                                .flex_1()
                                .overflow_y_scrollbar()
                                .p(px(16.0))
                                .font_family(theme.mono_font_family.clone())
                                .text_xs()
                                .text_color(theme.foreground)
                                .child(dialog.output.clone()),
                        ),
                )
                .into_any_element(),
            );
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
}

impl Focusable for DrmcruShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DrmcruShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_editor_bindings(window, cx);
        let header = self.render_header(cx);
        let sidebar = self.render_sidebar(cx);
        let main_pane = self.render_main_pane(cx);
        let footer = self.render_footer(cx);
        let modal = self.render_modal_overlay(cx);
        let theme = cx.theme();

        div()
            .id("drmcru-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .size_full()
                    .child(header)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(sidebar)
                            .child(main_pane),
                    )
                    .child(footer),
            )
            .when_some(modal, |this, overlay| this.child(overlay))
    }
}

fn default_export_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn pill_badge(label: impl Into<SharedString>, bg: Hsla, fg: Hsla) -> impl IntoElement {
    div()
        .px(px(7.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(bg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .child(label.into())
}

fn empty_table_notice(message: &'static str, theme: &gpui_kit::component::Theme) -> Div {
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

fn render_slot_bar(
    label: &'static str,
    used: usize,
    total: usize,
    theme: &gpui_kit::component::Theme,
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

fn modal_backdrop(overlay_bg: Hsla, content: impl IntoElement) -> Div {
    div()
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
        .max_h(px(500.0))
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
