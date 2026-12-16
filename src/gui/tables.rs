use super::modals::{empty_table_notice, pill_badge};
use super::shell::{DrmcruShell, ModeTab};
use crate::app::{ExtensionRow, FocusArea, ModeKey, ResolutionSection, SectionAction};
use crate::models::CtaVideoDescriptor;
use crate::workspace::format_location;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
enum BtnStyle {
    Primary,
    Default,
    DangerOutline,
    Ghost,
}

#[derive(Clone, Copy)]
enum ToolbarKind {
    Section(ResolutionSection, SectionAction),
    CopyClipboard,
    PasteClipboard,
}

fn toolbar_btn(
    id: &'static str,
    label: &'static str,
    style: BtnStyle,
    disabled: bool,
    kind: ToolbarKind,
    cx: &mut Context<DrmcruShell>,
) -> Button {
    let btn = Button::new(id).small().label(label).disabled(disabled);
    let btn = match style {
        BtnStyle::Primary => btn.primary(),
        BtnStyle::Default => btn,
        BtnStyle::DangerOutline => btn.danger().outline(),
        BtnStyle::Ghost => btn.ghost(),
    };
    btn.on_click(cx.listener(move |this, _, _, cx| {
        if this.has_blocking_overlay() {
            return;
        }
        match kind {
            ToolbarKind::Section(sec, act) => {
                this.state.activate_section_action(sec, act);
                cx.notify();
            }
            ToolbarKind::CopyClipboard => this.copy_selected_row_with_system_clipboard(cx),
            ToolbarKind::PasteClipboard => this.paste_row_from_clipboard(cx),
        }
    }))
}

fn table_header(theme: &Theme) -> Div {
    h_flex()
        .w_full()
        .gap(px(10.0))
        .px(px(12.0))
        .py(px(7.0))
        .bg(theme.list_head)
        .border_b_1()
        .border_color(theme.border)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted_foreground)
}

#[derive(Clone)]
struct DetailedRowDrag {
    index: usize,
    label: String,
}

struct DetailedDragPreview {
    label: String,
}

impl Render for DetailedDragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .px(px(10.0))
            .py(px(6.0))
            .gap(px(8.0))
            .items_center()
            .rounded(theme.radius)
            .bg(theme.popover)
            .border_1()
            .border_color(theme.primary)
            .shadow_md()
            .child(div().text_xs().text_color(theme.primary).child("⋮⋮"))
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.foreground)
                    .child(self.label.clone()),
            )
    }
}

fn table_row(
    id: String,
    selected: bool,
    blocking: bool,
    py_px: f32,
    theme: &Theme,
) -> Stateful<Div> {
    let primary = theme.primary;
    h_flex()
        .id(ElementId::Name(id.into()))
        .relative()
        .w_full()
        .gap(px(10.0))
        .px(px(12.0))
        .py(px(py_px))
        .items_center()
        .when(!blocking, |this| this.cursor_pointer())
        .border_b_1()
        .border_color(theme.border)
        .bg(if selected {
            primary.opacity(0.22)
        } else {
            theme.colors.list
        })
        .when(!blocking, |this| {
            this.hover(move |style| {
                style.bg(if selected {
                    primary.opacity(0.26)
                } else {
                    primary.opacity(0.08)
                })
            })
        })
        .when(selected, |this| {
            this.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(3.0))
                    .bg(primary),
            )
        })
}

