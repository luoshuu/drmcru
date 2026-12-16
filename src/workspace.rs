use crate::edid::{
    CtaDtdSlot, DtdLocation, EdidError, EdidSlotSummary, LocatedStandardTiming,
    block_checksum_valid, clear_detailed_timing_stereo, cta_dtd_slots, delete_detailed_timing,
    delete_standard_timing, detailed_timing_locations, insert_cta_detailed_timing,
    insert_detailed_timing, insert_standard_timing, parse_edid, patch_detailed_timing,
    patch_standard_timing, slot_summary, standard_timing_locations, swap_detailed_timings,
};
use crate::models::{EdidData, StandardTiming, TimingDescriptor};
use std::collections::VecDeque;
use std::path::Path;
use thiserror::Error;

const MAX_UNDO_HISTORY: usize = 64;

#[derive(Debug, Clone)]
struct WorkspaceSnapshot {
    raw: Vec<u8>,
    operations: Vec<WorkspaceOperation>,
}

#[derive(Debug, Clone)]
pub struct EdidWorkspace {
    original_raw: Vec<u8>,
    last_persisted_export_bytes: Vec<u8>,
    working: EdidData,
    operations: Vec<WorkspaceOperation>,
    undo_stack: VecDeque<WorkspaceSnapshot>,
    redo_stack: VecDeque<WorkspaceSnapshot>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WorkspaceOperation {
    SetVrrRange {
        range: crate::edid::VrrRange,
    },
    AddDtd {
        location: DtdLocation,
        timing: TimingDescriptor,
    },
    ReplaceDtd {
        location: DtdLocation,
        timing: TimingDescriptor,
    },
    DeleteDtd {
        location: DtdLocation,
    },
    DeleteStandardTiming {
        slot: usize,
    },
    AddStandardTiming {
        slot: usize,
        timing: StandardTiming,
    },
    ReplaceStandardTiming {
        slot: usize,
        timing: StandardTiming,
    },
    ReorderDtd {
        from: DtdLocation,
        to: DtdLocation,
    },
    Reset,
    ImportEdid {
        source: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub message: String,
}

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("failed to parse EDID: {0}")]
    Edid(#[from] EdidError),
    #[error("no original monitor EDID to reset to")]
    NoOriginalEdid,
}

impl EdidWorkspace {
    pub fn new(raw: Vec<u8>) -> Result<Self, WorkspaceError> {
        let working = parse_edid(raw.clone())?;
        let mut last_persisted_export_bytes = working.raw.clone();
        clear_detailed_timing_stereo(&mut last_persisted_export_bytes);
        Ok(Self {
            original_raw: raw,
            last_persisted_export_bytes,
            working,
            operations: Vec::new(),
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        })
    }

    pub fn from_edid(edid: &EdidData) -> Result<Self, WorkspaceError> {
        Self::new(edid.raw.clone())
    }

    pub fn imported(raw: Vec<u8>, source: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let working = parse_edid(raw)?;
        Ok(Self {
            original_raw: Vec::new(),
            last_persisted_export_bytes: Vec::new(),
            working,
            operations: vec![WorkspaceOperation::ImportEdid {
                source: source.as_ref().display().to_string(),
            }],
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        })
    }

    pub fn parsed(&self) -> &EdidData {
        &self.working
    }

    pub fn mark_persisted(&mut self) {
        self.last_persisted_export_bytes = self.export_bytes();
    }

    #[cfg(any(feature = "gui", test))]
    pub fn has_unsaved_edits(&self) -> bool {
        self.export_bytes() != self.last_persisted_export_bytes
    }

    #[cfg(any(feature = "gui", test))]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    #[cfg(any(feature = "gui", test))]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> Result<bool, WorkspaceError> {
        self.step_history(false)
    }

    pub fn redo(&mut self) -> Result<bool, WorkspaceError> {
        self.step_history(true)
    }

    fn step_history(&mut self, forward: bool) -> Result<bool, WorkspaceError> {
        let target = if forward {
            self.redo_stack.pop_back()
        } else {
            self.undo_stack.pop_back()
        };
        let Some(snapshot) = target else {
            return Ok(false);
        };
        let current = WorkspaceSnapshot {
            raw: self.working.raw.clone(),
            operations: self.operations.clone(),
        };
        let parsed = parse_edid(snapshot.raw)?;
        if forward {
            self.undo_stack.push_back(current);
        } else {
            self.redo_stack.push_back(current);
        }
        self.working = parsed;
        self.operations = snapshot.operations;
        Ok(true)
    }

