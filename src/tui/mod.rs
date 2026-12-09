mod input;
mod render;
mod support;

use crate::app::editors::{EditorField, ModalButton};
use crate::app::{AppState, GlobalAction, ResolutionSection, SectionAction};
use crate::models::Monitor;
use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use ratatui::prelude::*;
use std::time::Duration;
use support::TerminalSession;

#[derive(Debug)]
pub struct App {
    pub(crate) state: AppState,
    hitboxes: Vec<Hitbox>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    MonitorSelector,
    EstablishedRow(usize),
    DetailedRow(usize),
    StandardRow(usize),
    ExtensionRow(usize),
    SectionButton(ResolutionSection, SectionAction),
    GlobalButton(GlobalAction),
    ModalField(EditorField),
    ImportPathField,
    VrrField(usize),
    ModalButton(ModalButton),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hitbox {
    rect: Rect,
    target: HitTarget,
    z: u8,
}

impl App {
    pub fn new(monitors: Vec<Monitor>) -> Self {
        Self {
            state: AppState::new(monitors),
            hitboxes: Vec::new(),
        }
    }

    pub fn run(&mut self) -> Result<()> {
        let mut terminal = TerminalSession::enter()?;

        loop {
            // Poll for async install completion
            self.state.poll_install_result();

            terminal.draw(|frame| self.draw(frame))?;
            if event::poll(Duration::from_millis(200))? {
                match event::read()? {
                    Event::Key(key)
                        if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                    {
                        if self.state.applying_in_progress {
                            if self.handle_applying_key(key) {
                                break;
                            }
                        } else if self.state.vrr_editor.is_some() {
                            self.handle_vrr_editor_key(key);
                        } else if self.state.detailed_editor.is_some() {
                            self.handle_detailed_editor_key(key);
                        } else if self.state.standard_editor.is_some() {
                            self.handle_standard_editor_key(key);
                        } else if self.state.import_dialog.is_some() {
                            self.handle_import_dialog_key(key);
                        } else if self.state.details_dialog.is_some() {
                            self.handle_details_dialog_key(key);
                        } else if self.state.export_confirm_dialog.is_some() {
                            self.handle_export_confirm_key(key);
                        } else if self.state.export_dialog.is_some() {
                            self.handle_export_dialog_key(key);
                        } else if self.state.apply_confirm_dialog.is_some() {
                            self.handle_apply_confirm_key(key);
                        } else if self.state.apply_result_dialog.is_some() {
                            self.handle_apply_result_key(key);
                        } else if self.handle_main_key(key) {
                            break;
                        }
                    }
                    Event::Mouse(mouse) if !self.state.applying_in_progress => {
                        self.handle_mouse(mouse);
                    }
                    _ => {}
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::FocusArea;
    use crate::app::editors::{
        ApplyConfirmDialog, ApplyOutcome, ApplyResultDialog, DetailsDialog, EditorField,
        EditorMode, ModalButton, SystemOperation,
    };
    use crate::app::test_helpers::{monitor_with_cta_dtd, repair_checksum};
    use crate::edid::parse_edid;

    #[test]
    fn modal_mouse_events_cannot_change_background_selection() {
        use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
        let mut app = App::new(vec![monitor_with_cta_dtd(), monitor_with_cta_dtd()]);
        app.state.open_detailed_editor(EditorMode::Add);
        app.push_hitbox(Rect::new(0, 0, 20, 3), HitTarget::MonitorSelector, 0);
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.state.selected_monitor, 0);
        app.handle_mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(app.state.selected_detailed, None);
    }

    #[test]
    fn quit_needs_a_second_press_while_a_system_action_runs() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        app.state.applying_in_progress = true;
        let delete = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
        let quit = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);

        assert!(!app.handle_applying_key(delete));
        assert!(!app.state.quit_armed_during_apply);
        assert!(!app.handle_applying_key(quit));
        assert!(app.state.quit_armed_during_apply);
        assert!(app.handle_applying_key(ctrl_c));

        app.state.quit_armed_during_apply = false;
        assert!(!app.handle_applying_key(ctrl_c));
        assert!(!app.handle_applying_key(delete));
        assert!(!app.state.quit_armed_during_apply);
    }

    #[test]
    fn hit_test_prefers_the_later_hitbox_on_equal_z() {
        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        let rect = Rect::new(0, 0, 10, 10);
        app.push_hitbox(rect, HitTarget::MonitorSelector, 1);
        app.push_hitbox(rect, HitTarget::DetailedRow(3), 1);
        assert_eq!(
            app.hit_test(5, 5).map(|hitbox| hitbox.target),
            Some(HitTarget::DetailedRow(3))
        );
        app.push_hitbox(rect, HitTarget::StandardRow(1), 0);
        assert_eq!(
            app.hit_test(5, 5).map(|hitbox| hitbox.target),
            Some(HitTarget::DetailedRow(3))
        );
    }

    #[test]
    fn compact_terminal_keeps_active_editor_and_extension_rows_visible() {
        use ratatui::backend::TestBackend;
        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        app.state.open_detailed_editor(EditorMode::Add);
        for _ in 0..19 {
            let active = app.state.detailed_editor.as_ref().unwrap().active_field;
            terminal.draw(|frame| app.draw(frame)).unwrap();
            assert!(
                app.hitboxes
                    .iter()
                    .any(|hitbox| hitbox.target == HitTarget::ModalField(active)
                        && hitbox.rect.height > 0)
            );
            app.state.detailed_editor.as_mut().unwrap().next_field();
        }
        assert!(app.hitboxes.iter().any(|hitbox| hitbox.target
            == HitTarget::ModalButton(ModalButton::Ok)
            && hitbox.rect.height > 0));

        app.state.detailed_editor = None;
        app.state.selected_extension = Some(3);
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(
            app.hitboxes
                .iter()
                .any(|hitbox| hitbox.target == HitTarget::ExtensionRow(3) && hitbox.rect.height > 0)
        );
    }

    #[test]
    fn vrr_dialog_rejects_invalid_input_and_saves_a_valid_range() {
        let mut monitor = monitor_with_cta_dtd();
        let mut raw = monitor.edid.as_ref().unwrap().raw.clone();
        raw[18] = 1;
        raw[19] = 4;
        raw[24] |= 1;
        raw[108..126].copy_from_slice(&[
            0, 0, 0, 0xfd, 0, 24, 120, 30, 200, 60, 1, 10, 0, 0, 0, 0, 0, 0,
        ]);
        repair_checksum(&mut raw[..128]);
        monitor.edid = Some(parse_edid(raw).unwrap());
        let mut app = App::new(vec![monitor]);
        app.state.open_help_dialog();
        app.state.open_vrr_editor();
        assert!(app.state.vrr_editor.is_none());
        assert!(app.state.details_dialog.is_some());
        app.state.details_dialog = None;
        app.handle_main_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::Char('R'),
        ));
        app.state.vrr_editor.as_mut().unwrap().inputs[0].set("121".to_string());
        app.state.apply_vrr_editor();
        assert!(!app.state.vrr_editor.as_ref().unwrap().error.is_empty());
        assert!(!app.state.selected_workspace().unwrap().has_changes());
        app.state.vrr_editor.as_mut().unwrap().inputs[0].set("40".to_string());
        app.state.apply_vrr_editor();
        assert!(app.state.vrr_editor.is_none());
        assert!(app.state.selected_workspace().unwrap().has_changes());
        app.state.open_vrr_editor();
        assert_eq!(
            app.state.vrr_editor.as_ref().unwrap().inputs[0].buffer,
            "40"
        );
        assert!(app.state.modal_open());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let contents = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(contents.contains("VRR range limits"));
        assert!(contents.contains("Minimum Hz: [40|]"));
        app.handle_vrr_editor_key(crossterm::event::KeyEvent::from(
            crossterm::event::KeyCode::Esc,
        ));
        assert!(app.state.vrr_editor.is_none());
    }