impl DrmcruShell {
    pub(super) fn render_main_pane(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let provenance = self.state.mode_provenance_map();

        let detailed_count = self.state.working_dtds().len();
        let standard_count = self.state.working_standard_timings().len();
        let extension_count = self.state.working_extension_rows().len();
        let established_count = self
            .state
            .selected_edid()
            .map(|edid| edid.established_timings.len())
            .unwrap_or(0);

        let tabs = [
            (ModeTab::Detailed, "Detailed", detailed_count),
            (ModeTab::Standard, "Standard", standard_count),
            (ModeTab::Extension, "Extensions", extension_count),
            (ModeTab::Established, "Established", established_count),
        ];

        let tab_border = theme.border;
        let tab_primary = theme.primary;
        let tab_fg = theme.foreground;
        let tab_muted_fg = theme.muted_foreground;
        let tab_secondary = theme.secondary;
        let tab_radius = theme.radius;
        let tab_mono = theme.mono_font_family.clone();
        let blocking = self.has_blocking_overlay();

        let tab_bar = h_flex()
            .w_full()
            .flex_wrap()
            .px(px(16.0))
            .pt(px(10.0))
            .gap(px(6.0))
            .border_b_1()
            .border_color(tab_border)
            .children(tabs.into_iter().map(|(tab, label, count)| {
                let active = self.active_tab == tab;
                div()
                    .id(ElementId::Name(format!("mode-tab-{label}").into()))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .px(px(12.0))
                    .py(px(8.0))
                    .when(!blocking, |this| this.cursor_pointer())
                    .border_b_2()
                    .border_color(if active {
                        tab_primary
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .text_sm()
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { tab_fg } else { tab_muted_fg })
                    .when(!blocking, |this| {
                        this.hover(move |style| style.text_color(tab_fg))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.has_blocking_overlay() {
                            return;
                        }
                        this.set_tab(tab, cx);
                    }))
                    .child(
                        h_flex().gap(px(6.0)).items_center().child(label).child(
                            div()
                                .font_family(tab_mono.clone())
                                .text_xs()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(tab_radius)
                                .bg(tab_secondary)
                                .text_color(tab_muted_fg)
                                .child(format!("{count}")),
                        ),
                    )
            }));

        let validation_issues = self
            .state
            .selected_workspace()
            .map(|workspace| workspace.validate())
            .unwrap_or_default();
        let diff_lines = self
            .state
            .selected_workspace()
            .filter(|workspace| workspace.has_changes())
            .map(|workspace| workspace.diff_summary())
            .unwrap_or_default();

        let toolbar = self.render_section_toolbar(cx);
        let table_content = match self.active_tab {
            ModeTab::Detailed => self
                .render_detailed_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Standard => self
                .render_standard_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Extension => self
                .render_extension_table(&provenance, cx)
                .into_any_element(),
            ModeTab::Established => self
                .render_established_table(&provenance, cx)
                .into_any_element(),
        };

        let theme = cx.theme();
        let bg = theme.background;
        let border = theme.border;
        let group_box = theme.group_box;
        let danger = theme.danger;
        let warning = theme.warning;
        let mono_font = theme.mono_font_family.clone();

        v_flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(bg)
            .child(tab_bar)
            .child(toolbar)
            .child(
                div()
                    .id("mode-table-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_scrollbar()
                    .px(px(16.0))
                    .py(px(10.0))
                    .child(table_content),
            )
            .when(
                !validation_issues.is_empty() || !diff_lines.is_empty(),
                |this| {
                    this.child(
                        v_flex()
                            .px(px(16.0))
                            .py(px(8.0))
                            .gap(px(4.0))
                            .border_t_1()
                            .border_color(border)
                            .bg(group_box)
                            .children(validation_issues.into_iter().take(2).map(|issue| {
                                div()
                                    .text_xs()
                                    .text_color(danger)
                                    .child(format!("Validation error: {}", issue.message))
                            }))
                            .children(diff_lines.into_iter().take(2).map(|line| {
                                div()
                                    .font_family(mono_font.clone())
                                    .text_xs()
                                    .text_color(warning)
                                    .child(format!("Pending change: {line}"))
                            })),
                    )
                },
            )
    }

    fn render_section_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let blocking = self.has_blocking_overlay();
        let has_workspace = self.state.selected_workspace().is_some();
        let has_changes = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.has_changes());
        let can_undo = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.can_undo());
        let can_redo = self
            .state
            .selected_workspace()
            .is_some_and(|workspace| workspace.can_redo());

        let bar = h_flex()
            .w_full()
            .flex_wrap()
            .px(px(16.0))
            .py(px(8.0))
            .gap(px(6.0))
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.group_box);

        let left = match self.active_tab {
            ModeTab::Detailed => {
                let selected = self.state.selected_detailed.is_some();
                let count = self.state.working_dtds().len();
                let sec = ResolutionSection::Detailed;
                let items: [(&str, &str, BtnStyle, bool, ToolbarKind); 6] = [
                    (
                        "dtd-add",
                        "Add",
                        BtnStyle::Primary,
                        !has_workspace,
                        ToolbarKind::Section(sec, SectionAction::Add),
                    ),
                    (
                        "dtd-edit",
                        "Edit",
                        BtnStyle::Default,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Edit),
                    ),
                    (
                        "dtd-copy",
                        "Copy",
                        BtnStyle::Default,
                        !selected,
                        ToolbarKind::CopyClipboard,
                    ),
                    (
                        "dtd-paste",
                        "Paste",
                        BtnStyle::Default,
                        !has_workspace,
                        ToolbarKind::PasteClipboard,
                    ),
                    (
                        "dtd-delete",
                        "Delete",
                        BtnStyle::DangerOutline,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Delete),
                    ),
                    (
                        "dtd-delete-all",
                        "Clear All",
                        BtnStyle::Ghost,
                        count == 0,
                        ToolbarKind::Section(sec, SectionAction::DeleteAll),
                    ),
                ];
                h_flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .items_center()
                    .children(items.into_iter().map(|(id, lbl, st, dis, kind)| {
                        toolbar_btn(id, lbl, st, dis || blocking, kind, cx)
                    }))
            }
            ModeTab::Standard => {
                let selected = self.state.selected_standard.is_some();
                let count = self.state.working_standard_timings().len();
                let sec = ResolutionSection::Standard;
                let items: [(&str, &str, BtnStyle, bool, ToolbarKind); 4] = [
                    (
                        "std-add",
                        "Add",
                        BtnStyle::Primary,
                        !has_workspace,
                        ToolbarKind::Section(sec, SectionAction::Add),
                    ),
                    (
                        "std-edit",
                        "Edit",
                        BtnStyle::Default,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Edit),
                    ),
                    (
                        "std-delete",
                        "Delete",
                        BtnStyle::DangerOutline,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Delete),
                    ),
                    (
                        "std-delete-all",
                        "Clear All",
                        BtnStyle::Ghost,
                        count == 0,
                        ToolbarKind::Section(sec, SectionAction::DeleteAll),
                    ),
                ];
                h_flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .items_center()
                    .children(items.into_iter().map(|(id, lbl, st, dis, kind)| {
                        toolbar_btn(id, lbl, st, dis || blocking, kind, cx)
                    }))
            }
            ModeTab::Extension => {
                let selected = self.state.selected_extension.is_some();
                let sec = ResolutionSection::Extension;
                let items: [(&str, &str, BtnStyle, bool, ToolbarKind); 6] = [
                    (
                        "ext-add",
                        "Add CTA DTD",
                        BtnStyle::Primary,
                        !has_workspace,
                        ToolbarKind::Section(sec, SectionAction::Add),
                    ),
                    (
                        "ext-edit",
                        "Edit / Copy",
                        BtnStyle::Default,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Edit),
                    ),
                    (
                        "ext-copy",
                        "Copy",
                        BtnStyle::Default,
                        !selected,
                        ToolbarKind::CopyClipboard,
                    ),
                    (
                        "ext-paste",
                        "Paste",
                        BtnStyle::Default,
                        !has_workspace,
                        ToolbarKind::PasteClipboard,
                    ),
                    (
                        "ext-delete",
                        "Delete",
                        BtnStyle::DangerOutline,
                        !selected,
                        ToolbarKind::Section(sec, SectionAction::Delete),
                    ),
                    (
                        "ext-delete-all",
                        "Clear CTA DTDs",
                        BtnStyle::Ghost,
                        !has_workspace,
                        ToolbarKind::Section(sec, SectionAction::DeleteAll),
                    ),
                ];
                h_flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .items_center()
                    .children(items.into_iter().map(|(id, lbl, st, dis, kind)| {
                        toolbar_btn(id, lbl, st, dis || blocking, kind, cx)
                    }))
            }
            ModeTab::Established => {
                let selected = self.state.selected_established;
                h_flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        Button::new("est-clone")
                            .primary()
                            .small()
                            .label("Customize as DTD")
                            .disabled(!has_workspace || selected.is_none() || blocking)
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.has_blocking_overlay() {
                                    return;
                                }
                                if let Some(index) = this.state.selected_established {
                                    this.state.open_editor_for_established_row(index);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(
                                "Double-click any mode to edit or clone as a custom Detailed Timing",
                            ),
                    )
            }
        };

        let right = h_flex()
            .flex_shrink_0()
            .gap(px(6.0))
            .items_center()
            .child(
                Button::new("workspace-undo")
                    .ghost()
                    .small()
                    .label("Undo")
                    .disabled(!can_undo || blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.has_blocking_overlay() {
                            return;
                        }
                        this.state.undo_workspace();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("workspace-redo")
                    .ghost()
                    .small()
                    .label("Redo")
                    .disabled(!can_redo || blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.has_blocking_overlay() {
                            return;
                        }
                        this.state.redo_workspace();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("reset-workspace")
                    .ghost()
                    .small()
                    .label("Reset")
                    .disabled(!has_changes || blocking)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.has_blocking_overlay() {
                            return;
                        }
                        this.state.reset_workspace();
                        cx.notify();
                    })),
            );

        bar.child(left).child(right)
    }

    fn render_detailed_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_dtds();
        let blocking = self.has_blocking_overlay();

        if rows.is_empty() {
            return empty_table_notice(
                "No detailed timings in this EDID workspace. Click Add to create a custom resolution.",
                theme,
            )
            .into_any_element();
        }

        let header = table_header(theme)
            .rounded_t(theme.radius)
            .child(div().w(px(22.0)).flex_shrink_0().whitespace_nowrap())
            .child(
                div()
                    .w(px(195.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("MODE"),
            )
            .child(
                div()
                    .w(px(105.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("PIXEL CLOCK"),
            )
            .child(
                div()
                    .w(px(115.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("H × V TOTAL"),
            )
            .child(
                div()
                    .w(px(70.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("SYNC"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.0))
                    .whitespace_nowrap()
                    .child("LOCATION"),
            );

        let row_count = rows.len();
        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_detailed == Some(index);
            let mode_label = row.timing.hyprland_mode();
            let pclk_mhz = f64::from(row.timing.pixel_clock_khz) / 1000.0;
            let totals = format!("{} × {}", row.timing.h_total(), row.timing.v_total());
            let sync = format!(
                "H{} V{}{}",
                if row.timing.h_sync_positive { "+" } else { "-" },
                if row.timing.v_sync_positive { "+" } else { "-" },
                if row.timing.interlaced { " i" } else { "" }
            );
            let source_count = ModeKey::from_timing(&row.timing)
                .and_then(|key| provenance.get(&key))
                .map_or(0, Vec::len);

            let drag_label = mode_label.clone();
            table_row(
                format!("detailed-row-{index}"),
                selected,
                blocking,
                9.0,
                theme,
            )
            .when(!blocking && row_count > 1, |this| {
                this.on_drag(
                    DetailedRowDrag {
                        index,
                        label: drag_label,
                    },
                    |drag, _offset, _window, cx| {
                        cx.new(|_| DetailedDragPreview {
                            label: drag.label.clone(),
                        })
                    },
                )
                .drag_over::<DetailedRowDrag>(move |style, dragged, _window, cx| {
                    if dragged.index == index {
                        return style;
                    }
                    let accent = cx.theme().primary;
                    let style = style.bg(accent.opacity(0.14));
                    if dragged.index > index {
                        style.border_t_2().border_color(accent)
                    } else {
                        style.border_b_2().border_color(accent)
                    }
                })
                .on_drop(cx.listener(
                    move |this, dragged: &DetailedRowDrag, _, cx| {
                        if this.has_blocking_overlay() || dragged.index == index {
                            return;
                        }
                        this.state.reorder_detailed(dragged.index, index);
                        cx.notify();
                    },
                ))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if this.has_blocking_overlay() {
                    return;
                }
                this.state.selected_detailed = Some(index);
                this.state.focus = FocusArea::Detailed;
                if event.click_count() >= 2 {
                    this.state.edit_selected_detailed();
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(22.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(if row_count > 1 {
                        theme.muted_foreground
                    } else {
                        theme.muted_foreground.opacity(0.35)
                    })
                    .when(!blocking && row_count > 1, |this| this.cursor_grab())
                    .child("⋮⋮"),
            )
            .child(
                div()
                    .w(px(195.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(mode_label),
            )
            .child(
                div()
                    .w(px(105.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{pclk_mhz:.2} MHz")),
            )
            .child(
                div()
                    .w(px(115.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(totals),
            )
            .child(
                div()
                    .w(px(70.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(sync),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(180.0))
                    .overflow_hidden()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format_location(row.location)),
                    )
                    .when(source_count > 1, |this| {
                        this.child(pill_badge(
                            format!("{source_count} sources"),
                            theme.info.opacity(0.18),
                            theme.info,
                        ))
                    }),
            )
        });

        v_flex()
            .w_full()
            .min_w(px(760.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }

    fn render_standard_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_standard_timings();
        let blocking = self.has_blocking_overlay();

        if rows.is_empty() {
            return empty_table_notice("No standard timings in this EDID base block.", theme)
                .into_any_element();
        }

        let header = table_header(theme)
            .child(
                div()
                    .w(px(90.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("SLOT"),
            )
            .child(
                div()
                    .w(px(200.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("MODE"),
            )
            .child(
                div()
                    .w(px(95.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("ASPECT"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.0))
                    .whitespace_nowrap()
                    .child("PROVENANCE"),
            );

        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_standard == Some(index);
            let key = ModeKey::new(
                row.timing.width,
                row.timing.height,
                f64::from(row.timing.refresh_hz),
                false,
            );
            let source_count = provenance.get(&key).map_or(0, Vec::len);

            table_row(
                format!("standard-row-{index}"),
                selected,
                blocking,
                9.0,
                theme,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if this.has_blocking_overlay() {
                    return;
                }
                this.state.selected_standard = Some(index);
                this.state.focus = FocusArea::Standard;
                if event.click_count() >= 2 {
                    this.state.edit_selected_standard();
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(90.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("Slot {}", row.slot)),
            )
            .child(
                div()
                    .w(px(200.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(format!(
                        "{}×{} @ {} Hz",
                        row.timing.width, row.timing.height, row.timing.refresh_hz
                    )),
            )
            .child(
                div()
                    .w(px(95.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(row.timing.aspect.label()),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(120.0))
                    .when(source_count > 1, |this| {
                        this.child(pill_badge(
                            format!("{source_count} sources"),
                            theme.info.opacity(0.18),
                            theme.info,
                        ))
                    }),
            )
        });

        v_flex()
            .w_full()
            .min_w(px(560.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }

    fn render_extension_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let rows = self.state.working_extension_rows();
        let blocking = self.has_blocking_overlay();

        let block_cards = self
            .state
            .selected_edid()
            .map(|edid| {
                let mut cards = Vec::new();
                for cta in &edid.cta_blocks {
                    cards.push(extension_block_card(
                        format!(
                            "CTA-861 Ext {} rev {} · {} DTDs used, {} free",
                            cta.extension_index,
                            cta.revision,
                            cta.detailed_timings.len(),
                            cta.available_dtd_slots
                        ),
                        cta.checksum_valid,
                        theme,
                    ));
                }
                for displayid in &edid.displayid_blocks {
                    cards.push(extension_block_card(
                        format!(
                            "DisplayID Ext {} v{}.{} · {} Type I DTDs (read-only)",
                            displayid.extension_index,
                            displayid.version_major,
                            displayid.version_minor,
                            displayid.detailed_timings.len()
                        ),
                        displayid.checksum_valid,
                        theme,
                    ));
                }
                cards
            })
            .unwrap_or_default();

        if rows.is_empty() && block_cards.is_empty() {
            return empty_table_notice("No CTA-861 or DisplayID extension blocks found.", theme)
                .into_any_element();
        }

        let header = table_header(theme)
            .child(
                div()
                    .w(px(155.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("KIND"),
            )
            .child(
                div()
                    .w(px(220.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("MODE"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.0))
                    .whitespace_nowrap()
                    .child("STATUS / PROVENANCE"),
            );

        let items = rows.into_iter().enumerate().map(|(index, row)| {
            let selected = self.state.selected_extension == Some(index);
            let (kind, primary, secondary, source_count) = match row {
                ExtensionRow::Video {
                    extension_index,
                    descriptor,
                } => {
                    let count = match &descriptor {
                        CtaVideoDescriptor::Known(mode) => provenance
                            .get(&ModeKey::new(
                                mode.width,
                                mode.height,
                                mode.refresh_hz(),
                                mode.interlaced,
                            ))
                            .map_or(0, Vec::len),
                        CtaVideoDescriptor::Unknown { .. } => 0,
                    };
                    (
                        format!("CTA ext {extension_index} VIC"),
                        descriptor.label(),
                        "Read-only CTA video block".to_string(),
                        count,
                    )
                }
                ExtensionRow::Dtd(slot) => {
                    let (mode, count) = if let Some(timing) = &slot.timing {
                        (
                            timing.hyprland_mode(),
                            ModeKey::from_timing(timing)
                                .and_then(|key| provenance.get(&key))
                                .map_or(0, Vec::len),
                        )
                    } else if slot.occupied_unknown {
                        ("[occupied unknown DTD]".to_string(), 0)
                    } else {
                        ("[free DTD slot]".to_string(), 0)
                    };
                    (
                        format!("CTA DTD {}.{}", slot.extension_index, slot.slot),
                        mode,
                        if slot.checksum_valid {
                            "Editable slot".to_string()
                        } else {
                            "Checksum invalid".to_string()
                        },
                        count,
                    )
                }
                ExtensionRow::DisplayIdDtd(row) => {
                    let count = ModeKey::from_timing(&row.timing)
                        .and_then(|key| provenance.get(&key))
                        .map_or(0, Vec::len);
                    (
                        format!("DisplayID {}.{}", row.extension_index, row.descriptor_index),
                        row.timing.hyprland_mode(),
                        if row.preferred {
                            "Read-only · Preferred".to_string()
                        } else {
                            "Read-only (Copy to DTD)".to_string()
                        },
                        count,
                    )
                }
            };

            table_row(
                format!("extension-row-{index}"),
                selected,
                blocking,
                8.0,
                theme,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if this.has_blocking_overlay() {
                    return;
                }
                this.state.selected_extension = Some(index);
                this.state.focus = FocusArea::Extension;
                if event.click_count() >= 2 {
                    this.state.open_editor_for_extension_row(index);
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(155.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(kind),
            )
            .child(
                div()
                    .w(px(220.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(primary),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(180.0))
                    .overflow_hidden()
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(secondary),
                    )
                    .when(source_count > 1, |this| {
                        this.child(pill_badge(
                            format!("{source_count} sources"),
                            theme.info.opacity(0.18),
                            theme.info,
                        ))
                    }),
            )
        });

        v_flex()
            .w_full()
            .gap(px(10.0))
            .children(block_cards)
            .child(
                v_flex()
                    .w_full()
                    .min_w(px(600.0))
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(header)
                    .children(items),
            )
            .into_any_element()
    }

    fn render_established_table(
        &self,
        provenance: &BTreeMap<ModeKey, Vec<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let timings = self
            .state
            .selected_edid()
            .map(|edid| edid.established_timings.clone())
            .unwrap_or_default();
        let blocking = self.has_blocking_overlay();

        if timings.is_empty() {
            return empty_table_notice("No established timings advertised by this EDID.", theme)
                .into_any_element();
        }

        let header = table_header(theme)
            .child(
                div()
                    .w(px(160.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("RESOLUTION"),
            )
            .child(
                div()
                    .w(px(100.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child("REFRESH"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.0))
                    .whitespace_nowrap()
                    .child("PROVENANCE"),
            );

        let items = timings.into_iter().enumerate().map(|(index, timing)| {
            let selected = self.state.selected_established == Some(index);
            let key = ModeKey::new(
                timing.width,
                timing.height,
                f64::from(timing.refresh_hz),
                timing.interlaced,
            );
            let source_count = provenance.get(&key).map_or(0, Vec::len);

            table_row(
                format!("established-row-{index}"),
                selected,
                blocking,
                8.0,
                theme,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if this.has_blocking_overlay() {
                    return;
                }
                this.state.selected_established = Some(index);
                this.state.focus = FocusArea::Established;
                if event.click_count() >= 2 {
                    this.state.open_editor_for_established_row(index);
                }
                cx.notify();
            }))
            .child(
                div()
                    .w(px(160.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(theme.foreground)
                    .child(format!(
                        "{}×{}{}",
                        timing.width,
                        timing.height,
                        if timing.interlaced { "i" } else { "" }
                    )),
            )
            .child(
                div()
                    .w(px(100.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("{} Hz", timing.refresh_hz)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(120.0))
                    .when(source_count > 1, |this| {
                        this.child(pill_badge(
                            format!("{source_count} sources"),
                            theme.info.opacity(0.18),
                            theme.info,
                        ))
                    }),
            )
        });

        v_flex()
            .w_full()
            .min_w(px(430.0))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(header)
            .children(items)
            .into_any_element()
    }
}

fn extension_block_card(
    summary: String,
    checksum_valid: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    h_flex()
        .w_full()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
        .justify_between()
        .items_center()
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .text_color(theme.foreground)
                .child(summary),
        )
        .child(pill_badge(
            if checksum_valid {
                "checksum ok"
            } else {
                "checksum bad"
            },
            if checksum_valid {
                theme.success.opacity(0.18)
            } else {
                theme.danger.opacity(0.22)
            },
            if checksum_valid {
                theme.success
            } else {
                theme.danger
            },
        ))
}
