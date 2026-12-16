pub(crate) mod test_helpers {
    use crate::edid::{encode_detailed_timing, parse_edid};
    use crate::models::{ConnectorStatus, Monitor, TimingDescriptor};

    pub(crate) fn timing() -> TimingDescriptor {
        TimingDescriptor {
            pixel_clock_khz: 167_000,
            h_active: 1600,
            h_blanking: 160,
            h_front_porch: 48,
            h_sync_width: 32,
            h_back_porch: 80,
            v_active: 900,
            v_blanking: 50,
            v_front_porch: 3,
            v_sync_width: 5,
            v_back_porch: 42,
            h_sync_positive: true,
            v_sync_positive: false,
            interlaced: false,
        }
    }

    pub(crate) fn repair_checksum(block: &mut [u8]) {
        let last = block.len() - 1;
        block[last] = 0;
        let sum = block[..last]
            .iter()
            .fold(0u8, |acc, byte| acc.wrapping_add(*byte));
        block[last] = 0u8.wrapping_sub(sum);
    }

    pub(crate) fn monitor_with_cta_dtd() -> Monitor {
        let mut raw = vec![0u8; 256];
        raw[..8].copy_from_slice(&[0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00]);
        raw[38..54].fill(0x01);
        raw[126] = 1;
        repair_checksum(&mut raw[..128]);

        let cta = &mut raw[128..];
        cta[0] = 0x02;
        cta[1] = 3;
        cta[2] = 6;
        cta[4] = (2 << 5) | 1;
        cta[5] = 16;
        cta[6..24].copy_from_slice(&encode_detailed_timing(&timing()).unwrap());
        repair_checksum(cta);

        Monitor {
            connector: "DP-TEST".to_string(),
            drm_path: None,
            status: ConnectorStatus::Connected,
            hyprland: None,
            edid: Some(parse_edid(raw).unwrap()),
        }
    }
}

use super::*;
use crate::edid::{DtdLocation, parse_edid};
use test_helpers::{monitor_with_cta_dtd, repair_checksum, timing};

#[test]
fn deleting_all_cta_dtds_handles_compacted_slot_indices() {
    let mut app = AppState::new(crate::demo::monitors().unwrap());
    app.delete_all_extension_dtds();
    let workspace = app.selected_workspace().unwrap();
    assert!(
        workspace
            .cta_dtd_slots()
            .unwrap()
            .iter()
            .all(|slot| slot.timing.is_none())
    );
    assert_eq!(workspace.dtds().unwrap().len(), 2);
    assert!(workspace.validate().is_empty());
    let mut app = AppState::new(crate::demo::monitors().unwrap());
    app.delete_all_detailed();
    assert!(app.selected_workspace().unwrap().dtds().unwrap().is_empty());
}

#[test]
fn extension_edit_resolves_cta_location_after_video_rows() {
    let expected = timing();
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.selected_extension = app
        .working_extension_rows()
        .iter()
        .position(|row| matches!(row, ExtensionRow::Dtd(slot) if slot.timing.is_some()));

    app.edit_selected_extension_dtd();

    let editor = app.detailed_editor.as_ref().expect("DTD editor");
    assert_eq!(editor.timing().unwrap(), expected);
    assert!(matches!(
        editor.mode,
        editors::EditorMode::EditCta {
            location: DtdLocation::Cta {
                extension_index: 1,
                slot: 0
            },
            ..
        }
    ));
}

#[test]
fn cta_dtd_has_one_provenance_source() {
    let app = AppState::new(vec![monitor_with_cta_dtd()]);
    let key = ModeKey::from_timing(&timing()).unwrap();

    assert_eq!(app.mode_provenance(key).sources.len(), 1);
}

#[test]
fn deleting_last_detailed_and_standard_rows_clears_selection() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.selected_detailed = Some(0);
    app.delete_selected_detailed();
    assert!(app.working_dtds().is_empty());
    assert_eq!(app.selected_detailed, None);

    let standard = crate::models::StandardTiming {
        slot: 0,
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        aspect: crate::models::StandardTimingAspect::SixteenNine,
    };
    app.selected_workspace_mut()
        .unwrap()
        .add_standard_timing(standard)
        .unwrap();
    app.selected_standard = Some(0);
    app.delete_selected_standard();
    assert!(app.working_standard_timings().is_empty());
    assert_eq!(app.selected_standard, None);
}

