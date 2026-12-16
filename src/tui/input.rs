use super::support::column_to_char_offset;
use super::{App, HitTarget, Hitbox};
use crate::app::FocusArea;
use crate::app::editors::{EditorMode, StandardEditorMode};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn is_ctrl_c(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C'))
}

fn has_command_modifier(key: KeyEvent) -> bool {
    key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

impl App {
    /// While a privileged action runs only quitting is allowed, and it needs a
    /// second press so a stuck authentication prompt cannot trap the user.
    pub(super) fn handle_applying_key(&mut self, key: KeyEvent) -> bool {
        let quit = if key.modifiers.contains(KeyModifiers::CONTROL) {
            matches!(key.code, KeyCode::Char('c' | 'C' | 'q' | 'Q'))
        } else {
            !has_command_modifier(key) && matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
        };
        if !quit {
            self.state.quit_armed_during_apply = false;
            return false;
        }
        if self.state.quit_armed_during_apply {
            return true;
        }
        self.state.quit_armed_during_apply = true;
        self.state.status = "System action still running. Press q again to quit without waiting; \
                       the privileged transaction still completes or rolls back."
            .to_string();
        false
    }

    pub(super) fn handle_main_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('c' | 'C' | 'q' | 'Q') => return true,
                KeyCode::Char('z' | 'Z') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                    self.state.redo_workspace();
                    return false;
                }
                KeyCode::Char('z' | 'Z') => {
                    self.state.undo_workspace();
                    return false;
                }
                KeyCode::Char('y' | 'Y') => {
                    self.state.redo_workspace();
                    return false;
                }
                _ => return false,
            }
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            return false;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return true,
            KeyCode::Tab => self.state.next_focus(),
            KeyCode::BackTab => self.state.previous_focus(),
            KeyCode::Char('?') | KeyCode::Char('h') | KeyCode::F(1) => {
                self.state.open_help_dialog()
            }
            KeyCode::Down | KeyCode::Char('j') => self.state.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.state.move_selection(-1),
            KeyCode::Enter => self.state.activate_focused(),
            KeyCode::Char('a') => match self.state.focus {
                FocusArea::Detailed => self.state.open_detailed_editor(EditorMode::Add),
                FocusArea::Standard => self.state.open_standard_editor(StandardEditorMode::Add),
                FocusArea::Extension => self.state.open_extension_add_editor(),
                _ => {
                    self.state.status =
                        "Focus an editable timing section before adding a mode.".to_string()
                }
            },
            KeyCode::Char('e') => self.state.export_selected_monitor(),
            KeyCode::Char('R') => self.state.open_vrr_editor(),
            KeyCode::Char('E') => match self.state.focus {
                FocusArea::Detailed => self.state.edit_selected_detailed(),
                FocusArea::Standard => self.state.edit_selected_standard(),
                FocusArea::Extension => self.state.edit_selected_extension_dtd(),
                _ => {
                    self.state.status =
                        "Focus an editable timing row before editing it.".to_string()
                }
            },
            KeyCode::Char('s') => self.state.switch_selected_monitor_mode(),
            KeyCode::Char('v') => self.state.verify_selected_monitor_mode(),
            KeyCode::Char('A') => self.state.apply_selected_monitor(),
            KeyCode::Char('u') => self.state.uninstall_selected_monitor(),
            KeyCode::Char('i') => self.state.open_selected_details(),
            #[cfg(feature = "gui")]
            KeyCode::Char('g') => {
                let current = crate::config::load_user_config().frontend;
                match crate::config::toggle_default_frontend(current) {
                    Ok((next, path)) => {
                        self.state.status = match next {
                            crate::cli::FrontendPreference::Tui => format!(
                                "Default frontend set to TUI ({}). Press g or run `drmcru --gui` to switch back.",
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
            }
            KeyCode::Char('c') => match self.state.focus {
                FocusArea::Detailed => {
                    let _ = self.state.copy_selected_detailed();
                }
                FocusArea::Extension => {
                    let _ = self.state.copy_selected_extension_dtd();
                }
                FocusArea::Standard => {
                    self.state.status =
                        "Standard timings cannot be copied as full detailed timings.".to_string()
                }
                _ => {
                    self.state.status =
                        "Focus a detailed or CTA timing row before copying it.".to_string()
                }
            },
            KeyCode::Char('p') => match self.state.focus {
                FocusArea::Detailed | FocusArea::Extension => self.state.paste_detailed_as_new(),
                _ => {
                    self.state.status =
                        "Focus the detailed or CTA timing pane before pasting a mode.".to_string()
                }
            },
            KeyCode::Delete | KeyCode::Char('d') => match self.state.focus {
                FocusArea::Detailed => self.state.delete_selected_detailed(),
                FocusArea::Standard => self.state.delete_selected_standard(),
                FocusArea::Extension => self.state.delete_selected_extension_dtd(),
                _ => {
                    self.state.status =
                        "Focus an editable timing row before deleting it.".to_string()
                }
            },
            _ => {}
        }
        false
    }

    pub(super) fn handle_mouse(&mut self, mouse: MouseEvent) {
        if self.state.vrr_editor.is_some() {
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind
                && let Some(hitbox) = self.hit_test(mouse.column, mouse.row)
                && matches!(
                    hitbox.target,
                    HitTarget::VrrField(_) | HitTarget::ModalButton(_)
                )
            {
                self.activate_hit(hitbox, mouse.column);
            }
            return;
        }
        if self.state.details_dialog.is_some() {
            match mouse.kind {
                MouseEventKind::ScrollDown => {
                    if let Some(dialog) = self.state.details_dialog.as_mut() {
                        dialog.scroll_by(3);
                    }
                    return;
                }
                MouseEventKind::ScrollUp => {
                    if let Some(dialog) = self.state.details_dialog.as_mut() {
                        dialog.scroll_by(-3);
                    }
                    return;
                }
                _ => {}
            }
        }

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(hitbox) = self.hit_test(mouse.column, mouse.row) {
                    self.activate_hit(hitbox, mouse.column);
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if let Some(hitbox) = self.hit_test(mouse.column, mouse.row) {
                    let target = hitbox.target;
                    self.activate_hit(hitbox, mouse.column);
                    if matches!(
                        target,
                        HitTarget::EstablishedRow(_)
                            | HitTarget::DetailedRow(_)
                            | HitTarget::StandardRow(_)
                            | HitTarget::ExtensionRow(_)
                    ) {
                        self.state.open_selected_details();
                    }
                }
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp if self.state.modal_open() => {
                let delta = if mouse.kind == MouseEventKind::ScrollDown {
                    3
                } else {
                    -3
                };
                if let Some(dialog) = self.state.apply_confirm_dialog.as_mut() {
                    dialog.scroll_by(delta);
                } else if let Some(dialog) = self.state.apply_result_dialog.as_mut() {
                    dialog.scroll_by(delta);
                }
            }
            MouseEventKind::ScrollDown => self.state.move_selection(1),
            MouseEventKind::ScrollUp => self.state.move_selection(-1),
            _ => {}
        }
    }

    fn activate_hit(&mut self, hitbox: Hitbox, mouse_column: u16) {
        match hitbox.target {
            HitTarget::MonitorSelector => {
                self.state.focus = FocusArea::Monitor;
                self.state.move_monitor(1);
            }
            HitTarget::EstablishedRow(index) => {
                self.state.selected_established = Some(index);
                self.state.focus = FocusArea::Established;
            }
            HitTarget::DetailedRow(index) => {
                self.state.selected_detailed = Some(index);
                self.state.focus = FocusArea::Detailed;
            }
            HitTarget::StandardRow(index) => {
                self.state.selected_standard = Some(index);
                self.state.focus = FocusArea::Standard;
            }
            HitTarget::ExtensionRow(index) => {
                self.state.selected_extension = Some(index);
                self.state.focus = FocusArea::Extension;
            }
            HitTarget::SectionButton(section, action) => {
                self.state.activate_section_action(section, action);
            }
            HitTarget::GlobalButton(action) => self.state.activate_global_action(action),
            HitTarget::ModalField(field) => {
                let offset = column_to_char_offset(mouse_column, hitbox.rect, 12);
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.set_cursor_from_char_offset(field, offset);
                } else if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.active_field = field;
                    editor.set_cursor_from_char_offset(field, offset);
                }
            }
            HitTarget::ImportPathField => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    let offset = column_to_char_offset(mouse_column, hitbox.rect, 7);
                    dialog.path.set_cursor_from_char_offset(offset);
                }
            }
            HitTarget::VrrField(index) => {
                if let Some(editor) = self.state.vrr_editor.as_mut() {
                    editor.active = index;
                    let offset = column_to_char_offset(mouse_column, hitbox.rect, 13);
                    editor.inputs[index].set_cursor_from_char_offset(offset);
                }
            }
            HitTarget::ModalButton(button) => self.state.activate_modal_button(button),
        }
    }

    pub(super) fn handle_detailed_editor_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.detailed_editor = None;
            self.state.status = "Detailed resolution edit cancelled.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.state.detailed_editor = None;
                self.state.status = "Detailed resolution edit cancelled.".to_string();
            }
            KeyCode::Enter => self.state.apply_detailed_editor(),
            KeyCode::Tab | KeyCode::Down => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.next_field();
                }
            }
            KeyCode::BackTab | KeyCode::Up => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.previous_field();
                }
            }
            KeyCode::Left => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.move_cursor_left();
                }
            }
            KeyCode::Right => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.move_cursor_right();
                }
            }
            KeyCode::Home => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.move_cursor_home();
                }
            }
            KeyCode::End => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.move_cursor_end();
                }
            }
            KeyCode::Backspace => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.backspace();
                }
            }
            KeyCode::Delete => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.delete();
                }
            }
            KeyCode::Char(value) => {
                if let Some(editor) = self.state.detailed_editor.as_mut() {
                    editor.insert_char(value);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_standard_editor_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.standard_editor = None;
            self.state.status = "Standard resolution edit cancelled.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.state.standard_editor = None;
                self.state.status = "Standard resolution edit cancelled.".to_string();
            }
            KeyCode::Enter => self.state.apply_standard_editor(),
            KeyCode::Tab | KeyCode::Down => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.next_field();
                }
            }
            KeyCode::BackTab | KeyCode::Up => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.previous_field();
                }
            }
            KeyCode::Left => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.move_cursor_left();
                }
            }
            KeyCode::Right => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.move_cursor_right();
                }
            }
            KeyCode::Home => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.move_cursor_home();
                }
            }
            KeyCode::End => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.move_cursor_end();
                }
            }
            KeyCode::Backspace => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.backspace();
                }
            }
            KeyCode::Delete => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.delete();
                }
            }
            KeyCode::Char(value) => {
                if let Some(editor) = self.state.standard_editor.as_mut() {
                    editor.insert_char(value);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_import_dialog_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.import_dialog = None;
            self.state.status = "Import cancelled.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.state.import_dialog = None;
                self.state.status = "Import cancelled.".to_string();
            }
            KeyCode::Enter => self.state.apply_import_dialog(),
            KeyCode::Left => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.move_left();
                }
            }
            KeyCode::Right => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.move_right();
                }
            }
            KeyCode::Home => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.cursor = 0;
                }
            }
            KeyCode::End => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.move_end();
                }
            }
            KeyCode::Backspace => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.backspace();
                }
            }
            KeyCode::Delete => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.delete();
                }
            }
            KeyCode::Char(value) => {
                if let Some(dialog) = self.state.import_dialog.as_mut() {
                    dialog.path.insert(value);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_export_dialog_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.export_dialog = None;
            self.state.status = "Export summary closed.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
            self.state.export_dialog = None;
            self.state.status = "Export summary closed.".to_string();
        }
    }

    pub(super) fn handle_details_dialog_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.details_dialog = None;
            self.state.status = "Details closed.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter => {
                self.state.details_dialog = None;
                self.state.status = "Details closed.".to_string();
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_by(1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_by(-1);
                }
            }
            KeyCode::PageDown => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_page(1);
                }
            }
            KeyCode::PageUp => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_page(-1);
                }
            }
            KeyCode::Home => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_to_top();
                }
            }
            KeyCode::End => {
                if let Some(dialog) = self.state.details_dialog.as_mut() {
                    dialog.scroll_to_bottom();
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_export_confirm_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.export_confirm_dialog = None;
            self.state.pending_export_target = None;
            self.state.status = "Export cancelled after validation warnings.".to_string();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Enter => {
                self.state.export_confirm_dialog = None;
                self.state.export_selected_monitor_unchecked();
            }
            KeyCode::Esc => {
                self.state.export_confirm_dialog = None;
                self.state.pending_export_target = None;
                self.state.status = "Export cancelled after validation warnings.".to_string();
            }
            _ => {}
        }
    }

    pub(super) fn handle_apply_confirm_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.cancel_apply();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Enter => self.state.confirm_apply(),
            KeyCode::Esc => self.state.cancel_apply(),
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(dialog) = self.state.apply_confirm_dialog.as_mut() {
                    dialog.scroll_by(1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(dialog) = self.state.apply_confirm_dialog.as_mut() {
                    dialog.scroll_by(-1);
                }
            }
            KeyCode::PageDown => {
                if let Some(dialog) = self.state.apply_confirm_dialog.as_mut() {
                    dialog.scroll_by(8);
                }
            }
            KeyCode::PageUp => {
                if let Some(dialog) = self.state.apply_confirm_dialog.as_mut() {
                    dialog.scroll_by(-8);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_apply_result_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.dismiss_apply_result();
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Enter => self.state.dismiss_apply_result(),
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(dialog) = self.state.apply_result_dialog.as_mut() {
                    dialog.scroll_by(1);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(dialog) = self.state.apply_result_dialog.as_mut() {
                    dialog.scroll_by(-1);
                }
            }
            KeyCode::PageDown => {
                if let Some(dialog) = self.state.apply_result_dialog.as_mut() {
                    dialog.scroll_by(8);
                }
            }
            KeyCode::PageUp => {
                if let Some(dialog) = self.state.apply_result_dialog.as_mut() {
                    dialog.scroll_by(-8);
                }
            }
            _ => {}
        }
    }

    pub(super) fn handle_vrr_editor_key(&mut self, key: KeyEvent) {
        if is_ctrl_c(key) {
            self.state.vrr_editor = None;
            return;
        }
        if has_command_modifier(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.state.vrr_editor = None;
            }
            KeyCode::Enter => self.state.apply_vrr_editor(),
            _ => {
                let Some(editor) = self.state.vrr_editor.as_mut() else {
                    return;
                };
                match key.code {
                    KeyCode::Tab | KeyCode::BackTab | KeyCode::Up | KeyCode::Down => {
                        editor.active ^= 1
                    }
                    KeyCode::Left => editor.inputs[editor.active].move_left(),
                    KeyCode::Right => editor.inputs[editor.active].move_right(),
                    KeyCode::Home => editor.inputs[editor.active].cursor = 0,
                    KeyCode::End => editor.inputs[editor.active].move_end(),
                    KeyCode::Backspace => editor.inputs[editor.active].backspace(),
                    KeyCode::Delete => editor.inputs[editor.active].delete(),
                    KeyCode::Char(value) if value.is_ascii_digit() => {
                        editor.inputs[editor.active].insert(value)
                    }
                    _ => {}
                }
            }
        }
    }
}
