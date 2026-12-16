pub(crate) mod actions;
#[cfg_attr(not(feature = "tui"), allow(dead_code))]
pub(crate) mod editors;
pub(crate) mod provenance;

use crate::edid::{CtaDtdSlot, LocatedDetailedTiming, LocatedStandardTiming};
use crate::export::custom_edid_file_name;
use crate::install::{
    self, InstallError, InstallPlan, InstallReport, InstalledOverrideStatus, UninstallPlan,
};
use crate::models::{CtaVideoDescriptor, EdidData, Monitor, TimingDescriptor};
use crate::timings::{CvtRequest, cvt_reduced_blanking};
#[cfg(feature = "tui")]
use crate::workspace::MoveDirection;
use crate::workspace::{EdidWorkspace, format_location};
use editors::{
    ApplyConfirmDialog, ApplyResultDialog, DetailedResolutionEditor, DetailsDialog, EditorMode,
    ExportConfirmDialog, ExportDialog, ImportDialog, ModalButton, StandardEditorMode,
    StandardResolutionEditor, SystemOperation, VrrRangeEditor,
};
pub(crate) use provenance::{ExtensionRow, ModeKey, ModeProvenance, push_mode_source};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExportTarget {
    Directory(PathBuf),
    FilePath(PathBuf),
}

type InstallChannelPayload = (
    SystemOperation,
    Option<(String, Vec<u8>)>,
    Result<InstallReport, InstallError>,
);

