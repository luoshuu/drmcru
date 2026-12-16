use crate::edid::CtaDtdSlot;
use crate::models::{CtaVideoDescriptor, DisplayIdDetailedTiming, TimingDescriptor};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExtensionRow {
    Video {
        extension_index: u8,
        descriptor: CtaVideoDescriptor,
    },
    Dtd(CtaDtdSlot),
    DisplayIdDtd(DisplayIdDetailedTiming),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ModeKey {
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) refresh_millihz: u32,
    pub(crate) interlaced: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModeProvenance {
    pub(crate) key: ModeKey,
    pub(crate) sources: Vec<String>,
}

impl ModeKey {
    pub(crate) fn new(width: u16, height: u16, refresh_hz: f64, interlaced: bool) -> Self {
        Self {
            width,
            height,
            refresh_millihz: (refresh_hz * 1000.0)
                .round()
                .clamp(0.0, f64::from(u32::MAX)) as u32,
            interlaced,
        }
    }

    pub(crate) fn from_timing(timing: &TimingDescriptor) -> Option<Self> {
        Some(Self::new(
            timing.h_active,
            timing.v_active,
            timing.refresh_hz()?,
            timing.interlaced,
        ))
    }

    pub(crate) fn refresh_hz(self) -> f64 {
        f64::from(self.refresh_millihz) / 1000.0
    }
}

pub(crate) fn push_mode_source(
    map: &mut BTreeMap<ModeKey, Vec<String>>,
    key: ModeKey,
    source: String,
) {
    let sources = map.entry(key).or_default();
    if !sources.iter().any(|existing| existing == &source) {
        sources.push(source);
    }
}
