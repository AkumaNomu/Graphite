use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Render, ScrollEvent, StatefulInteractiveElement,
    Styled, Window, div, px, uniform_list,
};
use graphite_core::storage::settings::UiDensity;
use graphite_core::vault::VaultBoardPreferences;

use crate::app::theme::{GraphiteTheme, RAIL_WIDTH_PX, density_scale, scale_px};
use crate::atlas::canvas_element::render_board_canvas;
use crate::atlas::component_editor::ComponentEditorTab;
use crate::atlas::diagnostics::{DiagnosticSeverity, collect_atlas_diagnostics};
use crate::atlas::gestures::ActiveGesture;
use crate::atlas::inspector::{InspectorContext, render_inspector_panel};
use crate::atlas::launch::render_launch_screen;
use crate::atlas::navigation::{RailMode, filter_resources};
use crate::atlas::presentation::AtlasLens;
use crate::atlas::session::{AtlasScope, PageDisplayMode, TraceViewportMode};
use crate::atlas::skills::{is_skill_resource, skill_content};
use crate::atlas::workspace::{AtlasWorkspace, CachedAssetPreview, SkillEditorMode};
use crate::typeset::reader::ReaderCallbacks;
use crate::ui::controls::icon_button;
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::overlays::modal_backdrop;
use crate::ui::text_input::render_input_box;

type BoardLayerSetting = fn(&mut VaultBoardPreferences) -> &mut bool;

const BOARD_LAYERS: [(&str, &str, BoardLayerSetting); 4] = [
    ("rail-navigation", "Navigation", |p| &mut p.navigation),
    ("rail-conditions", "Conditions", |p| &mut p.conditions),
    ("rail-components", "Components", |p| &mut p.components),
    ("rail-assets", "Assets", |p| &mut p.assets),
];

struct AtlasToolbarTooltip(&'static str);

impl Render for AtlasToolbarTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .text_size(px(11.0))
            .text_color(theme.text_primary)
            .child(self.0)
    }
}

#[derive(Clone)]
struct ComponentBoardDrag {
    identity: String,
    name: String,
}

struct ComponentDragPreview(String);

impl Render for ComponentDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(4.0))
            .bg(theme.bg_elevated)
            .border_1()
            .border_color(theme.accent)
            .text_size(px(12.0))
            .text_color(theme.text_primary)
            .child(self.0.clone())
    }
}