#[test]
fn cta_delete_keeps_selection_after_video_rows() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.selected_workspace_mut()
        .unwrap()
        .add_cta_dtd(1, timing())
        .unwrap();
    app.selected_extension = Some(2);
    app.delete_selected_extension_dtd();
    assert_eq!(app.selected_extension, Some(2));
    assert!(
        matches!(&app.working_extension_rows()[2], ExtensionRow::Dtd(row) if row.slot == 1 && row.timing.is_none())
    );
    assert!(app.selected_workspace().unwrap().validate().is_empty());
}

#[test]
fn adding_on_later_free_cta_slot_inserts_contiguously_and_stays_valid() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    // Select a non-first free CTA slot (slot 4, after video row 0 and occupied slot 0).
    app.selected_extension = Some(5);
    app.open_extension_add_editor();
    app.apply_detailed_editor();

    let workspace = app.selected_workspace().unwrap();
    assert!(workspace.validate().is_empty());
    let slots = workspace.cta_dtd_slots().unwrap();
    assert!(slots[0].timing.is_some());
    assert!(slots[1].timing.is_some());
    assert!(slots[4].timing.is_none());
}

#[test]
fn workspace_export_checks_unknown_extension_checksums_and_length() {
    for truncate in [false, true] {
        let mut monitor = monitor_with_cta_dtd();
        let mut raw = monitor.edid.take().unwrap().raw;
        raw[128] = 0x40;
        repair_checksum(&mut raw[128..]);
        if truncate {
            raw.pop();
        } else {
            raw[129] ^= 1;
        }
        monitor.edid = Some(parse_edid(raw).unwrap());
        let mut app = AppState::new(vec![monitor]);
        app.selected_workspace_mut()
            .unwrap()
            .add_dtd(timing())
            .unwrap();
        app.export_selected_monitor();
        assert!(
            app.details_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.title == "Export Blocked")
        );
        assert!(app.export_confirm_dialog.is_none());
    }
}

#[test]
fn adding_a_timing_explicitly_can_append_a_cta_when_existing_slots_are_full() {
    let mut monitor = monitor_with_cta_dtd();
    let mut raw = monitor.edid.take().unwrap().raw;
    for slot in 0..4 {
        raw = crate::edid::patch_detailed_timing(&raw, DtdLocation::Base { slot }, &timing())
            .unwrap();
    }
    for slot in 0..6 {
        raw = crate::edid::patch_detailed_timing(
            &raw,
            DtdLocation::Cta {
                extension_index: 1,
                slot,
            },
            &timing(),
        )
        .unwrap();
    }
    monitor.edid = Some(parse_edid(raw).unwrap());
    let mut app = AppState::new(vec![monitor]);
    app.open_detailed_editor(editors::EditorMode::Add);
    app.apply_detailed_editor();

    assert!(app.detailed_editor.is_none());
    let workspace = app.selected_workspace().unwrap();
    assert!(workspace.has_changes());
    assert_eq!(workspace.parsed().raw.len(), 384);
    assert!(workspace.validate().is_empty());
}

#[test]
fn export_without_a_monitor_or_edid_has_an_actionable_error() {
    let mut app = AppState::new(Vec::new());
    app.export_selected_monitor();
    assert_eq!(app.status, "No monitor selected.");

    let mut monitor = monitor_with_cta_dtd();
    monitor.edid = None;
    let mut app = AppState::new(vec![monitor]);
    app.export_selected_monitor();
    assert_eq!(
        app.status,
        "Selected monitor has no readable EDID to export."
    );
    assert!(app.export_confirm_dialog.is_none());
    assert!(app.export_dialog.is_none());
}

#[test]
fn export_refuses_unchanged_non_stereo_workspace() {
    for flags in [0x1a, 0x19, 0x1b] {
        let mut monitor = monitor_with_cta_dtd();
        let mut raw = monitor.edid.take().unwrap().raw;
        raw[151] = flags;
        repair_checksum(&mut raw[128..]);
        monitor.edid = Some(parse_edid(raw.clone()).unwrap());
        let mut app = AppState::new(vec![monitor]);

        app.export_selected_monitor();

        assert!(app.export_confirm_dialog.is_none());
        assert!(app.export_dialog.is_none());
        assert!(app.details_dialog.is_none());
        assert!(app.status.contains("No workspace changes"));
        assert_eq!(app.selected_workspace().unwrap().export_bytes(), raw);
    }
}