#[derive(Debug)]
pub struct AppState {
    pub(crate) monitors: Vec<Monitor>,
    pub(crate) workspaces: Vec<Option<EdidWorkspace>>,
    pub(crate) override_statuses: Vec<InstalledOverrideStatus>,
    pub(crate) selected_monitor: usize,
    pub(crate) selected_detailed: Option<usize>,
    pub(crate) selected_standard: Option<usize>,
    pub(crate) selected_established: Option<usize>,
    pub(crate) selected_extension: Option<usize>,
    pub(crate) established_scroll: usize,
    pub(crate) detailed_scroll: usize,
    pub(crate) standard_scroll: usize,
    pub(crate) extension_scroll: usize,
    pub(crate) focus: FocusArea,
    pub(crate) draft_timing: TimingDescriptor,
    pub(crate) detailed_clipboard: Option<TimingDescriptor>,
    pub(crate) modal_generation: u64,
    pub(crate) detailed_editor: Option<DetailedResolutionEditor>,
    pub(crate) standard_editor: Option<StandardResolutionEditor>,
    pub(crate) vrr_editor: Option<VrrRangeEditor>,
    pub(crate) import_dialog: Option<ImportDialog>,
    pub(crate) details_dialog: Option<DetailsDialog>,
    pub(crate) export_confirm_dialog: Option<ExportConfirmDialog>,
    pub(crate) export_dialog: Option<ExportDialog>,
    pub(crate) pending_export_target: Option<ExportTarget>,
    pub(crate) apply_confirm_dialog: Option<ApplyConfirmDialog>,
    pub(crate) apply_result_dialog: Option<ApplyResultDialog>,
    pub(crate) applying_in_progress: bool,
    pub(crate) quit_armed_during_apply: bool,
    pub(crate) applying_operation: Option<SystemOperation>,
    pub(crate) pending_system_action: Option<PendingSystemAction>,
    pub(crate) install_receiver: Option<mpsc::Receiver<InstallChannelPayload>>,
    pub(crate) status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusArea {
    #[cfg(feature = "tui")]
    Monitor,
    Established,
    Detailed,
    Standard,
    Extension,
    #[cfg(feature = "tui")]
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolutionSection {
    Detailed,
    Standard,
    Extension,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SectionAction {
    Add,
    Edit,
    Delete,
    DeleteAll,
    #[cfg(feature = "tui")]
    Reset,
    #[cfg(feature = "tui")]
    Copy,
    #[cfg(feature = "tui")]
    MoveUp,
    #[cfg(feature = "tui")]
    MoveDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalAction {
    VrrRange,
    #[cfg(feature = "tui")]
    Import,
    #[cfg(feature = "tui")]
    Export,
    SwitchMode,
    VerifyMode,
    Install,
    Uninstall,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingSystemAction {
    Install {
        connector: String,
        exported_bytes: Vec<u8>,
        operation: SystemOperation,
    },
    Uninstall(UninstallPlan),
}

#[derive(Debug, Clone)]
pub(crate) enum SystemExecution {
    Install(InstallPlan),
    Uninstall(UninstallPlan),
}

impl AppState {
    pub fn new(monitors: Vec<Monitor>) -> Self {
        let workspaces: Vec<Option<EdidWorkspace>> = monitors
            .iter()
            .map(|monitor| {
                monitor
                    .edid
                    .as_ref()
                    .and_then(|edid| EdidWorkspace::from_edid(edid).ok())
            })
            .collect();
        let override_statuses = monitors
            .iter()
            .map(|monitor| inspect_connector_override(&monitor.connector))
            .collect();

        let status = if monitors.is_empty() {
            "No DRM connectors found under /sys/class/drm. Run drmcru doctor for details."
                .to_string()
        } else if workspaces.iter().all(Option::is_none) {
            "No readable monitor EDID found. Select a connector or run drmcru doctor for details."
                .to_string()
        } else {
            "Add/Edit timings, switch exposed modes, or install EDID overrides. Press ? for help."
                .to_string()
        };

        let mut app = Self {
            monitors,
            workspaces,
            override_statuses,
            selected_monitor: 0,
            selected_detailed: None,
            selected_standard: None,
            selected_established: None,
            selected_extension: None,
            established_scroll: 0,
            detailed_scroll: 0,
            standard_scroll: 0,
            extension_scroll: 0,
            focus: FocusArea::Detailed,
            draft_timing: fallback_baseline_timing(),
            detailed_clipboard: None,
            modal_generation: 0,
            detailed_editor: None,
            standard_editor: None,
            vrr_editor: None,
            import_dialog: None,
            details_dialog: None,
            export_confirm_dialog: None,
            export_dialog: None,
            pending_export_target: None,
            apply_confirm_dialog: None,
            apply_result_dialog: None,
            applying_in_progress: false,
            quit_armed_during_apply: false,
            applying_operation: None,
            pending_system_action: None,
            install_receiver: None,
            status,
        };
        app.draft_timing = app.default_timing_for_selected_monitor();
        app
    }

    pub(crate) fn selected_monitor(&self) -> Option<&Monitor> {
        self.monitors.get(self.selected_monitor)
    }

    pub(crate) fn modal_open(&self) -> bool {
        self.vrr_editor.is_some()
            || self.detailed_editor.is_some()
            || self.standard_editor.is_some()
            || self.import_dialog.is_some()
            || self.details_dialog.is_some()
            || self.export_confirm_dialog.is_some()
            || self.export_dialog.is_some()
            || self.apply_confirm_dialog.is_some()
            || self.apply_result_dialog.is_some()
            || self.applying_in_progress
    }

    pub(crate) fn clear_modals(&mut self) {
        self.vrr_editor = None;
        self.detailed_editor = None;
        self.standard_editor = None;
        self.import_dialog = None;
        self.details_dialog = None;
        self.export_confirm_dialog = None;
        self.export_dialog = None;
        self.pending_export_target = None;
        self.apply_confirm_dialog = None;
        self.apply_result_dialog = None;
        self.pending_system_action = None;
        self.modal_generation = self.modal_generation.wrapping_add(1);
    }

    pub(crate) fn selected_override_status(&self) -> Option<&InstalledOverrideStatus> {
        self.override_statuses.get(self.selected_monitor)
    }

    pub(crate) fn selected_override_present(&self) -> bool {
        self.selected_override_status()
            .is_some_and(InstalledOverrideStatus::has_any_override)
    }

    pub(crate) fn refresh_override_statuses(&mut self) {
        self.override_statuses = self
            .monitors
            .iter()
            .map(|monitor| inspect_connector_override(&monitor.connector))
            .collect();
    }

    pub(crate) fn selected_edid(&self) -> Option<&EdidData> {
        self.selected_workspace()
            .map(EdidWorkspace::parsed)
            .or_else(|| {
                self.selected_monitor()
                    .and_then(|monitor| monitor.edid.as_ref())
            })
    }

    pub(crate) fn selected_workspace(&self) -> Option<&EdidWorkspace> {
        self.workspaces
            .get(self.selected_monitor)
            .and_then(Option::as_ref)
    }

    pub(crate) fn selected_workspace_mut(&mut self) -> Option<&mut EdidWorkspace> {
        self.workspaces
            .get_mut(self.selected_monitor)
            .and_then(Option::as_mut)
    }

    #[cfg(feature = "gui")]
    pub(crate) fn dirty_monitor_connectors(&self) -> Vec<String> {
        self.monitors
            .iter()
            .zip(&self.workspaces)
            .filter_map(|(monitor, workspace)| {
                workspace
                    .as_ref()
                    .filter(|workspace| workspace.has_unsaved_edits())
                    .map(|_| monitor.connector.clone())
            })
            .collect()
    }

    pub(crate) fn selected_live_mode_label(&self) -> String {
        let Some(hypr) = self
            .selected_monitor()
            .and_then(|monitor| monitor.hyprland.as_ref())
        else {
            return "Live: not reported".to_string();
        };

        let (Some(width), Some(height), Some(refresh)) =
            (hypr.active_width, hypr.active_height, hypr.refresh_hz)
        else {
            return "Live: unknown".to_string();
        };

        format!("Live: {width}x{height}@{refresh:.2}")
    }

    pub(crate) fn working_dtds(&self) -> Vec<LocatedDetailedTiming> {
        self.selected_workspace()
            .and_then(|workspace| workspace.dtds().ok())
            .unwrap_or_default()
    }

    pub(crate) fn working_standard_timings(&self) -> Vec<LocatedStandardTiming> {
        self.selected_workspace()
            .and_then(|workspace| workspace.standard_timings().ok())
            .unwrap_or_default()
    }

    pub(crate) fn working_cta_dtd_slots(&self) -> Vec<CtaDtdSlot> {
        self.selected_workspace()
            .and_then(|workspace| workspace.cta_dtd_slots().ok())
            .unwrap_or_default()
    }

    pub(crate) fn working_extension_rows(&self) -> Vec<ExtensionRow> {
        let video_rows = self
            .selected_edid()
            .into_iter()
            .flat_map(|edid| edid.cta_blocks.iter())
            .flat_map(|cta| {
                cta.data_blocks
                    .iter()
                    .flat_map(|block| block.video_modes.iter())
                    .cloned()
                    .map(|descriptor| ExtensionRow::Video {
                        extension_index: cta.extension_index,
                        descriptor,
                    })
            });
        let dtd_rows = self
            .working_cta_dtd_slots()
            .into_iter()
            .map(ExtensionRow::Dtd);
        let displayid_rows = self
            .selected_edid()
            .into_iter()
            .flat_map(|edid| edid.displayid_blocks.iter())
            .flat_map(|block| block.detailed_timings.iter())
            .cloned()
            .map(ExtensionRow::DisplayIdDtd);

        video_rows.chain(dtd_rows).chain(displayid_rows).collect()
    }

    pub(crate) fn mode_provenance_map(&self) -> BTreeMap<ModeKey, Vec<String>> {
        let mut map: BTreeMap<ModeKey, Vec<String>> = BTreeMap::new();

        if let Some(edid) = self.selected_edid() {
            for (index, timing) in edid.established_timings.iter().enumerate() {
                push_mode_source(
                    &mut map,
                    ModeKey::new(
                        timing.width,
                        timing.height,
                        f64::from(timing.refresh_hz),
                        timing.interlaced,
                    ),
                    format!("Established row {}", index + 1),
                );
            }
        }

        for row in self.working_standard_timings() {
            push_mode_source(
                &mut map,
                ModeKey::new(
                    row.timing.width,
                    row.timing.height,
                    f64::from(row.timing.refresh_hz),
                    false,
                ),
                format!("Standard slot {}", row.slot),
            );
        }

        for row in self.working_dtds() {
            if let Some(key) = ModeKey::from_timing(&row.timing) {
                push_mode_source(&mut map, key, format_location(row.location));
            }
        }

        for row in self.working_extension_rows() {
            match row {
                ExtensionRow::Video {
                    extension_index,
                    descriptor: CtaVideoDescriptor::Known(mode),
                } => push_mode_source(
                    &mut map,
                    ModeKey::new(mode.width, mode.height, mode.refresh_hz(), mode.interlaced),
                    format!("CTA ext {extension_index} VIC {}", mode.vic),
                ),
                ExtensionRow::Dtd(_) => {}
                ExtensionRow::DisplayIdDtd(row) => {
                    if let Some(key) = ModeKey::from_timing(&row.timing) {
                        push_mode_source(
                            &mut map,
                            key,
                            format!(
                                "DisplayID ext {} Type I DTD {}",
                                row.extension_index, row.descriptor_index
                            ),
                        );
                    }
                }
                _ => {}
            }
        }

        map
    }

    pub(crate) fn mode_provenance(&self, key: ModeKey) -> ModeProvenance {
        let sources = self
            .mode_provenance_map()
            .remove(&key)
            .unwrap_or_else(|| vec!["Selected row".to_string()]);
        ModeProvenance { key, sources }
    }

    #[cfg(feature = "tui")]
    pub(crate) fn next_focus(&mut self) {
        self.focus = match self.focus {
            FocusArea::Monitor => FocusArea::Established,
            FocusArea::Established => FocusArea::Detailed,
            FocusArea::Detailed => FocusArea::Standard,
            FocusArea::Standard => FocusArea::Extension,
            FocusArea::Extension => FocusArea::Global,
            FocusArea::Global => FocusArea::Monitor,
        };
    }

    #[cfg(feature = "tui")]
    pub(crate) fn previous_focus(&mut self) {
        self.focus = match self.focus {
            FocusArea::Monitor => FocusArea::Global,
            FocusArea::Established => FocusArea::Monitor,
            FocusArea::Detailed => FocusArea::Established,
            FocusArea::Standard => FocusArea::Detailed,
            FocusArea::Extension => FocusArea::Standard,
            FocusArea::Global => FocusArea::Extension,
        };
    }

    pub(crate) fn move_selection(&mut self, delta: isize) {
        match self.focus {
            #[cfg(feature = "tui")]
            FocusArea::Monitor => self.move_monitor(delta),
            FocusArea::Established => self.move_established(delta),
            FocusArea::Detailed => self.move_detailed(delta),
            FocusArea::Standard => self.move_standard(delta),
            FocusArea::Extension => self.move_extension(delta),
            #[cfg(feature = "tui")]
            _ => {}
        }
    }

    pub(crate) fn select_monitor(&mut self, index: usize) {
        if index >= self.monitors.len() {
            return;
        }
        self.selected_monitor = index;
        self.selected_detailed = None;
        self.selected_standard = None;
        self.selected_established = None;
        self.selected_extension = None;
        self.established_scroll = 0;
        self.detailed_scroll = 0;
        self.standard_scroll = 0;
        self.extension_scroll = 0;
        self.draft_timing = self.default_timing_for_selected_monitor();
    }

    pub(crate) fn default_timing_for_selected_monitor(&self) -> TimingDescriptor {
        let working_dtds = self.working_dtds();
        let displayid_dtds: Vec<TimingDescriptor> = self
            .selected_edid()
            .into_iter()
            .flat_map(|edid| edid.displayid_blocks.iter())
            .flat_map(|block| block.detailed_timings.iter())
            .map(|row| row.timing.clone())
            .collect();

        // 1. Prefer an existing monitor DTD matching the live Hyprland mode so
        //    real blanking, sync polarities, and active refresh rate are preserved.
        let live_mode = self
            .selected_monitor()
            .and_then(|monitor| monitor.hyprland.as_ref())
            .and_then(|hypr| Some((hypr.active_width?, hypr.active_height?, hypr.refresh_hz?)));

        if let Some((live_w, live_h, live_hz)) = live_mode {
            let best_live_match = working_dtds
                .iter()
                .map(|row| &row.timing)
                .chain(displayid_dtds.iter())
                .filter_map(|timing| {
                    let refresh = timing.refresh_hz()?;
                    if u32::from(timing.h_active) == live_w
                        && u32::from(timing.v_active) == live_h
                        && (refresh - live_hz).abs() <= 1.0
                    {
                        Some((timing, timing.interlaced, (refresh - live_hz).abs()))
                    } else {
                        None
                    }
                })
                .min_by(|(_, int_a, diff_a), (_, int_b, diff_b)| {
                    int_a.cmp(int_b).then_with(|| diff_a.total_cmp(diff_b))
                })
                .map(|(timing, _, _)| timing);
            if let Some(timing) = best_live_match {
                return timing.clone();
            }
        }

        // 2. Fall back to the monitor's preferred/native DTD (first working DTD).
        if let Some(first) = working_dtds.first() {
            return first.timing.clone();
        }

        // 3. Fall back to the first DisplayID detailed timing if present.
        if let Some(first) = displayid_dtds.first() {
            return first.clone();
        }

        // 4. Synthesize CVT-RB from the live Hyprland mode if no DTD exists.
        if let Some((live_w, live_h, live_hz)) = live_mode
            && let (Ok(width), Ok(height)) = (u16::try_from(live_w), u16::try_from(live_h))
        {
            if let Ok(timing) = cvt_reduced_blanking(CvtRequest {
                width,
                height,
                refresh_hz: live_hz,
                interlaced: false,
            }) {
                return timing;
            }
            if let Ok(timing) = cvt_reduced_blanking(CvtRequest {
                width,
                height,
                refresh_hz: 60.0,
                interlaced: false,
            }) {
                return timing;
            }
        }

        // 5. Synthesize CVT-RB from the largest advertised Standard or Established timing.
        let standard_candidate = self
            .working_standard_timings()
            .into_iter()
            .map(|row| {
                (
                    row.timing.width,
                    row.timing.height,
                    f64::from(row.timing.refresh_hz),
                )
            })
            .max_by_key(|(w, h, hz)| (u32::from(*w) * u32::from(*h), *hz as u32));
        let established_candidate = self
            .selected_edid()
            .into_iter()
            .flat_map(|edid| edid.established_timings.iter())
            .filter(|timing| !timing.interlaced)
            .map(|timing| (timing.width, timing.height, f64::from(timing.refresh_hz)))
            .max_by_key(|(w, h, hz)| (u32::from(*w) * u32::from(*h), *hz as u32));

        let best_candidate = [standard_candidate, established_candidate]
            .into_iter()
            .flatten()
            .max_by_key(|(w, h, hz)| (u32::from(*w) * u32::from(*h), *hz as u32));

        if let Some((width, height, refresh_hz)) = best_candidate
            && let Ok(timing) = cvt_reduced_blanking(CvtRequest {
                width,
                height,
                refresh_hz,
                interlaced: false,
            })
        {
            return timing;
        }

        // 6. Safe baseline when the connector has neither a readable EDID nor a live mode.
        fallback_baseline_timing()
    }

    #[cfg(feature = "tui")]
    pub(crate) fn move_monitor(&mut self, delta: isize) {
        if self.monitors.is_empty() {
            return;
        }
        let next = wrap_index(self.selected_monitor, self.monitors.len(), delta);
        self.select_monitor(next);
    }

    pub(crate) fn move_established(&mut self, delta: isize) {
        let len = self
            .selected_edid()
            .map(|edid| edid.established_timings.len())
            .unwrap_or_default();
        self.selected_established = next_list_selection(self.selected_established, len, delta);
    }

    pub(crate) fn move_detailed(&mut self, delta: isize) {
        let len = self.working_dtds().len();
        self.selected_detailed = next_list_selection(self.selected_detailed, len, delta);
    }

    pub(crate) fn move_standard(&mut self, delta: isize) {
        let len = self.working_standard_timings().len();
        self.selected_standard = next_list_selection(self.selected_standard, len, delta);
    }

    pub(crate) fn move_extension(&mut self, delta: isize) {
        let len = self.working_extension_rows().len();
        self.selected_extension = next_list_selection(self.selected_extension, len, delta);
    }

    pub(crate) fn activate_focused(&mut self) {
        match self.focus {
            #[cfg(feature = "tui")]
            FocusArea::Monitor => self.move_monitor(1),
            FocusArea::Established => self.open_selected_details(),
            FocusArea::Detailed if self.selected_detailed.is_some() => {
                self.edit_selected_detailed()
            }
            FocusArea::Detailed => self.open_detailed_editor(EditorMode::Add),
            FocusArea::Standard if self.selected_standard.is_some() => {
                self.edit_selected_standard()
            }
            FocusArea::Standard => self.open_standard_editor(StandardEditorMode::Add),
            FocusArea::Extension => self.activate_extension_default(),
            #[cfg(feature = "tui")]
            FocusArea::Global => self.export_selected_monitor(),
        }
    }

    pub(crate) fn activate_section_action(
        &mut self,
        section: ResolutionSection,
        action: SectionAction,
    ) {
        match (section, action) {
            (ResolutionSection::Detailed, SectionAction::Add) => {
                self.open_detailed_editor(EditorMode::Add)
            }
            (ResolutionSection::Detailed, SectionAction::Edit) => self.edit_selected_detailed(),
            (ResolutionSection::Detailed, SectionAction::Delete) => self.delete_selected_detailed(),
            (ResolutionSection::Detailed, SectionAction::DeleteAll) => self.delete_all_detailed(),
            #[cfg(feature = "tui")]
            (ResolutionSection::Detailed, SectionAction::Reset) => {
                self.reset_workspace();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Detailed, SectionAction::Copy) => {
                let _ = self.copy_selected_detailed();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Detailed, SectionAction::MoveUp) => {
                self.move_selected_detailed(MoveDirection::Up);
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Detailed, SectionAction::MoveDown) => {
                self.move_selected_detailed(MoveDirection::Down);
            }
            (ResolutionSection::Standard, SectionAction::Delete) => {
                self.delete_selected_standard();
            }
            (ResolutionSection::Standard, SectionAction::DeleteAll) => {
                self.delete_all_standard();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Standard, SectionAction::Reset) => {
                self.reset_workspace();
            }
            (ResolutionSection::Standard, SectionAction::Add) => {
                self.open_standard_editor(StandardEditorMode::Add);
            }
            (ResolutionSection::Standard, SectionAction::Edit) => {
                self.edit_selected_standard();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Standard, SectionAction::Copy) => {
                self.status =
                    "Copy currently targets detailed timings; use detailed rows for full timing clones."
                        .to_string();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Standard, SectionAction::MoveUp | SectionAction::MoveDown) => {
                self.status =
                    "Standard timing reordering is not needed; slots stay fixed.".to_string();
            }
            (ResolutionSection::Extension, SectionAction::Add) => {
                self.open_extension_add_editor();
            }
            (ResolutionSection::Extension, SectionAction::Edit) => {
                self.edit_selected_extension_dtd();
            }
            (ResolutionSection::Extension, SectionAction::Delete) => {
                self.delete_selected_extension_dtd();
            }
            (ResolutionSection::Extension, SectionAction::DeleteAll) => {
                self.delete_all_extension_dtds();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Extension, SectionAction::Reset) => {
                self.reset_workspace();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Extension, SectionAction::Copy) => {
                let _ = self.copy_selected_extension_dtd();
            }
            #[cfg(feature = "tui")]
            (ResolutionSection::Extension, SectionAction::MoveUp | SectionAction::MoveDown) => {
                self.status =
                    "CTA DTD slots are fixed by EDID location; use Detailed rows for global reordering."
                        .to_string();
            }
        }
    }

    pub(crate) fn activate_global_action(&mut self, action: GlobalAction) {
        match action {
            GlobalAction::VrrRange => self.open_vrr_editor(),
            #[cfg(feature = "tui")]
            GlobalAction::Import => self.open_import_dialog(),
            #[cfg(feature = "tui")]
            GlobalAction::Export => self.export_selected_monitor(),
            GlobalAction::SwitchMode => self.switch_selected_monitor_mode(),
            GlobalAction::VerifyMode => self.verify_selected_monitor_mode(),
            GlobalAction::Install => self.apply_selected_monitor(),
            GlobalAction::Uninstall => self.uninstall_selected_monitor(),
        }
    }

    pub(crate) fn activate_modal_button(&mut self, button: ModalButton) {
        if self.vrr_editor.is_some() {
            match button {
                ModalButton::Ok => self.apply_vrr_editor(),
                ModalButton::Cancel => self.vrr_editor = None,
            }
            return;
        }
        if self.import_dialog.is_some() {
            match button {
                ModalButton::Ok => self.apply_import_dialog(),
                ModalButton::Cancel => {
                    self.import_dialog = None;
                    self.status = "Import cancelled.".to_string();
                }
            }
            return;
        }

        if self.standard_editor.is_some() {
            match button {
                ModalButton::Ok => self.apply_standard_editor(),
                ModalButton::Cancel => {
                    self.standard_editor = None;
                    self.status = "Standard resolution edit cancelled.".to_string();
                }
            }
            return;
        }

        if self.export_confirm_dialog.is_some() {
            match button {
                ModalButton::Ok => {
                    self.export_confirm_dialog = None;
                    self.export_selected_monitor_unchecked();
                }
                ModalButton::Cancel => {
                    self.export_confirm_dialog = None;
                    self.pending_export_target = None;
                    self.status = "Export cancelled after validation warnings.".to_string();
                }
            }
            return;
        }

        if self.export_dialog.is_some() {
            let _ = button;
            self.export_dialog = None;
            self.status = "Export summary closed.".to_string();
            return;
        }

        if self.details_dialog.is_some() {
            let _ = button;
            self.details_dialog = None;
            self.status = "Details closed.".to_string();
            return;
        }

        if self.apply_confirm_dialog.is_some() {
            match button {
                ModalButton::Ok => self.confirm_apply(),
                ModalButton::Cancel => self.cancel_apply(),
            }
            return;
        }

        if self.apply_result_dialog.is_some() {
            let _ = button;
            self.dismiss_apply_result();
            return;
        }

        match button {
            ModalButton::Ok => self.apply_detailed_editor(),
            ModalButton::Cancel => {
                self.detailed_editor = None;
                self.status = "Detailed resolution edit cancelled.".to_string();
            }
        }
    }
}

fn fallback_baseline_timing() -> TimingDescriptor {
    cvt_reduced_blanking(CvtRequest {
        width: 1920,
        height: 1080,
        refresh_hz: 60.0,
        interlaced: false,
    })
    .expect("CVT-RB timing for 1920x1080@60 is valid")
}

pub(crate) fn wrap_index(current: usize, len: usize, delta: isize) -> usize {
    if len == 0 {
        return 0;
    }
    (current as isize + delta).rem_euclid(len as isize) as usize
}

pub(crate) fn next_list_selection(
    current: Option<usize>,
    len: usize,
    delta: isize,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match current {
        Some(current) => wrap_index(current, len, delta),
        None if delta < 0 => len - 1,
        None => 0,
    })
}

fn inspect_connector_override(connector: &str) -> InstalledOverrideStatus {
    let edid_file_name = custom_edid_file_name(connector);
    let plan = UninstallPlan {
        connector: connector.to_string(),
        kernel_parameter: format!("drm.edid_firmware={connector}:edid/{edid_file_name}"),
        edid_file_name,
    };
    install::inspect_installed_override(&plan)
}

#[cfg(test)]
mod tests;
#[cfg(all(test, feature = "tui"))]
pub(crate) use tests::test_helpers;
