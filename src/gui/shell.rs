use super::editors::GuiEditorBindings;
use super::theme;
use crate::app::editors::{ExportConfirmDialog, ModalButton};
use crate::app::{AppState, ExportTarget, FocusArea};
use crate::cli::ThemePreference;
use crate::discovery;
use crate::export::custom_edid_file_name;
use crate::models::Monitor;
use crate::timings::{format_modeline, parse_modeline};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ModeTab {
    Detailed,
    Standard,
    Extension,
    Established,
}

impl ModeTab {
    pub(super) fn focus_area(self) -> FocusArea {
        match self {
            Self::Detailed => FocusArea::Detailed,
            Self::Standard => FocusArea::Standard,
            Self::Extension => FocusArea::Extension,
            Self::Established => FocusArea::Established,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CloseGuardModal {
    UnsavedChanges,
    ApplyInProgress,
    RefreshUnsavedChanges,
}

pub(crate) struct DrmcruShell {
    pub(crate) state: AppState,
    pub(crate) editors: GuiEditorBindings,
    pub(super) active_tab: ModeTab,
    pub(super) demo_mode: bool,
    theme_preference: ThemePreference,
    pub(super) theme_label: String,
    #[cfg(feature = "tui")]
    pub(super) default_frontend: crate::cli::FrontendPreference,
    pub(super) close_guard: Option<CloseGuardModal>,
    allow_immediate_close: bool,
    portal_busy: bool,
    was_modal_open: bool,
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
            #[cfg(feature = "tui")]
            default_frontend: crate::config::load_user_config().frontend,
            close_guard: None,
            allow_immediate_close: false,
            portal_busy: false,
            was_modal_open: false,
            focus_handle,
        }
    }

    pub(super) fn has_blocking_overlay(&self) -> bool {
        self.close_guard.is_some()
            || self.state.applying_in_progress
            || self.state.modal_open()
            || self.portal_busy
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

    pub(super) fn confirm_force_quit(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn set_tab(&mut self, tab: ModeTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.state.focus = tab.focus_area();
        cx.notify();
    }

    pub(super) fn cycle_theme(&mut self, cx: &mut Context<Self>) {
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

    #[cfg(feature = "tui")]
    pub(super) fn toggle_default_frontend(&mut self, cx: &mut Context<Self>) {
        match crate::config::toggle_default_frontend(self.default_frontend) {
            Ok((next, path)) => {
                self.default_frontend = next;
                self.state.status = match next {
                    crate::cli::FrontendPreference::Tui => format!(
                        "Default frontend set to TUI ({}). Future launches open TUI; use `drmcru --gui` or press `g` in TUI to switch back.",
                        path.display()
                    ),
                    _ => format!(
                        "Default frontend set to GUI/auto ({}). Future launches open GUI when available.",
                        path.display()
                    ),
                };
            }
            Err(error) => {
                self.state.status = format!("Could not save frontend preference: {error}");
            }
        }
        cx.notify();
    }

    pub(super) fn request_refresh_monitors(&mut self, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() {
            return;
        }
        if self.demo_mode {
            self.state.status = "Demo mode uses synthetic displays.".to_string();
            cx.notify();
            return;
        }
        if !self.state.dirty_monitor_connectors().is_empty() {
            self.close_guard = Some(CloseGuardModal::RefreshUnsavedChanges);
            cx.notify();
            return;
        }
        self.perform_refresh_monitors(cx);
    }

    pub(super) fn perform_refresh_monitors(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn start_portal_import(&mut self, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() {
            return;
        }
        let Some(target_connector) = self
            .state
            .selected_monitor()
            .map(|monitor| monitor.connector.clone())
        else {
            self.state.status =
                "Import failed: no monitor selected; an imported EDID needs a monitor workspace."
                    .to_string();
            cx.notify();
            return;
        };
        self.portal_busy = true;
        cx.notify();
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import Raw EDID Binary".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |shell, cx| {
                shell.portal_busy = false;
                if let Some(index) = shell
                    .state
                    .monitors
                    .iter()
                    .position(|monitor| monitor.connector == target_connector)
                {
                    shell.state.select_monitor(index);
                } else {
                    shell.state.status =
                        format!("Import aborted: monitor {target_connector} is no longer present.");
                    cx.notify();
                    return;
                }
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

    pub(super) fn start_portal_export(&mut self, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() {
            return;
        }
        let Some(connector) = self.state.preflight_export_connector() else {
            cx.notify();
            return;
        };
        let default_dir = default_export_dir();
        let suggested_name = custom_edid_file_name(&connector);
        self.portal_busy = true;
        cx.notify();
        let receiver = cx.prompt_for_new_path(&default_dir, Some(&suggested_name));
        cx.spawn(async move |this, cx| {
            let result = receiver.await;
            let _ = this.update(cx, |shell, cx| {
                shell.portal_busy = false;
                if let Some(index) = shell
                    .state
                    .monitors
                    .iter()
                    .position(|monitor| monitor.connector == connector)
                {
                    shell.state.select_monitor(index);
                } else {
                    shell.state.status =
                        format!("Export aborted: monitor {connector} is no longer present.");
                    cx.notify();
                    return;
                }
                match result {
                    Ok(Ok(Some(chosen_path))) => {
                        shell.state.export_selected_monitor_to_path(chosen_path);
                    }
                    Ok(Ok(None)) => {
                        shell.state.status = "Export cancelled.".to_string();
                    }
                    Ok(Err(_)) | Err(_) => {
                        // Portal unavailable; avoid silently overwriting an existing file.
                        let target_file = default_dir.join(custom_edid_file_name(&connector));
                        if target_file.exists() {
                            shell.state.clear_modals();
                            shell.state.pending_export_target =
                                Some(ExportTarget::Directory(default_dir));
                            shell.state.export_confirm_dialog = Some(ExportConfirmDialog {
                                issues: vec![format!(
                                    "File already exists and will be overwritten: {}",
                                    target_file.display()
                                )],
                            });
                        } else {
                            shell.state.export_selected_monitor_to_dir(default_dir);
                        }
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

        if key == "escape" && !self.state.applying_in_progress {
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

        if self.has_blocking_overlay() {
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
            "i" | "I" => {
                self.state.open_selected_details();
                cx.notify();
            }
            "?" | "f1" => {
                self.state.open_gui_help_dialog();
                cx.notify();
            }
            "f5" => self.request_refresh_monitors(cx),
            _ => {}
        }
    }

    pub(super) fn copy_selected_row_with_system_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() {
            return;
        }
        let copied = match self.active_tab {
            ModeTab::Detailed => self.state.copy_selected_detailed(),
            ModeTab::Extension => self.state.copy_selected_extension_dtd(),
            _ => return,
        };
        if copied && let Some(timing) = self.state.detailed_clipboard.as_ref() {
            cx.write_to_clipboard(ClipboardItem::new_string(format_modeline(timing)));
        }
        cx.notify();
    }

    pub(super) fn paste_row_from_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() {
            return;
        }
        if !matches!(self.active_tab, ModeTab::Detailed | ModeTab::Extension) {
            self.state.status =
                "Switch to Detailed or Extensions tab to paste a modeline.".to_string();
            cx.notify();
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            match parse_modeline(&text) {
                Ok(timing) => {
                    self.state.detailed_clipboard = Some(timing);
                }
                Err(error) if self.state.detailed_clipboard.is_none() => {
                    self.state.status =
                        format!("Clipboard does not contain a valid modeline: {error}");
                    cx.notify();
                    return;
                }
                Err(_) => {}
            }
        }
        self.state.focus = self.active_tab.focus_area();
        self.state.paste_detailed_as_new();
        cx.notify();
    }
}

impl Focusable for DrmcruShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DrmcruShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let modal_now = self.close_guard.is_some() || self.state.modal_open();
        if self.was_modal_open && !modal_now {
            self.focus_handle.focus(window, cx);
        }
        self.was_modal_open = modal_now;

        self.sync_editor_bindings(window, cx);
        let viewport_width = window.viewport_size().width;
        let header = self.render_header(viewport_width, cx);
        let sidebar = self.render_sidebar(viewport_width, cx);
        let main_pane = self.render_main_pane(cx);
        let footer = self.render_footer(viewport_width, cx);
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
    default_export_dir_for_home(std::env::var_os("HOME").map(PathBuf::from).as_deref())
}

fn default_export_dir_for_home(home: Option<&Path>) -> PathBuf {
    if let Some(home) = home {
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::default_export_dir_for_home;
    use std::fs;

    #[test]
    fn default_export_dir_prefers_downloads_then_home() {
        let temp = std::env::temp_dir().join(format!("drmcru-export-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).unwrap();
        assert_eq!(default_export_dir_for_home(Some(&temp)), temp);

        let downloads = temp.join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        assert_eq!(default_export_dir_for_home(Some(&temp)), downloads);

        let _ = fs::remove_dir_all(&temp);
    }
}