#[test]
fn stereo_only_export_uses_workspace_validation_instead_of_the_draft() {
    let mut monitor = monitor_with_cta_dtd();
    let mut raw = monitor.edid.take().unwrap().raw;
    raw[151] |= 0xe1;
    repair_checksum(&mut raw[128..]);
    monitor.edid = Some(parse_edid(raw.clone()).unwrap());
    let mut app = AppState::new(vec![monitor]);
    app.draft_timing.pixel_clock_khz = 0;

    app.export_selected_monitor();

    assert!(app.selected_workspace().unwrap().has_changes());
    assert!(app.export_confirm_dialog.is_some());
    assert!(app.details_dialog.is_none());
    assert_eq!(app.selected_workspace().unwrap().parsed().raw, raw);
}

#[test]
fn apply_refuses_unchanged_workspace() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);

    app.apply_selected_monitor();

    assert!(app.pending_system_action.is_none());
    assert!(app.apply_confirm_dialog.is_none());
    assert!(app.status.contains("No workspace changes"));
}

#[test]
fn empty_discovery_has_actionable_first_run_status() {
    let app = AppState::new(Vec::new());

    assert!(app.status.contains("No DRM connectors"));
    assert!(app.status.contains("drmcru doctor"));
}

#[test]
fn enter_edits_a_selected_detailed_timing() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.focus = FocusArea::Detailed;
    app.selected_detailed = Some(0);

    app.activate_focused();

    assert!(app.detailed_editor.is_some());
    assert!(matches!(
        app.detailed_editor.as_ref().map(|editor| editor.mode),
        Some(editors::EditorMode::Edit { .. })
    ));
}

#[test]
fn first_keyboard_movement_selects_the_nearest_row() {
    assert_eq!(next_list_selection(None, 4, 1), Some(0));
    assert_eq!(next_list_selection(None, 4, -1), Some(3));
    assert_eq!(next_list_selection(None, 0, 1), None);
}

#[test]
fn import_paths_expand_home_and_terminal_quotes() {
    let home = std::path::PathBuf::from("/home/example");

    assert_eq!(
        actions::normalize_import_path("~/Downloads/display.bin", Some(&home)),
        home.join("Downloads/display.bin")
    );
    assert_eq!(
        actions::normalize_import_path("'/tmp/display file.bin'", Some(&home)),
        std::path::PathBuf::from("/tmp/display file.bin")
    );
}

#[test]
fn workspace_export_validation_errors_cannot_be_bypassed() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    let mut invalid_timing = timing();
    invalid_timing.h_blanking = 16;
    app.selected_workspace_mut()
        .unwrap()
        .add_dtd(invalid_timing)
        .unwrap();

    app.export_selected_monitor();

    assert!(app.export_confirm_dialog.is_none());
    assert!(
        app.details_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.title == "Export Blocked")
    );
    assert!(app.status.contains("blocked"));
}

