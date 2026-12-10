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
use crate::atlas::design::{
    collect_token_map, design_color, design_preview_fields, is_design_resource, resolve_token_value, token_alias,
};
use crate::atlas::diagnostics::{DiagnosticSeverity, collect_atlas_diagnostics};
use crate::atlas::gestures::ActiveGesture;
use crate::atlas::inspector::{InspectorContext, render_inspector_panel};
use crate::atlas::launch::render_launch_screen;
use crate::atlas::navigation::{RailMode, filter_resources};
use crate::atlas::presentation::AtlasLens;
use crate::atlas::session::{AtlasScope, PageDisplayMode};
use crate::atlas::skills::{is_skill_resource, skill_content};
use crate::atlas::workspace::{AtlasWorkspace, CachedAssetPreview, SkillEditorMode};
use crate::platform::cursor::{AtlasCursor, set_atlas_cursor};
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

        let diag_items = collect_atlas_diagnostics(snap);
        let diags = &snap.diagnostics;

        let rail_w_px = f32::from(scale_px(sidebar_w, ui_scale));
        let left_rail_overlay = if !self.scope.shows_board() {
            None
        } else if self.rail_progress > 0.01 {
            let mut preferences = self.board_preferences.clone();
            let this_mode_res = cx.entity().clone();
            let this_mode_diag = cx.entity().clone();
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
                .border_color(theme.border_strong)
                .shadow_lg()
                .occlude()
                .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                    if !*hovered && !this.rail_pinned {
                        this.rail_open = false;
                        cx.notify();
                    }
                }))
                .flex()
                .flex_col()
                .p(scale_px(12.0, ui_scale))
                .gap(scale_px(14.0, ui_scale))
                .child(render_input_box(&self.rail_search, &theme))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(scale_px(2.0, ui_scale))
                        .child(
                            div()
                                .px(scale_px(8.0, ui_scale))
                                .text_size(scale_px(11.0, ui_scale))
                                .text_color(theme.text_secondary)
                                .child("Show on board"),
                        )
                        .children(BOARD_LAYERS.into_iter().map(|(id, label, layer)| {
                            let checked = *layer(&mut preferences);
                            div()
                                .id(id)
                                .px(scale_px(8.0, ui_scale))
                                .h(scale_px(30.0, ui_scale))
                                .flex()
                                .items_center()
                                .gap(scale_px(8.0, ui_scale))
                                .rounded(px(4.0))
                                .cursor_pointer()
                                .text_size(scale_px(12.0, ui_scale))
                                .text_color(theme.text_primary)
                                .hover(|s| s.bg(theme.bg_subtle))
                                .child(
                                    div()
                                        .size(scale_px(14.0, ui_scale))
                                        .border_1()
                                        .border_color(theme.border_strong)
                                        .rounded(px(3.0))
                                        .when(checked, |el| {
                                            el.bg(theme.accent).child(render_icon(
                                                IconKind::Check,
                                                scale_px(12.0, ui_scale),
                                                theme.accent_contrast,
                                            ))
                                        }),
                                )
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_board_layer(layer, cx);
                                }))
                        })),
                )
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
                                    let accent = match res.kind.as_str() {
                                        "page" | "component" => theme.accent,
                                        "data" | "model" | "endpoint" | "state" | "flow" => {
                                            gpui::rgb(0xf59e0b).into()
                                        }
                                        "token" | "tokens" | "theme" => gpui::rgb(0xa78bfa).into(),
                                        "asset" => gpui::rgb(0x22c55e).into(),
                                        _ => theme.text_muted,
                                    };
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
                                    let detail = if res.kind == "page" {
                                        res.value
                                            .get("route")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("overlay")
                                            .to_string()
                                    } else {
                                        res.relative_path.clone()
                                    };
                                    rows.push(RailRow::Item {
                                        id: res.identity.clone(),
                                        name: res.name.clone(),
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
                                                        .h(scale_px(32.0, ui_scale))
                                                        .px(scale_px(6.0, ui_scale))
                                                        .mt(px(10.0))
                                                        .rounded(px(4.0))
                                                        .border_b_1()
                                                        .border_color(list_theme.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(list_theme.bg_subtle))
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.0))
                                                        .text_size(scale_px(10.0, ui_scale))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(list_theme.text_muted)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, _, cx| {
                                                                toggle_handle.update(cx, |ws, cx| {
                                                                    if !ws
                                                                        .collapsed_rail_groups
                                                                        .remove(&group_key)
                                                                    {
                                                                        ws.collapsed_rail_groups
                                                                            .insert(
                                                                                group_key.clone(),
                                                                            );
                                                                    }
                                                                    cx.notify();
                                                                });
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
                                                                .py(px(2.0))
                                                                .rounded(px(4.0))
                                                                .bg(list_theme.bg_subtle)
                                                                .text_size(scale_px(9.0, ui_scale))
                                                                .text_color(
                                                                    list_theme.text_secondary,
                                                                )
                                                                .flex()
                                                                .justify_center()
                                                                .child(format!("{n}")),
                                                        )
                                                        .into_any_element()
                                                }
                                                RailRow::Item {
                                                    id,
                                                    name,
                                                    detail,
                                                    badge,
                                                    accent,
                                                } => {
                                                    let id = id.clone();
                                                    let is_sel = selected.contains(&id);
                                                    let handle = handle.clone();
                                                    div()
                                                        .id(gpui::SharedString::from(format!(
                                                            "rail-{index}-{id}"
                                                        )))
                                                        .w_full()
                                                        .min_w_0()
                                                        .h(scale_px(54.0, ui_scale))
                                                        .px(scale_px(8.0, ui_scale))
                                                        .py(px(6.0))
                                                        .my(px(5.0))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .when(is_sel, |el| {
                                                            el.bg(list_theme.accent_subtle)
                                                                .border_l_2()
                                                                .border_color(list_theme.accent)
                                                        })
                                                        .hover(|el| el.bg(list_theme.bg_subtle))
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, _, cx| {
                                                                handle.update(cx, |ws, cx| {
                                                                    ws.select_and_focus_resource(
                                                                        &id, true, cx,
                                                                    );
                                                                });
                                                            },
                                                        )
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
                                                                                .child(name.clone()),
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
                            el.children(diag_items.iter().take(40).map(|d| {
                                let color = if d.severity == DiagnosticSeverity::Error {
                                    theme.status_error
                                } else {
                                    theme.status_warning
                                };
                                div()
                                    .p(scale_px(6.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_elevated)
                                    .text_size(scale_px(11.0, ui_scale))
                                    .text_color(color)
                                    .child(format!("{}: {}", d.code, d.message))
                            }))
                        }),
                )
                .child(
                    div()
                        .pt(scale_px(8.0, ui_scale))
                        .border_t_1()
                        .border_color(theme.border_subtle)
                        .flex()
                        .items_center()
                        .gap(scale_px(6.0, ui_scale))
                        .child(
                            icon_button(
                                "rail-tab-resources",
                                render_icon(
                                    IconKind::Folder,
                                    scale_px(15.0, ui_scale),
                                    if self.rail_mode == RailMode::Resources {
                                        theme.text_primary
                                    } else {
                                        theme.text_secondary
                                    },
                                ),
                                self.rail_mode == RailMode::Resources,
                                &theme,
                                ui_scale,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                move |_, _, cx| {
                                    this_mode_res.update(cx, |ws, cx| {
                                        ws.rail_mode = RailMode::Resources;
                                        cx.notify();
                                    });
                                },
                            ),
                        )
                        .child(
                            icon_button(
                                "rail-tab-diags",
                                render_icon(
                                    IconKind::Alert,
                                    scale_px(15.0, ui_scale),
                                    if self.rail_mode == RailMode::Diagnostics {
                                        theme.status_warning
                                    } else {
                                        theme.text_secondary
                                    },
                                ),
                                self.rail_mode == RailMode::Diagnostics,
                                &theme,
                                ui_scale,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                move |_, _, cx| {
                                    this_mode_diag.update(cx, |ws, cx| {
                                        ws.rail_mode = RailMode::Diagnostics;
                                        cx.notify();
                                    });
                                },
                            ),
                        ),
                )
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

        let board_canvas = render_board_canvas(
            scene,
            self.viewport,
            Arc::new(self.selected.clone()),
            self.hovered_identity.clone(),
            self.gesture.clone(),
            self.board_preferences.minimap,
            self.page_display_mode,
            self.focus_subgraph,
            Arc::clone(&self.minimap_layout),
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .child(
                        icon_button(
                            "atlas-toolbar-undo-btn",
                            render_icon(IconKind::Undo, icon_sz, inactive_icon),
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
                                this.undo_edit(cx);
                            }),
                        ),
                    )
                    .child(
                        icon_button(
                            "atlas-toolbar-redo-btn",
                            render_icon(IconKind::Redo, icon_sz, inactive_icon),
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
                                this.redo_edit(cx);
                            }),
                        ),
                    ),
            );
        let zoom_dock = div()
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
            .right(scale_px(16.0, ui_scale))
            .bottom(scale_px(16.0, ui_scale))
            .child(
                div()
                    .relative()
                    .child(zoom_dock)
                    .when_some(zoom_presets, |el, menu| el.child(menu)),
            );

        let board_surface = div()
            .id("atlas-board-surface")
            .size_full()
            .on_mouse_move(cx.listener(|this, _ev: &MouseMoveEvent, _window, _cx| {
                let cursor = match this.gesture {
                    ActiveGesture::Pan { .. } | ActiveGesture::DragCards { .. } => {
                        AtlasCursor::Dragging
                    }
                    ActiveGesture::LinkPort { .. } => AtlasCursor::Crosshair,
                    _ if this.connect_tool => AtlasCursor::Crosshair,
                    _ if this.pan_tool => AtlasCursor::OpenHand,
                    _ => AtlasCursor::Select,
                };
                set_atlas_cursor(cursor);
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
                    let (bx, by) = this.viewport.screen_to_board(sx, sy);
                    let cursor = match this.gesture {
                        ActiveGesture::Pan { .. } | ActiveGesture::DragCards { .. } => {
                            AtlasCursor::Dragging
                        }
                        ActiveGesture::LinkPort { .. } => AtlasCursor::Crosshair,
                        _ if this.connect_tool => AtlasCursor::Crosshair,
                        _ if this.pan_tool => AtlasCursor::OpenHand,
                        _ => AtlasCursor::Select,
                    };
                    set_atlas_cursor(cursor);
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
                        set_atlas_cursor(AtlasCursor::Dragging);
                    } else if let Some(scene) = this.current_scene()
                        && let Some(card) = scene.hit_test_card(bx, by)
                    {
                        let id = card.identity.clone();
                        if !ev.modifiers.shift {
                            this.selected.clear();
                        }
                        this.selected.insert(id);
                        this.inspector_open = true;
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
                cx.listener(|this, ev: &MouseDownEvent, _window, cx| {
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
                    this.quick_create_kind = if this.scope == AtlasScope::DesignSystem {
                        "token".to_string()
                    } else {
                        "page".to_string()
                    };
                    this.quick_create_name
                        .update(cx, |input, cx| input.set_text("", cx));
                    this.quick_create_error = None;
                    this.quick_create_open = true;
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
                let cursor = match this.gesture {
                    ActiveGesture::Pan { .. } | ActiveGesture::DragCards { .. } => {
                        AtlasCursor::Dragging
                    }
                    ActiveGesture::LinkPort { .. } => AtlasCursor::Crosshair,
                    _ if this.connect_tool => AtlasCursor::Crosshair,
                    _ if this.pan_tool => AtlasCursor::OpenHand,
                    _ => AtlasCursor::Select,
                };
                set_atlas_cursor(cursor);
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
                        for id in &this.selected {
                            this.drag_offsets.insert(id.clone(), (dx, dy));
                        }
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
            }))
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
                        this.commit_drag_offsets(cx);
                    }
                    if let Some(rect) = this.gesture.marquee_rect()
                        && let Some(scene) = this.current_scene()
                    {
                        this.selected.extend(scene.cards_in_marquee(rect));
                        this.inspector_open = !this.selected.is_empty();
                    }
                    this.gesture = ActiveGesture::None;
                    let cursor = if this.connect_tool {
                        AtlasCursor::Crosshair
                    } else if this.pan_tool {
                        AtlasCursor::OpenHand
                    } else {
                        AtlasCursor::Select
                    };
                    set_atlas_cursor(cursor);
                    cx.notify();
                }),
            )
            .child(board_surface);

        let inspector = if let Some(selected_res) = selected_res {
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
                    inline_target: self
                        .inline_edit
                        .as_ref()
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
                            let handle = ws.component_picker_search.read(cx).focus_handle.clone();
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
            Some(
                div()
                    .w(scale_px(crate::app::theme::INSPECTOR_WIDTH_PX, ui_scale))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(div().flex_1().min_h_0().child(panel))
                    .into_any_element(),
            )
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
        let scope_body = match &self.scope {
            AtlasScope::Board | AtlasScope::Collection(_) | AtlasScope::Resource(_) => {
                canvas_stage.into_any_element()
            }
            AtlasScope::DesignSystem => self.render_design_scope(snap, ui_scale, &theme, cx),
            AtlasScope::Assets => self.render_assets_scope(snap, ui_scale, &theme, cx),
            AtlasScope::Skills => self.render_skills_scope(snap, ui_scale, &theme, cx),
            AtlasScope::Settings => self.render_settings_scope(snap, ui_scale, &theme, cx),
        };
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
                    .when_some(inspector, |el, insp| el.child(insp))
                    .when(
                        self.scope.shows_board(),
                        |el| el.child(toolbar).child(zoom_toolbar),
                    )
                    .when_some(multi_select_bar, |el, bar| el.child(bar))
                    .when_some(left_rail_overlay, |el, rail| el.child(rail)),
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
        let current_lens_idx = AtlasLens::ALL
            .iter()
            .position(|l| *l == self.lens)
            .unwrap_or(0);
        let next_lens = AtlasLens::ALL[(current_lens_idx + 1) % AtlasLens::ALL.len()];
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
                            .child(format!("{} · r{}", snap.name, snap.revision)),
                    )
                    .child(self.scope_chip("Board", AtlasScope::Board, ui_scale, theme, cx))
                    .child(self.scope_chip("Design", AtlasScope::DesignSystem, ui_scale, theme, cx))
                    .child(self.scope_chip("Assets", AtlasScope::Assets, ui_scale, theme, cx))
                    .child(self.scope_chip("Skills", AtlasScope::Skills, ui_scale, theme, cx))
                    .child(self.scope_chip("Settings", AtlasScope::Settings, ui_scale, theme, cx)),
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
                                            .id("hdr-mode-cycle")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(2.0, ui_scale))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(match self.page_display_mode {
                                                PageDisplayMode::Compact => "Mode: Compact",
                                                PageDisplayMode::Structural => "Mode: Structural",
                                                PageDisplayMode::Schematic => "Mode: Schematic",
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let next = match this.page_display_mode {
                                                    PageDisplayMode::Compact => {
                                                        PageDisplayMode::Structural
                                                    }
                                                    PageDisplayMode::Structural => {
                                                        PageDisplayMode::Schematic
                                                    }
                                                    PageDisplayMode::Schematic => {
                                                        PageDisplayMode::Compact
                                                    }
                                                };
                                                this.set_page_display_mode(next, cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("hdr-lens-cycle")
                                            .px(scale_px(7.0, ui_scale))
                                            .py(scale_px(2.0, ui_scale))
                                            .rounded(px(4.0))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .text_size(scale_px(11.0, ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(format!("Lens: {}", self.lens.label()))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.lens = next_lens;
                                                this.invalidate_scene();
                                                cx.notify();
                                            })),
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
                    .child(
                        div()
                            .id("hdr-quick-create")
                            .px(scale_px(7.0, ui_scale))
                            .py(scale_px(3.0, ui_scale))
                            .rounded(px(4.0))
                            .bg(theme.accent)
                            .cursor_pointer()
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.accent_contrast)
                            .flex()
                            .items_center()
                            .gap(scale_px(4.0, ui_scale))
                            .child(render_icon(IconKind::Plus, scale_px(12.0, ui_scale), theme.accent_contrast))
                            .child("New")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.quick_create_open = true;
                                this.quick_create_error = None;
                                cx.notify();
                            })),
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
                            .child("Close")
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

    fn render_design_scope(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let tokens = collect_token_map(&snap.resources);
        let mut resources: Vec<_> = snap
            .resources
            .iter()
            .filter(|r| is_design_resource(r))
            .collect();
        resources.sort_by_key(|r| r.kind != "theme");

        div()
            .id("atlas-design-scope")
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.bg_canvas)
            .p(scale_px(20.0, ui_scale))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(scale_px(10.0, ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(scale_px(18.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child("Design system"),
                    )
                    .child(div().flex().gap(scale_px(8.0, ui_scale)).children(
                        [("theme", "New theme"), ("token", "New token")].map(|(kind, label)| {
                            crate::ui::controls::action_button(
                                gpui::SharedString::from(format!("design-new-{kind}")),
                                label,
                                crate::ui::controls::ButtonVariant::Secondary,
                                crate::ui::controls::ButtonSize::Sm,
                                false,
                                theme,
                                ui_scale,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.quick_create_kind = kind.into();
                                    this.quick_create_name
                                        .update(cx, |input, cx| input.set_text("", cx));
                                    this.quick_create_error = None;
                                    this.quick_create_open = true;
                                    let focus =
                                        this.quick_create_name.read(cx).focus_handle.clone();
                                    window.focus(&focus, cx);
                                    cx.notify();
                                },
                            ))
                        }),
                    )),
            )
            .when(resources.is_empty(), |el| {
                el.child(
                    div()
                        .text_color(theme.text_muted)
                        .child("No themes or tokens in this vault."),
                )
            })
            .children(resources.into_iter().map(|resource| {
                let identity = resource.identity.clone();
                div()
                    .id(gpui::SharedString::from(format!("design-{identity}")))
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_surface)
                    .hover(|style| style.bg(theme.bg_elevated))
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(scale_px(5.0, ui_scale))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_and_focus_resource(&identity, true, cx);
                    }))
                    .child(
                        div()
                            .text_size(scale_px(14.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child(resource.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(scale_px(11.0, ui_scale))
                            .text_color(theme.text_muted)
                            .child(resource.identity.clone()),
                    )
                    .children(
                        design_preview_fields(resource)
                            .into_iter()
                            .map(|(label, value)| {
                                let alias = if label == "alias" { token_alias(value) } else { None };
                                let text = alias.unwrap_or_else(|| match value {
                                    serde_json::Value::String(text) => text.clone(),
                                    serde_json::Value::Array(items) => {
                                        format!("{} items", items.len())
                                    }
                                    serde_json::Value::Object(fields) => {
                                        format!("{} fields", fields.len())
                                    }
                                    value => value.to_string(),
                                });
                                let resolved = resolve_token_value(&text, &tokens).ok();
                                let swatch = resolved.as_deref().and_then(design_color);
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ui_scale))
                                    .text_size(scale_px(12.0, ui_scale))
                                    .child(
                                        div().text_color(theme.text_muted).child(label.to_owned()),
                                    )
                                    .when_some(swatch, |el, color| {
                                        el.child(
                                            div()
                                                .size(px(14.0))
                                                .rounded(px(3.0))
                                                .border_1()
                                                .border_color(theme.border_strong)
                                                .bg(gpui::rgb(color)),
                                        )
                                    })
                                    .child(div().text_color(theme.text_secondary).child(text))
                            }),
                    )
            }))
            .into_any_element()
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

    fn render_settings_scope(
        &self,
        snap: &graphite_core::vault::VaultSnapshot,
        ui_scale: u32,
        theme: &GraphiteTheme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        div()
            .id("atlas-settings-scope")
            .flex_1()
            .h_full()
            .bg(theme.bg_canvas)
            .p(scale_px(24.0, ui_scale))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(scale_px(14.0, ui_scale))
            .child(
                div()
                    .text_size(scale_px(16.0, ui_scale))
                    .text_color(theme.text_primary)
                    .child("Vault Settings & Manifest"),
            )
            .child(
                div()
                    .p(scale_px(12.0, ui_scale))
                    .rounded(px(6.0))
                    .bg(theme.bg_surface)
                    .border_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .flex_col()
                    .gap(scale_px(6.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!("Root: {}", snap.root_path)),
                    )
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "Revision: {} · Resources: {} · Entry: {}",
                                snap.revision,
                                snap.resources.len(),
                                snap.entry.as_deref().unwrap_or("(none)")
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(scale_px(6.0, ui_scale))
                    .max_w(px(420.0))
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Entry page identity"),
                    )
                    .child(render_input_box(&self.settings_manifest_entry, theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(8.0, ui_scale))
                            .child(
                                div()
                                    .id("vault-settings-save")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(6.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Save Settings")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.save_manifest_settings(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("settings-change-project")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(6.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_elevated)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle))
                                    .text_size(scale_px(12.0, ui_scale))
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
                    .flex()
                    .flex_col()
                    .gap(scale_px(6.0, ui_scale))
                    .max_w(px(420.0))
                    .child(
                        div()
                            .text_size(scale_px(12.0, ui_scale))
                            .text_color(theme.text_secondary)
                            .child("Quick-pick entry page"),
                    )
                    .child(
                        div()
                            .id("settings-entry-pages")
                            .max_h(scale_px(220.0, ui_scale))
                            .overflow_y_scroll()
                            .rounded(px(6.0))
                            .bg(theme.bg_surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .p(scale_px(4.0, ui_scale))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(snap.resources.iter().filter(|res| res.kind == "page").map(
                                |res| {
                                    let id = res.identity.clone();
                                    let active = snap.entry.as_deref() == Some(id.as_str());
                                    div()
                                        .id(gpui::SharedString::from(format!(
                                            "settings-entry-{id}"
                                        )))
                                        .px(scale_px(8.0, ui_scale))
                                        .py(scale_px(5.0, ui_scale))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .when(active, |el| el.bg(theme.accent_subtle))
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .text_size(scale_px(12.0, ui_scale))
                                        .text_color(if active {
                                            theme.accent_hover
                                        } else {
                                            theme.text_primary
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(scale_px(6.0, ui_scale))
                                        .child(
                                            div().w(scale_px(12.0, ui_scale)).when(active, |el| {
                                                el.child(render_icon(
                                                    IconKind::Check,
                                                    scale_px(12.0, ui_scale),
                                                    theme.accent_hover,
                                                ))
                                            }),
                                        )
                                        .child(res.name.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_entry_page(&id, cx)
                                        }))
                                },
                            )),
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
        let kinds = [
            "page",
            "component",
            "token",
            "theme",
            "flow",
            "data",
            "model",
            "endpoint",
            "documentation",
        ];
        Some(
            modal_backdrop(
                "atlas-quick-create-modal",
                div()
                    .w(px(460.0))
                    .flex()
                    .flex_col()
                    .gap(scale_px(10.0, ui_scale))
                    .child(
                        div()
                            .text_size(scale_px(15.0, ui_scale))
                            .text_color(theme.text_primary)
                            .child("Create Resource"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(scale_px(4.0, ui_scale))
                            .children(kinds.into_iter().map(|kind| {
                                let active = self.quick_create_kind == kind;
                                div()
                                    .id(gpui::SharedString::from(format!("qc-kind-{kind}")))
                                    .px(scale_px(8.0, ui_scale))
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
                                    .child(kind)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.quick_create_kind = kind.to_string();
                                        cx.notify();
                                    }))
                            })),
                    )
                    .child(render_input_box(&self.quick_create_name, theme))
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
                            .flex()
                            .justify_end()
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
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("qc-submit")
                                    .px(scale_px(12.0, ui_scale))
                                    .py(scale_px(5.0, ui_scale))
                                    .rounded(px(4.0))
                                    .bg(theme.accent)
                                    .cursor_pointer()
                                    .text_size(scale_px(12.0, ui_scale))
                                    .text_color(theme.accent_contrast)
                                    .child("Create")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let kind = this.quick_create_kind.clone();
                                        let name =
                                            this.quick_create_name.read(cx).text().to_string();
                                        this.create_resource_of_kind(&kind, &name, cx);
                                    })),
                            ),
                    )
                    .into_any_element(),
                theme,
            )
            .into_any_element(),
        )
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
}