impl Render for AtlasWorkspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = GraphiteTheme::default();
        let ui_prefs = self.state.storage.ui_preferences.get().ok();
        let ui_scale = ui_prefs.as_ref().map(|p| p.ui_scale).unwrap_or(100);
        let dens = density_scale(UiDensity::default());
        let sidebar_w = RAIL_WIDTH_PX;
        let viewport_size = window.viewport_size();
        let viewport_width = f32::from(viewport_size.width);
        let viewport_height = f32::from(viewport_size.height);
        self.viewport_width = viewport_width;
        self.viewport_height = viewport_height;

        let target_rail = if self.rail_open { 1.0_f32 } else { 0.0_f32 };
        if (self.rail_progress - target_rail).abs() > 0.005 {
            let this_anim = cx.entity().clone();
            window.on_next_frame(move |_, cx| {
                this_anim.update(cx, |ws, cx| {
                    let t = if ws.rail_open { 1.0_f32 } else { 0.0_f32 };
                    ws.rail_progress += (t - ws.rail_progress) * 0.28;
                    if (ws.rail_progress - t).abs() <= 0.005 {
                        ws.rail_progress = t;
                    }
                    cx.notify();
                });
            });
        } else {
            self.rail_progress = target_rail;
        }

        if self.snapshot.is_none() {
            let this_anim = cx.entity().clone();
            window.on_next_frame(move |_, cx| {
                this_anim.update(cx, |_, cx| cx.notify());
            });
            let loading = self.loading;
            let err = self.error.clone();
            let rename_error = self.recent_vault_error.clone();
            let rename_path = self.recent_vault_rename_path.clone();
            let this_open = cx.entity().clone();
            let this_init = cx.entity().clone();
            let this_recent_open = cx.entity().clone();
            let this_recent_forget = cx.entity().clone();
            let this_recent_rename_begin = cx.entity().clone();
            let this_recent_rename_save = cx.entity().clone();
            let this_recent_rename_cancel = cx.entity().clone();
            let launch = render_launch_screen(
                loading,
                err.as_deref(),
                rename_error.as_deref(),
                &self.recent_vaults,
                rename_path.as_deref(),
                &self.init_name_input,
                ui_scale,
                &theme,
                move |_, cx| {
                    this_open.update(cx, |ws, cx| ws.open_vault_dialog(cx));
                },
                move |_, cx| {
                    this_init.update(cx, |ws, cx| ws.initialize_vault_dialog(cx));
                },
                move |path, _, cx| {
                    this_recent_open.update(cx, |ws, cx| ws.open_recent_vault(&path, cx));
                },
                move |path, _, cx| {
                    this_recent_forget.update(cx, |ws, cx| ws.forget_recent_suggestion(&path, cx));
                },
                move |path, name, window, cx| {
                    this_recent_rename_begin.update(cx, |ws, cx| {
                        ws.begin_recent_vault_rename(&path, &name, window, cx);
                    });
                },
                move |path, _, cx| {
                    this_recent_rename_save
                        .update(cx, |ws, cx| ws.save_recent_vault_rename(&path, cx));
                },
                move |_, cx| {
                    this_recent_rename_cancel
                        .update(cx, |ws, cx| ws.cancel_recent_vault_rename(cx));
                },
            );
            let init_modal = self.render_init_preview_modal(ui_scale, &theme, cx);
            return div()
                .relative()
                .size_full()
                .child(launch)
                .when_some(init_modal, |el, modal| el.child(modal))
                .into_any_element();
        }

        let scene = self.current_scene().unwrap();
        let snap = self.snapshot.as_ref().unwrap();
        let selected_res = self
            .selected
            .iter()
            .next()
            .filter(|_| self.inspector_open)
            .and_then(|id| snap.resources.iter().find(|r| &r.identity == id));
        if let Some(res) = selected_res {
            self.last_inspected_identity = Some(res.identity.clone());
        }
        let target_inspector = if selected_res.is_some() {
            1.0_f32
        } else {
            0.0_f32
        };
        if (self.inspector_progress - target_inspector).abs() > 0.005 {
            let this_anim = cx.entity().clone();
            window.on_next_frame(move |_, cx| {
                this_anim.update(cx, |ws, cx| {
                    let t = if ws.inspector_open
                        && ws.selected.iter().next().is_some_and(|id| {
                            ws.snapshot
                                .as_ref()
                                .is_some_and(|s| s.resources.iter().any(|r| &r.identity == id))
                        }) {
                        1.0_f32
                    } else {
                        0.0_f32
                    };
                    ws.inspector_progress += (t - ws.inspector_progress) * 0.28;
                    if (ws.inspector_progress - t).abs() <= 0.005 {
                        ws.inspector_progress = t;
                    }
                    cx.notify();
                });
            });
        } else {
            self.inspector_progress = target_inspector;
            if target_inspector == 0.0 {
                self.last_inspected_identity = None;
            }
        }

        let diag_items = collect_atlas_diagnostics(snap);

        let rail_w_px = f32::from(scale_px(sidebar_w, ui_scale));
        let left_rail_overlay = if !self.scope.shows_board() {
            None
        } else if self.rail_progress > 0.01 {
            let this_sel = cx.entity().clone();
            let slide_x = -rail_w_px * (1.0 - self.rail_progress);
            div()
                .id("atlas-left-rail")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(slide_x))
                .w(px(rail_w_px))
                .h_full()
                .bg(theme.bg_surface)
                .border_r_1()
                .border_color(theme.border_subtle)
                .cursor(gpui::CursorStyle::Arrow)
                .occlude()
                .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                    if !*hovered
                        && !this.rail_pinned
                        && !this.inline_edit.as_ref().is_some_and(|edit| edit.rail)
                        && !this.rail_search.read(cx).focus_handle.is_focused(_window)
                    {
                        this.rail_open = false;
                        cx.notify();
                    }
                }))
                .flex()
                .flex_col()
                .p(scale_px(12.0, ui_scale))
                .gap(scale_px(10.0, ui_scale))
                .child({
                    let active_diags: Vec<_> = diag_items
                        .iter()
                        .filter(|d| {
                            let key = format!(
                                "{}|{}|{}",
                                d.code,
                                d.resource_identity.as_deref().unwrap_or(""),
                                d.message
                            );
                            !self.dismissed_diagnostics.contains(&key)
                        })
                        .collect();
                    let error_count = active_diags
                        .iter()
                        .filter(|d| d.severity == DiagnosticSeverity::Error)
                        .count();
                    let warn_count = active_diags.len().saturating_sub(error_count);
                    let dismissed_count = diag_items.len().saturating_sub(active_diags.len());
                    div()
                        .flex()
                        .flex_col()
                        .gap(scale_px(6.0, ui_scale))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(scale_px(14., ui_scale))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_primary)
                                        .child(if self.rail_mode == RailMode::Resources {
                                            "Resources"
                                        } else {
                                            "Diagnostics"
                                        }),
                                )
                                .when(self.rail_mode == RailMode::Resources, |row| {
                                    row.child(
                                        div()
                                            .text_size(scale_px(11., ui_scale))
                                            .text_color(theme.text_muted)
                                            .child(snap.resources.len().to_string()),
                                    )
                                })
                                .when(
                                    self.rail_mode == RailMode::Diagnostics && dismissed_count > 0,
                                    |row| {
                                        row.child(
                                            div()
                                                .id("diag-restore-dismissed")
                                                .cursor_pointer()
                                                .text_size(scale_px(10.5, ui_scale))
                                                .text_color(theme.text_muted)
                                                .hover(|s| s.text_color(theme.text_primary))
                                                .child(format!("{dismissed_count} hidden · Show"))
                                                .on_click(cx.listener(|ws, _, _, cx| {
                                                    ws.dismissed_diagnostics.clear();
                                                    cx.notify();
                                                })),
                                        )
                                    },
                                ),
                        )
                        .when(self.rail_mode == RailMode::Diagnostics, |col| {
                            let err_active =
                                self.diag_severity_filter == Some(DiagnosticSeverity::Error);
                            let warn_active =
                                self.diag_severity_filter == Some(DiagnosticSeverity::Advisory);
                            col.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(5.0, ui_scale))
                                    .child(
                                        div()
                                            .id("diag-filter-errors")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(3.0, ui_scale))
                                            .rounded(px(4.0))
                                            .border_1()
                                            .border_color(if err_active {
                                                theme.status_error
                                            } else {
                                                theme.border_subtle
                                            })
                                            .bg(if err_active {
                                                theme.status_error.opacity(0.14)
                                            } else {
                                                theme.bg_canvas
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(theme.border_strong))
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(if err_active || error_count > 0 {
                                                theme.text_primary
                                            } else {
                                                theme.text_muted
                                            })
                                            .child(
                                                div()
                                                    .w(px(6.0))
                                                    .h(px(6.0))
                                                    .rounded_full()
                                                    .bg(if error_count > 0 {
                                                        theme.status_error
                                                    } else {
                                                        theme.text_muted.opacity(0.4)
                                                    }),
                                            )
                                            .child(format!("Errors ({error_count})"))
                                            .on_click(cx.listener(|ws, _, _, cx| {
                                                ws.diag_severity_filter = if ws.diag_severity_filter
                                                    == Some(DiagnosticSeverity::Error)
                                                {
                                                    None
                                                } else {
                                                    Some(DiagnosticSeverity::Error)
                                                };
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("diag-filter-warnings")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(3.0, ui_scale))
                                            .rounded(px(4.0))
                                            .border_1()
                                            .border_color(if warn_active {
                                                theme.status_warning
                                            } else {
                                                theme.border_subtle
                                            })
                                            .bg(if warn_active {
                                                theme.status_warning.opacity(0.14)
                                            } else {
                                                theme.bg_canvas
                                            })
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(theme.border_strong))
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(if warn_active || warn_count > 0 {
                                                theme.text_primary
                                            } else {
                                                theme.text_muted
                                            })
                                            .child(
                                                div()
                                                    .w(px(6.0))
                                                    .h(px(6.0))
                                                    .rounded_full()
                                                    .bg(if warn_count > 0 {
                                                        theme.status_warning
                                                    } else {
                                                        theme.text_muted.opacity(0.4)
                                                    }),
                                            )
                                            .child(format!("Warnings ({warn_count})"))
                                            .on_click(cx.listener(|ws, _, _, cx| {
                                                ws.diag_severity_filter = if ws.diag_severity_filter
                                                    == Some(DiagnosticSeverity::Advisory)
                                                {
                                                    None
                                                } else {
                                                    Some(DiagnosticSeverity::Advisory)
                                                };
                                                cx.notify();
                                            })),
                                    ),
                            )
                        })
                })
                .when(self.rail_mode == RailMode::Resources, |el| el.child(render_input_box(&self.rail_search, &theme)))
                .child(
                    div()
                        .id("atlas-rail-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(scale_px(8.0, ui_scale))
                        .when(self.rail_mode == RailMode::Resources, |el| {
                            let rail_query = self.rail_search.read(cx).text();
                            let filtered = filter_resources(&snap.resources, rail_query, None);

                            #[derive(Clone)]
                            enum RailRow {
                                Header(String, usize, bool),
                                Item {
                                    id: String,
                                    name: String,
                                    detail: String,
                                    badge: String,
                                    stale: bool,
                                    accent: gpui::Hsla,
                                },
                            }

                            let mut rows: Vec<RailRow> = Vec::new();
                            let groups: [(&str, &[&str]); 5] = [
                                ("PAGES", &["page"]),
                                ("COMPONENTS", &["component"]),
                                ("DATA & API", &["data", "model", "endpoint", "state", "flow"]),
                                ("DESIGN & ASSETS", &["token", "tokens", "theme", "asset"]),
                                ("DOCS & REQS", &["documentation", "requirement", "relationship"]),
                            ];

                            let entry_id = snap.entry.as_deref();
                            for (group_label, kinds) in groups {
                                let members: Vec<_> = filtered
                                    .iter()
                                    .filter(|r| kinds.contains(&r.kind.as_str()))
                                    .collect();
                                if members.is_empty() {
                                    continue;
                                }
                                let collapsed = self.collapsed_rail_groups.contains(group_label);
                                rows.push(RailRow::Header(
                                    group_label.to_string(),
                                    members.len(),
                                    collapsed,
                                ));
                                if collapsed {
                                    continue;
                                }
                                for res in members {
                                    let accent = theme.resource_color(&res.kind);
                                    let is_entry = entry_id == Some(res.identity.as_str());
                                    let badge = if is_entry {
                                        "ENTRY"
                                    } else {
                                        match res.kind.as_str() {
                                            "page" => "PAGE",
                                            "component" => "COMP",
                                            "data" => "DATA",
                                            "model" => "MODEL",
                                            "endpoint" => "API",
                                            "state" => "STATE",
                                            "flow" => "FLOW",
                                            "token" | "tokens" | "theme" => "TOKEN",
                                            "asset" => "ASSET",
                                            "documentation" => "DOC",
                                            "requirement" => "REQ",
                                            "relationship" => "LINK",
                                            _ => "ITEM",
                                        }
                                    }
                                    .to_string();
                                    let elem_count = res
                                        .value
                                        .get("children")
                                        .or_else(|| res.value.get("composition"))
                                        .and_then(|v| v.as_array())
                                        .map_or(0, Vec::len);
                                    let used_by = snap
                                        .reverse_references
                                        .get(&res.identity)
                                        .map_or(0, Vec::len);
                                    let detail = match res.kind.as_str() {
                                        "page" => {
                                            let route = res
                                                .value
                                                .get("route")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("overlay");
                                            if elem_count > 0 {
                                                format!(
                                                    "{route} · {elem_count} {}",
                                                    if elem_count == 1 {
                                                        "element"
                                                    } else {
                                                        "elements"
                                                    }
                                                )
                                            } else {
                                                route.to_string()
                                            }
                                        }
                                        "component" => {
                                            let el_part = format!(
                                                "{elem_count} {}",
                                                if elem_count == 1 {
                                                    "element"
                                                } else {
                                                    "elements"
                                                }
                                            );
                                            if used_by > 0 {
                                                format!(
                                                    "{el_part} · {used_by} {}",
                                                    if used_by == 1 { "ref" } else { "refs" }
                                                )
                                            } else {
                                                el_part
                                            }
                                        }
                                        "flow" => {
                                            let steps = res
                                                .value
                                                .get("steps")
                                                .and_then(|v| v.as_array())
                                                .map_or(0, Vec::len);
                                            format!(
                                                "{steps} {}",
                                                if steps == 1 { "step" } else { "steps" }
                                            )
                                        }
                                        "endpoint" => {
                                            let method = res
                                                .value
                                                .get("method")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("");
                                            if !method.is_empty() && used_by > 0 {
                                                format!(
                                                    "{method} · {used_by} {}",
                                                    if used_by == 1 { "ref" } else { "refs" }
                                                )
                                            } else if !method.is_empty() {
                                                method.to_string()
                                            } else if used_by > 0 {
                                                format!(
                                                    "{used_by} {}",
                                                    if used_by == 1 { "ref" } else { "refs" }
                                                )
                                            } else {
                                                "API endpoint".to_string()
                                            }
                                        }
                                        "token" | "theme" => {
                                            let ty = res
                                                .value
                                                .get("type")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or(&res.kind);
                                            let val = res
                                                .value
                                                .get("value")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or("");
                                            if !val.is_empty() {
                                                format!("{ty} · {val}")
                                            } else {
                                                ty.to_string()
                                            }
                                        }
                                        _ => {
                                            if used_by > 0 {
                                                format!(
                                                    "{used_by} {}",
                                                    if used_by == 1 { "ref" } else { "refs" }
                                                )
                                            } else {
                                                res.kind.clone()
                                            }
                                        }
                                    };
                                    rows.push(RailRow::Item {
                                        id: res.identity.clone(),
                                        name: res.name.clone(),
                                        stale: res.stale,
                                        detail,
                                        badge,
                                        accent,
                                    });
                                }
                            }

                            let selected = self.selected.clone();
                            let handle = this_sel.clone();
                            let group_handle = this_sel.clone();
                            let list_theme = theme.clone();
                            let count = rows.len();
                            if count == 0 {
                                return el.child(div().p(scale_px(8.,ui_scale)).text_size(scale_px(12.,ui_scale)).text_color(theme.text_muted).child("No matching resources"));
                            }
                            el.child(
                                uniform_list(
                                    "atlas-resource-list",
                                    count,
                                    move |range, _window, _cx| {
                                        range
                                            .map(|index| match &rows[index] {
                                                RailRow::Header(title, n, collapsed) => {
                                                    let group_key = title.clone();
                                                    let toggle_handle = group_handle.clone();
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "rail-group-{group_key}"
                                                        )))
                                                        .w_full()
                                                        .h(scale_px(44.0, ui_scale))
                                                        .flex()
                                                        .flex_col()
                                                        .justify_end()
                                                        .pb(scale_px(3.0, ui_scale))
                                                        .when(index > 0, |el| {
                                                            el.child(
                                                                div()
                                                                    .w_full()
                                                                    .h(px(1.0))
                                                                    .bg(list_theme.border_subtle)
                                                                    .mb(scale_px(6.0, ui_scale)),
                                                            )
                                                        })
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .h(scale_px(28.0, ui_scale))
                                                                .px(scale_px(8.0, ui_scale))
                                                                .rounded(px(5.0))
                                                                .bg(list_theme.bg_canvas)
                                                                .border_1()
                                                                .border_color(
                                                                    list_theme.border_subtle,
                                                                )
                                                                .cursor_pointer()
                                                                .hover(|s| {
                                                                    s.bg(list_theme.bg_subtle)
                                                                        .border_color(
                                                                            list_theme
                                                                                .border_strong,
                                                                        )
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap(px(6.0))
                                                                .text_size(scale_px(
                                                                    10.0, ui_scale,
                                                                ))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(
                                                                    list_theme.text_secondary,
                                                                )
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, _, cx| {
                                                                        toggle_handle.update(
                                                                            cx,
                                                                            |ws, cx| {
                                                                                if !ws
                                                                                    .collapsed_rail_groups
                                                                                    .remove(
                                                                                        &group_key,
                                                                                    )
                                                                                {
                                                                                    ws.collapsed_rail_groups
                                                                                        .insert(
                                                                                            group_key
                                                                                                .clone(),
                                                                                        );
                                                                                }
                                                                                cx.notify();
                                                                            },
                                                                        );
                                                                    },
                                                                )
                                                                .child(render_icon(
                                                                    if *collapsed {
                                                                        IconKind::ChevronRight
                                                                    } else {
                                                                        IconKind::ChevronDown
                                                                    },
                                                                    scale_px(12.0, ui_scale),
                                                                    list_theme.text_muted,
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .child(title.clone()),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .min_w(px(20.0))
                                                                        .px(px(5.0))
                                                                        .py(px(1.5))
                                                                        .rounded(px(4.0))
                                                                        .bg(list_theme.bg_subtle)
                                                                        .text_size(scale_px(
                                                                            9.0, ui_scale,
                                                                        ))
                                                                        .text_color(
                                                                            list_theme
                                                                                .text_secondary,
                                                                        )
                                                                        .flex()
                                                                        .justify_center()
                                                                        .child(format!("{n}")),
                                                                ),
                                                        )
                                                        .into_any_element()
                                                }
                                                RailRow::Item {
                                                    id,
                                                    name,
                                                    detail,
                                                    badge,
                                                    stale,
                                                    accent,
                                                } => {
                                                    let id = id.clone();
                                                    let is_sel = selected.contains(&id);
                                                    let name_label = if *stale {
                                                        div().child(name.clone()).into_any_element()
                                                    } else {
                                                        crate::atlas::inline::ResourceLabel {
                                                            owner: handle.clone(),
                                                            identity: id.clone(),
                                                            field: "name".into(),
                                                            value: name.clone(),
                                                            placeholder: "Untitled".into(),
                                                            rail: true,
                                                            multiline: false,
                                                        }.into_any_element()
                                                    };
                                                    let handle = handle.clone();
                                                    let is_draggable_component =
                                                        id.starts_with("component:") && !*stale;
                                                    let drag_payload = ComponentBoardDrag {
                                                        identity: id.clone(),
                                                        name: name.clone(),
                                                    };
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "rail-{index}-{id}"
                                                        )))
                                                        .w_full()
                                                        .min_w_0()
                                                        .h(scale_px(44.0, ui_scale))
                                                        .pl(scale_px(14.0, ui_scale))
                                                        .pr(scale_px(8.0, ui_scale))
                                                        .py(scale_px(3.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .when(is_sel, |el| el.bg(list_theme.accent_subtle))
                                                        .when(!is_sel, |s| s.hover(|el| el.bg(list_theme.bg_subtle)))
                                                        .when(is_draggable_component, |el| {
                                                            el.on_drag(
                                                                drag_payload,
                                                                |drag, _, _, cx| {
                                                                    cx.new(|_| {
                                                                        ComponentDragPreview(
                                                                            drag.name.clone(),
                                                                        )
                                                                    })
                                                                },
                                                            )
                                                        })
                                                        .on_click(move |_, _, cx| {
                                                            handle.update(cx, |ws, cx| {
                                                                ws.select_and_focus_resource(
                                                                    &id, true, cx,
                                                                );
                                                            });
                                                        })
                                                        .child(
                                                            div()
                                                                .w(px(3.0))
                                                                .h(px(20.0))
                                                                .rounded(px(2.0))
                                                                .bg(*accent),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .flex_col()
                                                                .justify_center()
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_between()
                                                                        .gap(px(4.0))
                                                                        .child(
                                                                            div()
                                                                                .flex_1()
                                                                                .min_w_0()
                                                                                .overflow_hidden()
                                                                                .whitespace_nowrap()
                                                                                .text_ellipsis()
                                                                                .text_size(scale_px(
                                                                                    12.0, ui_scale,
                                                                                ))
                                                                                .text_color(
                                                                                    list_theme
                                                                                        .text_primary,
                                                                                )
                                                                                .child(name_label),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .px(px(4.0))
                                                                                .py(px(1.0))
                                                                                .rounded(px(3.0))
                                                                                .bg(list_theme
                                                                                    .bg_canvas)
                                                                                .text_size(scale_px(
                                                                                    9.0, ui_scale,
                                                                                ))
                                                                                .text_color(*accent)
                                                                                .child(badge.clone()),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .overflow_hidden()
                                                                        .whitespace_nowrap()
                                                                        .text_ellipsis()
                                                                        .text_size(scale_px(
                                                                            10.0, ui_scale,
                                                                        ))
                                                                        .text_color(
                                                                            list_theme.text_muted,
                                                                        )
                                                                        .child(detail.clone()),
                                                                ),
                                                        )
                                                        .into_any_element()
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                    },
                                )
                                .flex_1()
                                .min_h_0()
                                .w_full(),
                            )
                        })
                        .when(self.rail_mode == RailMode::Diagnostics, |el| {
                            let res_lookup: std::collections::HashMap<&str, (&str, &str)> = snap
                                .resources
                                .iter()
                                .map(|r| {
                                    (r.identity.as_str(), (r.kind.as_str(), r.name.as_str()))
                                })
                                .collect();
                            let filtered_diags: Vec<_> = diag_items
                                .iter()
                                .filter(|d| {
                                    let key = format!(
                                        "{}|{}|{}",
                                        d.code,
                                        d.resource_identity.as_deref().unwrap_or(""),
                                        d.message
                                    );
                                    if self.dismissed_diagnostics.contains(&key) {
                                        return false;
                                    }
                                    self.diag_severity_filter
                                        .is_none_or(|sev| d.severity == sev)
                                })
                                .collect();

                            // Group diagnostics by rule code in sorted priority order.
                            let mut group_order: Vec<String> = Vec::new();
                            let mut groups: std::collections::HashMap<
                                String,
                                Vec<&crate::atlas::diagnostics::AtlasDiagnosticItem>,
                            > = std::collections::HashMap::new();
                            for item in &filtered_diags {
                                if !groups.contains_key(&item.code) {
                                    group_order.push(item.code.clone());
                                }
                                groups.entry(item.code.clone()).or_default().push(*item);
                            }

                            let rule_title = |code: &str| -> String {
                                match code {
                                    "UNUSED_RESOURCE" => "Unused resources".to_string(),
                                    "MISSING_STATES" => "Missing page states".to_string(),
                                    "MISSING_REFERENCE" => "Broken references".to_string(),
                                    "INCOMPATIBLE_COMPONENT_PROP" => {
                                        "Component prop mismatches".to_string()
                                    }
                                    "MISSING_COMPOSITION_ROW" => {
                                        "Missing composition rows".to_string()
                                    }
                                    "UNREACHABLE_PAGE" => "Unreachable pages".to_string(),
                                    "DUPLICATE_ROUTE" => "Duplicate routes".to_string(),
                                    "MISSING_ENTRY" => "Missing entry page".to_string(),
                                    other => other
                                        .replace('_', " ")
                                        .to_lowercase(),
                                }
                            };

                            let kind_icon = |kind: &str| -> IconKind {
                                match kind {
                                    "page" => IconKind::File,
                                    "component" | "instance" => IconKind::Component,
                                    "data" | "endpoint" | "model" => IconKind::Layers,
                                    "flow" => IconKind::Arrange,
                                    "theme" | "token" | "tokenCollection" | "tokens" => {
                                        IconKind::Frame
                                    }
                                    _ => IconKind::File,
                                }
                            };

                            el.when(filtered_diags.is_empty(), |s| {
                                s.child(
                                    div()
                                        .py(scale_px(16.0, ui_scale))
                                        .text_size(scale_px(12., ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No issues found"),
                                )
                            })
                            .children(group_order.into_iter().map(|code| {
                                let items = groups.remove(&code).unwrap_or_default();
                                let count = items.len();
                                let is_error = items
                                    .iter()
                                    .any(|i| i.severity == DiagnosticSeverity::Error);
                                let accent = if is_error {
                                    theme.status_error
                                } else {
                                    theme.status_warning
                                };
                                let collapsed = self.collapsed_diag_groups.contains(&code);
                                let toggle_code = code.clone();
                                let title = rule_title(&code);
                                let is_unused_group = code == "UNUSED_RESOURCE";

                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .mb(scale_px(6.0, ui_scale))
                                    .child(
                                        div()
                                            .id(gpui::SharedString::from(format!(
                                                "diag-grp-{code}"
                                            )))
                                            .px(scale_px(6.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .border_l_2()
                                            .border_color(accent)
                                            .bg(theme.bg_elevated)
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .on_click(cx.listener(move |ws, _, _, cx| {
                                                if !ws.collapsed_diag_groups.remove(&toggle_code) {
                                                    ws.collapsed_diag_groups
                                                        .insert(toggle_code.clone());
                                                }
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .child(render_icon(
                                                        if collapsed {
                                                            IconKind::ChevronRight
                                                        } else {
                                                            IconKind::ChevronDown
                                                        },
                                                        scale_px(11.0, ui_scale),
                                                        theme.text_muted,
                                                    ))
                                                    .child(
                                                        div()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .text_ellipsis()
                                                            .text_size(scale_px(11.5, ui_scale))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(theme.text_primary)
                                                            .child(title),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .px(px(5.0))
                                                    .py(px(1.0))
                                                    .rounded(px(3.0))
                                                    .bg(accent.opacity(0.14))
                                                    .text_size(scale_px(10.0, ui_scale))
                                                    .text_color(accent)
                                                    .child(count.to_string()),
                                            ),
                                    )
                                    .when(!collapsed, |grp| {
                                        grp.children(items.into_iter().enumerate().map(
                                            |(idx, d)| {
                                                let identity = d.resource_identity.clone();
                                                let (res_kind, res_name) = identity
                                                    .as_deref()
                                                    .and_then(|id| res_lookup.get(id).copied())
                                                    .unwrap_or(("file", d.relative_path.as_str()));
                                                let entity_color = theme.resource_color(res_kind);
                                                let dismiss_key = format!(
                                                    "{}|{}|{}",
                                                    d.code,
                                                    d.resource_identity.as_deref().unwrap_or(""),
                                                    d.message
                                                );
                                                let row_group = gpui::SharedString::from(format!(
                                                    "diag-row-grp-{code}-{idx}"
                                                ));
                                                let nav_id = identity.clone();

                                                // Detect HTTP method + route (e.g. "GET /api/mobile/home")
                                                let endpoint_split = [
                                                    "GET ", "POST ", "PUT ", "PATCH ", "DELETE ",
                                                ]
                                                .into_iter()
                                                .find_map(|method| {
                                                    res_name.strip_prefix(method).map(|path| {
                                                        (method.trim().to_string(), path.to_string())
                                                    })
                                                });

                                                let detail_text = (!is_unused_group)
                                                    .then(|| d.message.clone());

                                                div()
                                                    .id(gpui::SharedString::from(format!(
                                                        "diag-row-{code}-{idx}"
                                                    )))
                                                    .group(row_group.clone())
                                                    .px(scale_px(7.0, ui_scale))
                                                    .py(scale_px(4.5, ui_scale))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.bg_elevated))
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(6.0))
                                                    .when_some(nav_id, |row, target_id| {
                                                        row.on_click(cx.listener(
                                                            move |ws, _, _, cx| {
                                                                ws.select_and_focus_resource(
                                                                    &target_id, true, cx,
                                                                );
                                                            },
                                                        ))
                                                    })
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap(px(6.0))
                                                                    .min_w_0()
                                                                    .child(render_icon(
                                                                        kind_icon(res_kind),
                                                                        scale_px(12.0, ui_scale),
                                                                        entity_color,
                                                                    ))
                                                                    .when_some(
                                                                        endpoint_split.clone(),
                                                                        |r, (method, path)| {
                                                                            r.child(
                                                                                div()
                                                                                    .flex_shrink_0()
                                                                                    .px(px(4.0))
                                                                                    .py(px(0.5))
                                                                                    .rounded(px(3.0))
                                                                                    .bg(entity_color
                                                                                        .opacity(0.16))
                                                                                    .font_family(
                                                                                        crate::app::theme::mono_font_family(),
                                                                                    )
                                                                                    .text_size(scale_px(
                                                                                        9.5,
                                                                                        ui_scale,
                                                                                    ))
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::SEMIBOLD,
                                                                                    )
                                                                                    .text_color(
                                                                                        entity_color,
                                                                                    )
                                                                                    .child(method),
                                                                            )
                                                                            .child(
                                                                                div()
                                                                                    .flex_1()
                                                                                    .min_w_0()
                                                                                    .overflow_hidden()
                                                                                    .whitespace_nowrap()
                                                                                    .text_ellipsis()
                                                                                    .font_family(
                                                                                        crate::app::theme::mono_font_family(),
                                                                                    )
                                                                                    .text_size(scale_px(
                                                                                        11.0,
                                                                                        ui_scale,
                                                                                    ))
                                                                                    .text_color(
                                                                                        theme.text_primary,
                                                                                    )
                                                                                    .child(path),
                                                                            )
                                                                        },
                                                                    )
                                                                    .when(
                                                                        endpoint_split.is_none(),
                                                                        |r| {
                                                                            r.child(
                                                                                div()
                                                                                    .flex_1()
                                                                                    .min_w_0()
                                                                                    .overflow_hidden()
                                                                                    .whitespace_nowrap()
                                                                                    .text_ellipsis()
                                                                                    .text_size(scale_px(
                                                                                        11.5,
                                                                                        ui_scale,
                                                                                    ))
                                                                                    .text_color(
                                                                                        theme.text_primary,
                                                                                    )
                                                                                    .child(
                                                                                        res_name
                                                                                            .to_string(),
                                                                                    ),
                                                                            )
                                                                        },
                                                                    ),
                                                            )
                                                            .when_some(detail_text, |col, msg| {
                                                                col.child(
                                                                    div()
                                                                        .pl(scale_px(
                                                                            18.0, ui_scale,
                                                                        ))
                                                                        .text_size(scale_px(
                                                                            10.5, ui_scale,
                                                                        ))
                                                                        .text_color(
                                                                            theme.text_muted,
                                                                        )
                                                                        .child(msg),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .id(gpui::SharedString::from(
                                                                        format!(
                                                                            "diag-dismiss-{code}-{idx}"
                                                                        ),
                                                                    ))
                                                                    .p(px(2.0))
                                                                    .rounded(px(3.0))
                                                                    .opacity(0.0)
                                                                    .group_hover(
                                                                        row_group.clone(),
                                                                        |s| s.opacity(0.85),
                                                                    )
                                                                    .hover(|s| {
                                                                        s.bg(theme.bg_subtle)
                                                                            .opacity(1.0)
                                                                    })
                                                                    .on_mouse_down(
                                                                        MouseButton::Left,
                                                                        cx.listener(
                                                                            move |ws, _, _, cx| {
                                                                                cx.stop_propagation();
                                                                                ws.dismissed_diagnostics
                                                                                    .insert(
                                                                                        dismiss_key
                                                                                            .clone(),
                                                                                    );
                                                                                cx.notify();
                                                                            },
                                                                        ),
                                                                    )
                                                                    .child(render_icon(
                                                                        IconKind::Close,
                                                                        scale_px(10.0, ui_scale),
                                                                        theme.text_muted,
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .opacity(0.45)
                                                                    .group_hover(row_group, |s| {
                                                                        s.opacity(1.0)
                                                                    })
                                                                    .child(render_icon(
                                                                        IconKind::ChevronRight,
                                                                        scale_px(11.0, ui_scale),
                                                                        theme.text_muted,
                                                                    )),
                                                            ),
                                                    )
                                            },
                                        ))
                                    })
                            }))
                        }),
                )
                .child({
                    let active_diag_count = diag_items
                        .iter()
                        .filter(|d| {
                            let key = format!(
                                "{}|{}|{}",
                                d.code,
                                d.resource_identity.as_deref().unwrap_or(""),
                                d.message
                            );
                            !self.dismissed_diagnostics.contains(&key)
                        })
                        .count();
                    let has_errors = diag_items.iter().any(|d| {
                        let key = format!(
                            "{}|{}|{}",
                            d.code,
                            d.resource_identity.as_deref().unwrap_or(""),
                            d.message
                        );
                        !self.dismissed_diagnostics.contains(&key)
                            && d.severity == DiagnosticSeverity::Error
                    });
                    div()
                        .pt(scale_px(8.0, ui_scale))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .gap(scale_px(6.0, ui_scale))
                        .children(
                            [
                                (
                                    "rail-tab-resources",
                                    "Resources",
                                    IconKind::Folder,
                                    RailMode::Resources,
                                ),
                                (
                                    "rail-tab-diags",
                                    "Diagnostics",
                                    IconKind::Alert,
                                    RailMode::Diagnostics,
                                ),
                            ]
                            .into_iter()
                            .map(|(id, label, icon, mode)| {
                                let active = self.rail_mode == mode;
                                let color = if active {
                                    theme.text_primary
                                } else {
                                    theme.text_secondary
                                };
                                let show_badge =
                                    mode == RailMode::Diagnostics && active_diag_count > 0;
                                let badge_accent = if has_errors {
                                    theme.status_error
                                } else {
                                    theme.status_warning
                                };
                                div()
                                    .id(id)
                                    .flex_1()
                                    .h(scale_px(30., ui_scale))
                                    .rounded(px(5.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(scale_px(5., ui_scale))
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(color)
                                    .when(active, |s| s.bg(theme.bg_elevated))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .child(render_icon(icon, scale_px(14., ui_scale), color))
                                    .child(label)
                                    .when(show_badge, |tab| {
                                        tab.child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(0.5))
                                                .rounded(px(8.0))
                                                .bg(badge_accent.opacity(0.18))
                                                .text_size(scale_px(9.5, ui_scale))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(badge_accent)
                                                .child(active_diag_count.to_string()),
                                        )
                                    })
                                    .on_click(cx.listener(move |ws, _, _, cx| {
                                        ws.rail_mode = mode;
                                        cx.notify();
                                    }))
                            }),
                        )
                })
                .into_any_element()
                .into()
        } else {
            div()
                .id("atlas-left-rail-trigger")
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .w(px(16.0))
                .h_full()
                .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                    if *hovered {
                        this.rail_open = true;
                        cx.notify();
                    }
                }))
                .into_any_element()
                .into()
        };

        let is_empty_scene = scene.cards.is_empty();
        let board_canvas = render_board_canvas(
            scene,
            self.viewport,
            Arc::new(self.selected.clone()),
            self.hovered_identity.clone(),
            self.component_drop_target.clone(),
            self.gesture.clone(),
            self.board_preferences.minimap,
            self.page_display_mode,
            self.viewport_mode,
            self.focus_subgraph,
            Arc::clone(&self.minimap_layout),
            Arc::clone(&self.offscreen_chips),
            Arc::clone(&self.canvas_origin),
            theme.clone(),
        );

        let this_fit = cx.entity().clone();
        let this_arrange = cx.entity().clone();
        let this_lens_all = cx.entity().clone();
        let this_lens_pages = cx.entity().clone();
        let this_zoom_presets = cx.entity().clone();
        let this_zoom_out = cx.entity().clone();
        let this_zoom_in = cx.entity().clone();
        let this_center_selection = cx.entity().clone();
        let this_entry = cx.entity().clone();
        let icon_sz = scale_px(20.0, ui_scale);
        let icon_hit = scale_px(32.0, ui_scale);
        let active_icon = gpui::rgb(0xffffff).into();
        let inactive_icon = theme.text_primary;
        let dock_divider = || {
            div()
                .w(px(1.0))
                .h(scale_px(16.0, ui_scale))
                .mx(scale_px(8.0, ui_scale))
                .bg(theme.border_subtle)
        };
        let zoom_preset_button = |id: &'static str, label: &'static str, zoom: Option<f32>| {
            let target = this_zoom_presets.clone();
            div()
                .id(id)
                .w_full()
                .px(scale_px(10.0, ui_scale))
                .py(scale_px(7.0, ui_scale))
                .rounded(px(4.0))
                .cursor_pointer()
                .text_size(scale_px(11.5, ui_scale))
                .text_color(theme.text_primary)
                .hover(|el| el.bg(theme.bg_subtle))
                .child(label)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    target.update(cx, |ws, cx| {
                        ws.zoom_presets_open = false;
                        if let Some(zoom) = zoom {
                            ws.viewport.zoom_around_screen_point(
                                viewport_width / 2.0,
                                viewport_height / 2.0,
                                zoom / ws.viewport.zoom,
                            );
                            cx.notify();
                        } else {
                            ws.fit_all_cards(cx);
                            cx.notify();
                        }
                    });
                })
        };
        let zoom_presets = self.zoom_presets_open.then(|| {
            div()
                .absolute()
                .bottom(scale_px(42.0, ui_scale))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(scale_px(148.0, ui_scale))
                        .p(scale_px(4.0, ui_scale))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(theme.border_strong)
                        .bg(theme.bg_surface)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .child(zoom_preset_button("atlas-zoom-preset-50", "50%", Some(0.5)))
                        .child(zoom_preset_button(
                            "atlas-zoom-preset-100",
                            "100%",
                            Some(1.0),
                        ))
                        .child(zoom_preset_button(
                            "atlas-zoom-preset-fit",
                            "Fit to screen",
                            None,
                        )),
                )
                .into_any_element()
        });
        let toolbar_dock = div()
            .occlude()
            .cursor(gpui::CursorStyle::Arrow)
            .p(scale_px(6.0, ui_scale))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(4.0), gpui::hsla(0.0, 0.0, 0.0, 0.35))
                    .blur_radius(px(12.0)),
            ])
            .flex()
            .items_center()
            .gap(scale_px(4.0, ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .child(
                        icon_button(
                            "atlas-select-tool",
                            render_icon(
                                IconKind::Select,
                                icon_sz,
                                if !self.pan_tool {
                                    active_icon
                                } else {
                                    inactive_icon
                                },
                            ),
                            !self.pan_tool,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Select (V)")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_pan_tool(false, cx);
                        })),
                    )
                    .child(
                        icon_button(
                            "atlas-pan-tool",
                            render_icon(
                                IconKind::Pan,
                                icon_sz,
                                if self.pan_tool {
                                    active_icon
                                } else {
                                    inactive_icon
                                },
                            ),
                            self.pan_tool,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Pan (H)")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_pan_tool(true, cx);
                        })),
                    ),
            )
            .child(dock_divider())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .child(
                        icon_button(
                            "atlas-lens-all",
                            render_icon(
                                IconKind::Layers,
                                icon_sz,
                                if self.lens == AtlasLens::All {
                                    active_icon
                                } else {
                                    inactive_icon
                                },
                            ),
                            self.lens == AtlasLens::All,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Show all layers")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                this_lens_all.update(cx, |ws, cx| {
                                    ws.lens = AtlasLens::All;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .child(
                        icon_button(
                            "atlas-lens-pages",
                            render_icon(
                                IconKind::File,
                                icon_sz,
                                if self.lens == AtlasLens::Pages {
                                    active_icon
                                } else {
                                    inactive_icon
                                },
                            ),
                            self.lens == AtlasLens::Pages,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                this_lens_pages.update(cx, |ws, cx| {
                                    ws.lens = AtlasLens::Pages;
                                    cx.notify();
                                });
                            },
                        ),
                    )
                    .child(
                        icon_button(
                            "atlas-arrange-btn",
                            render_icon(IconKind::Arrange, icon_sz, inactive_icon),
                            false,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Arrange board")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, cx| {
                                this_arrange.update(cx, |ws, cx| ws.arrange_board_async(cx));
                            },
                        ),
                    ),
            )
            .child(dock_divider())
            .child({
                let can_undo = self.snapshot.as_ref().is_some_and(|s| s.can_undo);
                let can_redo = self.snapshot.as_ref().is_some_and(|s| s.can_redo);
                let undo_color = if can_undo {
                    active_icon
                } else {
                    inactive_icon.opacity(0.45)
                };
                let redo_color = if can_redo {
                    active_icon
                } else {
                    inactive_icon.opacity(0.45)
                };
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .child(
                        icon_button(
                            "atlas-toolbar-undo-btn",
                            render_icon(IconKind::Undo, icon_sz, undo_color),
                            false,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Undo (Ctrl+Z)")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.undo_edit(cx);
                            }),
                        ),
                    )
                    .child(
                        icon_button(
                            "atlas-toolbar-redo-btn",
                            render_icon(IconKind::Redo, icon_sz, redo_color),
                            false,
                            &theme,
                            ui_scale,
                        )
                        .w(icon_hit)
                        .h(icon_hit)
                        .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Redo (Ctrl+Y)")).into())
                        .tooltip_show_delay(Duration::ZERO)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.redo_edit(cx);
                            }),
                        ),
                    )
            });
        let zoom_dock = div()
            .occlude()
            .cursor(gpui::CursorStyle::Arrow)
            .p(scale_px(4.0, ui_scale))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(4.0), gpui::hsla(0.0, 0.0, 0.0, 0.35))
                    .blur_radius(px(12.0)),
            ])
            .flex()
            .items_center()
            .gap(scale_px(2.0, ui_scale))
            .child(
                icon_button(
                    "atlas-fit-btn",
                    render_icon(IconKind::Maximize2, icon_sz, inactive_icon),
                    false,
                    &theme,
                    ui_scale,
                )
                .w(icon_hit)
                .h(icon_hit)
                .tooltip(|_, cx| {
                    gpui::AnyView::from(cx.new(|_| AtlasToolbarTooltip("Fit to screen (Shift+1)")))
                })
                .tooltip_show_delay(Duration::ZERO)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this_fit.update(cx, |ws, cx| ws.fit_all_cards(cx));
                }),
            )
            .child(
                icon_button(
                    "atlas-center-selection",
                    render_icon(IconKind::Crosshair, icon_sz, inactive_icon),
                    false,
                    &theme,
                    ui_scale,
                )
                .w(icon_hit)
                .h(icon_hit)
                .tooltip(|_, cx| {
                    gpui::AnyView::from(
                        cx.new(|_| AtlasToolbarTooltip("Center selection (Shift+2)")),
                    )
                })
                .tooltip_show_delay(Duration::ZERO)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this_center_selection.update(cx, |ws, cx| ws.center_selection(cx));
                }),
            )
            .child(
                icon_button(
                    "atlas-center-entry",
                    render_icon(IconKind::Entry, icon_sz, inactive_icon),
                    false,
                    &theme,
                    ui_scale,
                )
                .w(icon_hit)
                .h(icon_hit)
                .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Center entry")).into())
                .tooltip_show_delay(Duration::ZERO)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this_entry.update(cx, |ws, cx| ws.center_entry(cx));
                }),
            )
            .child(dock_divider())
            .child(
                icon_button(
                    "atlas-zoom-out",
                    render_icon(IconKind::ZoomOut, icon_sz, inactive_icon),
                    false,
                    &theme,
                    ui_scale,
                )
                .w(icon_hit)
                .h(icon_hit)
                .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Zoom out")).into())
                .tooltip_show_delay(Duration::ZERO)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this_zoom_out.update(cx, |ws, cx| {
                        ws.viewport.zoom_around_screen_point(
                            viewport_width / 2.0,
                            viewport_height / 2.0,
                            0.9,
                        );
                        cx.notify();
                    });
                }),
            )
            .child(
                div()
                    .id("atlas-zoom-presets-toggle")
                    .w(scale_px(44.0, ui_scale))
                    .h(icon_hit)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|el| el.bg(theme.bg_subtle))
                    .text_size(scale_px(12.0, ui_scale))
                    .text_color(theme.text_primary)
                    .font_features(gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
                    .child(format!("{:.0}%", self.viewport.zoom * 100.0))
                    .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Zoom presets")).into())
                    .tooltip_show_delay(Duration::ZERO)
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        this_zoom_presets.update(cx, |ws, cx| {
                            ws.zoom_presets_open = !ws.zoom_presets_open;
                            cx.notify();
                        });
                    }),
            )
            .child(
                icon_button(
                    "atlas-zoom-in",
                    render_icon(IconKind::ZoomIn, icon_sz, inactive_icon),
                    false,
                    &theme,
                    ui_scale,
                )
                .w(icon_hit)
                .h(icon_hit)
                .tooltip(|_, cx| cx.new(|_| AtlasToolbarTooltip("Zoom in")).into())
                .tooltip_show_delay(Duration::ZERO)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    this_zoom_in.update(cx, |ws, cx| {
                        ws.viewport.zoom_around_screen_point(
                            viewport_width / 2.0,
                            viewport_height / 2.0,
                            1.1,
                        );
                        cx.notify();
                    });
                }),
            );
        let insp_w_px = f32::from(scale_px(crate::app::theme::INSPECTOR_WIDTH_PX, ui_scale));
        let inspector_width = insp_w_px * self.inspector_progress;
        let stacked = viewport_width - inspector_width < f32::from(scale_px(720., ui_scale));
        let toolbar = div()
            .absolute()
            .bottom(scale_px(16.0, ui_scale))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(toolbar_dock);
        let zoom_toolbar = div()
            .absolute()
            .right(px(inspector_width) + scale_px(16.0, ui_scale))
            .bottom(scale_px(if stacked { 68. } else { 16. }, ui_scale))
            .child(
                div()
                    .relative()
                    .child(zoom_dock)
                    .when_some(zoom_presets, |el, menu| el.child(menu)),
            );

        let board_surface = div()
            .id("atlas-board-surface")
            .size_full()
            .cursor(match self.gesture {
                ActiveGesture::Pan { .. } => gpui::CursorStyle::ClosedHand,
                ActiveGesture::DragCards { .. } if !self.drag_offsets.is_empty() => {
                    gpui::CursorStyle::ClosedHand
                }
                ActiveGesture::LinkPort { .. } | ActiveGesture::Marquee { .. } => {
                    gpui::CursorStyle::Crosshair
                }
                _ if self.connect_tool => gpui::CursorStyle::Crosshair,
                _ if self.pan_tool => gpui::CursorStyle::OpenHand,
                _ => gpui::CursorStyle::Arrow,
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered {
                    let cleared_hover = this.hovered_identity.take().is_some();
                    let cleared_drop = this.component_drop_target.take().is_some();
                    if cleared_hover || cleared_drop {
                        cx.notify();
                    }
                }
            }))
            .child(board_canvas);

        let canvas_stage = div()
            .id("atlas-canvas-stage")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _window, cx| {
                let delta_y = ev.delta.pixel_delta(px(16.0)).y;
                let (origin_x, origin_y) = this
                    .canvas_origin
                    .lock()
                    .map(|origin| *origin)
                    .unwrap_or_default();
                if ev.modifiers.control {
                    let factor = if f32::from(delta_y) > 0.0 { 1.1 } else { 0.9 };
                    this.viewport.zoom_around_screen_point(
                        f32::from(ev.position.x) - origin_x,
                        f32::from(ev.position.y) - origin_y,
                        factor,
                    );
                } else {
                    let delta = ev.delta.pixel_delta(px(24.0));
                    this.viewport.pan_x += f32::from(delta.x);
                    this.viewport.pan_y += f32::from(delta.y);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
                    if this.zoom_presets_open {
                        this.zoom_presets_open = false;
                        cx.notify();
                        return;
                    }
                    if this.board_busy {
                        return;
                    }
                    let sx = f32::from(ev.position.x);
                    let sy = f32::from(ev.position.y);
                    let minimap = this.minimap_layout.lock().ok().and_then(|layout| *layout);
                    if let Some(map) = minimap
                        && sx >= map.x
                        && sx <= map.x + map.width
                        && sy >= map.y
                        && sy <= map.y + map.height
                    {
                        let bx = map.board.x
                            + ((sx - map.x - 6.0) / map.scale).clamp(0.0, map.board.width);
                        let by = map.board.y
                            + ((sy - map.y - 6.0) / map.scale).clamp(0.0, map.board.height);
                        this.viewport.pan_x = map.viewport_width / 2.0 - bx * this.viewport.zoom;
                        this.viewport.pan_y = map.viewport_height / 2.0 - by * this.viewport.zoom;
                        cx.notify();
                        return;
                    }
                    let (origin_x, origin_y) = this
                        .canvas_origin
                        .lock()
                        .map(|origin| *origin)
                        .unwrap_or_default();
                    let sx = sx - origin_x;
                    let sy = sy - origin_y;
                    let clicked_chip = this.offscreen_chips.lock().ok().and_then(|chips| {
                        chips
                            .iter()
                            .find(|c| {
                                sx >= c.x
                                    && sx <= c.x + c.width
                                    && sy >= c.y
                                    && sy <= c.y + c.height
                            })
                            .map(|c| c.target_identity.clone())
                    });
                    if let Some(target_id) = clicked_chip {
                        this.select_and_focus_resource(&target_id, true, cx);
                        return;
                    }
                    let (bx, by) = this.viewport.screen_to_board(sx, sy);

                    if this.connect_tool {
                        if crate::atlas::presentation::semantic_zoom_tier(
                            this.viewport.zoom,
                            crate::atlas::projection::CARD_WIDTH_STANDARD,
                        ) == crate::atlas::presentation::SemanticZoomTier::Overview
                        {
                            this.status_notice = Some("Zoom in to connect a page row".into());
                            cx.notify();
                            return;
                        }
                        let source = this.current_scene().and_then(|scene| {
                            let card = scene.hit_test_card(bx, by)?;
                            let row_index = ((by - card.y - 66.0) / 25.0).floor() as usize;
                            if by < card.y + 66.0 || row_index >= 8 || card.stale {
                                return None;
                            }
                            let row = card.page_flow.as_ref()?.rows.get(row_index)?;
                            Some((
                                card.identity.clone(),
                                row.row_id.clone(),
                                card.x + card.width,
                                card.y + 76.0 + row_index as f32 * 25.0,
                            ))
                        });
                        if let Some((from_identity, row, start_x, start_y)) = source {
                            this.gesture = ActiveGesture::LinkPort {
                                from_identity,
                                from_row: Some(row),
                                start_x,
                                start_y,
                                current_x: bx,
                                current_y: by,
                            };
                        } else {
                            this.status_notice =
                                Some("Start a connection on a visible page row".into());
                        }
                        cx.notify();
                        return;
                    }
                    if this.pan_tool {
                        this.gesture = ActiveGesture::Pan {
                            start_screen_x: sx,
                            start_screen_y: sy,
                            start_pan_x: this.viewport.pan_x,
                            start_pan_y: this.viewport.pan_y,
                        };
                    } else if let Some(scene) = this.current_scene()
                        && let Some(card) = scene.hit_test_card(bx, by)
                    {
                        let id = card.identity.clone();
                        let open_in_ink = ev.click_count == 2
                            && matches!(card.kind.as_str(), "skill" | "documentation");
                        let open_page = ev.click_count == 2 && card.kind == "page";
                        if !ev.modifiers.shift {
                            this.selected.clear();
                        }
                        this.selected.insert(id.clone());
                        this.inspector_open = true;
                        if open_in_ink {
                            this.gesture = ActiveGesture::None;
                            this.open_resource_in_ink(&id, cx);
                            return;
                        }
                        if open_page {
                            this.gesture = ActiveGesture::None;
                            this.open_page_preview(&id, cx);
                            return;
                        }
                        this.gesture = ActiveGesture::DragCards {
                            start_board_x: bx,
                            start_board_y: by,
                            offsets: Default::default(),
                        };
                    } else {
                        if !ev.modifiers.shift {
                            this.selected.clear();
                        }
                        this.inspector_open = false;
                        this.gesture = ActiveGesture::Marquee {
                            start_board_x: bx,
                            start_board_y: by,
                            current_board_x: bx,
                            current_board_y: by,
                        };
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    if this.board_busy
                        || !matches!(this.scope, AtlasScope::Board | AtlasScope::DesignSystem)
                    {
                        return;
                    }
                    let (origin_x, origin_y) = this
                        .canvas_origin
                        .lock()
                        .map(|origin| *origin)
                        .unwrap_or_default();
                    let (bx, by) = this.viewport.screen_to_board(
                        f32::from(ev.position.x) - origin_x,
                        f32::from(ev.position.y) - origin_y,
                    );
                    if this
                        .current_scene()
                        .is_some_and(|scene| scene.hit_test_card(bx, by).is_some())
                    {
                        return;
                    }
                    if this.scope == AtlasScope::DesignSystem {
                        this.open_design_quick_create("token", "color", "#82A8F5", window, cx);
                        return;
                    }
                    this.quick_create_kind = "page".to_string();
                    this.quick_create_page_type = "page".to_string();
                    this.quick_create_board_pos = Some((f64::from(bx), f64::from(by)));
                    this.quick_create_name
                        .update(cx, |input, cx| input.set_text("", cx));
                    this.quick_create_error = None;
                    this.quick_create_open = true;
                    window.focus(&this.quick_create_name.read(cx).focus_handle.clone(), cx);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _window, cx| {
                let (origin_x, origin_y) = this
                    .canvas_origin
                    .lock()
                    .map(|origin| *origin)
                    .unwrap_or_default();
                let sx = f32::from(ev.position.x) - origin_x;
                let sy = f32::from(ev.position.y) - origin_y;
                if ev.pressed_button != Some(MouseButton::Left)
                    && !matches!(this.gesture, ActiveGesture::None)
                {
                    this.finish_pointer_gesture(cx);
                }
                let idle_hover = if matches!(this.gesture, ActiveGesture::None) {
                    let (bx, by) = this.viewport.screen_to_board(sx, sy);
                    this.current_scene().and_then(|scene| {
                        scene
                            .hit_test_card(bx, by)
                            .map(|card| card.identity.clone())
                    })
                } else {
                    this.hovered_identity.clone()
                };

                match &mut this.gesture {
                    ActiveGesture::Pan {
                        start_screen_x,
                        start_screen_y,
                        start_pan_x,
                        start_pan_y,
                    } => {
                        this.viewport.pan_x = *start_pan_x + (sx - *start_screen_x);
                        this.viewport.pan_y = *start_pan_y + (sy - *start_screen_y);
                        cx.notify();
                    }
                    ActiveGesture::DragCards {
                        start_board_x,
                        start_board_y,
                        ..
                    } => {
                        let (bx, by) = this.viewport.screen_to_board(sx, sy);
                        let dx = bx - *start_board_x;
                        let dy = by - *start_board_y;
                        if this.drag_offsets.is_empty() && dx.hypot(dy) * this.viewport.zoom < 3.0 {
                            return;
                        }
                        for id in &this.selected {
                            this.drag_offsets.insert(id.clone(), (dx, dy));
                        }
                        let dragging_components = !this.drag_offsets.is_empty()
                            && this
                                .drag_offsets
                                .keys()
                                .all(|id| id.starts_with("component:"));
                        this.component_drop_target = if dragging_components {
                            this.current_scene().and_then(|scene| {
                                scene.hit_test_page(bx, by).map(|c| c.identity.clone())
                            })
                        } else {
                            None
                        };
                        cx.notify();
                    }
                    ActiveGesture::Marquee {
                        current_board_x,
                        current_board_y,
                        ..
                    } => {
                        let (bx, by) = this.viewport.screen_to_board(sx, sy);
                        *current_board_x = bx;
                        *current_board_y = by;
                        cx.notify();
                    }
                    ActiveGesture::LinkPort {
                        current_x,
                        current_y,
                        ..
                    } => {
                        let (bx, by) = this.viewport.screen_to_board(sx, sy);
                        *current_x = bx;
                        *current_y = by;
                        cx.notify();
                    }
                    _ => {}
                }
                if this.hovered_identity != idle_hover {
                    this.hovered_identity = idle_hover;
                    cx.notify();
                }
                if matches!(this.gesture, ActiveGesture::None)
                    && this.component_drop_target.take().is_some()
                {
                    cx.notify();
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_pointer_gesture(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, _window, cx| {
                    if let ActiveGesture::LinkPort {
                        from_identity,
                        from_row: Some(row),
                        ..
                    } = this.gesture.clone()
                    {
                        let (origin_x, origin_y) = this
                            .canvas_origin
                            .lock()
                            .map(|origin| *origin)
                            .unwrap_or_default();
                        let (bx, by) = this.viewport.screen_to_board(
                            f32::from(ev.position.x) - origin_x,
                            f32::from(ev.position.y) - origin_y,
                        );
                        let target = this.current_scene().and_then(|scene| {
                            scene
                                .hit_test_card(bx, by)
                                .filter(|card| card.kind == "page")
                                .map(|card| card.identity.clone())
                        });
                        if let Some(target) = target {
                            this.connect_page_row(&from_identity, &row, &target, cx);
                        } else {
                            this.status_notice = Some("Drop the connection on a page".into());
                        }
                    }
                    if matches!(this.gesture, ActiveGesture::DragCards { .. }) {
                        let dragging_components = !this.drag_offsets.is_empty()
                            && this
                                .drag_offsets
                                .keys()
                                .all(|id| id.starts_with("component:"));
                        let drop_page = if dragging_components {
                            let (origin_x, origin_y) = this
                                .canvas_origin
                                .lock()
                                .map(|origin| *origin)
                                .unwrap_or_default();
                            let (bx, by) = this.viewport.screen_to_board(
                                f32::from(ev.position.x) - origin_x,
                                f32::from(ev.position.y) - origin_y,
                            );
                            this.current_scene().and_then(|scene| {
                                scene.hit_test_page(bx, by).map(|c| c.identity.clone())
                            })
                        } else {
                            None
                        };
                        this.component_drop_target = None;
                        if let Some(page_id) = drop_page {
                            let mut comp_ids: Vec<String> =
                                std::mem::take(&mut this.drag_offsets).into_keys().collect();
                            comp_ids.sort();
                            for comp_id in comp_ids {
                                this.add_component_to_specific_page(&page_id, &comp_id, cx);
                            }
                        } else {
                            this.commit_drag_offsets(cx);
                        }
                    }
                    if let Some(rect) = this.gesture.marquee_rect()
                        && let Some(scene) = this.current_scene()
                    {
                        this.selected.extend(scene.cards_in_marquee(rect));
                        this.inspector_open = !this.selected.is_empty();
                    }
                    this.gesture = ActiveGesture::None;

                    cx.notify();
                }),
            )
            .on_drag_move::<ComponentBoardDrag>(cx.listener(
                |this, ev: &gpui::DragMoveEvent<ComponentBoardDrag>, _window, cx| {
                    let (origin_x, origin_y) = this
                        .canvas_origin
                        .lock()
                        .map(|origin| *origin)
                        .unwrap_or_default();
                    let (bx, by) = this.viewport.screen_to_board(
                        f32::from(ev.event.position.x) - origin_x,
                        f32::from(ev.event.position.y) - origin_y,
                    );
                    let target = this
                        .current_scene()
                        .and_then(|scene| scene.hit_test_page(bx, by).map(|c| c.identity.clone()));
                    if this.component_drop_target != target {
                        this.component_drop_target = target;
                        cx.notify();
                    }
                },
            ))
            .on_drop::<ComponentBoardDrag>(cx.listener(
                |this, drag: &ComponentBoardDrag, window, cx| {
                    let pos = window.mouse_position();
                    let (origin_x, origin_y) = this
                        .canvas_origin
                        .lock()
                        .map(|origin| *origin)
                        .unwrap_or_default();
                    let (bx, by) = this
                        .viewport
                        .screen_to_board(f32::from(pos.x) - origin_x, f32::from(pos.y) - origin_y);
                    let target = this
                        .current_scene()
                        .and_then(|scene| scene.hit_test_page(bx, by).map(|c| c.identity.clone()));
                    this.component_drop_target = None;
                    if let Some(page_id) = target {
                        this.add_component_to_specific_page(&page_id, &drag.identity, cx);
                    } else {
                        cx.notify();
                    }
                },
            ))
            .child(board_surface);

        let inspector_res = selected_res.or_else(|| {
            self.last_inspected_identity
                .as_deref()
                .and_then(|id| snap.resources.iter().find(|r| r.identity == id))
        });
        let inspector = if self.inspector_progress > 0.01 {
            if let Some(selected_res) = inspector_res {
                let this_tab = cx.entity().clone();
                let this_close = cx.entity().clone();
                let this_del = cx.entity().clone();
                let this_nav = cx.entity().clone();
                let this_add_component = cx.entity().clone();
                let this_toggle_component_picker = cx.entity().clone();
                let this_create_component = cx.entity().clone();
                let this_patch = cx.entity().clone();
                let this_begin_edit = cx.entity().clone();
                let this_save_edit = cx.entity().clone();
                let this_cancel_edit = cx.entity().clone();
                let panel = render_inspector_panel(
                    InspectorContext {
                        owner: cx.entity().clone(),
                        vault_handle: &snap.handle,
                        resource: Some(selected_res),
                        resources: &snap.resources,
                        diagnostics: &snap.diagnostics,
                        component_tab: self.component_tab,
                        ui_scale,
                        component_picker_open: self.component_picker_open,
                        component_picker_query: self
                            .component_picker_search
                            .read(cx)
                            .text()
                            .to_string(),
                        component_picker_input: self.component_picker_search.clone(),
                        font_picker_open: self.font_picker_open,
                        font_picker_query: self.font_picker_search.read(cx).text().to_string(),
                        font_picker_input: self.font_picker_search.clone(),
                        system_fonts: &self.cached_system_fonts,
                        variant_presets_open: self.variant_presets_open,
                        parent_page_picker_open: self.parent_page_picker_open,
                        trigger_picker_open: self.trigger_picker_open,
                        access_picker_open: self.access_picker_open,
                        color_format_mode: self.color_format_mode,
                        color_copied: self.color_copied,
                        inline_target: self
                            .inline_edit
                            .as_ref()
                            .filter(|edit| !edit.rail)
                            .map(|edit| (edit.identity.clone(), edit.field.clone())),
                        inline_input: self.inline_edit_input.clone(),
                        inline_error: self.edit_error.clone(),
                        can_edit: !selected_res.stale
                            && matches!(
                                selected_res.kind.as_str(),
                                "page"
                                    | "module"
                                    | "layout"
                                    | "section"
                                    | "component"
                                    | "instance"
                                    | "token"
                                    | "tokenCollection"
                                    | "theme"
                                    | "tokens"
                                    | "asset"
                                    | "model"
                                    | "endpoint"
                                    | "requirement"
                                    | "flow"
                                    | "relationship"
                                    | "documentation"
                                    | "data"
                                    | "state"
                                    | "skill"
                            ),
                    },
                    &theme,
                    move |tab, _, cx| {
                        this_tab.update(cx, |ws, cx| {
                            ws.component_tab = tab;
                            cx.notify();
                        });
                    },
                    move |_, cx| {
                        this_close.update(cx, |ws, cx| {
                            ws.inspector_open = false;
                            cx.notify();
                        });
                    },
                    move |id, _, cx| {
                        this_del.update(cx, |ws, cx| ws.delete_resource_by_id(&id, cx));
                    },
                    move |id, _, cx| {
                        this_nav.update(cx, |ws, cx| {
                            ws.selected.clear();
                            ws.selected.insert(id);
                            ws.inspector_open = true;
                            ws.component_tab = ComponentEditorTab::Overview;
                            cx.notify();
                        });
                    },
                    move |id, _, cx| {
                        this_add_component.update(cx, |ws, cx| {
                            ws.component_picker_open = false;
                            ws.add_component_to_page(&id, cx);
                        });
                    },
                    move |window, cx| {
                        this_toggle_component_picker.update(cx, |ws, cx| {
                            ws.component_picker_open = !ws.component_picker_open;
                            if ws.component_picker_open {
                                let handle =
                                    ws.component_picker_search.read(cx).focus_handle.clone();
                                window.focus(&handle, cx);
                            }
                            cx.notify();
                        });
                    },
                    move |_, cx| {
                        this_create_component.update(cx, |ws, cx| ws.create_component(cx));
                    },
                    move |id, patch, _, cx| {
                        this_patch.update(cx, |ws, cx| ws.patch_resource(&id, patch, cx));
                    },
                    move |id, field, initial, multiline, window, cx| {
                        this_begin_edit.update(cx, |ws, cx| {
                            ws.begin_inline_edit(&id, &field, &initial, multiline, window, cx)
                        });
                    },
                    move |_, cx| {
                        this_save_edit.update(cx, |ws, cx| ws.save_resource_edit(cx));
                    },
                    move |_, cx| {
                        this_cancel_edit.update(cx, |ws, cx| ws.cancel_inline_edit(cx));
                    },
                );
                let slide_x = -insp_w_px * (1.0 - self.inspector_progress);
                Some(
                    div()
                        .id("atlas-inspector-overlay")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(slide_x))
                        .w(px(insp_w_px))
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(div().flex_1().min_h_0().child(panel))
                        .into_any_element(),
                )
            } else {
                None
            }
        } else {
            None
        };
        let palette_overlay = if self.palette_open {
            let entries = self.palette_entries(cx);
            let this_exec = cx.entity().clone();
            let palette_index = self.palette_index;
            Some(modal_backdrop(
                "atlas-command-palette",
                div()
                    .key_context("CommandPalette")
                    .flex()
                    .flex_col()
                    .gap(scale_px(8.0, ui_scale))
                    .child(render_input_box(&self.palette_search, &theme))
                    .child(
                        div()
                            .max_h(px(320.0))
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(entries.into_iter().enumerate().map(|(index, entry)| {
                                let entry_clone = entry.clone();
                                let h = this_exec.clone();
                                div()
                                    .id(gpui::SharedString::from(format!("pal-{}", entry.id)))
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(6.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .when(index == palette_index, |el| el.bg(theme.accent_subtle))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        h.update(cx, |ws, cx| {
                                            ws.execute_palette_entry(&entry_clone, cx);
                                        });
                                    })
                                    .child(
                                        div()
                                            .text_size(scale_px(12.5, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(entry.label),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(10.5, ui_scale))
                                            .text_color(theme.text_muted)
                                            .child(entry.detail),
                                    )
                            })),
                    )
                    .into_any_element(),
                &theme,
            ))
        } else {
            None
        };

        let header_bar = self.render_vault_header(snap, ui_scale, dens, &theme, cx);
        let tab_strip = self.render_open_tabs_strip(snap, ui_scale, &theme, cx);
        let scope_body = if let AtlasScope::Resource(ref page_id) = self.scope {
            self.render_page_preview(snap, page_id, ui_scale, &theme, cx)
        } else {
            canvas_stage.into_any_element()
        };
        let design_empty_state = (self.scope == AtlasScope::DesignSystem && is_empty_scene)
            .then(|| self.render_design_empty_state(ui_scale, &theme, cx));
        let design_quick_bar = (self.scope == AtlasScope::DesignSystem && !is_empty_scene)
            .then(|| self.render_design_quick_bar(ui_scale, &theme, cx));
        let multi_select_bar = self.render_multi_select_bar(ui_scale, &theme, cx);
        let init_modal = self.render_init_preview_modal(ui_scale, &theme, cx);
        let error_modal = self.render_error_modal(ui_scale, &theme, cx);
        let quick_create_modal = self.render_quick_create_modal(ui_scale, &theme, cx);
        let delete_modal = self.render_delete_confirm_modal(snap, ui_scale, &theme, cx);
        let port_modal = self.render_port_picker_modal(snap, ui_scale, &theme, cx);
        let conflict_modal = self.render_conflict_review_modal(ui_scale, &theme, cx);
        let staged_modal = self.render_staged_review_modal(ui_scale, &theme, cx);

        div()
            .id("atlas-workspace")
            .key_context("Atlas")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(header_bar)
            .when_some(tab_strip, |el, strip| el.child(strip))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(scope_body)
                    .when_some(design_empty_state, |el, empty| el.child(empty))
                    .when_some(design_quick_bar, |el, bar| el.child(bar))
                    .when(self.scope.shows_board(), |el| {
                        el.child(toolbar).child(zoom_toolbar)
                    })
                    .when_some(multi_select_bar, |el, bar| el.child(bar))
                    .when_some(left_rail_overlay, |el, rail| el.child(rail))
                    .when_some(inspector, |el, insp| el.child(insp)),
            )
            .when_some(palette_overlay, |el, modal| el.child(modal))
            .when_some(init_modal, |el, modal| el.child(modal))
            .when_some(error_modal, |el, modal| el.child(modal))
            .when_some(quick_create_modal, |el, modal| el.child(modal))
            .when_some(delete_modal, |el, modal| el.child(modal))
            .when_some(port_modal, |el, modal| el.child(modal))
            .when_some(conflict_modal, |el, modal| el.child(modal))
            .when_some(staged_modal, |el, modal| el.child(modal))
            .into_any_element()
    }
}