    fn push_undo_snapshot(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_HISTORY {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(WorkspaceSnapshot {
            raw: self.working.raw.clone(),
            operations: self.operations.clone(),
        });
        self.redo_stack.clear();
    }

    fn commit_raw(
        &mut self,
        raw: Vec<u8>,
        op: WorkspaceOperation,
        replace_ops: bool,
    ) -> Result<bool, WorkspaceError> {
        let parsed = parse_edid(raw)?;
        if parsed.raw == self.working.raw && !replace_ops {
            return Ok(false);
        }
        if replace_ops && parsed.raw == self.working.raw {
            return Ok(false);
        }
        self.push_undo_snapshot();
        self.working = parsed;
        if replace_ops {
            self.operations.clear();
        }
        self.operations.push(op);
        Ok(true)
    }

    pub fn set_vrr_range(&mut self, range: crate::edid::VrrRange) -> Result<(), WorkspaceError> {
        let raw = crate::edid::patch_vrr_range(&self.working.raw, range)?;
        let _ = self.commit_raw(raw, WorkspaceOperation::SetVrrRange { range }, false)?;
        Ok(())
    }

    pub fn has_changes(&self) -> bool {
        self.original_raw != self.export_bytes()
    }

    pub fn add_dtd(&mut self, timing: TimingDescriptor) -> Result<DtdLocation, WorkspaceError> {
        let (raw, location) = insert_detailed_timing(&self.working.raw, &timing)?;
        let _ = self.commit_raw(raw, WorkspaceOperation::AddDtd { location, timing }, false)?;
        Ok(location)
    }

    pub fn add_cta_dtd(
        &mut self,
        extension_index: u8,
        timing: TimingDescriptor,
    ) -> Result<DtdLocation, WorkspaceError> {
        let (raw, location) =
            insert_cta_detailed_timing(&self.working.raw, extension_index, &timing)?;
        let _ = self.commit_raw(raw, WorkspaceOperation::AddDtd { location, timing }, false)?;
        Ok(location)
    }

    pub fn replace_dtd(
        &mut self,
        location: DtdLocation,
        timing: TimingDescriptor,
    ) -> Result<(), WorkspaceError> {
        let raw = patch_detailed_timing(&self.working.raw, location, &timing)?;
        let _ = self.commit_raw(
            raw,
            WorkspaceOperation::ReplaceDtd { location, timing },
            false,
        )?;
        Ok(())
    }

    pub fn delete_dtd(&mut self, location: DtdLocation) -> Result<(), WorkspaceError> {
        let raw = delete_detailed_timing(&self.working.raw, location)?;
        let _ = self.commit_raw(raw, WorkspaceOperation::DeleteDtd { location }, false)?;
        Ok(())
    }

    pub fn delete_all_dtds(&mut self) -> Result<usize, WorkspaceError> {
        let locations: Vec<DtdLocation> =
            self.dtds()?.into_iter().map(|row| row.location).collect();
        if locations.is_empty() {
            return Ok(0);
        }
        let mut raw = self.working.raw.clone();
        let mut ops = Vec::with_capacity(locations.len());
        for location in locations.into_iter().rev() {
            raw = delete_detailed_timing(&raw, location)?;
            ops.push(WorkspaceOperation::DeleteDtd { location });
        }
        let parsed = parse_edid(raw)?;
        let count = ops.len();
        self.push_undo_snapshot();
        self.working = parsed;
        self.operations.extend(ops);
        Ok(count)
    }

    pub fn delete_all_cta_dtds(&mut self) -> Result<usize, WorkspaceError> {
        let locations: Vec<DtdLocation> = self
            .cta_dtd_slots()?
            .into_iter()
            .filter(|slot| slot.timing.is_some())
            .map(|slot| DtdLocation::Cta {
                extension_index: slot.extension_index,
                slot: slot.slot,
            })
            .collect();
        if locations.is_empty() {
            return Ok(0);
        }
        let mut raw = self.working.raw.clone();
        let mut ops = Vec::with_capacity(locations.len());
        for location in locations.into_iter().rev() {
            raw = delete_detailed_timing(&raw, location)?;
            ops.push(WorkspaceOperation::DeleteDtd { location });
        }
        let parsed = parse_edid(raw)?;
        let count = ops.len();
        self.push_undo_snapshot();
        self.working = parsed;
        self.operations.extend(ops);
        Ok(count)
    }

    pub fn delete_standard_timing(&mut self, slot: usize) -> Result<(), WorkspaceError> {
        let raw = delete_standard_timing(&self.working.raw, slot)?;
        let _ = self.commit_raw(
            raw,
            WorkspaceOperation::DeleteStandardTiming { slot },
            false,
        )?;
        Ok(())
    }

    pub fn delete_all_standard_timings(&mut self) -> Result<usize, WorkspaceError> {
        let slots: Vec<usize> = self
            .standard_timings()?
            .into_iter()
            .map(|row| row.slot)
            .collect();
        if slots.is_empty() {
            return Ok(0);
        }
        let mut raw = self.working.raw.clone();
        let mut ops = Vec::with_capacity(slots.len());
        for slot in slots {
            raw = delete_standard_timing(&raw, slot)?;
            ops.push(WorkspaceOperation::DeleteStandardTiming { slot });
        }
        let parsed = parse_edid(raw)?;
        let count = ops.len();
        self.push_undo_snapshot();
        self.working = parsed;
        self.operations.extend(ops);
        Ok(count)
    }

    pub fn add_standard_timing(&mut self, timing: StandardTiming) -> Result<usize, WorkspaceError> {
        let (raw, slot) = insert_standard_timing(&self.working.raw, &timing)?;
        let _ = self.commit_raw(
            raw,
            WorkspaceOperation::AddStandardTiming { slot, timing },
            false,
        )?;
        Ok(slot)
    }

    pub fn replace_standard_timing(
        &mut self,
        slot: usize,
        timing: StandardTiming,
    ) -> Result<(), WorkspaceError> {
        let raw = patch_standard_timing(&self.working.raw, slot, &timing)?;
        let _ = self.commit_raw(
            raw,
            WorkspaceOperation::ReplaceStandardTiming { slot, timing },
            false,
        )?;
        Ok(())
    }

    #[cfg(any(feature = "tui", test))]
    pub fn move_dtd(
        &mut self,
        index: usize,
        direction: MoveDirection,
    ) -> Result<usize, WorkspaceError> {
        let dtds = self.dtds()?;
        if dtds.is_empty() {
            return Ok(index);
        }
        if index >= dtds.len() {
            return Ok(dtds.len() - 1);
        }

        let Some(target_index) = direction.target_index(index, dtds.len()) else {
            return Ok(index);
        };

        self.reorder_dtd(index, target_index)
    }

    pub fn reorder_dtd(
        &mut self,
        from_index: usize,
        to_index: usize,
    ) -> Result<usize, WorkspaceError> {
        let dtds = self.dtds()?;
        if dtds.is_empty() {
            return Ok(from_index);
        }
        if from_index >= dtds.len() {
            return Ok(dtds.len() - 1);
        }
        let target_index = to_index.min(dtds.len() - 1);
        if from_index == target_index {
            return Ok(target_index);
        }

        let mut raw = self.working.raw.clone();
        if from_index < target_index {
            for pos in from_index..target_index {
                raw = swap_detailed_timings(&raw, dtds[pos].location, dtds[pos + 1].location)?;
            }
        } else {
            for pos in (target_index..from_index).rev() {
                raw = swap_detailed_timings(&raw, dtds[pos + 1].location, dtds[pos].location)?;
            }
        }

        let from = dtds[from_index].location;
        let to = dtds[target_index].location;
        let _ = self.commit_raw(raw, WorkspaceOperation::ReorderDtd { from, to }, false)?;
        Ok(target_index)
    }

    pub fn reset(&mut self) -> Result<(), WorkspaceError> {
        if self.original_raw.is_empty() {
            return Err(WorkspaceError::NoOriginalEdid);
        }
        let _ = self.commit_raw(self.original_raw.clone(), WorkspaceOperation::Reset, true)?;
        Ok(())
    }

    pub fn import_working_raw(
        &mut self,
        raw: Vec<u8>,
        source: impl AsRef<Path>,
    ) -> Result<(), WorkspaceError> {
        // Earlier edits applied to the replaced EDID no longer describe it.
        let _ = self.commit_raw(
            raw,
            WorkspaceOperation::ImportEdid {
                source: source.as_ref().display().to_string(),
            },
            true,
        )?;
        Ok(())
    }

    pub fn dtds(&self) -> Result<Vec<crate::edid::LocatedDetailedTiming>, WorkspaceError> {
        detailed_timing_locations(&self.working.raw).map_err(WorkspaceError::Edid)
    }

    pub fn standard_timings(&self) -> Result<Vec<LocatedStandardTiming>, WorkspaceError> {
        standard_timing_locations(&self.working.raw).map_err(WorkspaceError::Edid)
    }

    pub fn cta_dtd_slots(&self) -> Result<Vec<CtaDtdSlot>, WorkspaceError> {
        cta_dtd_slots(&self.working.raw).map_err(WorkspaceError::Edid)
    }

    pub fn slot_summary(&self) -> Result<EdidSlotSummary, WorkspaceError> {
        slot_summary(&self.working.raw).map_err(WorkspaceError::Edid)
    }

    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        issues.extend(
            crate::edid::cta_layout_issues(&self.working.raw)
                .into_iter()
                .map(|message| ValidationIssue { message }),
        );
        let expected_len = (usize::from(self.working.extension_blocks) + 1) * 128;
        if self.working.raw.len() != expected_len {
            issues.push(ValidationIssue {
                message: format!(
                    "EDID length is {} bytes but its extension count requires {expected_len}",
                    self.working.raw.len()
                ),
            });
        }

        for (index, block) in self.working.raw.as_chunks::<128>().0.iter().enumerate() {
            if !block_checksum_valid(block) {
                issues.push(ValidationIssue {
                    message: if index == 0 {
                        "base EDID checksum is invalid".to_string()
                    } else {
                        format!("EDID extension {index} checksum is invalid")
                    },
                });
            }
        }

        issues
    }