#[test]
fn import_reads_only_bounded_regular_files() {
    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir =
        TempDir(std::env::temp_dir().join(format!("drmcru-import-{}-{nonce}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let edid = dir.0.join("edid.bin");
    std::fs::write(&edid, [0u8; 256]).unwrap();
    assert_eq!(actions::read_import_file(&edid).unwrap().len(), 256);
    let large = dir.0.join("large.bin");
    std::fs::write(&large, vec![0u8; 256 * 128 + 1]).unwrap();
    assert!(actions::read_import_file(&large).is_err());
    assert!(actions::read_import_file(&dir.0).is_err());
    assert!(actions::read_import_file(std::path::Path::new("/dev/zero")).is_err());
    let fifo = dir.0.join("pipe.bin");
    let mkfifo = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo should run");
    assert!(mkfifo.success());
    assert!(actions::read_import_file(&fifo).is_err());
}

#[test]
fn adding_base_dtd_selects_inserted_location_not_trailing_cta_row() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    let dtds_before = app.working_dtds();
    assert_eq!(dtds_before.len(), 1);
    assert!(matches!(dtds_before[0].location, DtdLocation::Cta { .. }));

    app.open_detailed_editor(editors::EditorMode::Add);
    app.apply_detailed_editor();

    let dtds_after = app.working_dtds();
    assert_eq!(dtds_after.len(), 2);
    let selected = app
        .selected_detailed
        .expect("inserted DTD should be selected");
    assert_eq!(selected, 0);
    assert_eq!(dtds_after[selected].location, DtdLocation::Base { slot: 0 });
}

#[test]
fn apply_detailed_editor_surfaces_specific_validation_error() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.open_detailed_editor(editors::EditorMode::Add);
    let editor = app.detailed_editor.as_mut().unwrap();
    editor.active_field = editors::EditorField::HBlanking;
    for _ in 0..4 {
        editor.backspace();
    }
    editor.insert_char('1');
    app.apply_detailed_editor();

    assert!(app.detailed_editor.is_some());
    assert!(
        app.status.contains("horizontal blanking must be at least"),
        "expected specific blanking error, got: {}",
        app.status
    );
    assert!(
        app.detailed_editor
            .as_ref()
            .unwrap()
            .error
            .contains("horizontal blanking must be at least")
    );
}

#[test]
fn reset_and_import_clear_all_selections_and_scroll_offsets() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.selected_workspace_mut()
        .unwrap()
        .add_dtd(timing())
        .unwrap();
    app.selected_detailed = Some(1);
    app.selected_standard = Some(0);
    app.selected_established = Some(0);
    app.selected_extension = Some(0);
    app.detailed_scroll = 3;
    app.standard_scroll = 2;
    app.established_scroll = 4;
    app.extension_scroll = 5;

    app.reset_workspace();
    assert_eq!(app.selected_detailed, None);
    assert_eq!(app.selected_standard, None);
    assert_eq!(app.selected_established, None);
    assert_eq!(app.selected_extension, None);
    assert_eq!(app.detailed_scroll, 0);
    assert_eq!(app.standard_scroll, 0);
    assert_eq!(app.established_scroll, 0);
    assert_eq!(app.extension_scroll, 0);

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "drmcru-import-reset-{}-{nonce}.bin",
        std::process::id()
    ));
    let raw = app.selected_edid().unwrap().raw.clone();
    std::fs::write(&path, &raw).unwrap();

    app.selected_detailed = Some(0);
    app.selected_standard = Some(0);
    app.selected_established = Some(0);
    app.selected_extension = Some(0);
    app.detailed_scroll = 2;
    app.standard_scroll = 2;
    app.established_scroll = 2;
    app.extension_scroll = 2;
    app.open_import_dialog();
    app.import_dialog
        .as_mut()
        .unwrap()
        .path
        .set(path.display().to_string());
    app.apply_import_dialog();
    let _ = std::fs::remove_file(&path);

    assert!(app.import_dialog.is_none());
    assert_eq!(app.selected_detailed, None);
    assert_eq!(app.selected_standard, None);
    assert_eq!(app.selected_established, None);
    assert_eq!(app.selected_extension, None);
    assert_eq!(app.detailed_scroll, 0);
    assert_eq!(app.standard_scroll, 0);
    assert_eq!(app.established_scroll, 0);
    assert_eq!(app.extension_scroll, 0);
}

#[test]
fn import_without_a_monitor_reports_an_error_and_stores_nothing() {
    let mut app = AppState::new(Vec::new());
    app.open_import_dialog();
    app.import_dialog
        .as_mut()
        .unwrap()
        .path
        .set("/nonexistent/edid.bin".to_string());
    app.apply_import_dialog();

    assert!(app.status.starts_with("Import failed: no monitor selected"));
    assert!(app.import_dialog.is_some());
    assert!(app.workspaces.iter().all(Option::is_none));
}

#[test]
fn cancelled_apply_shows_a_result_and_ends_progress() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    let (tx, rx) = mpsc::channel();
    app.install_receiver = Some(rx);
    app.applying_in_progress = true;
    app.applying_operation = Some(SystemOperation::Install);
    tx.send((SystemOperation::Install, None, Err(InstallError::Cancelled)))
        .unwrap();

    app.poll_install_result();

    assert!(!app.applying_in_progress);
    assert!(app.install_receiver.is_none());
    let dialog = app.apply_result_dialog.as_ref().unwrap();
    assert_eq!(dialog.outcome, editors::ApplyOutcome::Cancelled);
    assert!(app.status.contains("cancelled"));
}