impl AtlasWorkspace {
    fn render_vault_header(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        dens: f32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let h_px = scale_px((36.0 * dens).max(28.0), ui_scale);
        let lens_menu_open = self.lens_menu_open;
        let active_lens = self.lens;
        let conflict_count = snap.conflicts.len();
        let staged_count = snap
            .diagnostics
            .iter()
            .filter(|d| d.recovery_id.is_some())
            .count();

        div()
            .id("atlas-vault-header")
            .h(h_px)
            .flex_shrink_0()
            .px(scale_px(10.0, ui_scale))
            .bg(theme.bg_surface)
            .border_b_1()
            .border_color(theme.border_subtle)
            .flex()
            .items_center()
            .justify_between()
            .gap(scale_px(8.0, ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(6.0, ui_scale))
                    .when(self.scope.shows_board(), |el| {
                        el.child(
                            icon_button(
                                "hdr-rail-toggle",
                                render_icon(
                                    IconKind::Rail,
                                    scale_px(14.0, ui_scale),
                                    theme.text_secondary,
                                ),
                                false,
                                theme,
                                ui_scale,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_rail(cx))),
                        )
                    })
                    .child(
                        div()
                            .text_size(scale_px(12.5, ui_scale))
                            .text_color(theme.text_primary)
                            .child(snap.name.clone()),
                    )
                    .child(self.scope_chip("Board", AtlasScope::Board, ui_scale, theme, cx))
                    .child(self.scope_chip(
                        "Design",
                        AtlasScope::DesignSystem,
                        ui_scale,
                        theme,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(6.0, ui_scale))
                    .when(
                        matches!(self.scope, AtlasScope::Board | AtlasScope::Resource(_)),
                        |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .p(px(2.0))
                                    .rounded(px(6.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .id("hdr-viewport-desktop")
                                                    .px(scale_px(7.0, ui_scale))
                                                    .py(scale_px(2.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .when(
                                                        self.viewport_mode
                                                            == TraceViewportMode::Desktop,
                                                        |el| el.bg(theme.accent_subtle),
                                                    )
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(
                                                        if self.viewport_mode
                                                            == TraceViewportMode::Desktop
                                                        {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_secondary
                                                        },
                                                    )
                                                    .child("Desktop")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.set_viewport_mode(
                                                            TraceViewportMode::Desktop,
                                                            cx,
                                                        );
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .id("hdr-viewport-mobile")
                                                    .px(scale_px(7.0, ui_scale))
                                                    .py(scale_px(2.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .when(
                                                        self.viewport_mode
                                                            == TraceViewportMode::Mobile,
                                                        |el| el.bg(theme.accent_subtle),
                                                    )
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(
                                                        if self.viewport_mode
                                                            == TraceViewportMode::Mobile
                                                        {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_secondary
                                                        },
                                                    )
                                                    .child("Mobile")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.set_viewport_mode(
                                                            TraceViewportMode::Mobile,
                                                            cx,
                                                        );
                                                    })),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(1.0))
                                            .h(scale_px(14.0, ui_scale))
                                            .mx(px(2.0))
                                            .bg(theme.border_subtle),
                                    )
                                    .child(
                                        div()
                                            .id("hdr-mode-cycle")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(2.0, ui_scale))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(match self.page_display_mode {
                                                PageDisplayMode::Normal => "Mode: Normal",
                                                PageDisplayMode::Compact => "Mode: Compact",
                                            })
                                            .child(render_icon(
                                                IconKind::ChevronDown,
                                                scale_px(10.0, ui_scale),
                                                theme.text_muted,
                                            ))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_page_display_mode(
                                                    this.page_display_mode.next(),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        div()
                                            .relative()
                                            .child(
                                                div()
                                                    .id("hdr-lens-dropdown")
                                                    .px(scale_px(7.0, ui_scale))
                                                    .py(scale_px(2.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .when(lens_menu_open, |el| {
                                                        el.bg(theme.bg_elevated)
                                                    })
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(theme.text_primary)
                                                    .child(format!("Lens: {}", active_lens.label()))
                                                    .child(render_icon(
                                                        IconKind::ChevronDown,
                                                        scale_px(10.0, ui_scale),
                                                        theme.text_muted,
                                                    ))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(|this, _, _, cx| {
                                                            cx.stop_propagation();
                                                            this.lens_menu_open =
                                                                !this.lens_menu_open;
                                                            cx.notify();
                                                        }),
                                                    ),
                                            )
                                            .when(lens_menu_open, |el| {
                                                let items: Vec<_> = AtlasLens::ALL
                                                    .iter()
                                                    .copied()
                                                    .map(|lens| {
                                                        let selected = lens == active_lens;
                                                        div()
                                                            .id(gpui::SharedString::from(format!(
                                                                "hdr-lens-opt-{}",
                                                                lens.label()
                                                            )))
                                                            .w_full()
                                                            .px(scale_px(10.0, ui_scale))
                                                            .py(scale_px(5.0, ui_scale))
                                                            .rounded(px(4.0))
                                                            .cursor_pointer()
                                                            .when(selected, |r| {
                                                                r.bg(theme.accent_subtle)
                                                            })
                                                            .hover(|s| s.bg(theme.bg_subtle))
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap(px(8.0))
                                                            .text_size(scale_px(11.5, ui_scale))
                                                            .text_color(if selected {
                                                                theme.text_primary
                                                            } else {
                                                                theme.text_secondary
                                                            })
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        cx.stop_propagation();
                                                                        this.lens = lens;
                                                                        this.lens_menu_open = false;
                                                                        this.invalidate_scene();
                                                                        cx.notify();
                                                                    },
                                                                ),
                                                            )
                                                            .child(lens.label())
                                                            .when(selected, |r| {
                                                                r.child(render_icon(
                                                                    IconKind::Check,
                                                                    scale_px(11.0, ui_scale),
                                                                    theme.accent,
                                                                ))
                                                            })
                                                    })
                                                    .collect();
                                                el.child(
                                                    div()
                                                        .id("hdr-lens-menu")
                                                        .occlude()
                                                        .absolute()
                                                        .top(scale_px(26.0, ui_scale))
                                                        .left_0()
                                                        .w(scale_px(156.0, ui_scale))
                                                        .p(px(4.0))
                                                        .rounded(px(6.0))
                                                        .bg(theme.bg_surface)
                                                        .border_1()
                                                        .border_color(theme.border_strong)
                                                        .shadow_lg()
                                                        .flex()
                                                        .flex_col()
                                                        .gap(px(2.0))
                                                        .children(items),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .w(px(1.0))
                                            .h(scale_px(14.0, ui_scale))
                                            .mx(px(2.0))
                                            .bg(theme.border_subtle),
                                    )
                                    .children({
                                        let mut prefs = self.board_preferences.clone();
                                        let buttons: Vec<_> = BOARD_LAYERS
                                            .into_iter()
                                            .map(|(id, label, layer)| {
                                                let enabled = *layer(&mut prefs);
                                                div()
                                                    .id(gpui::SharedString::from(format!(
                                                        "hdr-{id}"
                                                    )))
                                                    .px(scale_px(6.0, ui_scale))
                                                    .py(scale_px(2.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .when(enabled, |el| el.bg(theme.bg_elevated))
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .text_size(scale_px(10.5, ui_scale))
                                                    .text_color(if enabled {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_muted.opacity(0.6)
                                                    })
                                                    .child(label)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.toggle_board_layer(layer, cx);
                                                    }))
                                            })
                                            .collect();
                                        buttons
                                    })
                                    .child(
                                        div()
                                            .w(px(1.0))
                                            .h(scale_px(14.0, ui_scale))
                                            .mx(px(2.0))
                                            .bg(theme.border_subtle),
                                    )
                                    .child(
                                        div()
                                            .id("hdr-focus-subgraph")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(2.0, ui_scale))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .when(self.focus_subgraph, |el| {
                                                el.bg(theme.accent_subtle)
                                            })
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(if self.focus_subgraph {
                                                theme.accent_hover
                                            } else {
                                                theme.text_secondary
                                            })
                                            .child("Focus")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.toggle_focus_subgraph(cx);
                                            })),
                                    ),
                            )
                        },
                    )
                    .when(conflict_count > 0, |el| {
                        let first_id = snap.conflicts[0].id.clone();
                        el.child(
                            div()
                                .id("hdr-conflicts")
                                .px(scale_px(7.0, ui_scale))
                                .py(scale_px(3.0, ui_scale))
                                .rounded(px(4.0))
                                .bg(theme.accent)
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.accent_contrast)
                                .child(format!("Conflicts ({conflict_count})"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_conflict_review(&first_id, cx);
                                })),
                        )
                    })
                    .when(staged_count > 0, |el| {
                        let first_op = snap
                            .diagnostics
                            .iter()
                            .find_map(|d| d.recovery_id.clone())
                            .unwrap_or_default();
                        el.child(
                            div()
                                .id("hdr-staged")
                                .px(scale_px(7.0, ui_scale))
                                .py(scale_px(3.0, ui_scale))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(theme.status_warning)
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.status_warning)
                                .child(format!("Recovery ({staged_count})"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_staged_review(&first_op, cx);
                                })),
                        )
                    })
                    .when(self.error_detail.is_some(), |el| {
                        el.child(
                            div()
                                .id("hdr-error-detail")
                                .px(scale_px(7.0, ui_scale))
                                .py(scale_px(3.0, ui_scale))
                                .rounded(px(4.0))
                                .bg(theme.accent)
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.accent_contrast)
                                .child("Error")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error_modal_open = true;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        div()
                            .id("hdr-close-vault")
                            .px(scale_px(7.0, ui_scale))
                            .py(scale_px(3.0, ui_scale))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_subtle))
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Close project")
                            .on_click(cx.listener(|this, _, _, cx| this.close_vault(cx))),
                    ),
            )
            .into_any_element()
    }

    fn scope_chip(
        &self,
        label: &str,
        target: AtlasScope,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let active = self.scope == target
            || (target == AtlasScope::Board && matches!(self.scope, AtlasScope::Resource(_)));
        div()
            .id(gpui::SharedString::from(format!("scope-{label}")))
            .px(scale_px(7.0, ui_scale))
            .py(scale_px(3.0, ui_scale))
            .rounded(px(4.0))
            .cursor_pointer()
            .when(active, |el| el.bg(theme.accent_subtle))
            .hover(|s| s.bg(theme.bg_subtle))
            .text_size(scale_px(11.0, ui_scale))
            .text_color(if active {
                theme.accent_hover
            } else {
                theme.text_secondary
            })
            .child(label.to_string())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_scope(target.clone(), cx);
            }))
            .into_any_element()
    }

    fn render_open_tabs_strip(
        &self,
        _snap: &graphite_core::vault::VaultSnapshot,
        _ui_scale: u32,
        _theme: &GraphiteTheme,
        _cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        None
    }

    fn render_multi_select_bar(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if self.selected.len() < 2
            || !matches!(self.scope, AtlasScope::Board | AtlasScope::Resource(_))
        {
            return None;
        }
        let btn = |id: &'static str, label: &'static str, mode: &'static str| {
            div()
                .id(id)
                .px(scale_px(6.0, ui_scale))
                .py(scale_px(3.0, ui_scale))
                .rounded(px(4.0))
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_subtle))
                .text_size(scale_px(11.0, ui_scale))
                .text_color(theme.text_primary)
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.align_selection(mode, cx)))
        };
        Some(
            div()
                .absolute()
                .bottom(scale_px(64.0, ui_scale))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(scale_px(8.0, ui_scale))
                        .py(scale_px(4.0, ui_scale))
                        .rounded(px(6.0))
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_strong)
                        .flex()
                        .items_center()
                        .gap(scale_px(4.0, ui_scale))
                        .child(
                            div()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child(format!("{} selected", self.selected.len())),
                        )
                        .child(btn("align-l", "L", "left"))
                        .child(btn("align-cx", "CX", "center_x"))
                        .child(btn("align-r", "R", "right"))
                        .child(btn("align-t", "T", "top"))
                        .child(btn("align-cy", "CY", "center_y"))
                        .child(btn("align-b", "B", "bottom"))
                        .when(self.selected.len() >= 3, |el| {
                            el.child(
                                div()
                                    .id("dist-h")
                                    .px(scale_px(6.0, ui_scale))
                                    .py(scale_px(3.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Dist H")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.distribute_selection(true, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("dist-v")
                                    .px(scale_px(6.0, ui_scale))
                                    .py(scale_px(3.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Dist V")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.distribute_selection(false, cx);
                                    })),
                            )
                        })
                        .child(
                            div()
                                .id("multi-group")
                                .px(scale_px(6.0, ui_scale))
                                .py(scale_px(3.0, ui_scale))
                                .rounded(px(4.0))
                                .bg(theme.accent_subtle)
                                .cursor_pointer()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.accent_hover)
                                .child("Group")
                                .on_click(cx.listener(|this, _, _, cx| this.group_selection(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_assets_scope(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let assets: Vec<_> = snap
            .resources
            .iter()
            .filter(|r| r.kind == "asset")
            .collect();
        div()
            .id("atlas-assets-scope")
            .flex_1()
            .h_full()
            .bg(theme.bg_canvas)
            .p(scale_px(20.0, ui_scale))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(scale_px(12.0, ui_scale))
            .child(
                div()
                    .text_size(scale_px(16.0, ui_scale))
                    .text_color(theme.text_primary)
                    .child(format!("Assets ({})", assets.len())),
            )
            .children(assets.into_iter().map(|res| {
                let id_load = res.identity.clone();
                let id_replace = res.identity.clone();
                let id_select = res.identity.clone();
                let preview_state = self.asset_previews.get(&res.identity).cloned();
                div()
                    .id(gpui::SharedString::from(format!("asset-{}", res.identity)))
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scale_px(12.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(12.0, ui_scale))
                            .child(match preview_state {
                                Some(CachedAssetPreview::Image(img)) => gpui::img(img)
                                    .w(scale_px(56.0, ui_scale))
                                    .h(scale_px(56.0, ui_scale))
                                    .rounded(px(4.0))
                                    .into_any_element(),
                                Some(CachedAssetPreview::Loading) => div()
                                    .w(scale_px(56.0, ui_scale))
                                    .h(scale_px(56.0, ui_scale))
                                    .bg(theme.bg_subtle)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(scale_px(10.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("...")
                                    .into_any_element(),
                                Some(CachedAssetPreview::Failed(err)) => div()
                                    .max_w(px(160.0))
                                    .text_size(scale_px(10.0, ui_scale))
                                    .text_color(theme.status_warning)
                                    .child(err)
                                    .into_any_element(),
                                Some(CachedAssetPreview::Text(txt)) => div()
                                    .max_w(px(160.0))
                                    .text_size(scale_px(10.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(txt)
                                    .into_any_element(),
                                None => div()
                                    .id(gpui::SharedString::from(format!(
                                        "asset-load-{}",
                                        res.identity
                                    )))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(4.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Preview")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.ensure_asset_preview(&id_load, cx);
                                    }))
                                    .into_any_element(),
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(scale_px(13.0, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(res.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(theme.text_muted)
                                            .child(res.relative_path.clone()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(6.0, ui_scale))
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!(
                                        "asset-insp-{}",
                                        res.identity
                                    )))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(4.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Inspect")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.select_and_focus_resource(&id_select, true, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id(gpui::SharedString::from(format!(
                                        "asset-rep-{}",
                                        res.identity
                                    )))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(4.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.accent_hover)
                                    .child("Replace…")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.replace_asset_dialog(&id_replace, cx);
                                    })),
                            ),
                    )
            }))
            .into_any_element()
    }

    fn render_skills_scope(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let skills: Vec<_> = snap
            .resources
            .iter()
            .filter(|r| is_skill_resource(r))
            .collect();
        let active_skill = skills
            .iter()
            .copied()
            .find(|r| self.skill_editor_identity.as_deref() == Some(r.identity.as_str()))
            .or_else(|| skills.first().copied());
        let prefs = self.state.storage.ui_preferences.get().unwrap_or_default();

        div()
            .id("atlas-skills-scope")
            .flex_1()
            .h_full()
            .bg(theme.bg_canvas)
            .flex()
            .child(
                div()
                    .id("skill-list")
                    .w(px(240.0))
                    .flex_shrink_0()
                    .h_full()
                    .overflow_y_scroll()
                    .border_r_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_surface)
                    .p(scale_px(10.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(6.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(scale_px(12.5, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(format!("Skills ({})", skills.len())),
                            )
                            .child(
                                div()
                                    .id("skill-new-btn")
                                    .px(scale_px(6.0, ui_scale))
                                    .py(scale_px(2.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_subtle)
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(4.0, ui_scale))
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.accent_hover)
                                    .child(render_icon(
                                        IconKind::Plus,
                                        scale_px(12.0, ui_scale),
                                        theme.accent_hover,
                                    ))
                                    .child("New")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.create_resource_of_kind("documentation", "", cx);
                                    })),
                            ),
                    )
                    .children(skills.iter().map(|sk| {
                        let id = sk.identity.clone();
                        let active = active_skill.is_some_and(|r| r.identity == id);
                        div()
                            .id(gpui::SharedString::from(format!("skill-{}", sk.identity)))
                            .px(scale_px(8.0, ui_scale))
                            .py(scale_px(6.0, ui_scale))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .when(active, |el| el.bg(theme.accent_subtle))
                            .hover(|s| s.bg(theme.bg_subtle))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_skill(&id, cx);
                            }))
                            .child(
                                div()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(sk.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(10.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(sk.relative_path.clone()),
                            )
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .p(scale_px(16.0, ui_scale))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .when_some(active_skill, |el, sk| {
                        let editing_this_skill =
                            self.skill_editor_identity.as_deref() == Some(sk.identity.as_str());
                        let mode = if editing_this_skill {
                            self.skill_editor_mode
                        } else {
                            SkillEditorMode::Preview
                        };
                        let dirty = self.skill_draft_dirty(cx);
                        let preview = (mode != SkillEditorMode::Edit).then(|| {
                            let text = if editing_this_skill && dirty {
                                self.skill_editor_input.read(cx).text()
                            } else {
                                skill_content(sk)
                            };
                            let mut callbacks = ReaderCallbacks::default();
                            if mode == SkillEditorMode::InPlace {
                                let owner = cx.entity().downgrade();
                                callbacks.prose_input = self.skill_prose.as_ref().map(|draft| {
                                    (
                                        draft.target.block.clone(),
                                        draft.target.context,
                                        draft.target.run,
                                        draft.input.clone(),
                                    )
                                });
                                callbacks.on_begin_prose_edit =
                                    Some(Arc::new(move |hit, window, cx| {
                                        let _ = owner.update(cx, |ws, cx| {
                                            ws.begin_skill_prose(hit, window, cx)
                                        });
                                    }));
                            }
                            self.skill_preview
                                .render(sk, text, &prefs, theme, &callbacks)
                        });
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(scale_px(15.0, ui_scale))
                                        .text_color(theme.text_primary)
                                        .child(sk.name.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .child(self.skill_mode_btn(
                                            "Edit text",
                                            SkillEditorMode::InPlace,
                                            mode,
                                            &sk.identity,
                                            ui_scale,
                                            theme,
                                            cx,
                                        ))
                                        .child(self.skill_mode_btn(
                                            "Source",
                                            SkillEditorMode::Edit,
                                            mode,
                                            &sk.identity,
                                            ui_scale,
                                            theme,
                                            cx,
                                        ))
                                        .child(self.skill_mode_btn(
                                            "Split",
                                            SkillEditorMode::Split,
                                            mode,
                                            &sk.identity,
                                            ui_scale,
                                            theme,
                                            cx,
                                        ))
                                        .child(self.skill_mode_btn(
                                            "Preview",
                                            SkillEditorMode::Preview,
                                            mode,
                                            &sk.identity,
                                            ui_scale,
                                            theme,
                                            cx,
                                        ))
                                        .when(dirty, |el| {
                                            el.child(
                                                div()
                                                    .id("skill-discard-btn")
                                                    .px(scale_px(8.0, ui_scale))
                                                    .py(scale_px(4.0, ui_scale))
                                                    .cursor_pointer()
                                                    .text_size(scale_px(11.5, ui_scale))
                                                    .text_color(theme.text_secondary)
                                                    .child("Discard")
                                                    .on_click(cx.listener({
                                                        let identity = sk.identity.clone();
                                                        move |this, _, _, cx| {
                                                            this.load_skill(&identity, cx)
                                                        }
                                                    })),
                                            )
                                        })
                                        .when(dirty && editing_this_skill, |el| {
                                            el.child(
                                                div()
                                                    .id("skill-save-btn")
                                                    .px(scale_px(10.0, ui_scale))
                                                    .py(scale_px(4.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .bg(theme.accent)
                                                    .cursor_pointer()
                                                    .text_size(scale_px(11.5, ui_scale))
                                                    .text_color(theme.accent_contrast)
                                                    .child("Save")
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.save_skill_content(cx);
                                                    })),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .gap(scale_px(12.0, ui_scale))
                                .when(
                                    matches!(mode, SkillEditorMode::Edit | SkillEditorMode::Split),
                                    |el| {
                                        el.child(div().flex_1().h_full().child(render_input_box(
                                            &self.skill_editor_input,
                                            theme,
                                        )))
                                    },
                                )
                                .when_some(preview, |el, preview| {
                                    el.child(
                                        div()
                                            .id("skill-preview-pane")
                                            .flex_1()
                                            .h_full()
                                            .p(scale_px(12.0, ui_scale))
                                            .rounded(px(6.0))
                                            .bg(theme.bg_canvas)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .overflow_y_scroll()
                                            .child(preview),
                                    )
                                }),
                        )
                    })
                    .when(active_skill.is_none(), |el| {
                        el.child(
                            div()
                                .text_size(scale_px(13.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child("No skill documents in this vault yet."),
                        )
                    }),
            )
            .into_any_element()
    }

    fn skill_mode_btn(
        &self,
        label: &'static str,
        mode: SkillEditorMode,
        current_mode: SkillEditorMode,
        identity: &str,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let active = current_mode == mode;
        let identity = identity.to_owned();
        div()
            .id(gpui::SharedString::from(format!("skill-mode-{label}")))
            .px(scale_px(8.0, ui_scale))
            .py(scale_px(4.0, ui_scale))
            .rounded(px(4.0))
            .cursor_pointer()
            .when(active, |el| el.bg(theme.accent_subtle))
            .hover(|s| s.bg(theme.bg_subtle))
            .text_size(scale_px(11.0, ui_scale))
            .text_color(if active {
                theme.accent_hover
            } else {
                theme.text_secondary
            })
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_skill_editor_mode(&identity, mode, cx);
            }))
            .into_any_element()
    }

    pub fn render_settings_scope(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let clean_root = snap
            .root_path
            .strip_prefix(r"\\?\UNC\")
            .map(|rest| format!(r"\\{rest}"))
            .or_else(|| snap.root_path.strip_prefix(r"\\?\").map(str::to_owned))
            .unwrap_or_else(|| snap.root_path.clone());
        let open_dir_path = std::path::PathBuf::from(&clean_root);
        let copy_path = clean_root.clone();
        let current_entry_id = snap.entry.as_deref();
        let current_entry_page = current_entry_id.and_then(|eid| {
            snap.resources
                .iter()
                .find(|r| r.kind == "page" && r.identity == eid)
        });
        let entry_name = current_entry_page
            .map(|r| r.name.clone())
            .or_else(|| current_entry_id.map(str::to_owned))
            .unwrap_or_else(|| "Select entry page…".to_string());
        let entry_id_badge = current_entry_id.map(str::to_owned);
        let entry_query = self.entry_picker_search.read(cx).text().to_lowercase();
        let filtered_pages: Vec<(String, String)> = snap
            .resources
            .iter()
            .filter(|res| {
                res.kind == "page"
                    && (entry_query.is_empty()
                        || res.name.to_lowercase().contains(&entry_query)
                        || res.identity.to_lowercase().contains(&entry_query))
            })
            .map(|res| (res.identity.clone(), res.name.clone()))
            .collect();

        div()
            .id("atlas-settings-scope")
            .w_full()
            .flex()
            .flex_col()
            .gap(scale_px(14.0, ui_scale))
            .child(
                // Full-width project summary card with workspace-level actions right-aligned
                div()
                    .w_full()
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(12.0, ui_scale))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child({
                                        let draft_name = self
                                            .settings_manifest_name
                                            .read(cx)
                                            .text()
                                            .trim()
                                            .to_string();
                                        let name_dirty = !draft_name.is_empty()
                                            && draft_name != snap.name;
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(scale_px(6.0, ui_scale))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .max_w(scale_px(280.0, ui_scale))
                                                    .h(scale_px(28.0, ui_scale))
                                                    .px(scale_px(8.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .bg(theme.bg_canvas)
                                                    .border_1()
                                                    .border_color(if name_dirty {
                                                        theme.accent
                                                    } else {
                                                        theme.border_subtle
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .text_size(scale_px(13.0, ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child(self.settings_manifest_name.clone()),
                                            )
                                            .when(name_dirty, |el| {
                                                el.child(
                                                    div()
                                                        .id("settings-save-project-name")
                                                        .h(scale_px(28.0, ui_scale))
                                                        .px(scale_px(10.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .bg(theme.accent)
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .text_size(scale_px(11.5, ui_scale))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(theme.bg_canvas)
                                                        .child("Save")
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(|this, _, _, cx| {
                                                                this.save_project_name(cx);
                                                            }),
                                                        ),
                                                )
                                            })
                                    })
                                    .child(
                                        div()
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(format!(
                                                "{} {}",
                                                snap.resources.len(),
                                                if snap.resources.len() == 1 {
                                                    "resource"
                                                } else {
                                                    "resources"
                                                }
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(6.0, ui_scale))
                                    .child(
                                        div()
                                            .id("settings-open-project-folder")
                                            .px(scale_px(10.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_elevated)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme.bg_subtle)
                                                    .border_color(theme.border_strong)
                                            })
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(render_icon(
                                                IconKind::Folder,
                                                scale_px(12.0, ui_scale),
                                                theme.text_muted,
                                            ))
                                            .child("Open folder")
                                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                                let _ = crate::platform::open::open_directory(
                                                    &open_dir_path,
                                                );
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("settings-change-project")
                                            .px(scale_px(10.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_elevated)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme.bg_subtle)
                                                    .border_color(theme.border_strong)
                                            })
                                            .text_size(scale_px(11.5, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child("Change project…")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.open_vault_dialog(cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-copy-project-root")
                            .group("proj-root-row")
                            .px(scale_px(8.0, ui_scale))
                            .py(scale_px(6.0, ui_scale))
                            .rounded(px(4.0))
                            .bg(theme.bg_canvas)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .cursor_pointer()
                            .hover(|s| s.border_color(theme.border_strong))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(8.0, ui_scale))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.copy_project_root_path(&copy_path, cx);
                                }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(crate::app::theme::mono_font_family())
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(clean_root),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .when(self.project_path_copied, |el| {
                                        el.child(
                                            div()
                                                .text_size(scale_px(11.0, ui_scale))
                                                .text_color(theme.status_success)
                                                .child("Copied"),
                                        )
                                    })
                                    .child(
                                        div()
                                            .opacity(if self.project_path_copied {
                                                1.0
                                            } else {
                                                0.45
                                            })
                                            .group_hover("proj-root-row", |s| s.opacity(1.0))
                                            .child(render_icon(
                                                if self.project_path_copied {
                                                    IconKind::Check
                                                } else {
                                                    IconKind::Copy
                                                },
                                                scale_px(12.0, ui_scale),
                                                if self.project_path_copied {
                                                    theme.status_success
                                                } else {
                                                    theme.text_muted
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
            .child(
                // Full-width Entry Page card with a single searchable combobox that auto-saves
                div()
                    .w_full()
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(scale_px(13.0, ui_scale))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_primary)
                                    .child("Entry page"),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(
                                        "Choose the starting page for this project. Changes save automatically.",
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .child(
                                div()
                                    .id("settings-entry-combobox")
                                    .w_full()
                                    .h(scale_px(34.0, ui_scale))
                                    .px(scale_px(10.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(if self.entry_picker_open {
                                        theme.accent
                                    } else {
                                        theme.border_subtle
                                    })
                                    .cursor_pointer()
                                    .hover(|s| s.border_color(theme.border_strong))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(scale_px(8.0, ui_scale))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_entry_picker(window, cx);
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(scale_px(8.0, ui_scale))
                                            .child(
                                                div()
                                                    .text_size(scale_px(12.5, ui_scale))
                                                    .text_color(if entry_id_badge.is_some() {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_muted
                                                    })
                                                    .child(entry_name),
                                            )
                                            .when_some(entry_id_badge, |row, eid| {
                                                row.child(
                                                    div()
                                                        .px(px(6.0))
                                                        .py(px(1.0))
                                                        .rounded(px(3.0))
                                                        .bg(theme.bg_subtle)
                                                        .font_family(
                                                            crate::app::theme::mono_font_family(),
                                                        )
                                                        .text_size(scale_px(10.5, ui_scale))
                                                        .text_color(theme.text_muted)
                                                        .child(eid),
                                                )
                                            }),
                                    )
                                    .child(render_icon(
                                        IconKind::ChevronDown,
                                        scale_px(13.0, ui_scale),
                                        theme.text_muted,
                                    )),
                            )
                            .when(self.entry_picker_open, |wrap| {
                                wrap.child(
                                    gpui::deferred(
                                        div()
                                            .id("settings-entry-popover")
                                            .occlude()
                                            .absolute()
                                            .top_full()
                                            .left_0()
                                            .right_0()
                                            .mt(px(4.0))
                                            .max_h(scale_px(240.0, ui_scale))
                                            .overflow_y_scroll()
                                            .p(px(6.0))
                                            .rounded(px(6.0))
                                            .bg(theme.bg_elevated)
                                            .border_1()
                                            .border_color(theme.border_strong)
                                            .shadow(vec![
                                                gpui::BoxShadow::new(
                                                    px(0.0),
                                                    px(12.0),
                                                    gpui::hsla(0.0, 0.0, 0.0, 0.85),
                                                )
                                                .blur_radius(px(28.0)),
                                            ])
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(render_input_box(
                                                &self.entry_picker_search,
                                                theme,
                                            ))
                                            .when(filtered_pages.is_empty(), |col| {
                                                col.child(
                                                    div()
                                                        .px(px(8.0))
                                                        .py(px(6.0))
                                                        .text_size(scale_px(11.5, ui_scale))
                                                        .text_color(theme.text_muted)
                                                        .child("No matching pages."),
                                                )
                                            })
                                            .children(filtered_pages.into_iter().map(
                                                |(id, name)| {
                                                    let active = current_entry_id
                                                        == Some(id.as_str());
                                                    let select_id = id.clone();
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "settings-entry-{id}"
                                                        )))
                                                        .px(scale_px(8.0, ui_scale))
                                                        .py(scale_px(5.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .when(active, |el| {
                                                            el.bg(theme.accent_subtle)
                                                        })
                                                        .hover(|s| s.bg(theme.bg_subtle))
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(scale_px(8.0, ui_scale))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            cx.listener(move |this, _, _, cx| {
                                                                this.entry_picker_open = false;
                                                                this.set_entry_page(
                                                                    &select_id, cx,
                                                                );
                                                            }),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(scale_px(6.0, ui_scale))
                                                                .child(
                                                                    div()
                                                                        .w(scale_px(
                                                                            12.0, ui_scale,
                                                                        ))
                                                                        .when(active, |el| {
                                                                            el.child(render_icon(
                                                                                IconKind::Check,
                                                                                scale_px(
                                                                                    12.0, ui_scale,
                                                                                ),
                                                                                theme.accent_hover,
                                                                            ))
                                                                        }),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .text_size(scale_px(
                                                                            12.0, ui_scale,
                                                                        ))
                                                                        .text_color(if active {
                                                                            theme.text_primary
                                                                        } else {
                                                                            theme.text_secondary
                                                                        })
                                                                        .child(name),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(
                                                                    crate::app::theme::mono_font_family(
                                                                    ),
                                                                )
                                                                .text_size(scale_px(
                                                                    10.5, ui_scale,
                                                                ))
                                                                .text_color(theme.text_muted)
                                                                .child(id),
                                                        )
                                                },
                                            )),
                                    )
                                    .with_priority(15),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_init_preview_modal(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let preview = self.init_preview.as_ref()?;
        Some(
            modal_backdrop(
                "atlas-init-preview-modal",
                div()
                    .w(px(460.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child("Initialize Blueprint Vault"),
                    )
                    .child(
                        div()
                            .text_size(scale_px(11.5, ui_scale))
                            .text_color(theme.text_muted)
                            .child(preview.root_path.clone()),
                    )
                    .child(render_input_box(&self.init_name_input, theme))
                    .child(
                        div()
                            .text_size(scale_px(11.5, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "Will create {} file(s); {} existing file(s).",
                                preview.files_to_create.len(),
                                preview.existing_files.len()
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .id("init-cancel")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_initialize_vault(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("init-confirm")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Create Vault")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_initialize_vault(cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_error_modal(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.error_modal_open {
            return None;
        }
        let detail = self.error_detail.as_ref()?;
        Some(
            modal_backdrop(
                "atlas-error-modal",
                div()
                    .w(px(440.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(8.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.accent_hover)
                            .child(format!("Error · {}", detail.code)),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child(detail.message.clone()),
                    )
                    .child(
                        div()
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child(format!("Source: {} · {}", detail.source, detail.timestamp)),
                    )
                    .child(
                        div().flex().justify_end().child(
                            div()
                                .id("err-dismiss")
                                .px(scale_px(10.0, ui_scale))
                                .py(scale_px(5.0, ui_scale))
                                .rounded(px(4.0))
                                .bg(theme.bg_subtle)
                                .cursor_pointer()
                                .text_size(scale_px(12.0, ui_scale))
                                .text_color(theme.text_primary)
                                .child("Dismiss")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error_modal_open = false;
                                    cx.notify();
                                })),
                        ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_quick_create_modal(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.quick_create_open {
            return None;
        }
        let is_design = self.scope == AtlasScope::DesignSystem;
        let kinds: &[&str] = if is_design {
            &["token", "theme"]
        } else {
            &[
                "page",
                "component",
                "flow",
                "data",
                "model",
                "endpoint",
                "documentation",
            ]
        };
        let selected_kind = if kinds.contains(&self.quick_create_kind.as_str()) {
            self.quick_create_kind.as_str()
        } else {
            kinds[0]
        };
        let submit_kind = selected_kind.to_string();
        let token_types: [(&str, &str, &str); 6] = [
            ("color", "Color", "#82A8F5"),
            ("typography", "Type", "Inter"),
            ("spacing", "Spacing", "16px"),
            ("radius", "Radius", "8px"),
            ("shadow", "Shadow", "0 4px 12px rgba(0,0,0,0.35)"),
            ("string", "Value", ""),
        ];
        let color_swatches: [&str; 8] = [
            "#B7FF3C", "#82A8F5", "#B49AF1", "#70C9B1", "#E6B775", "#E78A88", "#F3F4F6", "#14161A",
        ];
        let current_name = self.quick_create_name.read(cx).text().to_string();
        let has_name = !current_name.trim().is_empty();
        let current_value = self.quick_create_value.read(cx).text().to_string();
        let live_swatch = crate::atlas::design::design_color(&current_value);
        let active_token_type = self.quick_create_token_type.clone();
        let seed_theme = self.quick_create_seed_theme;

        let kind_label = |k: &str| -> &'static str {
            match k {
                "token" => "Token",
                "theme" => "Theme",
                "page" => "Page",
                "component" => "Component",
                "flow" => "Flow",
                "data" => "Data",
                "model" => "Model",
                "endpoint" => "Endpoint",
                "documentation" => "Doc",
                _ => "Resource",
            }
        };
        let value_field_label = match active_token_type.as_str() {
            "color" => "HEX COLOR",
            "typography" => "FONT FAMILY",
            "spacing" => "SPACING VALUE",
            "radius" => "CORNER RADIUS",
            "shadow" => "SHADOW DEFINITION",
            _ => "VALUE",
        };
        let parse_px_val = |raw: &str, fallback: f32| -> f32 {
            let num: String = raw
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            num.parse::<f32>().unwrap_or(fallback)
        };
        let field_label = |text: &str| {
            div()
                .text_size(scale_px(10.0, ui_scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(text.to_string())
        };
        let shadow_presets: [(&str, &str, f32, f32, f32); 4] = [
            ("sm", "0 1px 2px rgba(0,0,0,0.28)", 1.0, 4.0, 0.35),
            ("md", "0 4px 12px rgba(0,0,0,0.35)", 4.0, 12.0, 0.45),
            ("lg", "0 10px 24px rgba(0,0,0,0.45)", 10.0, 24.0, 0.55),
            ("xl", "0 18px 36px rgba(0,0,0,0.55)", 16.0, 34.0, 0.65),
        ];

        Some(
            modal_backdrop(
                "atlas-quick-create-modal",
                div()
                    .w(px(468.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(12.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(if is_design {
                                "Create Design Resource"
                            } else {
                                "Create Resource"
                            }),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(6.0))
                            .bg(theme.bg_canvas)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_wrap()
                            .gap(px(3.0))
                            .children(kinds.iter().copied().map(|kind| {
                                let active = selected_kind == kind;
                                div()
                                    .id(gpui::SharedString::from(format!("qc-kind-{kind}")))
                                    .when(is_design, |el| el.flex_1())
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .when(active, |el| el.bg(theme.bg_elevated))
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .flex()
                                    .justify_center()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .font_weight(if active {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .child(kind_label(kind))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.quick_create_kind = kind.to_string();
                                        cx.notify();
                                    }))
                            })),
                    )
                    .when(!is_design && selected_kind == "page", |el| {
                        let active_page_type = self.quick_create_page_type.clone();
                        let route_hint = crate::atlas::page_editor::page_presentation_route_hint(
                            &active_page_type,
                        );
                        el.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(field_label("PAGE TYPE"))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(scale_px(5.0, ui_scale))
                                        .children(
                                            crate::atlas::page_editor::PAGE_TYPE_OPTIONS
                                                .iter()
                                                .copied()
                                                .map(|(ty, label)| {
                                                    let active = active_page_type == ty;
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "qc-page-type-{ty}"
                                                        )))
                                                        .px(scale_px(9.0, ui_scale))
                                                        .py(scale_px(4.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .border_1()
                                                        .border_color(if active {
                                                            theme.accent
                                                        } else {
                                                            theme.border_subtle
                                                        })
                                                        .when(active, |s| s.bg(theme.accent_subtle))
                                                        .hover(|s| s.bg(theme.bg_subtle))
                                                        .cursor_pointer()
                                                        .text_size(scale_px(11.0, ui_scale))
                                                        .text_color(if active {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_secondary
                                                        })
                                                        .child(label)
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.quick_create_page_type =
                                                                    ty.to_string();
                                                                cx.notify();
                                                            },
                                                        ))
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(scale_px(10.0, ui_scale))
                                        .text_color(theme.text_muted)
                                        .child(route_hint),
                                ),
                        )
                    })
                    .when(is_design && selected_kind == "token", |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(field_label("TOKEN TYPE"))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(scale_px(5.0, ui_scale))
                                        .children(token_types.into_iter().map(
                                            |(ty, label, default_val)| {
                                                let active = active_token_type == ty;
                                                div()
                                                    .id(gpui::SharedString::from(format!(
                                                        "qc-token-type-{ty}"
                                                    )))
                                                    .px(scale_px(9.0, ui_scale))
                                                    .py(scale_px(4.0, ui_scale))
                                                    .rounded(px(4.0))
                                                    .border_1()
                                                    .border_color(if active {
                                                        theme.accent
                                                    } else {
                                                        theme.border_subtle
                                                    })
                                                    .when(active, |s| s.bg(theme.accent_subtle))
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .cursor_pointer()
                                                    .text_size(scale_px(11.0, ui_scale))
                                                    .text_color(if active {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_secondary
                                                    })
                                                    .child(label)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.quick_create_token_type =
                                                            ty.to_string();
                                                        this.quick_create_value.update(
                                                            cx,
                                                            |input, cx| {
                                                                input.set_text(default_val, cx);
                                                            },
                                                        );
                                                        cx.notify();
                                                    }))
                                            },
                                        )),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(field_label("NAME"))
                            .child(render_input_box(&self.quick_create_name, theme)),
                    )
                    .child(
                        div()
                            .when(is_design, |el| el.min_h(scale_px(188.0, ui_scale)))
                            .flex()
                            .flex_col()
                            .gap(scale_px(10.0, ui_scale))
                            .when(
                                is_design
                                    && selected_kind == "token"
                                    && active_token_type != "typography",
                                |el| {
                                    let spacing_px =
                                        parse_px_val(&current_value, 16.0).clamp(2.0, 64.0);
                                    let radius_px =
                                        parse_px_val(&current_value, 8.0).clamp(0.0, 32.0);
                                    let active_shadow = shadow_presets
                                        .iter()
                                        .find(|(_, css, _, _, _)| {
                                            current_value.trim().eq_ignore_ascii_case(css)
                                        })
                                        .copied()
                                        .unwrap_or(shadow_presets[1]);
                                    el.child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.0))
                                            .child(field_label(value_field_label))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(scale_px(8.0, ui_scale))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(render_input_box(
                                                                &self.quick_create_value,
                                                                theme,
                                                            )),
                                                    )
                                                    .when_some(live_swatch, |row, rgb| {
                                                        row.child(
                                                            div()
                                                                .size(scale_px(28.0, ui_scale))
                                                                .rounded(px(4.0))
                                                                .border_1()
                                                                .border_color(gpui::hsla(
                                                                    0.0, 0.0, 1.0, 0.20,
                                                                ))
                                                                .bg(gpui::rgb(rgb)),
                                                        )
                                                    }),
                                            ),
                                    )
                                    .when(active_token_type == "color", |col| {
                                        let preview_rgb = live_swatch.unwrap_or(0x82A8F5);
                                        col.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(scale_px(6.0, ui_scale))
                                                .children(color_swatches.into_iter().map(|hex| {
                                                    let swatch_rgb =
                                                        crate::atlas::design::design_color(hex)
                                                            .unwrap_or(0);
                                                    let active =
                                                        current_value.eq_ignore_ascii_case(hex);
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "qc-swatch-{hex}"
                                                        )))
                                                        .size(scale_px(22.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .border_1()
                                                        .border_color(if active {
                                                            theme.accent
                                                        } else {
                                                            gpui::hsla(0.0, 0.0, 1.0, 0.18)
                                                        })
                                                        .bg(gpui::rgb(swatch_rgb))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.quick_create_value.update(
                                                                    cx,
                                                                    |input, cx| {
                                                                        input.set_text(hex, cx);
                                                                    },
                                                                );
                                                                cx.notify();
                                                            },
                                                        ))
                                                })),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(scale_px(76.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(gpui::rgb(preview_rgb))
                                                .border_1()
                                                .border_color(gpui::hsla(0.0, 0.0, 1.0, 0.15)),
                                        )
                                    })
                                    .when(active_token_type == "spacing", |col| {
                                        col.child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(5.0))
                                                .children(
                                                    ["4px", "8px", "12px", "16px", "24px", "32px"]
                                                        .into_iter()
                                                        .map(|preset| {
                                                            let active =
                                                                current_value.trim() == preset;
                                                            div()
                                                                .id(gpui::SharedString::from(
                                                                    format!("qc-sp-{preset}"),
                                                                ))
                                                                .px(px(8.0))
                                                                .py(px(3.0))
                                                                .rounded(px(4.0))
                                                                .border_1()
                                                                .border_color(if active {
                                                                    theme.accent
                                                                } else {
                                                                    theme.border_subtle
                                                                })
                                                                .when(active, |el| {
                                                                    el.bg(theme.accent_subtle)
                                                                })
                                                                .hover(|s| s.bg(theme.bg_subtle))
                                                                .cursor_pointer()
                                                                .font_family(
                                                                    crate::app::theme::mono_font_family(),
                                                                )
                                                                .text_size(scale_px(10.5, ui_scale))
                                                                .text_color(if active {
                                                                    theme.text_primary
                                                                } else {
                                                                    theme.text_secondary
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.quick_create_value
                                                                            .update(
                                                                                cx,
                                                                                |input, cx| {
                                                                                    input.set_text(
                                                                                        preset, cx,
                                                                                    );
                                                                                },
                                                                            );
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(preset)
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(scale_px(76.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_canvas)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    div()
                                                        .w(px(44.0))
                                                        .h(px(36.0))
                                                        .rounded(px(4.0))
                                                        .bg(theme.bg_elevated)
                                                        .border_1()
                                                        .border_color(theme.border_strong),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(spacing_px))
                                                        .h(px(36.0))
                                                        .bg(theme.accent.opacity(0.22))
                                                        .border_x_1()
                                                        .border_color(theme.accent.opacity(0.65)),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(44.0))
                                                        .h(px(36.0))
                                                        .rounded(px(4.0))
                                                        .bg(theme.bg_elevated)
                                                        .border_1()
                                                        .border_color(theme.border_strong),
                                                ),
                                        )
                                    })
                                    .when(active_token_type == "radius", |col| {
                                        col.child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(5.0))
                                                .children(
                                                    ["0px", "4px", "8px", "12px", "16px", "999px"]
                                                        .into_iter()
                                                        .map(|preset| {
                                                            let active =
                                                                current_value.trim() == preset;
                                                            div()
                                                                .id(gpui::SharedString::from(
                                                                    format!("qc-rad-{preset}"),
                                                                ))
                                                                .px(px(8.0))
                                                                .py(px(3.0))
                                                                .rounded(px(4.0))
                                                                .border_1()
                                                                .border_color(if active {
                                                                    theme.accent
                                                                } else {
                                                                    theme.border_subtle
                                                                })
                                                                .when(active, |el| {
                                                                    el.bg(theme.accent_subtle)
                                                                })
                                                                .hover(|s| s.bg(theme.bg_subtle))
                                                                .cursor_pointer()
                                                                .font_family(
                                                                    crate::app::theme::mono_font_family(),
                                                                )
                                                                .text_size(scale_px(10.5, ui_scale))
                                                                .text_color(if active {
                                                                    theme.text_primary
                                                                } else {
                                                                    theme.text_secondary
                                                                })
                                                                .on_click(cx.listener(
                                                                    move |this, _, _, cx| {
                                                                        this.quick_create_value
                                                                            .update(
                                                                                cx,
                                                                                |input, cx| {
                                                                                    input.set_text(
                                                                                        preset, cx,
                                                                                    );
                                                                                },
                                                                            );
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .child(preset)
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(scale_px(76.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_canvas)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    div()
                                                        .w(px(120.0))
                                                        .h(px(46.0))
                                                        .rounded(px(radius_px))
                                                        .bg(theme.bg_elevated)
                                                        .border_1()
                                                        .border_color(theme.accent.opacity(0.75)),
                                                ),
                                        )
                                    })
                                    .when(active_token_type == "shadow", |col| {
                                        col.child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(5.0))
                                                .children(shadow_presets.into_iter().map(
                                                    |(sname, scss, _, _, _)| {
                                                        let active = current_value
                                                            .trim()
                                                            .eq_ignore_ascii_case(scss);
                                                        div()
                                                            .id(gpui::SharedString::from(format!(
                                                                "qc-shd-{sname}"
                                                            )))
                                                            .px(px(10.0))
                                                            .py(px(3.0))
                                                            .rounded(px(4.0))
                                                            .border_1()
                                                            .border_color(if active {
                                                                theme.accent
                                                            } else {
                                                                theme.border_subtle
                                                            })
                                                            .when(active, |el| {
                                                                el.bg(theme.accent_subtle)
                                                            })
                                                            .hover(|s| s.bg(theme.bg_subtle))
                                                            .cursor_pointer()
                                                            .font_family(
                                                                crate::app::theme::mono_font_family(),
                                                            )
                                                            .text_size(scale_px(10.5, ui_scale))
                                                            .text_color(if active {
                                                                theme.text_primary
                                                            } else {
                                                                theme.text_secondary
                                                            })
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.quick_create_value.update(
                                                                        cx,
                                                                        |input, cx| {
                                                                            input.set_text(
                                                                                scss, cx,
                                                                            );
                                                                        },
                                                                    );
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(sname)
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .w_full()
                                                .h(scale_px(76.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_subtle.opacity(0.45))
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    div()
                                                        .w(px(136.0))
                                                        .h(px(40.0))
                                                        .rounded(px(6.0))
                                                        .bg(theme.bg_elevated)
                                                        .border_1()
                                                        .border_color(theme.border_strong)
                                                        .shadow(vec![
                                                            gpui::BoxShadow::new(
                                                                px(0.0),
                                                                px(active_shadow.2),
                                                                gpui::hsla(
                                                                    0.0,
                                                                    0.0,
                                                                    0.0,
                                                                    active_shadow.4,
                                                                ),
                                                            )
                                                            .blur_radius(px(active_shadow.3)),
                                                        ])
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .font_family(
                                                            crate::app::theme::mono_font_family(),
                                                        )
                                                        .text_size(scale_px(10.5, ui_scale))
                                                        .text_color(theme.text_secondary)
                                                        .child(format!(
                                                            "shadow-{}",
                                                            active_shadow.0
                                                        )),
                                                ),
                                        )
                                    })
                                    .when(active_token_type == "string", |col| {
                                        col.child(
                                            div()
                                                .w_full()
                                                .h(scale_px(76.0, ui_scale))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_canvas)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .font_family(crate::app::theme::mono_font_family())
                                                .text_size(scale_px(12.0, ui_scale))
                                                .text_color(if current_value.trim().is_empty() {
                                                    theme.text_muted
                                                } else {
                                                    theme.text_primary
                                                })
                                                .child(if current_value.trim().is_empty() {
                                                    "e.g. 200ms, 1.5, 1280px".to_string()
                                                } else {
                                                    current_value.clone()
                                                }),
                                        )
                                    })
                                },
                            )
                            .when(
                                is_design
                                    && selected_kind == "token"
                                    && active_token_type == "typography",
                                |el| {
                                    let selected_font = if current_value.trim().is_empty() {
                                        "Inter".to_string()
                                    } else {
                                        current_value.trim().to_string()
                                    };
                                    let selected_font_shared =
                                        gpui::SharedString::from(selected_font.clone());
                                    let font_query =
                                        self.font_picker_search.read(cx).text().to_lowercase();
                                    let font_options: Vec<String> = self
                                        .cached_system_fonts
                                        .iter()
                                        .filter(|f| {
                                            font_query.is_empty()
                                                || f.to_lowercase().contains(&font_query)
                                        })
                                        .take(80)
                                        .cloned()
                                        .collect();
                                    el.child(field_label("FONT FAMILY"))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(scale_px(6.0, ui_scale))
                                                .child(
                                                    div()
                                                        .relative()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(
                                                            div()
                                                                .id("qc-font-dropdown")
                                                                .w_full()
                                                                .h(scale_px(30.0, ui_scale))
                                                                .px(scale_px(9.0, ui_scale))
                                                                .rounded(px(4.0))
                                                                .bg(theme.bg_subtle)
                                                                .border_1()
                                                                .border_color(theme.border_subtle)
                                                                .cursor_pointer()
                                                                .hover(|s| {
                                                                    s.border_color(
                                                                        theme.border_strong,
                                                                    )
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .text_size(scale_px(12.0, ui_scale))
                                                                .text_color(theme.text_primary)
                                                                .on_click(cx.listener(
                                                                    |this, _, window, cx| {
                                                                        this.toggle_font_picker(
                                                                            window, cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .overflow_hidden()
                                                                        .whitespace_nowrap()
                                                                        .text_ellipsis()
                                                                        .font_family(
                                                                            selected_font_shared
                                                                                .clone(),
                                                                        )
                                                                        .child(
                                                                            selected_font.clone(),
                                                                        ),
                                                                )
                                                                .child(render_icon(
                                                                    IconKind::ChevronDown,
                                                                    px(13.0),
                                                                    theme.text_muted,
                                                                )),
                                                        )
                                                        .when(self.font_picker_open, |wrap| {
                                                            wrap.child(
                                                                gpui::deferred(
                                                                    div()
                                                                        .id("qc-font-dropdown-popover")
                                                                        .occlude()
                                                                        .absolute()
                                                                        .top_full()
                                                                        .left_0()
                                                                        .right_0()
                                                                        .mt(px(4.0))
                                                                        .max_h(px(220.0))
                                                                        .overflow_y_scroll()
                                                                        .p(px(6.0))
                                                                        .rounded(px(6.0))
                                                                        .bg(theme.bg_elevated)
                                                                        .border_1()
                                                                        .border_color(
                                                                            theme.border_strong,
                                                                        )
                                                                        .shadow(vec![
                                                                            gpui::BoxShadow::new(
                                                                                px(0.0),
                                                                                px(12.0),
                                                                                gpui::hsla(
                                                                                    0.0, 0.0, 0.0,
                                                                                    0.85,
                                                                                ),
                                                                            )
                                                                            .blur_radius(px(28.0)),
                                                                        ])
                                                                        .flex()
                                                                        .flex_col()
                                                                        .gap(px(2.0))
                                                                        .child(render_input_box(
                                                                            &self.font_picker_search,
                                                                            theme,
                                                                        ))
                                                                        .children(
                                                                            font_options
                                                                                .into_iter()
                                                                                .enumerate()
                                                                                .map(|(fidx, fname)| {
                                                                                    let chosen = fname.clone();
                                                                                    let active = fname == selected_font;
                                                                                    div()
                                                                                        .id(gpui::SharedString::from(format!("qc-font-opt-{fidx}")))
                                                                                        .px(px(6.0))
                                                                                        .py(px(4.0))
                                                                                        .rounded(px(4.0))
                                                                                        .cursor_pointer()
                                                                                        .when(active, |s| s.bg(theme.accent_subtle))
                                                                                        .hover(|s| s.bg(theme.bg_subtle).text_color(theme.text_primary))
                                                                                        .font_family(gpui::SharedString::from(fname.clone()))
                                                                                        .text_size(scale_px(12.0, ui_scale))
                                                                                        .text_color(if active { theme.text_primary } else { theme.text_secondary })
                                                                                        .on_mouse_down(
                                                                                            MouseButton::Left,
                                                                                            cx.listener(move |this, _, _, cx| {
                                                                                                this.font_picker_open = false;
                                                                                                this.quick_create_value.update(cx, |input, cx| {
                                                                                                    input.set_text(&chosen, cx);
                                                                                                });
                                                                                                if this.quick_create_name.read(cx).text().trim().is_empty() {
                                                                                                    this.quick_create_name.update(cx, |input, cx| {
                                                                                                        input.set_text(&chosen, cx);
                                                                                                    });
                                                                                                }
                                                                                                cx.notify();
                                                                                            }),
                                                                                        )
                                                                                        .child(fname)
                                                                                }),
                                                                        ),
                                                                )
                                                                .with_priority(20),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .id("qc-load-font-files")
                                                        .h(scale_px(30.0, ui_scale))
                                                        .px(scale_px(9.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .bg(theme.bg_subtle)
                                                        .border_1()
                                                        .border_color(theme.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| {
                                                            s.bg(theme.bg_elevated)
                                                                .border_color(theme.border_strong)
                                                                .text_color(theme.text_primary)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .text_size(scale_px(11.0, ui_scale))
                                                        .text_color(theme.text_secondary)
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.import_font_files(None, cx);
                                                        }))
                                                        .child(render_icon(
                                                            IconKind::Folder,
                                                            scale_px(12.0, ui_scale),
                                                            theme.text_muted,
                                                        ))
                                                        .child("Upload font"),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .p(px(8.0))
                                                .rounded(px(5.0))
                                                .bg(theme.bg_canvas)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .flex()
                                                .flex_col()
                                                .gap(px(4.0))
                                                .children(
                                                    [
                                                        ("Light", gpui::FontWeight::LIGHT),
                                                        ("Regular", gpui::FontWeight::NORMAL),
                                                        ("Medium", gpui::FontWeight::MEDIUM),
                                                        ("SemiBold", gpui::FontWeight::SEMIBOLD),
                                                        ("Bold", gpui::FontWeight::BOLD),
                                                    ]
                                                    .into_iter()
                                                    .map(|(wlabel, weight)| {
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .w(scale_px(56.0, ui_scale))
                                                                    .text_size(scale_px(
                                                                        9.5, ui_scale,
                                                                    ))
                                                                    .text_color(theme.text_muted)
                                                                    .child(wlabel),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .min_w_0()
                                                                    .overflow_hidden()
                                                                    .whitespace_nowrap()
                                                                    .text_ellipsis()
                                                                    .font_family(
                                                                        selected_font_shared.clone(),
                                                                    )
                                                                    .font_weight(weight)
                                                                    .text_size(scale_px(
                                                                        12.0, ui_scale,
                                                                    ))
                                                                    .text_color(theme.text_primary)
                                                                    .child(
                                                                        "Sphinx of black quartz 123",
                                                                    ),
                                                            )
                                                    }),
                                                ),
                                        )
                                },
                            )
                            .when(is_design && selected_kind == "theme", |el| {
                                el.child(field_label("TEMPLATE")).child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .children(
                                            [(true, "Starter palette"), (false, "Empty theme")]
                                                .into_iter()
                                                .map(|(seeded, label)| {
                                                    let active = seed_theme == seeded;
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "qc-theme-seed-{seeded}"
                                                        )))
                                                        .px(scale_px(10.0, ui_scale))
                                                        .py(scale_px(5.0, ui_scale))
                                                        .rounded(px(4.0))
                                                        .border_1()
                                                        .border_color(if active {
                                                            theme.accent
                                                        } else {
                                                            theme.border_subtle
                                                        })
                                                        .when(active, |s| s.bg(theme.accent_subtle))
                                                        .hover(|s| s.bg(theme.bg_subtle))
                                                        .cursor_pointer()
                                                        .text_size(scale_px(11.0, ui_scale))
                                                        .text_color(if active {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_secondary
                                                        })
                                                        .child(label)
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.quick_create_seed_theme =
                                                                    seeded;
                                                                cx.notify();
                                                            },
                                                        ))
                                                }),
                                        ),
                                )
                            }),
                    )
                    .when_some(self.quick_create_error.as_ref(), |el, err| {
                        el.child(
                            div()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.status_warning)
                                .child(err.clone()),
                        )
                    })
                    .child(
                        div()
                            .pt(px(4.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .text_size(scale_px(10.5, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(if !has_name {
                                        "Leave blank to auto-name"
                                    } else {
                                        ""
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ui_scale))
                                    .child(
                                        div()
                                            .id("qc-cancel")
                                            .px(scale_px(10.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_subtle)
                                            .cursor_pointer()
                                            .text_size(scale_px(12.0, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child("Cancel")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.quick_create_open = false;
                                                this.quick_create_board_pos = None;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("qc-submit")
                                            .px(scale_px(12.0, ui_scale))
                                            .py(scale_px(5.0, ui_scale))
                                            .rounded(px(4.0))
                                            .bg(if has_name {
                                                theme.accent
                                            } else {
                                                theme.bg_elevated
                                            })
                                            .border_1()
                                            .border_color(if has_name {
                                                theme.accent
                                            } else {
                                                theme.border_strong
                                            })
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(if has_name {
                                                    theme.accent_hover
                                                } else {
                                                    theme.bg_subtle
                                                })
                                            })
                                            .text_size(scale_px(12.0, ui_scale))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(if has_name {
                                                theme.accent_contrast
                                            } else {
                                                theme.text_primary
                                            })
                                            .child("Create")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let name = this
                                                    .quick_create_name
                                                    .read(cx)
                                                    .text()
                                                    .to_string();
                                                if is_design {
                                                    let token_type =
                                                        this.quick_create_token_type.clone();
                                                    let value = this
                                                        .quick_create_value
                                                        .read(cx)
                                                        .text()
                                                        .to_string();
                                                    let seed = this.quick_create_seed_theme;
                                                    this.create_design_resource(
                                                        &submit_kind,
                                                        &name,
                                                        &token_type,
                                                        &value,
                                                        seed,
                                                        cx,
                                                    );
                                                } else if submit_kind == "page" {
                                                    let page_type =
                                                        this.quick_create_page_type.clone();
                                                    this.create_page_of_type(
                                                        &page_type,
                                                        &name,
                                                        cx,
                                                    );
                                                } else {
                                                    this.create_resource_of_kind(
                                                        &submit_kind,
                                                        &name,
                                                        cx,
                                                    );
                                                }
                                            })),
                                    ),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_design_empty_state(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let quick_actions: [(&str, &str, &str, &str, &str); 4] = [
            (
                "design-empty-color",
                "Add Color",
                "token",
                "color",
                "#82A8F5",
            ),
            (
                "design-empty-type",
                "Add Typography",
                "token",
                "typography",
                "Inter",
            ),
            (
                "design-empty-space",
                "Add Spacing",
                "token",
                "spacing",
                "16px",
            ),
            ("design-empty-theme", "New Theme", "theme", "color", ""),
        ];
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .occlude()
                    .cursor(gpui::CursorStyle::Arrow)
                    .w(scale_px(420.0, ui_scale))
                    .p(scale_px(20.0, ui_scale))
                    .rounded(px(8.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(scale_px(12.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(scale_px(4.0, ui_scale))
                            .child(
                                div()
                                    .font_family(crate::app::theme::display_font_family())
                                    .text_size(scale_px(16.0, ui_scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child("Design System"),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(
                                        "Define colors, typography, spacing, and themes for this vault.",
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(scale_px(6.0, ui_scale))
                            .children(quick_actions.into_iter().map(
                                |(id, label, kind, token_type, default_val)| {
                                    div()
                                        .id(id)
                                        .px(scale_px(10.0, ui_scale))
                                        .py(scale_px(6.0, ui_scale))
                                        .rounded(px(5.0))
                                        .bg(theme.bg_elevated)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| {
                                            s.bg(theme.bg_subtle)
                                                .border_color(theme.border_strong)
                                        })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(5.0, ui_scale))
                                        .text_size(scale_px(11.5, ui_scale))
                                        .text_color(theme.text_primary)
                                        .child(render_icon(
                                            IconKind::Plus,
                                            scale_px(12.0, ui_scale),
                                            theme.text_secondary,
                                        ))
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_design_quick_create(
                                                kind,
                                                token_type,
                                                default_val,
                                                window,
                                                cx,
                                            );
                                        }))
                                },
                            )),
                    )
                    .child(
                        div()
                            .pt(scale_px(4.0, ui_scale))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("Or start from a clean starter set"),
                            )
                            .child(
                                div()
                                    .id("design-seed-starter")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.accent_contrast)
                                    .child("Seed Starter System")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.seed_starter_design_system(cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_design_quick_bar(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let items: [(&str, &str, &str, &str, &str); 4] = [
            ("design-add-color", "Color", "token", "color", "#82A8F5"),
            ("design-add-type", "Type", "token", "typography", "Inter"),
            ("design-add-space", "Space", "token", "spacing", "16px"),
            ("design-add-theme", "Theme", "theme", "color", ""),
        ];
        div()
            .absolute()
            .left(scale_px(16.0, ui_scale))
            .bottom(scale_px(16.0, ui_scale))
            .occlude()
            .cursor(gpui::CursorStyle::Arrow)
            .p(scale_px(4.0, ui_scale))
            .rounded(px(4.0))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_surface)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(4.0), gpui::hsla(0.0, 0.0, 0.0, 0.35))
                    .blur_radius(px(12.0)),
            ])
            .flex()
            .items_center()
            .gap(scale_px(2.0, ui_scale))
            .children(
                items
                    .into_iter()
                    .map(|(id, label, kind, token_type, default_val)| {
                        div()
                            .id(id)
                            .px(scale_px(8.0, ui_scale))
                            .py(scale_px(5.0, ui_scale))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.bg_subtle))
                            .flex()
                            .items_center()
                            .gap(scale_px(4.0, ui_scale))
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(render_icon(
                                IconKind::Plus,
                                scale_px(11.0, ui_scale),
                                theme.text_muted,
                            ))
                            .child(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_design_quick_create(
                                    kind,
                                    token_type,
                                    default_val,
                                    window,
                                    cx,
                                );
                            }))
                    }),
            )
            .into_any_element()
    }

    fn render_delete_confirm_modal(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let target = self.delete_confirm_identity.as_ref()?;
        let refs_count = snap
            .reverse_references
            .get(target)
            .map(Vec::len)
            .unwrap_or(0);
        Some(
            modal_backdrop(
                "atlas-delete-modal",
                div()
                    .w(px(420.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child("Delete Resource?"),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "Target: {target} ({refs_count} incoming references)"
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .id("del-cancel")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.delete_confirm_identity = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("del-confirm")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Delete")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_delete_resource(cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_port_picker_modal(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let (source_id, label) = self.port_picker_source.as_ref()?;
        let pages: Vec<_> = snap
            .resources
            .iter()
            .filter(|r| r.kind == "page" && &r.identity != source_id)
            .collect();
        Some(
            modal_backdrop(
                "atlas-port-picker-modal",
                div()
                    .w(px(440.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child(format!("Connect '{label}' to page")),
                    )
                    .child(
                        div()
                            .id("port-picker-pages")
                            .max_h(px(200.0))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(pages.into_iter().map(|p| {
                                let target_id = p.identity.clone();
                                div()
                                    .id(gpui::SharedString::from(format!("pick-{}", p.identity)))
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.accent_subtle))
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(p.name.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.connect_port_to_existing(&target_id, cx);
                                    }))
                            })),
                    )
                    .child(render_input_box(&self.port_picker_new_name, theme))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .id("port-cancel")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.port_picker_source = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("port-create-connect")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Create & Connect")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.connect_port_to_new_page(cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_conflict_review_modal(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let review = self.conflict_review.as_ref()?;
        Some(
            modal_backdrop(
                "atlas-conflict-modal",
                div()
                    .w(px(560.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child(format!("Resolve Conflict · {}", review.identity)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .flex_1()
                                    .p(scale_px(8.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_canvas)
                                    .text_size(scale_px(10.5, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(format!(
                                        "Intended:\n{}",
                                        review
                                            .intended_content
                                            .chars()
                                            .take(280)
                                            .collect::<String>()
                                    )),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .p(scale_px(8.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_canvas)
                                    .text_size(scale_px(10.5, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(format!(
                                        "On Disk:\n{}",
                                        review
                                            .external_content
                                            .chars()
                                            .take(280)
                                            .collect::<String>()
                                    )),
                            ),
                    )
                    .when_some(self.conflict_error.as_ref(), |el, err| {
                        el.child(
                            div()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.status_warning)
                                .child(err.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(6.0, ui_scale))
                            .child(
                                div()
                                    .id("conf-cancel")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.conflict_review = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("conf-disk")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Accept Disk")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.resolve_active_conflict("external", cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("conf-merge")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.accent_hover)
                                    .child("3-Way Merge")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.resolve_active_conflict("merged", cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("conf-mine")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Keep Mine")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.resolve_active_conflict("intended", cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_staged_review_modal(
        &self,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let review = self.staged_review.as_ref()?;
        Some(
            modal_backdrop(
                "atlas-staged-modal",
                div()
                    .w(px(500.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child(format!("Staged Batch Recovery · {}", review.operation.id)),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!("{} staged file(s)", review.files.len())),
                    )
                    .when_some(self.staged_error.as_ref(), |el, err| {
                        el.child(
                            div()
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.status_warning)
                                .child(err.clone()),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .id("staged-cancel")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.staged_review = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("staged-discard")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.status_warning)
                                    .child("Discard")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.resolve_active_staged("discard", cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("staged-commit")
                                    .px(scale_px(10.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Commit")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.resolve_active_staged("commit", cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
    }

    fn render_page_preview(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        page_id: &str,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(page) = snap.resources.iter().find(|r| r.identity == page_id) else {
            return div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.text_muted)
                .child("Page not found.")
                .into_any_element();
        };
        let is_mobile = self.viewport_mode == TraceViewportMode::Mobile;
        let route = page
            .value
            .get("route")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("overlay");
        let access = page
            .value
            .get("access")
            .and_then(|v| v.as_str())
            .unwrap_or("public");
        let purpose = page
            .value
            .get("purpose")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());
        let parent_state_of = page
            .value
            .get("stateOf")
            .and_then(|v| v.as_object())
            .and_then(|obj| {
                let pid = obj.get("page")?.as_str()?.to_string();
                let pname = snap
                    .resources
                    .iter()
                    .find(|r| r.identity == pid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| pid.clone());
                let trigger = obj
                    .get("trigger")
                    .and_then(|v| v.as_str())
                    .unwrap_or("action");
                let label = obj
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Some((pid, pname, trigger == "api", label))
            });
        let states: Vec<String> = page
            .value
            .get("states")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        item.as_str()
                            .map(str::to_string)
                            .or_else(|| {
                                item.get("name")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string)
                            })
                            .or_else(|| item.get("id").and_then(|v| v.as_str()).map(str::to_string))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let child_state_pages: Vec<_> = snap
            .resources
            .iter()
            .filter(|r| {
                r.kind == "page"
                    && r.identity != page.identity
                    && r.value
                        .get("stateOf")
                        .and_then(|v| v.get("page"))
                        .and_then(|v| v.as_str())
                        == Some(page.identity.as_str())
            })
            .map(|child| {
                let cid = child.identity.clone();
                let cname = child.name.clone();
                let is_api = child
                    .value
                    .get("stateOf")
                    .and_then(|v| v.get("trigger"))
                    .and_then(|v| v.as_str())
                    == Some("api");
                let clabel = child
                    .value
                    .get("stateOf")
                    .and_then(|v| v.get("label"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let tag = if is_api { "API" } else { "Click" };
                let text = if clabel.is_empty() {
                    format!("{cname} ({tag})")
                } else {
                    format!("{cname} · {tag}: {clabel}")
                };
                div()
                    .id(gpui::SharedString::from(format!(
                        "prev-state-pg-{}",
                        child.id
                    )))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(theme.bg_elevated)
                    .border_1()
                    .border_color(theme.border_strong)
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme.accent))
                    .text_size(scale_px(10.5, ui_scale))
                    .text_color(theme.text_primary)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.open_page_preview(&cid, cx);
                        }),
                    )
                    .child(text)
            })
            .collect();

        let owner = cx.entity().clone();
        let elements = page
            .value
            .get("children")
            .or_else(|| page.value.get("composition"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        fn render_wireframe_node(
            item: &serde_json::Value,
            snap: &graphite_core::vault::VaultSnapshot,
            depth: usize,
            idx: usize,
            ui_scale: u32,
            theme: &GraphiteTheme,
            owner: &gpui::Entity<AtlasWorkspace>,
        ) -> gpui::AnyElement {
            let comp_ref = item.get("component").and_then(|v| {
                v.as_str().map(str::to_string).or_else(|| {
                    v.get("id")
                        .or_else(|| v.get("ref"))
                        .and_then(|s| s.as_str())
                        .map(str::to_string)
                })
            });
            let comp_resource = comp_ref.as_deref().and_then(|cid| {
                let full = if cid.contains(':') {
                    cid.to_string()
                } else {
                    format!("component:{cid}")
                };
                snap.resources.iter().find(|r| r.identity == full)
            });
            let kind = if comp_ref.is_some() {
                "component"
            } else {
                item.get("type")
                    .or_else(|| item.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("element")
            };
            let label = item
                .get("name")
                .or_else(|| item.get("label"))
                .or_else(|| item.get("props").and_then(|p| p.get("text")))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| comp_resource.map(|c| c.name.clone()))
                .or_else(|| comp_ref.clone())
                .unwrap_or_else(|| kind.to_string());
            let target_page = item
                .get("action")
                .and_then(|a| {
                    a.get("target")
                        .or_else(|| a.get("to"))
                        .or_else(|| a.get("page"))
                        .and_then(|v| v.as_str())
                })
                .map(|t| {
                    if t.contains(':') {
                        t.to_string()
                    } else {
                        format!("page:{t}")
                    }
                });
            let target_page_name = target_page.as_deref().map(|tid| {
                snap.resources
                    .iter()
                    .find(|r| r.identity == tid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| tid.to_string())
            });
            let source_label = item.get("source").and_then(|s| {
                s.get("id")
                    .or_else(|| s.get("ref"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            });

            let mut nested: Vec<gpui::AnyElement> = Vec::new();
            if depth < 4 {
                if let Some(children) = item.get("children").and_then(|v| v.as_array()) {
                    for (ci, child) in children.iter().enumerate() {
                        nested.push(render_wireframe_node(
                            child,
                            snap,
                            depth + 1,
                            ci,
                            ui_scale,
                            theme,
                            owner,
                        ));
                    }
                }
                if let Some(tpl) = item.get("itemTemplate") {
                    nested.push(render_wireframe_node(
                        tpl,
                        snap,
                        depth + 1,
                        0,
                        ui_scale,
                        theme,
                        owner,
                    ));
                }
                if nested.is_empty()
                    && let Some(comp) = comp_resource
                    && let Some(comp_children) = comp
                        .value
                        .get("children")
                        .or_else(|| comp.value.get("composition"))
                        .and_then(|v| v.as_array())
                {
                    for (ci, child) in comp_children.iter().take(6).enumerate() {
                        nested.push(render_wireframe_node(
                            child,
                            snap,
                            depth + 1,
                            ci,
                            ui_scale,
                            theme,
                            owner,
                        ));
                    }
                }
            }

            let nav_chip = target_page.zip(target_page_name).map(|(tid, tname)| {
                let nav_owner = owner.clone();
                div()
                    .id(gpui::SharedString::from(format!(
                        "prev-nav-{depth}-{idx}-{tid}"
                    )))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(3.0))
                    .bg(theme.bg_elevated)
                    .border_1()
                    .border_color(theme.border_strong)
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme.accent))
                    .text_size(scale_px(10.0, ui_scale))
                    .text_color(theme.accent_hover)
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        nav_owner.update(cx, |ws, cx| {
                            ws.open_page_preview(&tid, cx);
                        });
                    })
                    .child(format!("→ {tname}"))
            });

            match kind {
                "heading" => div()
                    .w_full()
                    .py(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(scale_px(16.0, ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(label),
                    )
                    .child(
                        div()
                            .font_family(crate::app::theme::mono_font_family())
                            .text_size(scale_px(9.5, ui_scale))
                            .text_color(theme.text_muted)
                            .child("HEADING"),
                    )
                    .into_any_element(),
                "button" | "link" => div()
                    .px(scale_px(12.0, ui_scale))
                    .py(scale_px(6.0, ui_scale))
                    .rounded(px(5.0))
                    .bg(theme.bg_subtle)
                    .border_1()
                    .border_color(theme.border_strong)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_primary)
                            .child(label),
                    )
                    .children(nav_chip)
                    .into_any_element(),
                "input" | "search" | "select" => div()
                    .w_full()
                    .px(scale_px(10.0, ui_scale))
                    .py(scale_px(7.0, ui_scale))
                    .rounded(px(5.0))
                    .bg(theme.bg_canvas)
                    .border_1()
                    .border_color(theme.border_strong)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(scale_px(11.5, ui_scale))
                            .text_color(theme.text_muted)
                            .child(label),
                    )
                    .child(
                        div()
                            .font_family(crate::app::theme::mono_font_family())
                            .text_size(scale_px(9.5, ui_scale))
                            .text_color(theme.text_muted)
                            .child(kind.to_ascii_uppercase()),
                    )
                    .into_any_element(),
                "image" | "media" | "avatar" => div()
                    .w_full()
                    .h(scale_px(76.0, ui_scale))
                    .rounded(px(5.0))
                    .bg(theme.bg_canvas)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(scale_px(11.0, ui_scale))
                    .text_color(theme.text_muted)
                    .child(format!("[ {label} ]"))
                    .into_any_element(),
                _ => div()
                    .w_full()
                    .p(scale_px(10.0, ui_scale))
                    .rounded(px(6.0))
                    .bg(if kind == "component" {
                        theme.bg_subtle.opacity(0.65)
                    } else {
                        theme.bg_canvas.opacity(0.75)
                    })
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(scale_px(6.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .rounded(px(3.0))
                                            .bg(theme.bg_elevated)
                                            .font_family(crate::app::theme::mono_font_family())
                                            .text_size(scale_px(9.0, ui_scale))
                                            .text_color(theme.text_muted)
                                            .child(kind.to_ascii_uppercase()),
                                    )
                                    .child(
                                        div()
                                            .text_size(scale_px(12.0, ui_scale))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(theme.text_primary)
                                            .child(label),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .when_some(source_label, |row, src| {
                                        row.child(
                                            div()
                                                .px(px(5.0))
                                                .py(px(1.0))
                                                .rounded(px(3.0))
                                                .bg(theme.bg_elevated)
                                                .font_family(crate::app::theme::mono_font_family())
                                                .text_size(scale_px(9.5, ui_scale))
                                                .text_color(theme.text_secondary)
                                                .child(format!("data: {src}")),
                                        )
                                    })
                                    .children(nav_chip),
                            ),
                    )
                    .when(!nested.is_empty(), |box_el| {
                        box_el.child(
                            div()
                                .pl(scale_px(10.0, ui_scale))
                                .border_l_1()
                                .border_color(theme.border_subtle)
                                .flex()
                                .flex_col()
                                .gap(scale_px(6.0, ui_scale))
                                .children(nested),
                        )
                    })
                    .into_any_element(),
            }
        }

        let wireframe_items: Vec<gpui::AnyElement> = elements
            .iter()
            .enumerate()
            .map(|(i, el)| render_wireframe_node(el, snap, 0, i, ui_scale, theme, &owner))
            .collect();

        let frame_chrome = if is_mobile {
            div()
                .w_full()
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(64.0))
                        .h(px(5.0))
                        .rounded(px(999.0))
                        .bg(theme.border_strong),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(10.5, ui_scale))
                                .text_color(theme.text_muted)
                                .child(route.to_string()),
                        )
                        .child(
                            div()
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(9.5, ui_scale))
                                .text_color(theme.text_muted)
                                .child("390 × 844"),
                        ),
                )
        } else {
            div()
                .w_full()
                .px(px(14.0))
                .py(px(8.0))
                .bg(theme.bg_subtle.opacity(0.6))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded(px(999.0))
                                .bg(theme.border_strong),
                        )
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded(px(999.0))
                                .bg(theme.border_strong),
                        )
                        .child(
                            div()
                                .w(px(8.0))
                                .h(px(8.0))
                                .rounded(px(999.0))
                                .bg(theme.border_strong),
                        )
                        .child(
                            div()
                                .ml(px(8.0))
                                .px(px(10.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_canvas)
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(10.5, ui_scale))
                                .text_color(theme.text_secondary)
                                .child(route.to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.5))
                                .rounded(px(3.0))
                                .bg(theme.bg_canvas)
                                .text_size(scale_px(10.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child(access.to_string()),
                        )
                        .child(
                            div()
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(10.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child("1280 × 800"),
                        ),
                )
        };

        let frame_body = div()
            .flex_1()
            .w_full()
            .p(scale_px(if is_mobile { 14.0 } else { 20.0 }, ui_scale))
            .flex()
            .flex_col()
            .gap(scale_px(12.0, ui_scale))
            .when_some(parent_state_of, |el, (pid, pname, is_api, lbl)| {
                let trig = if is_api { "API state" } else { "Button click" };
                let desc = if lbl.is_empty() {
                    trig.to_string()
                } else {
                    format!("{trig}: {lbl}")
                };
                el.child(
                    div()
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(5.0))
                        .bg(theme.bg_canvas)
                        .border_1()
                        .border_color(theme.border_strong)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("prev-parent-page-btn")
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .text_size(scale_px(11.5, ui_scale))
                                .text_color(theme.accent_hover)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.open_page_preview(&pid, cx);
                                    }),
                                )
                                .child(format!("← State of {pname}")),
                        )
                        .child(
                            div()
                                .font_family(crate::app::theme::mono_font_family())
                                .text_size(scale_px(10.0, ui_scale))
                                .text_color(theme.text_muted)
                                .child(desc),
                        ),
                )
            })
            .when(!states.is_empty() || !child_state_pages.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(scale_px(10.0, ui_scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child("STATES"),
                        )
                        .children(states.into_iter().map(|st| {
                            div()
                                .px(px(7.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_canvas)
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_size(scale_px(10.5, ui_scale))
                                .text_color(theme.text_secondary)
                                .child(st)
                        }))
                        .children(child_state_pages),
                )
            })
            .when_some(purpose, |el, notes| {
                el.child(
                    div()
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(5.0))
                        .bg(theme.bg_canvas)
                        .border_l_2()
                        .border_color(theme.border_strong)
                        .text_size(scale_px(11.5, ui_scale))
                        .text_color(theme.text_secondary)
                        .child(notes.to_string()),
                )
            })
            .when(wireframe_items.is_empty(), |el| {
                el.child(
                    div()
                        .w_full()
                        .py(scale_px(48.0, ui_scale))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(scale_px(12.0, ui_scale))
                        .text_color(theme.text_muted)
                        .child("No elements on this page yet. Add elements in the Inspector."),
                )
            })
            .children(wireframe_items);

        let viewport_frame = div()
            .when(is_mobile, |el| {
                el.w(px(390.0)).min_h(px(760.0)).rounded(px(28.0))
            })
            .when(!is_mobile, |el| {
                el.w(px(1040.0))
                    .max_w_full()
                    .min_h(px(660.0))
                    .rounded(px(10.0))
            })
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border_strong)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(frame_chrome)
            .child(frame_body)
            .when(is_mobile, |el| {
                el.child(
                    div().w_full().py(px(10.0)).flex().justify_center().child(
                        div()
                            .w(px(110.0))
                            .h(px(4.0))
                            .rounded(px(999.0))
                            .bg(theme.border_strong),
                    ),
                )
            });

        div()
            .id("atlas-page-preview")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.bg_canvas)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(scale_px(14.0, ui_scale))
                    .py(scale_px(8.0, ui_scale))
                    .bg(theme.bg_surface)
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(10.0, ui_scale))
                            .child(
                                div()
                                    .id("page-preview-back")
                                    .px(scale_px(9.0, ui_scale))
                                    .py(scale_px(4.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_elevated)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(theme.bg_subtle).border_color(theme.border_strong)
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(scale_px(11.5, ui_scale))
                                    .text_color(theme.text_primary)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.close_page_preview(cx);
                                        }),
                                    )
                                    .child(render_icon(
                                        IconKind::ChevronLeft,
                                        scale_px(12.0, ui_scale),
                                        theme.text_secondary,
                                    ))
                                    .child("Board"),
                            )
                            .child(
                                div()
                                    .text_size(scale_px(13.0, ui_scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(page.name.clone()),
                            )
                            .child(
                                div()
                                    .font_family(crate::app::theme::mono_font_family())
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(route.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .p(px(2.0))
                            .rounded(px(5.0))
                            .bg(theme.bg_canvas)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .id("prev-vp-desktop")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .when(!is_mobile, |el| el.bg(theme.bg_elevated))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(if !is_mobile {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_viewport_mode(TraceViewportMode::Desktop, cx);
                                        }),
                                    )
                                    .child("Desktop 1280×800"),
                            )
                            .child(
                                div()
                                    .id("prev-vp-mobile")
                                    .px(scale_px(8.0, ui_scale))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .when(is_mobile, |el| el.bg(theme.bg_elevated))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(if is_mobile {
                                        theme.text_primary
                                    } else {
                                        theme.text_muted
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_viewport_mode(TraceViewportMode::Mobile, cx);
                                        }),
                                    )
                                    .child("Mobile 390×844"),
                            ),
                    ),
            )
            .child(
                div()
                    .id("atlas-page-preview-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(scale_px(24.0, ui_scale))
                    .flex()
                    .justify_center()
                    .items_start()
                    .child(viewport_frame),
            )
            .into_any_element()
    }
}
