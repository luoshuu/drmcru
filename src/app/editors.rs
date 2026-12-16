use super::wrap_index;
use crate::edid::DtdLocation;
use crate::export::ExportResult;
use crate::models::{StandardTiming, StandardTimingAspect, TimingDescriptor};
use crate::timings::{CvtRequest, TimingPreset, timing_for_preset};
use crate::validation::validate_timing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalButton {
    Ok,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SystemOperation {
    Install,
    Update,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorMode {
    Add,
    AddCta {
        extension_index: u8,
    },
    Edit {
        index: usize,
        location: DtdLocation,
    },
    EditCta {
        extension_row: usize,
        location: DtdLocation,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandardEditorMode {
    Add,
    Edit { index: usize, slot: usize },
}

#[derive(Debug, Clone)]
pub(crate) struct ImportDialog {
    pub(crate) path: TextInput,
}

#[derive(Debug, Clone)]
pub(crate) struct VrrRangeEditor {
    pub(crate) inputs: [TextInput; 2],
    pub(crate) active: usize,
    pub(crate) error: String,
}

impl VrrRangeEditor {
    pub(crate) fn new(range: crate::edid::VrrRange) -> Self {
        Self {
            inputs: [
                TextInput::new(range.min_hz.to_string()),
                TextInput::new(range.max_hz.to_string()),
            ],
            active: 0,
            error: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExportDialog {
    pub(crate) path: String,
    pub(crate) instructions_path: String,
    pub(crate) location: String,
    pub(crate) kernel_parameter: String,
    pub(crate) hyprland_rule: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ExportConfirmDialog {
    pub(crate) issues: Vec<String>,
}

impl ExportConfirmDialog {
    pub(crate) fn new(issues: Vec<String>) -> Self {
        Self { issues }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ApplyConfirmDialog {
    pub(crate) operation: SystemOperation,
    pub(crate) summary_lines: Vec<String>,
    pub(crate) scroll: usize,
    /// Rendered (wrapped) scroll limit, known after the first draw.
    pub(crate) max_scroll: Option<usize>,
}

impl ApplyConfirmDialog {
    pub(crate) fn new(operation: SystemOperation, summary_lines: Vec<String>) -> Self {
        Self {
            operation,
            summary_lines,
            scroll: 0,
            max_scroll: None,
        }
    }

    pub(crate) fn scroll_by(&mut self, delta: isize) {
        let max_scroll = self
            .max_scroll
            .unwrap_or_else(|| self.summary_lines.len().saturating_sub(1));
        if delta < 0 {
            self.scroll = self.scroll.saturating_sub(delta.unsigned_abs());
        } else {
            self.scroll = self.scroll.saturating_add(delta as usize).min(max_scroll);
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ApplyResultDialog {
    pub(crate) operation: SystemOperation,
    pub(crate) outcome: ApplyOutcome,
    pub(crate) output: String,
    pub(crate) scroll: usize,
    /// Rendered (wrapped) scroll limit, known after the first draw.
    pub(crate) max_scroll: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyOutcome {
    Succeeded,
    Failed,
    Cancelled,
}

impl ApplyResultDialog {
    pub(crate) fn new(operation: SystemOperation, outcome: ApplyOutcome, output: String) -> Self {
        Self {
            operation,
            outcome,
            output,
            scroll: 0,
            max_scroll: None,
        }
    }

    pub(crate) fn scroll_by(&mut self, delta: isize) {
        let max_scroll = self
            .max_scroll
            .unwrap_or_else(|| self.output.lines().count().saturating_add(5));
        if delta < 0 {
            self.scroll = self.scroll.saturating_sub(delta.unsigned_abs());
        } else {
            self.scroll = self.scroll.saturating_add(delta as usize).min(max_scroll);
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DetailsDialog {
    pub(crate) title: String,
    pub(crate) lines: Vec<String>,
    pub(crate) scroll: usize,
    /// Rendered (wrapped) scroll limit, known after the first draw.
    pub(crate) max_scroll: Option<usize>,
}

impl DetailsDialog {
    pub(crate) fn new(title: impl Into<String>, lines: Vec<String>) -> Self {
        Self {
            title: title.into(),
            lines,
            scroll: 0,
            max_scroll: None,
        }
    }

    pub(crate) fn scroll_by(&mut self, delta: isize) {
        if delta < 0 {
            self.scroll = self.scroll.saturating_sub(delta.unsigned_abs());
        } else {
            self.scroll = self.scroll.saturating_add(delta as usize).min(
                self.max_scroll
                    .unwrap_or_else(|| self.lines.len().saturating_sub(1)),
            );
        }
    }

    pub(crate) fn scroll_page(&mut self, delta: isize) {
        self.scroll_by(delta.saturating_mul(10));
    }

    pub(crate) fn scroll_to_top(&mut self) {
        self.scroll = 0;
    }

    pub(crate) fn scroll_to_bottom(&mut self) {
        self.scroll = self
            .max_scroll
            .unwrap_or_else(|| self.lines.len().saturating_sub(1));
    }
}

impl ExportDialog {
    pub(crate) fn from_result(result: &ExportResult) -> Self {
        Self {
            path: result.path.display().to_string(),
            instructions_path: result.instructions_path.display().to_string(),
            location: "workspace EDID".to_string(),
            kernel_parameter: result.plan.drm_kernel_parameter(),
            hyprland_rule: result.plan.hyprland_monitor_rule(),
        }
    }
}

impl Default for ImportDialog {
    fn default() -> Self {
        Self {
            path: TextInput::new(String::new()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) enum ManualTimingLock {
    /// Editing blanking/totals keeps pixel clock fixed and recalculates refresh rate.
    PixelClock,
    /// Editing blanking/totals keeps refresh rate fixed and recalculates pixel clock.
    RefreshRate,
    /// Editing front porch or sync adjusts back porch so totals, clock, and refresh stay fixed.
    Totals,
}

#[cfg(feature = "gui")]
impl ManualTimingLock {
    pub(crate) const ALL: [Self; 3] = [Self::PixelClock, Self::RefreshRate, Self::Totals];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::PixelClock => "Lock Clock",
            Self::RefreshRate => "Lock Refresh",
            Self::Totals => "Lock Totals",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DetailedResolutionEditor {
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    initial_timing: TimingDescriptor,
    base_timing: TimingDescriptor,
    #[cfg(feature = "gui")]
    source_note: Option<String>,
    manual_lock: ManualTimingLock,
    h_active: TextInput,
    v_active: TextInput,
    h_front: TextInput,
    h_sync: TextInput,
    h_back: TextInput,
    h_blanking: TextInput,
    h_total: TextInput,
    v_front: TextInput,
    v_sync: TextInput,
    v_back: TextInput,
    v_blanking: TextInput,
    v_total: TextInput,
    pixel_clock: TextInput,
    h_rate: TextInput,
    refresh_hint: TextInput,
    h_sync_positive: bool,
    v_sync_positive: bool,
    interlaced: bool,
    preset: TimingPreset,
    pub(crate) error: String,
    pub(crate) active_field: EditorField,
    pub(crate) mode: EditorMode,
}

impl DetailedResolutionEditor {
    pub(crate) fn from_timing(timing: TimingDescriptor, mode: EditorMode) -> Self {
        Self {
            h_active: TextInput::new(timing.h_active.to_string()),
            v_active: TextInput::new(timing.v_active.to_string()),
            h_front: TextInput::new(timing.h_front_porch.to_string()),
            h_sync: TextInput::new(timing.h_sync_width.to_string()),
            h_back: TextInput::new(timing.h_back_porch.to_string()),
            h_blanking: TextInput::new(timing.h_blanking.to_string()),
            h_total: TextInput::new(timing.h_total().to_string()),
            v_front: TextInput::new(timing.v_front_porch.to_string()),
            v_sync: TextInput::new(timing.v_sync_width.to_string()),
            v_back: TextInput::new(timing.v_back_porch.to_string()),
            v_blanking: TextInput::new(timing.v_blanking.to_string()),
            v_total: TextInput::new(timing.v_total().to_string()),
            pixel_clock: TextInput::new(timing.pixel_clock_khz.to_string()),
            h_rate: TextInput::new(format!(
                "{:.3}",
                timing.horizontal_rate_khz().unwrap_or_default()
            )),
            refresh_hint: TextInput::new(format_refresh_hint(timing.refresh_hz().unwrap_or(60.0))),
            h_sync_positive: timing.h_sync_positive,
            v_sync_positive: timing.v_sync_positive,
            interlaced: timing.interlaced,
            initial_timing: timing.clone(),
            base_timing: timing,
            #[cfg(feature = "gui")]
            source_note: None,
            manual_lock: ManualTimingLock::PixelClock,
            preset: TimingPreset::Manual,
            error: String::new(),
            active_field: EditorField::Width,
            mode,
        }
    }

    pub(crate) fn timing(&self) -> Result<TimingDescriptor, &'static str> {
        if self.preset == TimingPreset::Manual {
            return self.manual_timing();
        }

        let request = self.preset_request()?;
        timing_for_preset(self.preset, request, Some(&self.base_timing))
    }

    pub(crate) fn manual_timing(&self) -> Result<TimingDescriptor, &'static str> {
        let h_active = self.parse_u16(EditorField::Width, "invalid horizontal active pixels")?;
        let v_active = self.parse_u16(EditorField::Height, "invalid vertical active pixels")?;
        let h_front = self.parse_u16(EditorField::HFront, "invalid horizontal front porch")?;
        let h_sync = self.parse_u16(EditorField::HSync, "invalid horizontal sync width")?;
        let h_back = self.parse_u16(EditorField::HBack, "invalid horizontal back porch")?;
        let v_front = self.parse_u16(EditorField::VFront, "invalid vertical front porch")?;
        let v_sync = self.parse_u16(EditorField::VSync, "invalid vertical sync width")?;
        let v_back = self.parse_u16(EditorField::VBack, "invalid vertical back porch")?;
        let pixel_clock_khz = self
            .pixel_clock
            .buffer
            .parse::<u32>()
            .map_err(|_| "invalid pixel clock")?;

        if h_active == 0 || v_active == 0 || pixel_clock_khz == 0 {
            return Err("active pixels and pixel clock must be greater than zero");
        }

        let h_blanking = h_front
            .checked_add(h_sync)
            .and_then(|value| value.checked_add(h_back))
            .ok_or("horizontal blanking exceeds EDID limits")?;
        let v_blanking = v_front
            .checked_add(v_sync)
            .and_then(|value| value.checked_add(v_back))
            .ok_or("vertical blanking exceeds EDID limits")?;

        if self.h_blanking.buffer.parse::<u32>().ok() != Some(u32::from(h_blanking)) {
            return Err("horizontal blanking must be at least H Front + H Sync");
        }
        if self.h_total.buffer.parse::<u32>().ok()
            != Some(u32::from(h_active) + u32::from(h_blanking))
        {
            return Err("horizontal total must be at least H Active + H Front + H Sync");
        }
        if self.v_blanking.buffer.parse::<u32>().ok() != Some(u32::from(v_blanking)) {
            return Err("vertical blanking must be at least V Front + V Sync");
        }
        if self.v_total.buffer.parse::<u32>().ok()
            != Some(u32::from(v_active) + u32::from(v_blanking))
        {
            return Err("vertical total must be at least V Active + V Front + V Sync");
        }

        Ok(TimingDescriptor {
            pixel_clock_khz,
            h_active,
            h_blanking,
            h_front_porch: h_front,
            h_sync_width: h_sync,
            h_back_porch: h_back,
            v_active,
            v_blanking,
            v_front_porch: v_front,
            v_sync_width: v_sync,
            v_back_porch: v_back,
            h_sync_positive: self.h_sync_positive,
            v_sync_positive: self.v_sync_positive,
            interlaced: self.interlaced,
        })
    }

    pub(crate) fn preset_request(&self) -> Result<CvtRequest, &'static str> {
        let width = self.parse_u16(EditorField::Width, "invalid horizontal active pixels")?;
        let height = self.parse_u16(EditorField::Height, "invalid vertical active pixels")?;
        let refresh_hz = self
            .refresh_hint
            .buffer
            .parse::<f64>()
            .map_err(|_| "invalid refresh")?;
        if width == 0 || height == 0 || !refresh_hz.is_finite() || refresh_hz <= 0.0 {
            return Err("active pixels and refresh must be greater than zero");
        }

        Ok(CvtRequest {
            width,
            height,
            refresh_hz,
            interlaced: self.interlaced,
        })
    }

    pub(crate) fn derived_text(&self) -> String {
        match self.timing() {
            Ok(timing) => {
                let mut lines = vec![
                    "Detailed Timing Summary".to_string(),
                    format!("Mode: {}", timing.hyprland_mode()),
                    format!(
                        "Pixel clock: {} kHz   Horizontal rate: {:.3} kHz   Refresh: {:.3} Hz",
                        timing.pixel_clock_khz,
                        timing.horizontal_rate_khz().unwrap_or_default(),
                        timing.refresh_hz().unwrap_or_default()
                    ),
                    format!(
                        "Horizontal blanking {} total {}   Vertical blanking {} total {}",
                        timing.h_blanking,
                        timing.h_total(),
                        timing.v_blanking,
                        timing.v_total()
                    ),
                    format!(
                        "Sync polarity: H{} V{}   Interlaced: {}",
                        if timing.h_sync_positive { "+" } else { "-" },
                        if timing.v_sync_positive { "+" } else { "-" },
                        if timing.interlaced { "yes" } else { "no" }
                    ),
                    format!("Preset: {}", self.preset.label()),
                ];
                let warnings = validate_timing(&timing);
                if !warnings.is_empty() {
                    lines.push(String::new());
                    lines.push("Timing warnings".to_string());
                    lines.extend(
                        warnings
                            .iter()
                            .take(5)
                            .map(|warning| format!("- {}: {}", warning.label(), warning.message)),
                    );
                    if warnings.len() > 5 {
                        lines.push(format!("- ... {} more warning(s)", warnings.len() - 5));
                    }
                }
                lines.join("\n")
            }
            Err(reason) => format!("Invalid detailed timing: {reason}."),
        }
    }

    pub(crate) fn summary_text(&self, height: u16) -> String {
        if height >= 9 {
            return self.derived_text();
        }
        match self.timing() {
            Ok(timing) => {
                let mut lines = vec![
                    format!("Mode: {}", timing.hyprland_mode()),
                    format!("Pixel clock: {} kHz", timing.pixel_clock_khz),
                ];
                lines.extend(
                    validate_timing(&timing)
                        .into_iter()
                        .take(usize::from(height.saturating_sub(2)))
                        .map(|warning| format!("{}: {}", warning.label(), warning.message)),
                );
                lines.join("\n")
            }
            Err(reason) => format!("Invalid detailed timing: {reason}."),
        }
    }

    pub(crate) fn input(&self, field: EditorField) -> &TextInput {
        match field {
            EditorField::Width => &self.h_active,
            EditorField::Height => &self.v_active,
            EditorField::HFront => &self.h_front,
            EditorField::HSync => &self.h_sync,
            EditorField::HBack => &self.h_back,
            EditorField::HBlanking => &self.h_blanking,
            EditorField::HTotal => &self.h_total,
            EditorField::VFront => &self.v_front,
            EditorField::VSync => &self.v_sync,
            EditorField::VBack => &self.v_back,
            EditorField::VBlanking => &self.v_blanking,
            EditorField::VTotal => &self.v_total,
            EditorField::HRate => &self.h_rate,
            EditorField::PixelClock => &self.pixel_clock,
            EditorField::Refresh => &self.refresh_hint,
            EditorField::Preset
            | EditorField::HPolarity
            | EditorField::VPolarity
            | EditorField::Interlaced => &self.refresh_hint,
        }
    }

    pub(crate) fn render_field(&self, field: EditorField, active: bool) -> String {
        match field {
            EditorField::Preset => self.preset.label().to_string(),
            EditorField::HPolarity => {
                format!("H{}", if self.h_sync_positive { "+" } else { "-" })
            }
            EditorField::VPolarity => {
                format!("V{}", if self.v_sync_positive { "+" } else { "-" })
            }
            EditorField::Interlaced => {
                if self.interlaced {
                    "yes".to_string()
                } else {
                    "no".to_string()
                }
            }
            _ => self.input(field).render(active),
        }
    }

    pub(crate) fn active_input_mut(&mut self) -> &mut TextInput {
        self.input_mut(self.active_field)
    }

    pub(crate) fn next_field(&mut self) {
        self.active_field = cycle_detailed_field(self.active_field, 1);
    }

    pub(crate) fn previous_field(&mut self) {
        self.active_field = cycle_detailed_field(self.active_field, -1);
    }

    pub(crate) fn set_cursor_from_char_offset(&mut self, field: EditorField, offset: usize) {
        self.active_field = field;
        if self.toggle_field(field) {
            return;
        }
        let input = self.input_mut(field);
        input.set_cursor_from_char_offset(offset);
    }

    pub(crate) fn move_cursor_left(&mut self) {
        if self.active_field == EditorField::Preset {
            self.cycle_preset(-1);
            return;
        }
        if !self.active_field.is_text_field() {
            return;
        }
        self.active_input_mut().move_left();
    }

    pub(crate) fn move_cursor_right(&mut self) {
        if self.active_field == EditorField::Preset {
            self.cycle_preset(1);
            return;
        }
        if !self.active_field.is_text_field() {
            return;
        }
        self.active_input_mut().move_right();
    }

    pub(crate) fn move_cursor_home(&mut self) {
        if !self.active_field.is_text_field() {
            return;
        }
        self.active_input_mut().cursor = 0;
    }

    pub(crate) fn move_cursor_end(&mut self) {
        if !self.active_field.is_text_field() {
            return;
        }
        let input = self.active_input_mut();
        input.cursor = input.buffer.len();
    }

    pub(crate) fn backspace(&mut self) {
        if !self.active_field.is_text_field() {
            return;
        }
        let field = self.active_field;
        self.active_input_mut().backspace();
        self.after_text_edit(field);
    }

    pub(crate) fn delete(&mut self) {
        if !self.active_field.is_text_field() {
            return;
        }
        let field = self.active_field;
        self.active_input_mut().delete();
        self.after_text_edit(field);
    }

    pub(crate) fn insert_char(&mut self, value: char) {
        let field = self.active_field;
        if value == ' ' {
            let _ = self.toggle_field(field);
        } else if field.allows(value, self.input(field)) {
            self.active_input_mut()
                .insert(if value == ',' { '.' } else { value });
            self.after_text_edit(field);
        }
    }

    pub(crate) fn input_mut(&mut self, field: EditorField) -> &mut TextInput {
        match field {
            EditorField::Width => &mut self.h_active,
            EditorField::Height => &mut self.v_active,
            EditorField::HFront => &mut self.h_front,
            EditorField::HSync => &mut self.h_sync,
            EditorField::HBack => &mut self.h_back,
            EditorField::HBlanking => &mut self.h_blanking,
            EditorField::HTotal => &mut self.h_total,
            EditorField::VFront => &mut self.v_front,
            EditorField::VSync => &mut self.v_sync,
            EditorField::VBack => &mut self.v_back,
            EditorField::VBlanking => &mut self.v_blanking,
            EditorField::VTotal => &mut self.v_total,
            EditorField::HRate => &mut self.h_rate,
            EditorField::PixelClock => &mut self.pixel_clock,
            EditorField::Refresh => &mut self.refresh_hint,
            EditorField::Preset
            | EditorField::HPolarity
            | EditorField::VPolarity
            | EditorField::Interlaced => &mut self.refresh_hint,
        }
    }

    pub(crate) fn parse_u16(
        &self,
        field: EditorField,
        error: &'static str,
    ) -> Result<u16, &'static str> {
        self.input(field).buffer.parse::<u16>().map_err(|_| error)
    }

    pub(crate) fn toggle_field(&mut self, field: EditorField) -> bool {
        self.error.clear();
        match field {
            EditorField::Preset => self.cycle_preset(1),
            EditorField::HPolarity => {
                self.preset = TimingPreset::Manual;
                self.h_sync_positive = !self.h_sync_positive;
                self.refresh_base_timing();
            }
            EditorField::VPolarity => {
                self.preset = TimingPreset::Manual;
                self.v_sync_positive = !self.v_sync_positive;
                self.refresh_base_timing();
            }
            EditorField::Interlaced => {
                self.interlaced = !self.interlaced;
                if self.preset != TimingPreset::Manual {
                    self.apply_preset_to_fields(None);
                } else {
                    self.recalculate_rates_for_manual_lock(EditorField::Interlaced);
                    self.refresh_base_timing();
                }
            }
            _ => return false,
        }
        true
    }

    #[cfg(feature = "gui")]
    pub(crate) fn preset(&self) -> TimingPreset {
        self.preset
    }

    #[cfg(feature = "gui")]
    pub(crate) fn set_preset(&mut self, preset: TimingPreset) {
        self.error.clear();
        self.preset = preset;
        if self.preset != TimingPreset::Manual {
            self.apply_preset_to_fields(None);
        } else {
            self.sync_aggregate_fields();
            self.update_rate_fields_from_pixel_clock(EditorField::Preset);
            self.refresh_base_timing();
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn h_sync_positive(&self) -> bool {
        self.h_sync_positive
    }

    #[cfg(feature = "gui")]
    pub(crate) fn v_sync_positive(&self) -> bool {
        self.v_sync_positive
    }

    #[cfg(feature = "gui")]
    pub(crate) fn interlaced(&self) -> bool {
        self.interlaced
    }

    #[cfg(feature = "gui")]
    pub(crate) fn manual_lock(&self) -> ManualTimingLock {
        self.manual_lock
    }

    #[cfg(any(feature = "gui", test))]
    pub(crate) fn set_manual_lock(&mut self, lock: ManualTimingLock) {
        self.manual_lock = lock;
    }

    #[cfg(feature = "gui")]
    pub(crate) fn source_note(&self) -> Option<&str> {
        self.source_note.as_deref()
    }

    #[cfg(feature = "gui")]
    pub(crate) fn set_source_note(&mut self, note: impl Into<String>) {
        self.source_note = Some(note.into());
    }

    #[cfg(any(feature = "gui", test))]
    pub(crate) fn can_revert(&self) -> bool {
        self.timing().ok().as_ref() != Some(&self.initial_timing)
    }

    #[cfg(any(feature = "gui", test))]
    pub(crate) fn revert(&mut self) {
        self.error.clear();
        let initial = self.initial_timing.clone();
        self.load_timing(&initial);
    }

    #[cfg(any(feature = "gui", test))]
    pub(crate) fn load_timing(&mut self, timing: &TimingDescriptor) {
        self.error.clear();
        self.preset = TimingPreset::Manual;
        self.set_timing_fields(timing, None);
        self.refresh_hint
            .set(format_refresh_hint(timing.refresh_hz().unwrap_or(60.0)));
        self.base_timing = timing.clone();
    }

    #[cfg(feature = "gui")]
    pub(crate) fn requested_refresh_hz(&self) -> Option<f64> {
        self.refresh_hint
            .buffer
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|hz| hz.is_finite() && *hz > 0.0)
            .or_else(|| self.timing().ok()?.refresh_hz())
    }

    #[cfg(feature = "gui")]
    pub(crate) fn set_refresh_hz(&mut self, refresh_hz: f64) {
        if !refresh_hz.is_finite() || refresh_hz <= 0.0 {
            return;
        }
        self.error.clear();
        self.refresh_hint.set(format_refresh_hint(refresh_hz));
        self.after_text_edit(EditorField::Refresh);
    }

    #[cfg(any(feature = "gui", test))]
    pub(crate) fn max_refresh_for_clock_khz(&self, max_clock_khz: u32) -> Option<f64> {
        match self.preset {
            TimingPreset::Manual => {
                let (h_total, v_total) = self.totals_from_fields()?;
                let denom = f64::from(h_total) * f64::from(v_total);
                if denom <= 0.0 {
                    return None;
                }
                let multiplier = if self.interlaced { 2000.0 } else { 1000.0 };
                let mut hz = (f64::from(max_clock_khz) * multiplier / denom).floor();
                while hz >= 1.0 {
                    let clk = (denom * hz / multiplier).round() as u32;
                    if clk <= max_clock_khz {
                        return Some(hz);
                    }
                    hz -= 1.0;
                }
                None
            }
            // QFT anchors pixel clock to base_timing, so raising refresh shrinks VTotal.
            TimingPreset::VerticalTotal => None,
            preset => {
                let width = self.parse_u16(EditorField::Width, "").ok()?;
                let height = self.parse_u16(EditorField::Height, "").ok()?;
                let fits = |hz: u32| -> bool {
                    timing_for_preset(
                        preset,
                        CvtRequest {
                            width,
                            height,
                            refresh_hz: f64::from(hz),
                            interlaced: self.interlaced,
                        },
                        Some(&self.base_timing),
                    )
                    .is_ok_and(|t| t.pixel_clock_khz <= max_clock_khz)
                };
                if !fits(1) {
                    return None;
                }
                let mut lo = 1u32;
                let mut hi = 1000u32;
                while lo < hi {
                    let mid = lo + (hi - lo).div_ceil(2);
                    if fits(mid) {
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
                Some(f64::from(lo))
            }
        }
    }

    #[cfg(feature = "gui")]
    pub(crate) fn set_field_text(&mut self, field: EditorField, value: String) {
        if !field.is_text_field() {
            return;
        }
        self.error.clear();
        let trimmed = value.trim();
        let normalized = match field {
            EditorField::HRate | EditorField::Refresh => trimmed.replace(',', "."),
            _ => trimmed.to_string(),
        };
        self.active_field = field;
        self.input_mut(field).set(normalized);
        self.after_text_edit(field);
    }

    pub(crate) fn cycle_preset(&mut self, delta: isize) {
        self.preset = self.preset.cycle(delta);
        if self.preset != TimingPreset::Manual {
            self.apply_preset_to_fields(None);
        }
    }

    pub(crate) fn after_text_edit(&mut self, field: EditorField) {
        self.error.clear();
        if self.preset != TimingPreset::Manual
            && matches!(
                field,
                EditorField::Width | EditorField::Height | EditorField::Refresh
            )
        {
            self.apply_preset_to_fields(Some(field));
            return;
        }

        if field != EditorField::Preset {
            self.preset = TimingPreset::Manual;
        }

        match field {
            EditorField::Refresh => self.set_pixel_clock_from_refresh(),
            EditorField::HRate => self.set_pixel_clock_from_h_rate(),
            EditorField::HBlanking => {
                if self.set_h_back_from_blanking() {
                    self.sync_horizontal_totals(Some(field));
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::HTotal => {
                if self.set_h_back_from_total() {
                    self.sync_horizontal_totals(Some(field));
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::VBlanking => {
                if self.set_v_back_from_blanking() {
                    self.sync_vertical_totals(Some(field));
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::VTotal => {
                if self.set_v_back_from_total() {
                    self.sync_vertical_totals(Some(field));
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::Width | EditorField::Height => {
                self.sync_aggregate_fields();
                // Keep the refresh rate, recalculate pixel clock (like Windows CRU)
                self.set_pixel_clock_from_refresh();
            }
            EditorField::HFront | EditorField::HSync => {
                if self.manual_lock == ManualTimingLock::Totals {
                    if self.set_h_back_from_total() {
                        self.sync_horizontal_totals(Some(EditorField::HTotal));
                    }
                } else {
                    self.sync_aggregate_fields();
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::VFront | EditorField::VSync => {
                if self.manual_lock == ManualTimingLock::Totals {
                    if self.set_v_back_from_total() {
                        self.sync_vertical_totals(Some(EditorField::VTotal));
                    }
                } else {
                    self.sync_aggregate_fields();
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::HBack => {
                if self.manual_lock == ManualTimingLock::Totals {
                    if self.set_h_front_from_total() {
                        self.sync_horizontal_totals(Some(EditorField::HTotal));
                    }
                } else {
                    self.sync_aggregate_fields();
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::VBack => {
                if self.manual_lock == ManualTimingLock::Totals {
                    if self.set_v_front_from_total() {
                        self.sync_vertical_totals(Some(EditorField::VTotal));
                    }
                } else {
                    self.sync_aggregate_fields();
                    self.recalculate_rates_for_manual_lock(field);
                }
            }
            EditorField::PixelClock => {
                self.sync_aggregate_fields();
                self.update_rate_fields_from_pixel_clock(field);
            }
            _ => {}
        }
        self.refresh_base_timing();
    }

    fn recalculate_rates_for_manual_lock(&mut self, field: EditorField) {
        match self.manual_lock {
            ManualTimingLock::RefreshRate => self.set_pixel_clock_from_refresh(),
            ManualTimingLock::PixelClock | ManualTimingLock::Totals => {
                self.update_rate_fields_from_pixel_clock(field);
            }
        }
    }

    fn refresh_base_timing(&mut self) {
        if let Ok(manual) = self.manual_timing() {
            self.base_timing = manual;
        }
    }

    pub(crate) fn apply_preset_to_fields(&mut self, edited_field: Option<EditorField>) {
        let Ok(request) = self.preset_request() else {
            return;
        };
        let Ok(timing) = timing_for_preset(self.preset, request, Some(&self.base_timing)) else {
            return;
        };
        self.set_timing_fields(&timing, edited_field);
    }

    pub(crate) fn set_timing_fields(
        &mut self,
        timing: &TimingDescriptor,
        edited_field: Option<EditorField>,
    ) {
        if edited_field != Some(EditorField::Width) {
            self.h_active.set(timing.h_active.to_string());
        }
        if edited_field != Some(EditorField::Height) {
            self.v_active.set(timing.v_active.to_string());
        }
        self.h_front.set(timing.h_front_porch.to_string());
        self.h_sync.set(timing.h_sync_width.to_string());
        self.h_back.set(timing.h_back_porch.to_string());
        self.h_blanking.set(timing.h_blanking.to_string());
        self.h_total.set(timing.h_total().to_string());
        self.v_front.set(timing.v_front_porch.to_string());
        self.v_sync.set(timing.v_sync_width.to_string());
        self.v_back.set(timing.v_back_porch.to_string());
        self.v_blanking.set(timing.v_blanking.to_string());
        self.v_total.set(timing.v_total().to_string());
        self.pixel_clock.set(timing.pixel_clock_khz.to_string());
        self.h_rate.set(format!(
            "{:.3}",
            timing.horizontal_rate_khz().unwrap_or_default()
        ));
        self.h_sync_positive = timing.h_sync_positive;
        self.v_sync_positive = timing.v_sync_positive;
        self.interlaced = timing.interlaced;
    }

    pub(crate) fn set_pixel_clock_from_refresh(&mut self) {
        let Ok(refresh_hz) = self.refresh_hint.buffer.parse::<f64>() else {
            return;
        };
        let Some((h_total, v_total)) = self.totals_from_fields() else {
            return;
        };
        if !refresh_hz.is_finite() || refresh_hz <= 0.0 {
            return;
        }

        let pixel_clock_khz = (f64::from(h_total) * f64::from(v_total) * refresh_hz
            / if self.interlaced { 2000.0 } else { 1000.0 })
        .round() as u32;
        self.pixel_clock.set(pixel_clock_khz.to_string());
        self.h_rate.set(format!(
            "{:.3}",
            f64::from(pixel_clock_khz) / f64::from(h_total)
        ));
    }

    pub(crate) fn sync_aggregate_fields(&mut self) {
        self.sync_horizontal_totals(None);
        self.sync_vertical_totals(None);
    }

    pub(crate) fn sync_horizontal_totals(&mut self, edited_field: Option<EditorField>) {
        let Some((h_active, h_front, h_sync, h_back)) = self.horizontal_parts() else {
            return;
        };
        let h_blanking = h_front + h_sync + h_back;
        if edited_field != Some(EditorField::HBlanking) {
            self.h_blanking.set(h_blanking.to_string());
        }
        if edited_field != Some(EditorField::HTotal) {
            self.h_total.set((h_active + h_blanking).to_string());
        }
    }

    pub(crate) fn sync_vertical_totals(&mut self, edited_field: Option<EditorField>) {
        let Some((v_active, v_front, v_sync, v_back)) = self.vertical_parts() else {
            return;
        };
        let v_blanking = v_front + v_sync + v_back;
        if edited_field != Some(EditorField::VBlanking) {
            self.v_blanking.set(v_blanking.to_string());
        }
        if edited_field != Some(EditorField::VTotal) {
            self.v_total.set((v_active + v_blanking).to_string());
        }
    }

    pub(crate) fn set_h_back_from_blanking(&mut self) -> bool {
        let Ok(blanking) = self.h_blanking.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(front) = self.h_front.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.h_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Some(back) = blanking.checked_sub(u32::from(front) + u32::from(sync)) else {
            return false;
        };
        self.h_back.set(back.min(u32::from(u16::MAX)).to_string());
        true
    }

    pub(crate) fn set_h_back_from_total(&mut self) -> bool {
        let Ok(total) = self.h_total.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(active) = self.h_active.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(front) = self.h_front.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.h_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Some(back) = total.checked_sub(u32::from(active) + u32::from(front) + u32::from(sync))
        else {
            return false;
        };
        self.h_back.set(back.min(u32::from(u16::MAX)).to_string());
        true
    }

    fn set_h_front_from_total(&mut self) -> bool {
        let Ok(total) = self.h_total.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(active) = self.h_active.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.h_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(back) = self.h_back.buffer.parse::<u16>() else {
            return false;
        };
        let Some(front) = total.checked_sub(u32::from(active) + u32::from(sync) + u32::from(back))
        else {
            return false;
        };
        self.h_front.set(front.min(u32::from(u16::MAX)).to_string());
        true
    }

    pub(crate) fn set_v_back_from_blanking(&mut self) -> bool {
        let Ok(blanking) = self.v_blanking.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(front) = self.v_front.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.v_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Some(back) = blanking.checked_sub(u32::from(front) + u32::from(sync)) else {
            return false;
        };
        self.v_back.set(back.min(u32::from(u16::MAX)).to_string());
        true
    }

    pub(crate) fn set_v_back_from_total(&mut self) -> bool {
        let Ok(total) = self.v_total.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(active) = self.v_active.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(front) = self.v_front.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.v_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Some(back) = total.checked_sub(u32::from(active) + u32::from(front) + u32::from(sync))
        else {
            return false;
        };
        self.v_back.set(back.min(u32::from(u16::MAX)).to_string());
        true
    }

    fn set_v_front_from_total(&mut self) -> bool {
        let Ok(total) = self.v_total.buffer.parse::<u32>() else {
            return false;
        };
        let Ok(active) = self.v_active.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(sync) = self.v_sync.buffer.parse::<u16>() else {
            return false;
        };
        let Ok(back) = self.v_back.buffer.parse::<u16>() else {
            return false;
        };
        let Some(front) = total.checked_sub(u32::from(active) + u32::from(sync) + u32::from(back))
        else {
            return false;
        };
        self.v_front.set(front.min(u32::from(u16::MAX)).to_string());
        true
    }

    pub(crate) fn set_pixel_clock_from_h_rate(&mut self) {
        let Ok(horizontal_rate_khz) = self.h_rate.buffer.parse::<f64>() else {
            return;
        };
        let Some((h_total, v_total)) = self.totals_from_fields() else {
            return;
        };
        if !horizontal_rate_khz.is_finite() || horizontal_rate_khz <= 0.0 {
            return;
        }

        let pixel_clock_khz = (horizontal_rate_khz * f64::from(h_total)).round() as u32;
        self.pixel_clock.set(pixel_clock_khz.to_string());
        self.refresh_hint.set(format!(
            "{:.3}",
            f64::from(pixel_clock_khz) * if self.interlaced { 2000.0 } else { 1000.0 }
                / (f64::from(h_total) * f64::from(v_total))
        ));
    }

    pub(crate) fn update_rate_fields_from_pixel_clock(&mut self, edited_field: EditorField) {
        let Ok(pixel_clock_khz) = self.pixel_clock.buffer.parse::<u32>() else {
            return;
        };
        let Some((h_total, v_total)) = self.totals_from_fields() else {
            return;
        };
        if pixel_clock_khz == 0 {
            return;
        }

        if edited_field != EditorField::HRate {
            self.h_rate.set(format!(
                "{:.3}",
                f64::from(pixel_clock_khz) / f64::from(h_total)
            ));
        }
        if edited_field != EditorField::Refresh {
            self.refresh_hint.set(format!(
                "{:.3}",
                f64::from(pixel_clock_khz) * if self.interlaced { 2000.0 } else { 1000.0 }
                    / (f64::from(h_total) * f64::from(v_total))
            ));
        }
    }

    pub(crate) fn totals_from_fields(&self) -> Option<(u32, u32)> {
        let (h_active, h_front, h_sync, h_back) = self.horizontal_parts()?;
        let (v_active, v_front, v_sync, v_back) = self.vertical_parts()?;
        let h_total = h_active
            .checked_add(h_front)?
            .checked_add(h_sync)?
            .checked_add(h_back)?;
        let v_total = v_active
            .checked_add(v_front)?
            .checked_add(v_sync)?
            .checked_add(v_back)?;

        (h_total > 0 && v_total > 0).then_some((h_total, v_total))
    }

    pub(crate) fn horizontal_parts(&self) -> Option<(u32, u32, u32, u32)> {
        Some((
            u32::from(self.h_active.buffer.parse::<u16>().ok()?),
            u32::from(self.h_front.buffer.parse::<u16>().ok()?),
            u32::from(self.h_sync.buffer.parse::<u16>().ok()?),
            u32::from(self.h_back.buffer.parse::<u16>().ok()?),
        ))
    }

    pub(crate) fn vertical_parts(&self) -> Option<(u32, u32, u32, u32)> {
        Some((
            u32::from(self.v_active.buffer.parse::<u16>().ok()?),
            u32::from(self.v_front.buffer.parse::<u16>().ok()?),
            u32::from(self.v_sync.buffer.parse::<u16>().ok()?),
            u32::from(self.v_back.buffer.parse::<u16>().ok()?),
        ))
    }
}

#[derive(Debug, Clone)]
pub(crate) struct StandardResolutionEditor {
    width: TextInput,
    height: TextInput,
    refresh: TextInput,
    pub(crate) error: String,
    pub(crate) active_field: EditorField,
    pub(crate) mode: StandardEditorMode,
}

impl StandardResolutionEditor {
    pub(crate) fn from_timing(timing: StandardTiming, mode: StandardEditorMode) -> Self {
        Self {
            width: TextInput::new(timing.width.to_string()),
            height: TextInput::new(timing.height.to_string()),
            refresh: TextInput::new(timing.refresh_hz.to_string()),
            error: String::new(),
            active_field: EditorField::Width,
            mode,
        }
    }

    pub(crate) fn timing(&self) -> Result<StandardTiming, &'static str> {
        let width = self
            .width
            .buffer
            .parse::<u16>()
            .map_err(|_| "invalid width")?;
        let height = self
            .height
            .buffer
            .parse::<u16>()
            .map_err(|_| "invalid height")?;
        let refresh_hz = self
            .refresh
            .buffer
            .parse::<u16>()
            .map_err(|_| "refresh must be an integer")?;

        if !(256..=2288).contains(&width) {
            return Err("width must be 256..2288");
        }
        if !width.is_multiple_of(8) {
            return Err("width must be divisible by 8");
        }
        if !(60..=123).contains(&refresh_hz) {
            return Err("refresh must be 60..123 Hz");
        }

        let Some(aspect) = StandardTimingAspect::from_dimensions(width, height) else {
            return Err("height must match 16:10, 4:3, 5:4, or 16:9 exactly");
        };
        if width == 256 && height == 160 && refresh_hz == 61 {
            return Err("256x160 at 61 Hz encodes the unused-slot marker");
        }

        Ok(StandardTiming {
            slot: 0,
            width,
            height,
            refresh_hz,
            aspect,
        })
    }

    pub(crate) fn derived_text(&self) -> String {
        match self.timing() {
            Ok(timing) => [
                "Encodable EDID Standard Timing".to_string(),
                format!(
                    "Mode: {}x{} @ {} Hz",
                    timing.width, timing.height, timing.refresh_hz
                ),
                format!("Aspect: {}", timing.aspect.label()),
                "This writes one base-block standard timing slot.".to_string(),
            ]
            .join("\n"),
            Err(reason) => format!(
                "Not encodable: {reason}\nStandard timings cannot store arbitrary modelines; use Detailed resolutions for custom porch/pixel-clock control."
            ),
        }
    }

    pub(crate) fn input(&self, field: EditorField) -> &TextInput {
        match field {
            EditorField::Width => &self.width,
            EditorField::Height => &self.height,
            EditorField::Refresh => &self.refresh,
            _ => &self.width,
        }
    }

    pub(crate) fn active_input_mut(&mut self) -> &mut TextInput {
        match self.active_field {
            EditorField::Width => &mut self.width,
            EditorField::Height => &mut self.height,
            EditorField::Refresh => &mut self.refresh,
            _ => &mut self.width,
        }
    }

    pub(crate) fn next_field(&mut self) {
        self.active_field = match self.active_field {
            EditorField::Width => EditorField::Height,
            EditorField::Height => EditorField::Refresh,
            EditorField::Refresh => EditorField::Width,
            _ => EditorField::Width,
        };
    }

    pub(crate) fn previous_field(&mut self) {
        self.active_field = match self.active_field {
            EditorField::Width => EditorField::Refresh,
            EditorField::Height => EditorField::Width,
            EditorField::Refresh => EditorField::Height,
            _ => EditorField::Width,
        };
    }

    pub(crate) fn set_cursor_from_char_offset(&mut self, field: EditorField, offset: usize) {
        let input = match field {
            EditorField::Width => &mut self.width,
            EditorField::Height => &mut self.height,
            EditorField::Refresh => &mut self.refresh,
            _ => &mut self.width,
        };
        input.set_cursor_from_char_offset(offset);
    }

    pub(crate) fn move_cursor_left(&mut self) {
        self.active_input_mut().move_left();
    }

    pub(crate) fn move_cursor_right(&mut self) {
        self.active_input_mut().move_right();
    }

    pub(crate) fn move_cursor_home(&mut self) {
        self.active_input_mut().cursor = 0;
    }

    pub(crate) fn move_cursor_end(&mut self) {
        let input = self.active_input_mut();
        input.cursor = input.buffer.len();
    }

    pub(crate) fn backspace(&mut self) {
        self.active_input_mut().backspace();
    }

    pub(crate) fn delete(&mut self) {
        self.active_input_mut().delete();
    }

    #[cfg(feature = "gui")]
    pub(crate) fn set_field_text(&mut self, field: EditorField, value: String) {
        self.error.clear();
        let trimmed = value.trim().to_string();
        match field {
            EditorField::Width => self.width.set(trimmed),
            EditorField::Height => self.height.set(trimmed),
            EditorField::Refresh => self.refresh.set(trimmed),
            _ => {}
        }
    }

    pub(crate) fn insert_char(&mut self, value: char) {
        self.error.clear();
        if value.is_ascii_digit() {
            self.active_input_mut().insert(value);
        }
    }
}

fn format_refresh_hint(refresh_hz: f64) -> String {
    let text = format!("{refresh_hz:.3}");
    text.strip_suffix('0').unwrap_or(&text).to_string()
}

pub(crate) fn detailed_field_order() -> [(EditorField, &'static str); 19] {
    [
        (EditorField::Preset, "Timing"),
        (EditorField::Width, "H Active"),
        (EditorField::HFront, "H Front"),
        (EditorField::HSync, "H Sync"),
        (EditorField::HBack, "H Back"),
        (EditorField::HBlanking, "H Blank"),
        (EditorField::HTotal, "H Total"),
        (EditorField::Height, "V Active"),
        (EditorField::VFront, "V Front"),
        (EditorField::VSync, "V Sync"),
        (EditorField::VBack, "V Back"),
        (EditorField::VBlanking, "V Blank"),
        (EditorField::VTotal, "V Total"),
        (EditorField::HRate, "H Rate"),
        (EditorField::Refresh, "Refresh"),
        (EditorField::PixelClock, "Pixel kHz"),
        (EditorField::HPolarity, "H Pol"),
        (EditorField::VPolarity, "V Pol"),
        (EditorField::Interlaced, "Interlace"),
    ]
}

fn cycle_detailed_field(current: EditorField, delta: isize) -> EditorField {
    let order = detailed_field_order();
    let current = order
        .iter()
        .position(|(field, _)| *field == current)
        .unwrap_or(0);
    order[wrap_index(current, order.len(), delta)].0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorField {
    Width,
    Height,
    Refresh,
    HFront,
    HSync,
    HBack,
    HBlanking,
    HTotal,
    VFront,
    VSync,
    VBack,
    VBlanking,
    VTotal,
    HRate,
    PixelClock,
    Preset,
    HPolarity,
    VPolarity,
    Interlaced,
}

impl EditorField {
    pub(crate) fn is_text_field(self) -> bool {
        !matches!(
            self,
            Self::Preset | Self::HPolarity | Self::VPolarity | Self::Interlaced
        )
    }

    pub(crate) fn allows(self, value: char, input: &TextInput) -> bool {
        match self {
            Self::Width
            | Self::Height
            | Self::HFront
            | Self::HSync
            | Self::HBack
            | Self::HBlanking
            | Self::HTotal
            | Self::VFront
            | Self::VSync
            | Self::VBack
            | Self::VBlanking
            | Self::VTotal
            | Self::PixelClock => value.is_ascii_digit(),
            Self::HRate | Self::Refresh => {
                value.is_ascii_digit()
                    || ((value == '.' || value == ',') && !input.buffer.contains('.'))
            }
            Self::Preset | Self::HPolarity | Self::VPolarity | Self::Interlaced => false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TextInput {
    pub(crate) buffer: String,
    pub(crate) cursor: usize,
}

impl TextInput {
    pub(crate) fn new(buffer: String) -> Self {
        let cursor = buffer.len();
        Self { buffer, cursor }
    }

    pub(crate) fn set(&mut self, buffer: String) {
        self.buffer = buffer;
        self.cursor = self.buffer.len();
    }

    pub(crate) fn render(&self, active: bool) -> String {
        if !active {
            return self.buffer.clone();
        }
        let mut rendered = self.buffer.clone();
        rendered.insert(self.cursor, '|');
        rendered
    }

    pub(crate) fn insert(&mut self, value: char) {
        self.buffer.insert(self.cursor, value);
        self.cursor += value.len_utf8();
    }

    pub(crate) fn backspace(&mut self) {
        if let Some(previous) = previous_char_boundary(&self.buffer, self.cursor) {
            self.buffer.drain(previous..self.cursor);
            self.cursor = previous;
        }
    }

    pub(crate) fn delete(&mut self) {
        if let Some(next) = next_char_boundary(&self.buffer, self.cursor) {
            self.buffer.drain(self.cursor..next);
        }
    }

    pub(crate) fn move_left(&mut self) {
        if let Some(previous) = previous_char_boundary(&self.buffer, self.cursor) {
            self.cursor = previous;
        }
    }

    pub(crate) fn move_right(&mut self) {
        if let Some(next) = next_char_boundary(&self.buffer, self.cursor) {
            self.cursor = next;
        }
    }

    pub(crate) fn move_end(&mut self) {
        self.cursor = self.buffer.len();
    }

    pub(crate) fn set_cursor_from_char_offset(&mut self, offset: usize) {
        self.cursor = self
            .buffer
            .char_indices()
            .nth(offset)
            .map(|(index, _)| index)
            .unwrap_or(self.buffer.len());
    }
}

fn previous_char_boundary(value: &str, cursor: usize) -> Option<usize> {
    value[..cursor]
        .char_indices()
        .next_back()
        .map(|(index, _)| index)
}

fn next_char_boundary(value: &str, cursor: usize) -> Option<usize> {
    value[cursor..]
        .chars()
        .next()
        .map(|character| cursor + character.len_utf8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_edits_preserve_requested_refresh_and_saved_geometry() {
        let initial = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();

        for (preset, refresh) in [
            (TimingPreset::ExactReduced, "59.999"),
            (TimingPreset::AutomaticPc, "60.501"),
            (TimingPreset::CvtStandard, "75.001"),
            (TimingPreset::ExactReduced, "59.9995"),
        ] {
            for edit_refresh in [false, true] {
                let mut editor =
                    DetailedResolutionEditor::from_timing(initial.clone(), EditorMode::Add);
                editor.input_mut(EditorField::Refresh).set(refresh.into());
                let expected =
                    timing_for_preset(preset, editor.preset_request().unwrap(), Some(&initial))
                        .unwrap();

                if edit_refresh {
                    editor.preset = preset;
                    editor.after_text_edit(EditorField::Refresh);
                } else {
                    let index = TimingPreset::ALL
                        .iter()
                        .position(|candidate| *candidate == preset)
                        .unwrap();
                    editor.cycle_preset(index as isize);
                }

                assert_eq!(editor.input(EditorField::Refresh).buffer, refresh);
                assert_eq!(editor.manual_timing().unwrap(), expected);
                assert_eq!(editor.timing().unwrap(), expected);
            }
        }
    }

    #[test]
    fn typing_fractional_refresh_in_a_preset_preserves_the_input() {
        let initial = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let mut editor = DetailedResolutionEditor::from_timing(initial, EditorMode::Add);
        editor.preset = TimingPreset::ExactReduced;
        editor.active_field = EditorField::Refresh;
        editor.input_mut(EditorField::Refresh).set(String::new());
        for character in "59.999".chars() {
            editor.insert_char(character);
        }

        assert_eq!(editor.input(EditorField::Refresh).buffer, "59.999");
        assert_eq!(editor.timing().unwrap(), editor.manual_timing().unwrap());
        assert_eq!(editor.timing().unwrap().pixel_clock_khz, 140_400);
        assert_eq!(editor.timing().unwrap().v_total(), 1125);
    }

    #[test]
    fn interlaced_editor_and_exact_preset_use_frame_height_and_field_rate() {
        let timing = TimingDescriptor {
            pixel_clock_khz: 74_250,
            h_active: 1920,
            h_blanking: 280,
            h_front_porch: 88,
            h_sync_width: 44,
            h_back_porch: 148,
            v_active: 1080,
            v_blanking: 45,
            v_front_porch: 4,
            v_sync_width: 10,
            v_back_porch: 31,
            h_sync_positive: true,
            v_sync_positive: true,
            interlaced: true,
        };
        let mut editor = DetailedResolutionEditor::from_timing(timing.clone(), EditorMode::Add);
        assert_eq!(editor.input(EditorField::Height).buffer, "1080");
        assert_eq!(editor.input(EditorField::Refresh).buffer, "60.00");
        editor.set_pixel_clock_from_refresh();
        assert_eq!(editor.timing().unwrap(), timing);
        editor.input_mut(EditorField::Refresh).set("50.00".into());
        editor.set_pixel_clock_from_refresh();
        assert_eq!(editor.timing().unwrap().pixel_clock_khz, 61_875);
        editor.preset = TimingPreset::Exact;
        assert!((editor.timing().unwrap().refresh_hz().unwrap() - 50.0).abs() < 0.001);
        // Toggling interlace in a preset keeps the preset active and yields a valid timing.
        editor.toggle_field(EditorField::Interlaced);
        assert_eq!(editor.preset, TimingPreset::Exact);
        assert!(!editor.timing().unwrap().interlaced);
        assert!(editor.timing().unwrap().edid_vertical_fields().is_ok());
        assert!((editor.timing().unwrap().refresh_hz().unwrap() - 50.0).abs() < 0.001);
        editor.toggle_field(EditorField::Interlaced);
        assert_eq!(editor.preset, TimingPreset::Exact);
        assert!(editor.timing().unwrap().interlaced);
        assert!(editor.timing().unwrap().edid_vertical_fields().is_ok());

        // Toggling interlace in Manual mode preserves pixel clock and halves/doubles refresh.
        let mut manual_editor =
            DetailedResolutionEditor::from_timing(timing.clone(), EditorMode::Add);
        manual_editor
            .input_mut(EditorField::Refresh)
            .set("50.00".into());
        manual_editor.set_pixel_clock_from_refresh();
        manual_editor.toggle_field(EditorField::Interlaced);
        assert_eq!(
            manual_editor
                .input(EditorField::Refresh)
                .buffer
                .parse::<f64>()
                .unwrap(),
            25.0
        );
        manual_editor.toggle_field(EditorField::Interlaced);
        assert_eq!(
            manual_editor
                .input(EditorField::Refresh)
                .buffer
                .parse::<f64>()
                .unwrap(),
            50.0
        );
    }

    #[test]
    fn cycling_presets_and_typing_qft_refresh_preserve_base_timing() {
        let base = TimingDescriptor {
            pixel_clock_khz: 148_500,
            h_active: 1920,
            h_blanking: 280,
            h_front_porch: 88,
            h_sync_width: 44,
            h_back_porch: 148,
            v_active: 1080,
            v_blanking: 45,
            v_front_porch: 4,
            v_sync_width: 5,
            v_back_porch: 36,
            h_sync_positive: true,
            v_sync_positive: false,
            interlaced: false,
        };

        // Cycling right through all presets vs left 1 step must produce identical QFT timings.
        let mut right = DetailedResolutionEditor::from_timing(base.clone(), EditorMode::Add);
        for _ in 0..13 {
            right.cycle_preset(1);
        }
        assert_eq!(right.preset, TimingPreset::VerticalTotal);

        let mut left = DetailedResolutionEditor::from_timing(base.clone(), EditorMode::Add);
        left.cycle_preset(-1);
        assert_eq!(left.preset, TimingPreset::VerticalTotal);
        assert_eq!(right.timing().unwrap(), left.timing().unwrap());

        // Cycling right vs left to Exact preserves the base polarity (H+ V-).
        let mut exact_right = DetailedResolutionEditor::from_timing(base.clone(), EditorMode::Add);
        for _ in 0..6 {
            exact_right.cycle_preset(1);
        }
        assert_eq!(exact_right.preset, TimingPreset::Exact);
        assert_eq!(
            (
                exact_right.timing().unwrap().h_sync_positive,
                exact_right.timing().unwrap().v_sync_positive
            ),
            (true, false)
        );

        // Typing a refresh digit-by-digit in QFT must not drift away from base_timing pixel clock.
        let mut qft = DetailedResolutionEditor::from_timing(base.clone(), EditorMode::Add);
        qft.cycle_preset(-1);
        qft.active_field = EditorField::Refresh;
        qft.input_mut(EditorField::Refresh).set(String::new());
        for ch in "59.94".chars() {
            qft.insert_char(ch);
        }
        let direct = timing_for_preset(
            TimingPreset::VerticalTotal,
            CvtRequest {
                width: 1920,
                height: 1080,
                refresh_hz: 59.94,
                interlaced: false,
            },
            Some(&base),
        )
        .unwrap();
        assert_eq!(qft.timing().unwrap(), direct);
    }

    #[test]
    fn aggregate_blanking_fields_can_be_backspaced_and_preset_width_keeps_cursor() {
        let initial = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let mut editor = DetailedResolutionEditor::from_timing(initial.clone(), EditorMode::Add);
        editor.active_field = EditorField::HBlanking;
        // Backspace 160 -> 16 -> 1 -> "" without snapping back to 80.
        editor.backspace();
        assert_eq!(editor.input(EditorField::HBlanking).buffer, "16");
        assert!(editor.manual_timing().is_err());
        editor.backspace();
        assert_eq!(editor.input(EditorField::HBlanking).buffer, "1");
        editor.backspace();
        assert_eq!(editor.input(EditorField::HBlanking).buffer, "");
        for ch in "280".chars() {
            editor.insert_char(ch);
        }
        assert_eq!(editor.input(EditorField::HBlanking).buffer, "280");
        assert_eq!(editor.manual_timing().unwrap().h_back_porch, 200);

        // Mid-string width edit in preset mode keeps the cursor position.
        let mut preset_editor = DetailedResolutionEditor::from_timing(initial, EditorMode::Add);
        preset_editor.cycle_preset(1);
        preset_editor.active_field = EditorField::Width;
        preset_editor.input_mut(EditorField::Width).cursor = 1; // 1|920
        preset_editor.backspace(); // |920
        assert_eq!(preset_editor.input(EditorField::Width).cursor, 0);
        preset_editor.insert_char('2'); // 2|920
        assert_eq!(preset_editor.input(EditorField::Width).buffer, "2920");
    }

    #[test]
    fn standard_editor_rejects_unused_slot_marker_and_preserves_fractional_refresh_hint() {
        let editor = StandardResolutionEditor::from_timing(
            StandardTiming {
                slot: 0,
                width: 256,
                height: 160,
                refresh_hz: 61,
                aspect: StandardTimingAspect::SixteenTen,
            },
            StandardEditorMode::Add,
        );
        assert!(editor.timing().is_err());
        assert_eq!(format_refresh_hint(60.0), "60.00");
        assert_eq!(format_refresh_hint(23.976), "23.976");
    }

    #[test]
    fn text_paths_preserve_commas_while_refresh_accepts_decimal_commas() {
        let mut input = TextInput::new("/tmp/display".to_string());
        input.insert(',');
        assert_eq!(input.buffer, "/tmp/display,");
        let timing = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let mut editor = DetailedResolutionEditor::from_timing(timing, EditorMode::Add);
        editor.active_field = EditorField::Refresh;
        editor.input_mut(EditorField::Refresh).set("60".to_string());
        editor.insert_char(',');
        editor.insert_char('5');
        assert_eq!(editor.input(EditorField::Refresh).buffer, "60.5");
    }

    #[test]
    fn large_editor_totals_do_not_overflow_clock_calculations() {
        let timing = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let mut editor = DetailedResolutionEditor::from_timing(timing, EditorMode::Add);
        for field in [
            EditorField::Width,
            EditorField::Height,
            EditorField::HBack,
            EditorField::VBack,
        ] {
            editor.input_mut(field).set(u16::MAX.to_string());
        }
        editor.after_text_edit(EditorField::Width);
        editor.set_pixel_clock_from_h_rate();
        editor.update_rate_fields_from_pixel_clock(EditorField::PixelClock);
        assert!(editor.manual_timing().is_err());
    }

    #[test]
    fn text_input_moves_and_deletes_on_unicode_boundaries() {
        let mut input = TextInput::new("éx".to_string());

        input.move_left();
        assert_eq!(input.cursor, "é".len());
        input.backspace();
        assert_eq!(input.buffer, "x");
        assert_eq!(input.cursor, 0);
        assert!(input.buffer.is_char_boundary(input.cursor));
        input.delete();
        assert_eq!(input.buffer, "");
        assert!(input.render(true).contains('|'));
    }

    #[test]
    fn text_input_mouse_cursor_uses_character_indexes() {
        let mut input = TextInput::new("écran".to_string());

        input.set_cursor_from_char_offset(1);

        assert_eq!(input.cursor, "é".len());
        assert!(input.buffer.is_char_boundary(input.cursor));
    }

    #[test]
    fn lock_totals_survives_transient_overshoot_and_preset_max_refresh_stays_within_clock() {
        let initial = crate::timings::cvt_reduced_blanking(CvtRequest {
            width: 1920,
            height: 1080,
            refresh_hz: 60.0,
            interlaced: false,
        })
        .unwrap();
        let mut editor = DetailedResolutionEditor::from_timing(initial.clone(), EditorMode::Add);
        editor.set_manual_lock(ManualTimingLock::Totals);

        // Typing a transient overshoot (e.g. "548" while replacing "48" -> "56") must NOT corrupt HTotal.
        editor.input_mut(EditorField::HFront).set("548".to_string());
        editor.after_text_edit(EditorField::HFront);
        assert_eq!(
            editor.input(EditorField::HTotal).buffer,
            initial.h_total().to_string()
        );
        editor.input_mut(EditorField::HFront).set("56".to_string());
        editor.after_text_edit(EditorField::HFront);
        let after = editor.timing().unwrap();
        assert_eq!(after.h_total(), initial.h_total());
        assert_eq!(after.h_back_porch, initial.h_back_porch - 8);

        // Preset max_refresh_for_clock_khz must not overshoot 655.35 MHz in CVT-RB.
        editor.preset = TimingPreset::CvtRbStandard;
        let max_hz = editor.max_refresh_for_clock_khz(655_350).unwrap();
        let at_max = timing_for_preset(
            TimingPreset::CvtRbStandard,
            CvtRequest {
                width: 1920,
                height: 1080,
                refresh_hz: max_hz,
                interlaced: false,
            },
            None,
        )
        .unwrap();
        assert!(at_max.pixel_clock_khz <= 655_350);

        // QFT returns None for max_refresh_for_clock_khz.
        editor.preset = TimingPreset::VerticalTotal;
        assert_eq!(editor.max_refresh_for_clock_khz(655_350), None);
    }
}