    pub fn diff_summary(&self) -> Vec<String> {
        let mut exported = self.working.raw.clone();
        let cleared = clear_detailed_timing_stereo(&mut exported);
        if self.original_raw == exported {
            return vec!["No EDID byte changes.".to_string()];
        }

        let changed_bytes = self
            .original_raw
            .iter()
            .zip(exported.iter())
            .filter(|(original, working)| original != working)
            .count()
            + self.original_raw.len().abs_diff(exported.len());

        let mut summary = vec![format!("{changed_bytes} EDID bytes changed.")];
        if cleared > 0 {
            summary.push(format!(
                "Clear stereo flags from {cleared} detailed timings on export"
            ));
        }
        for operation in &self.operations {
            summary.push(match operation {
                WorkspaceOperation::SetVrrRange { range } => {
                    format!("Set VRR range to {}–{} Hz", range.min_hz, range.max_hz)
                }
                WorkspaceOperation::AddDtd { location, timing } => {
                    format!(
                        "Added {} at {}",
                        timing.hyprland_mode(),
                        format_location(*location)
                    )
                }
                WorkspaceOperation::ReplaceDtd { location, timing } => {
                    format!(
                        "Replaced {} with {}",
                        format_location(*location),
                        timing.hyprland_mode()
                    )
                }
                WorkspaceOperation::DeleteDtd { location } => {
                    format!("Deleted DTD at {}", format_location(*location))
                }
                WorkspaceOperation::DeleteStandardTiming { slot } => {
                    format!("Deleted standard timing slot {slot}")
                }
                WorkspaceOperation::AddStandardTiming { slot, timing } => {
                    format!(
                        "Added standard timing slot {slot}: {}x{} @ {} Hz",
                        timing.width, timing.height, timing.refresh_hz
                    )
                }
                WorkspaceOperation::ReplaceStandardTiming { slot, timing } => {
                    format!(
                        "Replaced standard timing slot {slot} with {}x{} @ {} Hz",
                        timing.width, timing.height, timing.refresh_hz
                    )
                }
                WorkspaceOperation::ReorderDtd { from, to } => {
                    format!(
                        "Moved DTD from {} to {}",
                        format_location(*from),
                        format_location(*to)
                    )
                }
                WorkspaceOperation::Reset => "Reset working EDID to original bytes".to_string(),
                WorkspaceOperation::ImportEdid { source } => {
                    format!("Imported EDID from {source}")
                }
            });
        }

        summary
    }