    #[test]
    fn ctrl_c_and_command_modifiers_behave_safely() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        app.state.focus = FocusArea::Detailed;
        app.state.selected_detailed = Some(0);
        let initial_dtd_count = app.state.working_dtds().len();

        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(app.handle_main_key(ctrl_c));
        assert!(app.state.detailed_clipboard.is_none());

        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        assert!(app.handle_main_key(ctrl_q));

        let ctrl_d = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert!(!app.handle_main_key(ctrl_d));
        assert_eq!(app.state.working_dtds().len(), initial_dtd_count);

        let alt_d = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::ALT);
        assert!(!app.handle_main_key(alt_d));
        assert_eq!(app.state.working_dtds().len(), initial_dtd_count);

        app.state.open_detailed_editor(EditorMode::Add);
        let before_width = app
            .state
            .detailed_editor
            .as_ref()
            .unwrap()
            .input(EditorField::Width)
            .buffer
            .clone();
        app.handle_detailed_editor_key(KeyEvent::new(KeyCode::Char('9'), KeyModifiers::CONTROL));
        assert_eq!(
            app.state
                .detailed_editor
                .as_ref()
                .unwrap()
                .input(EditorField::Width)
                .buffer,
            before_width
        );
        app.handle_detailed_editor_key(ctrl_c);
        assert!(app.state.detailed_editor.is_none());

        app.state.open_import_dialog();
        let before_path = app
            .state
            .import_dialog
            .as_ref()
            .unwrap()
            .path
            .buffer
            .clone();
        app.handle_import_dialog_key(KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL));
        assert_eq!(
            app.state.import_dialog.as_ref().unwrap().path.buffer,
            before_path
        );
        app.handle_import_dialog_key(ctrl_c);
        assert!(app.state.import_dialog.is_none());
    }

    #[test]
    fn wrapped_dialog_output_can_be_scrolled_to_the_end() {
        let long = "word ".repeat(500);
        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        app.state.details_dialog = Some(DetailsDialog::new(
            "Long",
            vec![long.clone(), "last line".to_string()],
        ));
        app.state.apply_confirm_dialog = Some(ApplyConfirmDialog::new(
            SystemOperation::Install,
            vec![long.clone(), "last line".to_string()],
        ));
        app.state.apply_result_dialog = Some(ApplyResultDialog::new(
            SystemOperation::Install,
            ApplyOutcome::Failed,
            format!("{long}\nlast line"),
        ));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();

        let details = app.state.details_dialog.as_mut().unwrap();
        details.scroll_by(10_000);
        // Two logical lines, but the first wraps over many rendered rows.
        assert!(details.scroll > 1, "{}", details.scroll);
        assert_eq!(Some(details.scroll), details.max_scroll);
        details.scroll_to_top();
        assert_eq!(details.scroll, 0);
        details.scroll_to_bottom();
        assert_eq!(Some(details.scroll), details.max_scroll);

        let confirm = app.state.apply_confirm_dialog.as_mut().unwrap();
        confirm.scroll_by(10_000);
        assert!(confirm.scroll > 1, "{}", confirm.scroll);
        assert_eq!(Some(confirm.scroll), confirm.max_scroll);

        let result = app.state.apply_result_dialog.as_mut().unwrap();
        result.scroll_by(10_000);
        assert!(result.scroll > 8, "{}", result.scroll);
        assert_eq!(Some(result.scroll), result.max_scroll);
    }

    #[test]
    fn compact_24_row_terminal_renders_cleanly() {
        let mut app = App::new(vec![monitor_with_cta_dtd()]);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let contents = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(contents.contains("Detailed resolutions"));
        assert!(contents.contains("Extension blocks"));
    }
}
