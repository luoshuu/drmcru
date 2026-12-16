mod detailed;
mod dialogs;

use super::shell::DrmcruShell;
use crate::app::editors::{DetailedResolutionEditor, EditorField, StandardResolutionEditor};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable, h_flex, v_flex};
use gpui_kit::*;

const DETAILED_TEXT_FIELDS: [EditorField; 15] = [
    EditorField::Width,
    EditorField::Height,
    EditorField::Refresh,
    EditorField::PixelClock,
    EditorField::HRate,
    EditorField::HFront,
    EditorField::HSync,
    EditorField::HBack,
    EditorField::HBlanking,
    EditorField::HTotal,
    EditorField::VFront,
    EditorField::VSync,
    EditorField::VBack,
    EditorField::VBlanking,
    EditorField::VTotal,
];

#[derive(Default)]
pub(crate) struct GuiEditorBindings {
    pub(crate) detailed: Option<(u64, DetailedBindings)>,
    pub(crate) standard: Option<(u64, StandardBindings)>,
    pub(crate) vrr: Option<(u64, VrrBindings)>,
    pub(crate) import: Option<(u64, ImportBindings)>,
}

pub(crate) struct DetailedBindings {
    fields: [(EditorField, Entity<InputState>); 15],
    _subscriptions: Vec<Subscription>,
}

impl DetailedBindings {
    pub(crate) fn input_for(&self, field: EditorField) -> &Entity<InputState> {
        &self
            .fields
            .iter()
            .find(|(candidate, _)| *candidate == field)
            .expect("detailed editor text field exists")
            .1
    }

    pub(crate) fn sync_from_state(
        &self,
        editor: &DetailedResolutionEditor,
        skip: Option<EditorField>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (field, entity) in &self.fields {
            if Some(*field) == skip {
                continue;
            }
            let expected = editor.input(*field).buffer.as_str();
            if entity.read(cx).value().as_ref() != expected {
                let value = expected.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                });
            }
        }
    }
}

pub(crate) struct StandardBindings {
    pub(crate) width: Entity<InputState>,
    pub(crate) height: Entity<InputState>,
    pub(crate) refresh: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl StandardBindings {
    pub(crate) fn sync_from_state(
        &self,
        editor: &StandardResolutionEditor,
        window: &mut Window,
        cx: &mut App,
    ) {
        for (field, entity) in [
            (EditorField::Width, &self.width),
            (EditorField::Height, &self.height),
            (EditorField::Refresh, &self.refresh),
        ] {
            let expected = editor.input(field).buffer.as_str();
            if entity.read(cx).value().as_ref() != expected {
                let value = expected.to_string();
                entity.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                });
            }
        }
    }
}

pub(crate) struct VrrBindings {
    pub(crate) min_hz: Entity<InputState>,
    pub(crate) max_hz: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

pub(crate) struct ImportBindings {
    pub(crate) path: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl DrmcruShell {
    pub(super) fn update_detailed_editor(
        &mut self,
        skip: Option<EditorField>,
        window: &mut Window,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut DetailedResolutionEditor),
    ) {
        if let Some(ed) = self.state.detailed_editor.as_mut() {
            update(ed);
        }
        if let (Some(ed), Some((_, bindings))) = (
            self.state.detailed_editor.as_ref(),
            self.editors.detailed.as_ref(),
        ) {
            bindings.sync_from_state(ed, skip, window, cx);
        }
        cx.notify();
    }

    pub(crate) fn sync_editor_bindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let generation = self.state.modal_generation;

        // Detailed editor
        if let Some(editor) = self.state.detailed_editor.as_ref() {
            let stale = self
                .editors
                .detailed
                .as_ref()
                .is_none_or(|(bound_gen, _)| *bound_gen != generation);
            if stale {
                let mut subscriptions = Vec::with_capacity(DETAILED_TEXT_FIELDS.len());
                let fields = DETAILED_TEXT_FIELDS.map(|field| {
                    let initial = editor.input(field).buffer.clone();
                    let entity = cx.new(|cx| InputState::new(window, cx).default_value(initial));
                    let sub = cx.subscribe_in(
                        &entity,
                        window,
                        move |this, input, event: &InputEvent, window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                this.update_detailed_editor(Some(field), window, cx, |ed| {
                                    ed.set_field_text(field, value);
                                });
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_detailed_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    );
                    subscriptions.push(sub);
                    (field, entity)
                });
                self.editors.detailed = Some((
                    generation,
                    DetailedBindings {
                        fields,
                        _subscriptions: subscriptions,
                    },
                ));
            }
        } else {
            self.editors.detailed = None;
        }