    pub fn export_bytes(&self) -> Vec<u8> {
        let mut raw = self.working.raw.clone();
        clear_detailed_timing_stereo(&mut raw);
        raw
    }
}

#[cfg(any(feature = "tui", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
}

#[cfg(any(feature = "tui", test))]
impl MoveDirection {
    fn target_index(self, index: usize, len: usize) -> Option<usize> {
        match self {
            Self::Up => index.checked_sub(1),
            Self::Down => (index + 1 < len).then_some(index + 1),
        }
    }
}

pub fn format_location(location: DtdLocation) -> String {
    match location {
        DtdLocation::Base { slot } => format!("base DTD slot {slot}"),
        DtdLocation::Cta {
            extension_index,
            slot,
        } => format!("CTA-861 extension {extension_index} DTD slot {slot}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::{block_checksum_valid, patch_base_detailed_timing};
    use crate::models::StandardTimingAspect;

    const HEADER: [u8; 8] = [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00];

    fn sample_timing() -> TimingDescriptor {
        TimingDescriptor {
            pixel_clock_khz: 138_500,
            h_active: 1920,
            h_blanking: 160,
            h_front_porch: 48,
            h_sync_width: 32,
            h_back_porch: 80,
            v_active: 1080,
            v_blanking: 31,
            v_front_porch: 3,
            v_sync_width: 5,
            v_back_porch: 23,
            h_sync_positive: true,
            v_sync_positive: false,
            interlaced: false,
        }
    }

    #[test]
    fn reordering_moves_complete_descriptors_including_sync_and_size() {
        let mut raw = minimal_base_edid(0);
        raw = patch_base_detailed_timing(&raw, 0, &sample_timing()).unwrap();
        raw = patch_base_detailed_timing(&raw, 1, &alternate_timing()).unwrap();
        raw[54 + 12..54 + 18].copy_from_slice(&[1, 2, 3, 4, 5, 0x10]);
        raw[72 + 12..72 + 18].copy_from_slice(&[6, 7, 8, 9, 10, 0x1e]);
        let first = raw[54..72].to_vec();
        let second = raw[72..90].to_vec();
        let mut workspace = EdidWorkspace::new(raw).unwrap();
        workspace.move_dtd(0, MoveDirection::Down).unwrap();
        assert_eq!(&workspace.export_bytes()[54..72], second);
        assert_eq!(&workspace.export_bytes()[72..90], first);
        assert!(workspace.validate().is_empty());
    }

    fn alternate_timing() -> TimingDescriptor {
        TimingDescriptor {
            pixel_clock_khz: 241_500,
            h_active: 2560,
            h_blanking: 160,
            h_front_porch: 48,
            h_sync_width: 32,
            h_back_porch: 80,
            v_active: 1440,
            v_blanking: 41,
            v_front_porch: 3,
            v_sync_width: 5,
            v_back_porch: 33,
            h_sync_positive: true,
            v_sync_positive: false,
            interlaced: false,
        }
    }

    fn minimal_base_edid(extension_blocks: u8) -> Vec<u8> {
        let mut edid = vec![0u8; 128];
        edid[..8].copy_from_slice(&HEADER);
        edid[8] = 0x04;
        edid[9] = 0x6d;
        edid[38..54].fill(0x01);
        edid[126] = extension_blocks;
        repair_checksum(&mut edid);
        edid
    }

    fn cta_extension() -> Vec<u8> {
        let mut cta = vec![0u8; 128];
        cta[0] = 0x02;
        cta[1] = 3;
        cta[2] = 4;
        repair_checksum(&mut cta);
        cta
    }

    fn repair_checksum(block: &mut [u8]) {
        let last = block.len() - 1;
        block[last] = 0;
        let sum = block[..last]
            .iter()
            .fold(0u8, |acc, byte| acc.wrapping_add(*byte));
        block[last] = 0u8.wrapping_sub(sum);
    }

    #[test]
    fn add_dtd_tracks_location_and_diff() {
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        let location = workspace.add_dtd(sample_timing()).expect("add DTD");

        assert_eq!(location, DtdLocation::Base { slot: 0 });
        assert_eq!(workspace.operations.len(), 1);
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("Added"))
        );
        assert!(workspace.validate().is_empty());
    }

    #[test]
    fn stereo_only_override_is_pending_and_leaves_the_source_edid_untouched() {
        let mut raw =
            patch_base_detailed_timing(&minimal_base_edid(0), 0, &sample_timing()).unwrap();
        raw[71] |= 0x61;
        repair_checksum(&mut raw);
        let workspace = EdidWorkspace::new(raw.clone()).unwrap();
        assert!(workspace.has_changes());
        assert_eq!(workspace.parsed().raw, raw);
        assert_eq!(workspace.export_bytes()[71] & 0x61, 0);
        assert!(block_checksum_valid(&workspace.export_bytes()));
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("stereo flags"))
        );
    }

    #[test]
    fn non_stereo_bit_zero_is_not_a_pending_override() {
        for flags in [0x19, 0x1b] {
            let mut raw =
                patch_base_detailed_timing(&minimal_base_edid(0), 0, &sample_timing()).unwrap();
            raw[71] = flags;
            repair_checksum(&mut raw);
            let workspace = EdidWorkspace::new(raw.clone()).unwrap();

            assert!(!workspace.has_changes());
            assert_eq!(workspace.export_bytes(), raw);
            assert_eq!(workspace.diff_summary(), vec!["No EDID byte changes."]);
        }
    }

    #[test]
    fn range_changes_export_with_a_valid_checksum_and_can_be_reset() {
        let mut raw = minimal_base_edid(0);
        raw[18] = 1;
        raw[19] = 4;
        raw[24] = 1;
        raw[54..72].copy_from_slice(&[
            0, 0, 0, 0xfd, 0, 24, 120, 30, 200, 60, 1, 10, 0, 0, 0, 0, 0, 0,
        ]);
        repair_checksum(&mut raw);
        let mut workspace = EdidWorkspace::new(raw.clone()).unwrap();
        workspace
            .set_vrr_range(crate::edid::VrrRange {
                min_hz: 40,
                max_hz: 120,
            })
            .unwrap();
        assert!(workspace.has_changes());
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("40–120 Hz"))
        );
        assert!(block_checksum_valid(&workspace.export_bytes()));
        assert_eq!(workspace.export_bytes()[59], 40);
        workspace.reset().unwrap();
        assert_eq!(workspace.export_bytes(), raw);
        assert!(!workspace.has_changes());
    }

    #[test]
    fn unchanged_valid_workspace_has_no_validation_issues() {
        let workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");

        assert!(workspace.validate().is_empty());
    }

    #[test]
    fn validation_checks_extension_count_and_every_block_checksum() {
        let mut truncated = minimal_base_edid(1);
        let workspace = EdidWorkspace::new(truncated.clone()).expect("workspace");
        assert!(
            workspace
                .validate()
                .iter()
                .any(|issue| issue.message.contains("length"))
        );

        truncated[126] = 0;
        repair_checksum(&mut truncated);
        let mut raw = truncated;
        let mut unknown = vec![0u8; 128];
        unknown[0] = 0x70;
        unknown[10] = 1;
        raw[126] = 1;
        repair_checksum(&mut raw[..128]);
        raw.extend(unknown);
        let workspace = EdidWorkspace::new(raw).expect("workspace");
        assert!(
            workspace
                .validate()
                .iter()
                .any(|issue| issue.message.contains("extension 1 checksum"))
        );
    }

    #[test]
    fn add_cta_dtd_targets_extension_slots() {
        let mut edid = minimal_base_edid(1);
        edid.extend(cta_extension());
        let mut workspace = EdidWorkspace::new(edid).expect("workspace");

        let location = workspace
            .add_cta_dtd(1, sample_timing())
            .expect("add CTA DTD");

        assert_eq!(
            location,
            DtdLocation::Cta {
                extension_index: 1,
                slot: 0
            }
        );
        assert!(block_checksum_valid(&workspace.export_bytes()[128..256]));
        let slots = workspace.cta_dtd_slots().expect("CTA DTD slots");
        assert!(slots[0].timing.is_some());
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("CTA-861 extension 1 DTD slot 0"))
        );
    }

    #[test]
    fn add_cta_dtd_packs_contiguously_and_passes_validation() {
        let mut edid = minimal_base_edid(1);
        edid.extend(cta_extension());
        let mut workspace = EdidWorkspace::new(edid).expect("workspace");

        let first = workspace
            .add_cta_dtd(1, sample_timing())
            .expect("add first CTA DTD");
        let second = workspace
            .add_cta_dtd(1, alternate_timing())
            .expect("add second CTA DTD");

        assert_eq!(
            first,
            DtdLocation::Cta {
                extension_index: 1,
                slot: 0
            }
        );
        assert_eq!(
            second,
            DtdLocation::Cta {
                extension_index: 1,
                slot: 1
            }
        );
        assert!(workspace.validate().is_empty());
    }

    #[test]
    fn imported_workspace_without_original_reports_no_original_on_reset() {
        let mut workspace =
            EdidWorkspace::imported(minimal_base_edid(0), "/tmp/imported.bin").unwrap();
        assert!(matches!(
            workspace.reset(),
            Err(WorkspaceError::NoOriginalEdid)
        ));
    }

    #[test]
    fn replace_and_delete_dtd_are_checksum_safe() {
        let timing = sample_timing();
        let mut edid = minimal_base_edid(0);
        edid = patch_base_detailed_timing(&edid, 0, &timing).expect("patch");

        let mut workspace = EdidWorkspace::new(edid).expect("workspace");
        workspace
            .replace_dtd(DtdLocation::Base { slot: 0 }, alternate_timing())
            .expect("replace");
        workspace
            .delete_dtd(DtdLocation::Base { slot: 0 })
            .expect("delete");

        assert!(block_checksum_valid(&workspace.export_bytes()[..128]));
        assert_eq!(workspace.dtds().expect("dtds").len(), 0);
        assert_eq!(workspace.operations.len(), 2);
    }

    #[test]
    fn move_dtd_swaps_adjacent_timing_payloads() {
        let first = sample_timing();
        let second = alternate_timing();
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        workspace.add_dtd(first.clone()).expect("add first");
        workspace.add_dtd(second.clone()).expect("add second");

        let selected = workspace.move_dtd(1, MoveDirection::Up).expect("move up");
        let dtds = workspace.dtds().expect("dtds");

        assert_eq!(selected, 0);
        assert_eq!(dtds[0].timing, second);
        assert_eq!(dtds[1].timing, first);
        assert!(block_checksum_valid(&workspace.export_bytes()[..128]));
    }

    #[test]
    fn reset_restores_original_bytes_and_clears_pending_changes() {
        let original = minimal_base_edid(0);
        let mut workspace = EdidWorkspace::new(original.clone()).expect("workspace");
        workspace.add_dtd(sample_timing()).expect("add");

        workspace.reset().expect("reset");

        assert_eq!(workspace.export_bytes(), original.as_slice());
        assert_eq!(workspace.operations, vec![WorkspaceOperation::Reset]);
        assert_eq!(workspace.diff_summary(), vec!["No EDID byte changes."]);
    }

    #[test]
    fn import_replaces_working_edid_and_preserves_original_diff() {
        let original = minimal_base_edid(0);
        let mut imported = minimal_base_edid(0);
        imported[16] = 1;
        repair_checksum(&mut imported);

        let mut workspace = EdidWorkspace::new(original).expect("workspace");
        workspace
            .import_working_raw(imported.clone(), "/tmp/imported.bin")
            .expect("import");

        assert_eq!(workspace.export_bytes(), imported.as_slice());
        assert!(workspace.has_changes());
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("Imported EDID"))
        );
    }

    #[test]
    fn import_discards_history_of_replaced_edits() {
        let original = minimal_base_edid(0);
        let mut imported = minimal_base_edid(0);
        imported[16] = 1;
        repair_checksum(&mut imported);

        let mut workspace = EdidWorkspace::new(original).expect("workspace");
        workspace.add_dtd(sample_timing()).expect("add");
        workspace
            .import_working_raw(imported, "/tmp/imported.bin")
            .expect("import");

        assert_eq!(
            workspace.operations,
            vec![WorkspaceOperation::ImportEdid {
                source: "/tmp/imported.bin".into()
            }]
        );
        let summary = workspace.diff_summary();
        assert!(!summary.iter().any(|line| line.starts_with("Added")));
        assert_eq!(
            summary.last().unwrap(),
            "Imported EDID from /tmp/imported.bin"
        );
    }

    #[test]
    fn delete_standard_timing_repairs_checksum() {
        let mut edid = minimal_base_edid(0);
        edid[38] = (1920u16 / 8 - 31) as u8;
        edid[39] = 0b11_000000;
        repair_checksum(&mut edid);

        let mut workspace = EdidWorkspace::new(edid).expect("workspace");
        assert_eq!(
            workspace
                .standard_timings()
                .expect("standard timings")
                .len(),
            1
        );

        workspace
            .delete_standard_timing(0)
            .expect("delete standard");

        assert!(block_checksum_valid(&workspace.export_bytes()[..128]));
        assert!(
            workspace
                .standard_timings()
                .expect("standard timings")
                .is_empty()
        );
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("Deleted standard timing"))
        );
    }

    #[test]
    fn add_and_replace_standard_timing_repairs_checksum() {
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        let slot = workspace
            .add_standard_timing(StandardTiming {
                slot: 0,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                aspect: StandardTimingAspect::SixteenNine,
            })
            .expect("add standard");

        assert_eq!(slot, 0);
        workspace
            .replace_standard_timing(
                slot,
                StandardTiming {
                    slot,
                    width: 1280,
                    height: 1024,
                    refresh_hz: 75,
                    aspect: StandardTimingAspect::FiveFour,
                },
            )
            .expect("replace standard");

        assert!(block_checksum_valid(&workspace.export_bytes()[..128]));
        let timings = workspace.standard_timings().expect("standard timings");
        assert_eq!(timings.len(), 1);
        assert_eq!(timings[0].slot, slot);
        assert_eq!(timings[0].timing.width, 1280);
        assert!(
            workspace
                .diff_summary()
                .iter()
                .any(|line| line.contains("Replaced standard timing"))
        );
    }

    #[test]
    fn undo_and_redo_restore_workspace_edid_and_diff() {
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        assert!(!workspace.can_undo());
        assert!(!workspace.can_redo());

        let loc = workspace.add_dtd(sample_timing()).expect("add dtd");
        assert!(workspace.can_undo());
        assert!(!workspace.can_redo());
        assert_eq!(workspace.dtds().unwrap().len(), 1);

        workspace.delete_dtd(loc).expect("delete dtd");
        assert!(workspace.dtds().unwrap().is_empty());

        // Undo delete -> restores added DTD
        assert!(workspace.undo().expect("undo delete"));
        assert_eq!(workspace.dtds().unwrap().len(), 1);
        assert!(workspace.can_redo());

        // Undo add -> restores clean original workspace
        assert!(workspace.undo().expect("undo add"));
        assert!(workspace.dtds().unwrap().is_empty());
        assert!(!workspace.has_changes());
        assert!(!workspace.can_undo());

        // Redo add -> restores added DTD
        assert!(workspace.redo().expect("redo add"));
        assert_eq!(workspace.dtds().unwrap().len(), 1);
        assert!(workspace.has_changes());
    }

    #[test]
    fn unsaved_edits_ignores_untouched_stereo_and_tracks_persisted_state() {
        let mut raw = minimal_base_edid(0);
        // Add a DTD with a stereo bit set (byte 17 bit 5 = 1: field sequential stereo).
        let loc = insert_detailed_timing(&raw, &sample_timing()).unwrap().1;
        raw = patch_detailed_timing(&raw, loc, &sample_timing()).unwrap();
        raw[54 + 17] |= 0x20;
        let sum: u8 = raw[..127].iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
        raw[127] = sum.wrapping_neg();

        let mut workspace = EdidWorkspace::new(raw).expect("workspace");
        assert!(workspace.has_changes());
        assert!(!workspace.has_unsaved_edits());

        workspace.add_dtd(sample_timing()).expect("add dtd");
        assert!(workspace.has_unsaved_edits());

        workspace.mark_persisted();
        assert!(!workspace.has_unsaved_edits());

        // No-op replace/reset when unchanged should not push undo snapshots.
        let mut clean = EdidWorkspace::new(minimal_base_edid(0)).expect("clean");
        clean.reset().expect("noop reset");
        assert!(!clean.can_undo());
        let loc = clean.add_dtd(sample_timing()).expect("add");
        clean
            .replace_dtd(loc, sample_timing())
            .expect("noop replace");
        assert!(clean.undo().expect("single undo"));
        assert!(!clean.can_undo());
    }

    #[test]
    fn atomic_bulk_deletes_undo_in_one_step_and_history_caps_at_64() {
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        workspace.add_dtd(sample_timing()).unwrap();
        workspace.add_dtd(sample_timing()).unwrap();
        workspace
            .add_standard_timing(StandardTiming {
                slot: 0,
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                aspect: StandardTimingAspect::SixteenNine,
            })
            .unwrap();
        workspace
            .add_standard_timing(StandardTiming {
                slot: 1,
                width: 1280,
                height: 720,
                refresh_hz: 60,
                aspect: StandardTimingAspect::SixteenNine,
            })
            .unwrap();

        assert_eq!(workspace.delete_all_dtds().unwrap(), 2);
        assert!(workspace.dtds().unwrap().is_empty());
        assert!(workspace.undo().unwrap());
        assert_eq!(workspace.dtds().unwrap().len(), 2);

        assert_eq!(workspace.delete_all_standard_timings().unwrap(), 2);
        assert!(workspace.standard_timings().unwrap().is_empty());
        assert!(workspace.undo().unwrap());
        assert_eq!(workspace.standard_timings().unwrap().len(), 2);

        // New edit clears redo stack.
        assert!(workspace.can_redo());
        workspace.reset().unwrap();
        assert!(!workspace.can_redo());

        // Push > MAX_UNDO_HISTORY edits and verify eviction caps at 64.
        let mut cap_ws = EdidWorkspace::new(minimal_base_edid(0)).expect("cap_ws");
        let loc = cap_ws.add_dtd(sample_timing()).unwrap();
        let mut t = sample_timing();
        for i in 1..=70u16 {
            t.h_front_porch = 48 + i;
            t.h_blanking = t.h_front_porch + t.h_sync_width + t.h_back_porch;
            cap_ws.replace_dtd(loc, t.clone()).unwrap();
        }
        let mut undos = 0;
        while cap_ws.undo().unwrap() {
            undos += 1;
        }
        assert_eq!(undos, MAX_UNDO_HISTORY);
    }

    #[test]
    fn reorder_dtd_shifts_rows_atomically_across_multiple_slots() {
        let mut workspace = EdidWorkspace::new(minimal_base_edid(0)).expect("workspace");
        let mut t1 = sample_timing();
        t1.h_front_porch = 48;
        let mut t2 = sample_timing();
        t2.h_front_porch = 56;
        let mut t3 = sample_timing();
        t3.h_front_porch = 64;
        workspace.add_dtd(t1).unwrap();
        workspace.add_dtd(t2).unwrap();
        workspace.add_dtd(t3).unwrap();

        assert_eq!(workspace.reorder_dtd(0, 2).unwrap(), 2);
        let porches: Vec<u16> = workspace
            .dtds()
            .unwrap()
            .into_iter()
            .map(|r| r.timing.h_front_porch)
            .collect();
        assert_eq!(porches, vec![56, 64, 48]);

        assert_eq!(workspace.reorder_dtd(2, 0).unwrap(), 0);
        let porches: Vec<u16> = workspace
            .dtds()
            .unwrap()
            .into_iter()
            .map(|r| r.timing.h_front_porch)
            .collect();
        assert_eq!(porches, vec![48, 56, 64]);

        // Single undo reverses the entire multi-slot drag.
        assert!(workspace.undo().unwrap());
        let porches: Vec<u16> = workspace
            .dtds()
            .unwrap()
            .into_iter()
            .map(|r| r.timing.h_front_porch)
            .collect();
        assert_eq!(porches, vec![56, 64, 48]);
    }
}