#[test]
fn apply_result_dialog_clamps_downward_scroll() {
    let mut dialog = editors::ApplyResultDialog::new(
        SystemOperation::Install,
        editors::ApplyOutcome::Succeeded,
        "line 1\nline 2\nline 3".to_string(),
    );
    dialog.scroll_by(10_000);
    assert_eq!(dialog.scroll, 8);
    dialog.scroll_by(-10_000);
    assert_eq!(dialog.scroll, 0);
}

#[test]
fn add_detailed_editor_seeds_from_selected_monitor_live_or_native_timing() {
    let mut monitor = monitor_with_cta_dtd();
    let dtd_240 = cvt_reduced_blanking(CvtRequest {
        width: 1920,
        height: 1080,
        refresh_hz: 240.0,
        interlaced: false,
    })
    .unwrap();
    let mut ws = EdidWorkspace::new(monitor.edid.take().unwrap().raw).unwrap();
    ws.add_dtd(dtd_240.clone()).unwrap();
    monitor.edid = Some(parse_edid(ws.export_bytes()).unwrap());
    monitor.hyprland = Some(crate::models::HyprlandMonitor {
        id: Some(0),
        name: "DP-1".to_string(),
        description: "OMEN".to_string(),
        make: Some("HP".to_string()),
        model: Some("OMEN".to_string()),
        serial: None,
        active_width: Some(1920),
        active_height: Some(1080),
        refresh_hz: Some(239.76),
        x: Some(0),
        y: Some(0),
        scale: Some(1.0),
        available_modes: Vec::new(),
        focused: true,
    });

    let mut app = AppState::new(vec![monitor]);
    app.open_detailed_editor(editors::EditorMode::Add);
    let seeded = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    assert_eq!(seeded.h_active, 1920);
    assert_eq!(seeded.v_active, 1080);
    assert!((seeded.refresh_hz().unwrap() - dtd_240.refresh_hz().unwrap()).abs() < 0.05);
}

#[test]
fn add_detailed_editor_updates_seed_when_switching_monitors_and_preserves_paste() {
    let mut first_monitor = monitor_with_cta_dtd();
    first_monitor.connector = "DP-1".to_string();
    let dtd_1080 = cvt_reduced_blanking(CvtRequest {
        width: 1920,
        height: 1080,
        refresh_hz: 240.0,
        interlaced: false,
    })
    .unwrap();
    let mut ws1 = EdidWorkspace::new(first_monitor.edid.take().unwrap().raw).unwrap();
    ws1.add_dtd(dtd_1080.clone()).unwrap();
    first_monitor.edid = Some(parse_edid(ws1.export_bytes()).unwrap());

    let mut second_monitor = monitor_with_cta_dtd();
    second_monitor.connector = "eDP-1".to_string();
    let dtd_1600 = cvt_reduced_blanking(CvtRequest {
        width: 2560,
        height: 1600,
        refresh_hz: 120.0,
        interlaced: false,
    })
    .unwrap();
    let mut ws2 = EdidWorkspace::new(second_monitor.edid.take().unwrap().raw).unwrap();
    ws2.add_dtd(dtd_1600.clone()).unwrap();
    second_monitor.edid = Some(parse_edid(ws2.export_bytes()).unwrap());

    let mut app = AppState::new(vec![first_monitor, second_monitor]);

    // Seed on monitor 0 matches monitor 0's resolution (1920x1080).
    app.open_detailed_editor(editors::EditorMode::Add);
    let first_seed = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    assert_eq!((first_seed.h_active, first_seed.v_active), (1920, 1080));
    app.detailed_editor = None;

    // Copy monitor 0's first DTD, then switch to monitor 1.
    let copied_source = app.working_dtds()[0].timing.clone();
    app.selected_detailed = Some(0);
    app.copy_selected_detailed();
    app.select_monitor(1);

    // Plain Add on monitor 1 uses monitor 1's own resolution (2560x1600), not monitor 0's.
    app.open_detailed_editor(editors::EditorMode::Add);
    let second_seed = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    assert_eq!((second_seed.h_active, second_seed.v_active), (2560, 1600));
    app.detailed_editor = None;

    // Explicit Paste still inserts the copied timing from monitor 0.
    app.paste_detailed_as_new();
    let pasted = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    assert_eq!(pasted, copied_source);
}

