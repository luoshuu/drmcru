pub(crate) mod actions;
pub(crate) mod editors;
pub(crate) mod provenance;

use crate::edid::{CtaDtdSlot, LocatedDetailedTiming, LocatedStandardTiming};
use crate::export::custom_edid_file_name;
use crate::install::{
    self, InstallError, InstallPlan, InstallReport, InstalledOverrideStatus, UninstallPlan,
};
use crate::models::{CtaVideoDescriptor, EdidData, Monitor, TimingDescriptor};
use crate::timings::{CvtRequest, cvt_reduced_blanking};
use crate::workspace::{EdidWorkspace, MoveDirection, format_location};
use editors::{
    ApplyConfirmDialog, ApplyResultDialog, DetailedResolutionEditor, DetailsDialog, EditorMode,
    ExportConfirmDialog, ExportDialog, ImportDialog, ModalButton, StandardEditorMode,
    StandardResolutionEditor, SystemOperation, VrrRangeEditor,
};
pub(crate) use provenance::{ExtensionRow, ModeKey, ModeProvenance, push_mode_source};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc;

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
    pub(crate) detailed_editor: Option<DetailedResolutionEditor>,
    pub(crate) standard_editor: Option<StandardResolutionEditor>,
    pub(crate) vrr_editor: Option<VrrRangeEditor>,
    pub(crate) import_dialog: Option<ImportDialog>,
    pub(crate) details_dialog: Option<DetailsDialog>,
    pub(crate) export_confirm_dialog: Option<ExportConfirmDialog>,
    pub(crate) export_dialog: Option<ExportDialog>,
    pub(crate) pending_export_dir: Option<PathBuf>,
    pub(crate) apply_confirm_dialog: Option<ApplyConfirmDialog>,
    pub(crate) apply_result_dialog: Option<ApplyResultDialog>,
    pub(crate) applying_in_progress: bool,
    pub(crate) quit_armed_during_apply: bool,
    pub(crate) applying_operation: Option<SystemOperation>,
    pub(crate) pending_system_action: Option<PendingSystemAction>,
    pub(crate) install_receiver:
        Option<mpsc::Receiver<(SystemOperation, Result<InstallReport, InstallError>)>>,
    pub(crate) status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusArea {
    Monitor,
    Established,
    Detailed,
    Standard,
    Extension,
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
    Reset,
    Copy,
    MoveUp,
    MoveDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalAction {
    VrrRange,
    Import,
    Export,
    SwitchMode,
    VerifyMode,
    Install,
    Uninstall,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingSystemAction {
    Install {
        monitor: Box<Monitor>,
        workspace: Box<EdidWorkspace>,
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
            detailed_editor: None,
            standard_editor: None,
            vrr_editor: None,
            import_dialog: None,
            details_dialog: None,
            export_confirm_dialog: None,
            export_dialog: None,
            pending_export_dir: None,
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
                    .filter(|workspace| workspace.has_changes())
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
            FocusArea::Monitor => self.move_monitor(delta),
            FocusArea::Established => self.move_established(delta),
            FocusArea::Detailed => self.move_detailed(delta),
            FocusArea::Standard => self.move_standard(delta),
            FocusArea::Extension => self.move_extension(delta),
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
                        Some((timing, (refresh - live_hz).abs()))
                    } else {
                        None
                    }
                })
                .min_by(|(_, diff_a), (_, diff_b)| diff_a.total_cmp(diff_b))
                .map(|(timing, _)| timing);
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

        if let Some((width, height, refresh_hz)) = standard_candidate.or(established_candidate)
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
            (ResolutionSection::Detailed, SectionAction::Reset) => {
                self.reset_workspace();
            }
            (ResolutionSection::Detailed, SectionAction::Copy) => self.copy_selected_detailed(),
            (ResolutionSection::Detailed, SectionAction::MoveUp) => {
                self.move_selected_detailed(MoveDirection::Up);
            }
            (ResolutionSection::Detailed, SectionAction::MoveDown) => {
                self.move_selected_detailed(MoveDirection::Down);
            }
            (ResolutionSection::Standard, SectionAction::Delete) => {
                self.delete_selected_standard();
            }
            (ResolutionSection::Standard, SectionAction::DeleteAll) => {
                self.delete_all_standard();
            }
            (ResolutionSection::Standard, SectionAction::Reset) => {
                self.reset_workspace();
            }
            (ResolutionSection::Standard, SectionAction::Add) => {
                self.open_standard_editor(StandardEditorMode::Add);
            }
            (ResolutionSection::Standard, SectionAction::Edit) => {
                self.edit_selected_standard();
            }
            (ResolutionSection::Standard, SectionAction::Copy) => {
                self.status =
                    "Copy currently targets detailed timings; use detailed rows for full timing clones."
                        .to_string();
            }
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
            (ResolutionSection::Extension, SectionAction::Reset) => {
                self.reset_workspace();
            }
            (ResolutionSection::Extension, SectionAction::Copy) => {
                self.copy_selected_extension_dtd();
            }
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
            GlobalAction::Import => self.open_import_dialog(),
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
                    self.pending_export_dir = None;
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

#[cfg(test)]
mod tests {
    use super::test_helpers::{monitor_with_cta_dtd, repair_checksum, timing};
    use super::*;
    use crate::edid::{DtdLocation, parse_edid};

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
        let dir = TempDir(
            std::env::temp_dir().join(format!("drmcru-import-{}-{nonce}", std::process::id())),
        );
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
        tx.send((SystemOperation::Install, Err(InstallError::Cancelled)))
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
        let modeline = "Modeline \"1920x1080_144\" 325.08 1920 1968 2000 2080 1080 1083 1088 1122 +hsync -vsync";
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
}