        // Standard editor
        if let Some(editor) = self.state.standard_editor.as_ref() {
            let stale = self
                .editors
                .standard
                .as_ref()
                .is_none_or(|(bound_gen, _)| *bound_gen != generation);
            if stale {
                let width_val = editor.input(EditorField::Width).buffer.clone();
                let height_val = editor.input(EditorField::Height).buffer.clone();
                let refresh_val = editor.input(EditorField::Refresh).buffer.clone();
                let width = cx.new(|cx| InputState::new(window, cx).default_value(width_val));
                let height = cx.new(|cx| InputState::new(window, cx).default_value(height_val));
                let refresh = cx.new(|cx| InputState::new(window, cx).default_value(refresh_val));

                let mut subscriptions = Vec::with_capacity(3);
                for (field, entity) in [
                    (EditorField::Width, &width),
                    (EditorField::Height, &height),
                    (EditorField::Refresh, &refresh),
                ] {
                    subscriptions.push(cx.subscribe_in(
                        entity,
                        window,
                        move |this, input, event: &InputEvent, _window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().to_string();
                                if let Some(ed) = this.state.standard_editor.as_mut() {
                                    ed.set_field_text(field, value);
                                }
                                cx.notify();
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_standard_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    ));
                }
                self.editors.standard = Some((
                    generation,
                    StandardBindings {
                        width,
                        height,
                        refresh,
                        _subscriptions: subscriptions,
                    },
                ));
            }
        } else {
            self.editors.standard = None;
        }

        // VRR editor
        if let Some(editor) = self.state.vrr_editor.as_ref() {
            let stale = self
                .editors
                .vrr
                .as_ref()
                .is_none_or(|(bound_gen, _)| *bound_gen != generation);
            if stale {
                let min_val = editor.inputs[0].buffer.clone();
                let max_val = editor.inputs[1].buffer.clone();
                let min_hz = cx.new(|cx| InputState::new(window, cx).default_value(min_val));
                let max_hz = cx.new(|cx| InputState::new(window, cx).default_value(max_val));
                let mut subscriptions = Vec::with_capacity(2);
                for (index, entity) in [(0usize, &min_hz), (1usize, &max_hz)] {
                    subscriptions.push(cx.subscribe_in(
                        entity,
                        window,
                        move |this, input, event: &InputEvent, _window, cx| match event {
                            InputEvent::Change => {
                                let value = input.read(cx).value().trim().to_string();
                                if let Some(ed) = this.state.vrr_editor.as_mut() {
                                    ed.inputs[index].set(value);
                                    ed.error.clear();
                                }
                                cx.notify();
                            }
                            InputEvent::PressEnter { .. } => {
                                this.state.apply_vrr_editor();
                                cx.notify();
                            }
                            _ => {}
                        },
                    ));
                }
                self.editors.vrr = Some((
                    generation,
                    VrrBindings {
                        min_hz,
                        max_hz,
                        _subscriptions: subscriptions,
                    },
                ));
            }
        } else {
            self.editors.vrr = None;
        }

        // Fallback import path dialog
        if let Some(dialog) = self.state.import_dialog.as_ref() {
            let stale = self
                .editors
                .import
                .as_ref()
                .is_none_or(|(bound_gen, _)| *bound_gen != generation);
            if stale {
                let initial = dialog.path.buffer.clone();
                let path = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(initial)
                        .placeholder("/path/to/edid.bin")
                });
                let sub = cx.subscribe_in(
                    &path,
                    window,
                    |this, input, event: &InputEvent, _window, cx| match event {
                        InputEvent::Change => {
                            let value = input.read(cx).value().to_string();
                            if let Some(dialog) = this.state.import_dialog.as_mut() {
                                dialog.path.set(value);
                            }
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => {
                            this.state.apply_import_dialog();
                            cx.notify();
                        }
                        _ => {}
                    },
                );
                self.editors.import = Some((
                    generation,
                    ImportBindings {
                        path,
                        _subscriptions: vec![sub],
                    },
                ));
            }
        } else {
            self.editors.import = None;
        }
    }
}

pub(super) fn labeled_input(
    label: &'static str,
    state: &Entity<InputState>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    v_flex()
        .flex_1()
        .min_w_0()
        .gap(px(4.0))
        .child(div().text_xs().text_color(muted).child(label))
        .child(Input::new(state).small())
}

pub(super) fn timing_matrix_row(
    label: &'static str,
    h_state: &Entity<InputState>,
    v_state: &Entity<InputState>,
    muted: Hsla,
) -> impl IntoElement + use<> {
    h_flex()
        .gap(px(8.0))
        .items_center()
        .child(div().w(px(95.0)).text_xs().text_color(muted).child(label))
        .child(div().flex_1().min_w_0().child(Input::new(h_state).small()))
        .child(div().flex_1().min_w_0().child(Input::new(v_state).small()))
}