#[test]
fn editor_manual_lock_modes_copy_paste_modeline_revert_and_save_as_new() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    app.selected_detailed = Some(0);
    app.edit_selected_detailed();

    // Lock Totals: changing HFront adjusts HBack so HTotal stays constant.
    let initial = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    {
        let editor = app.detailed_editor.as_mut().unwrap();
        editor.set_manual_lock(editors::ManualTimingLock::Totals);
        editor.active_field = editors::EditorField::HFront;
        let new_front = initial.h_front_porch + 8;
        editor
            .input_mut(editors::EditorField::HFront)
            .set(new_front.to_string());
        editor.after_text_edit(editors::EditorField::HFront);
        let after = editor.timing().unwrap();
        assert_eq!(after.h_total(), initial.h_total());
        assert_eq!(after.h_back_porch, initial.h_back_porch - 8);
        assert!(editor.can_revert());

        // Lock Refresh: changing VTotal recalculates pixel clock instead of drifting refresh.
        editor.revert();
        assert!(!editor.can_revert());
        editor.set_manual_lock(editors::ManualTimingLock::RefreshRate);
        let before_hz = editor.timing().unwrap().refresh_hz().unwrap();
        let new_vtotal = initial.v_total() + 40;
        editor
            .input_mut(editors::EditorField::VTotal)
            .set(new_vtotal.to_string());
        editor.after_text_edit(editors::EditorField::VTotal);
        let after_refresh_lock = editor.timing().unwrap();
        assert!((after_refresh_lock.refresh_hz().unwrap() - before_hz).abs() < 0.05);
        assert!(after_refresh_lock.pixel_clock_khz > initial.pixel_clock_khz);
    }

    // Paste X11 Modeline directly into the open editor.
    let modeline =
        "Modeline \"1920x1080_144\" 325.08 1920 1968 2000 2080 1080 1083 1088 1122 +hsync -vsync";
    assert!(app.paste_into_detailed_editor(Some(modeline)));
    let pasted = app.detailed_editor.as_ref().unwrap().timing().unwrap();
    assert_eq!((pasted.h_active, pasted.v_active), (1920, 1080));
    assert_eq!(pasted.pixel_clock_khz, 325_080);

    // Save as New adds a second DTD without overwriting the original slot.
    let count_before = app.working_dtds().len();
    app.save_detailed_editor_as_new();
    assert!(app.detailed_editor.is_none());
    assert_eq!(app.working_dtds().len(), count_before + 1);

    // Undo removes the duplicate; Redo restores it.
    app.undo_workspace();
    assert_eq!(app.working_dtds().len(), count_before);
    app.redo_workspace();
    assert_eq!(app.working_dtds().len(), count_before + 1);
}

#[test]
fn clear_modals_closes_vrr_and_other_dialogs_and_bumps_generation() {
    let mut app = AppState::new(vec![monitor_with_cta_dtd()]);
    let gen0 = app.modal_generation;
    app.open_vrr_editor();
    // Even if vrr_editor wasn't opened on demo monitor without VRR, simulate both set:
    app.vrr_editor = Some(editors::VrrRangeEditor::new(crate::edid::VrrRange {
        min_hz: 40,
        max_hz: 120,
    }));
    app.open_help_dialog();
    assert!(app.vrr_editor.is_none());
    assert!(app.details_dialog.is_some());
    assert!(app.modal_generation > gen0);

    app.activate_modal_button(editors::ModalButton::Ok);
    assert!(app.details_dialog.is_none());
}

#[test]
fn reorder_detailed_moves_across_slots_and_undoes_atomically() {
    let mut app = AppState::new(crate::demo::monitors().unwrap());
    let initial = app.working_dtds();
    assert!(initial.len() >= 2);
    let first_clock = initial[0].timing.pixel_clock_khz;
    let second_clock = initial[1].timing.pixel_clock_khz;

    app.reorder_detailed(0, 1);
    assert_eq!(app.selected_detailed, Some(1));
    let after = app.working_dtds();
    assert_eq!(after[0].timing.pixel_clock_khz, second_clock);
    assert_eq!(after[1].timing.pixel_clock_khz, first_clock);

    app.undo_workspace();
    let undone = app.working_dtds();
    assert_eq!(undone[0].timing.pixel_clock_khz, first_clock);
    assert_eq!(undone[1].timing.pixel_clock_khz, second_clock);
}
