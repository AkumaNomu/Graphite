use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use graphite_core::vault::{VaultDiagnostic, VaultResource};

use crate::app::theme::{GraphiteTheme, INSPECTOR_WIDTH_PX, scale_px};
use crate::atlas::component_editor::ComponentEditorTab;
use crate::ui::controls::icon_button;
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::text_input::{TextInput, render_input_box};

pub struct InspectorContext<'a> {
    pub resource: Option<&'a VaultResource>,
    pub resources: &'a [VaultResource],
    pub diagnostics: &'a [VaultDiagnostic],
    pub component_tab: ComponentEditorTab,
    pub ui_scale: u32,
    pub component_picker_open: bool,
    pub component_picker_query: String,
    pub component_picker_input: gpui::Entity<crate::ui::text_input::TextInput>,
    pub inline_target: Option<(String, String)>,
    pub inline_input: gpui::Entity<TextInput>,
    pub inline_error: Option<String>,
    pub can_edit: bool,
}

type BeginInlineEdit = dyn Fn(String, String, String, bool, &mut Window, &mut App);
type InlineEditAction = dyn Fn(&mut Window, &mut App);

fn inline_field(
    id: String,
    identity: &str,
    field: &str,
    initial: &str,
    multiline: bool,
    display: AnyElement,
    ctx: &InspectorContext<'_>,
    theme: &GraphiteTheme,
    on_begin: &std::rc::Rc<BeginInlineEdit>,
    on_save: &std::rc::Rc<InlineEditAction>,
    on_cancel: &std::rc::Rc<InlineEditAction>,
) -> AnyElement {
    let editing = ctx
        .inline_target
        .as_ref()
        .is_some_and(|(target, key)| target == identity && key == field);
    if editing {
        let save = std::rc::Rc::clone(on_save);
        let cancel = std::rc::Rc::clone(on_cancel);
        return div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(render_input_box(&ctx.inline_input, theme)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-save")))
                            .size(px(22.0))
                            .rounded(px(4.0))
                            .bg(theme.accent_subtle)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(theme.accent))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                save(window, cx);
                            })
                            .child(render_icon(IconKind::Check, px(12.0), theme.text_primary)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-cancel")))
                            .size(px(22.0))
                            .rounded(px(4.0))
                            .bg(theme.bg_elevated)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(theme.bg_subtle))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cancel(window, cx);
                            })
                            .child(render_icon(IconKind::Close, px(12.0), theme.text_muted)),
                    ),
            )
            .when_some(ctx.inline_error.as_deref(), |el, error| {
                el.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme.status_error)
                        .child(error.to_string()),
                )
            })
            .into_any_element();
    }

    if !ctx.can_edit {
        return display;
    }
    let begin = std::rc::Rc::clone(on_begin);
    let target_identity = identity.to_string();
    let target_field = field.to_string();
    let initial = initial.to_string();
    div()
        .id(SharedString::from(id))
        .cursor_pointer()
        .hover(|style| style.bg(theme.bg_subtle))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            begin(
                target_identity.clone(),
                target_field.clone(),
                initial.clone(),
                multiline,
                window,
                cx,
            );
        })
        .child(display)
        .into_any_element()
}

fn section_card(title: &str, theme: &GraphiteTheme, ui_scale: u32) -> gpui::Div {
    div()
        .p(scale_px(10.0, ui_scale))
        .rounded(px(6.0))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_canvas)
        .flex()
        .flex_col()
        .gap(scale_px(6.0, ui_scale))
        .child(
            div()
                .text_size(scale_px(10.5, ui_scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(title.to_uppercase()),
        )
}

fn kv_row(key: &str, value: &str, theme: &GraphiteTheme, ui_scale: u32) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(scale_px(8.0, ui_scale))
        .py(px(2.0))
        .child(
            div()
                .text_size(scale_px(11.5, ui_scale))
                .text_color(theme.text_muted)
                .child(key.to_string()),
        )
        .child(
            div()
                .text_size(scale_px(12.0, ui_scale))
                .text_color(theme.text_primary)
                .child(value.to_string()),
        )
        .into_any_element()
}

pub fn render_inspector_panel(
    ctx: InspectorContext<'_>,
    theme: &GraphiteTheme,
    on_tab: impl Fn(ComponentEditorTab, &mut gpui::Window, &mut gpui::App) + 'static,
    on_close: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_delete: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
    on_navigate: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
    on_add_component: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static,
    on_toggle_component_picker: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_create_component: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_patch: impl Fn(String, serde_json::Value, &mut gpui::Window, &mut gpui::App) + 'static,
    on_begin_edit: impl Fn(String, String, String, bool, &mut Window, &mut App) + 'static,
    on_save_edit: impl Fn(&mut Window, &mut App) + 'static,
    on_cancel_edit: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let w = scale_px(INSPECTOR_WIDTH_PX, ctx.ui_scale);
    let mut panel = div()
        .id("atlas-inspector")
        .w(w)
        .h_full()
        .bg(theme.bg_surface)
        .border_l_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col();

    let Some(res) = ctx.resource else {
        return panel
            .p(scale_px(14.0, ctx.ui_scale))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(scale_px(13.0, ctx.ui_scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child("Inspector"),
                    )
                    .child(
                        icon_button(
                            "atlas-inspector-close",
                            render_icon(
                                IconKind::Close,
                                scale_px(13.0, ctx.ui_scale),
                                theme.text_secondary,
                            ),
                            false,
                            theme,
                            ctx.ui_scale,
                        )
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            on_close(window, cx)
                        }),
                    ),
            )
            .child(
                div()
                    .pt(scale_px(16.0, ctx.ui_scale))
                    .text_size(scale_px(12.0, ctx.ui_scale))
                    .text_color(theme.text_muted)
                    .child("Select a card on the board to inspect its properties."),
            )
            .into_any_element();
    };

    let identity = res.identity.clone();
    let navigate = std::rc::Rc::new(on_navigate);
    let add_component = std::rc::Rc::new(on_add_component);
    let toggle_component_picker = std::rc::Rc::new(on_toggle_component_picker);
    let create_component = std::rc::Rc::new(on_create_component);
    let patch_resource = std::rc::Rc::new(on_patch);
    let begin_inline_edit: std::rc::Rc<BeginInlineEdit> = std::rc::Rc::new(on_begin_edit);
    let save_inline_edit: std::rc::Rc<InlineEditAction> = std::rc::Rc::new(on_save_edit);
    let cancel_inline_edit: std::rc::Rc<InlineEditAction> = std::rc::Rc::new(on_cancel_edit);
    let is_page_or_component = matches!(res.kind.as_str(), "page" | "component");
    let is_supported = matches!(
        res.kind.as_str(),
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
    );

    let kind_color = match res.kind.as_str() {
        "page" => theme.accent_hover,
        _ => theme.text_secondary,
    };

    let title_field = inline_field(
        format!("inspector-title-{}", res.id),
        &identity,
        "name",
        &res.name,
        false,
        div()
            .text_size(scale_px(14.0, ctx.ui_scale))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.text_primary)
            .child(res.name.clone())
            .into_any_element(),
        &ctx,
        theme,
        &begin_inline_edit,
        &save_inline_edit,
        &cancel_inline_edit,
    );

    // Header (.detail-heading)
    let header = div()
        .px(scale_px(14.0, ctx.ui_scale))
        .pt(scale_px(12.0, ctx.ui_scale))
        .pb(scale_px(10.0, ctx.ui_scale))
        .border_b_1()
        .border_color(theme.border_subtle)
        .flex()
        .flex_col()
        .gap(scale_px(8.0, ctx.ui_scale))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(scale_px(8.0, ctx.ui_scale))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(scale_px(10.0, ctx.ui_scale))
                        .min_w_0()
                        .child(
                            div()
                                .w(scale_px(28.0, ctx.ui_scale))
                                .h(scale_px(28.0, ctx.ui_scale))
                                .rounded(px(4.0))
                                .bg(theme.bg_elevated)
                                .border_1()
                                .border_color(kind_color)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(render_icon(
                                    if res.kind == "component" {
                                        IconKind::Component
                                    } else {
                                        IconKind::File
                                    },
                                    scale_px(14.0, ctx.ui_scale),
                                    kind_color,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(scale_px(9.5, ctx.ui_scale))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(kind_color)
                                        .child(res.kind.to_ascii_uppercase()),
                                )
                                .child(title_field),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .when(is_supported, |el| {
                            let del_id = identity.clone();
                            el.child(
                                icon_button(
                                    "inspector-delete-res",
                                    render_icon(
                                        IconKind::Trash,
                                        scale_px(14.0, ctx.ui_scale),
                                        theme.status_error,
                                    ),
                                    false,
                                    theme,
                                    ctx.ui_scale,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    move |_, window, cx| {
                                        on_delete(del_id.clone(), window, cx);
                                    },
                                ),
                            )
                        })
                        .child(
                            icon_button(
                                "atlas-inspector-close",
                                render_icon(
                                    IconKind::Close,
                                    scale_px(13.0, ctx.ui_scale),
                                    theme.text_secondary,
                                ),
                                false,
                                theme,
                                ctx.ui_scale,
                            )
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                on_close(window, cx)
                            }),
                        ),
                ),
        )
        .when(!is_supported || res.stale, |el| {
            el.child(
                div()
                    .flex()
                    .gap(scale_px(6.0, ctx.ui_scale))
                    .when(!is_supported, |row| {
                        row.child(
                            div()
                                .px(scale_px(6.0, ctx.ui_scale))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(theme.bg_elevated)
                                .text_size(scale_px(10.0, ctx.ui_scale))
                                .text_color(theme.status_warning)
                                .child("READ ONLY · UNSUPPORTED KIND"),
                        )
                    })
                    .when(res.stale, |row| {
                        row.child(
                            div()
                                .px(scale_px(6.0, ctx.ui_scale))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(theme.status_warning_bg)
                                .text_size(scale_px(10.0, ctx.ui_scale))
                                .text_color(theme.status_warning)
                                .child("STALE SOURCE"),
                        )
                    }),
            )
        });

    panel = panel.child(header);

    // Tabs for Page / Component (.component-inspector-tabs)
    if is_page_or_component {
        let on_tab_ov = std::rc::Rc::new(on_tab);
        let on_tab_rel = std::rc::Rc::clone(&on_tab_ov);
        let on_tab_ins = std::rc::Rc::clone(&on_tab_ov);
        let tab_btn = |id: &'static str,
                       label: &'static str,
                       tab: ComponentEditorTab,
                       cb: std::rc::Rc<
            dyn Fn(ComponentEditorTab, &mut gpui::Window, &mut gpui::App),
        >| {
            let active = ctx.component_tab == tab;
            div()
                .id(id)
                .flex_1()
                .py(scale_px(7.0, ctx.ui_scale))
                .border_b_2()
                .border_color(if active {
                    theme.accent
                } else {
                    gpui::transparent_black()
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(scale_px(12.0, ctx.ui_scale))
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if active {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .hover(|s| s.text_color(theme.text_primary))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cb(tab, window, cx);
                })
                .child(label)
        };

        panel = panel.child(
            div()
                .px(scale_px(14.0, ctx.ui_scale))
                .border_b_1()
                .border_color(theme.border_subtle)
                .flex()
                .items_center()
                .child(tab_btn(
                    "insp-tab-overview",
                    "Overview",
                    ComponentEditorTab::Overview,
                    on_tab_ov,
                ))
                .child(tab_btn(
                    "insp-tab-relations",
                    "Relations",
                    ComponentEditorTab::Relations,
                    on_tab_rel,
                ))
                .child(tab_btn(
                    "insp-tab-instructions",
                    "Instructions",
                    ComponentEditorTab::Instructions,
                    on_tab_ins,
                )),
        );
    }

    // Scrollable Body
    let res_diags: Vec<&VaultDiagnostic> = ctx
        .diagnostics
        .iter()
        .filter(|d| d.resource_identity.as_deref() == Some(res.identity.as_str()))
        .collect();

    let mut body = div()
        .id("atlas-inspector-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(scale_px(14.0, ctx.ui_scale))
        .pb(scale_px(24.0, ctx.ui_scale))
        .pb(scale_px(24.0, ctx.ui_scale))
        .flex()
        .flex_col()
        .gap(scale_px(10.0, ctx.ui_scale));

    if !res_diags.is_empty() {
        body = body.child(
            div()
                .p(scale_px(8.0, ctx.ui_scale))
                .rounded(px(6.0))
                .bg(theme.status_warning_bg)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(res_diags.into_iter().take(6).map(|d| {
                    div()
                        .text_size(scale_px(11.0, ctx.ui_scale))
                        .text_color(theme.status_warning)
                        .child(format!("{}: {}", d.code, d.message))
                })),
        );
    }

    if is_page_or_component {
        match ctx.component_tab {
            ComponentEditorTab::Overview => {
                if res.kind == "page" {
                    let route = res
                        .value
                        .get("route")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—");
                    let presentation = res
                        .value
                        .get("presentation")
                        .and_then(|v| v.as_str())
                        .unwrap_or("page");
                    let children = res
                        .value
                        .get("children")
                        .and_then(|v| v.as_array())
                        .map(|a| a.as_slice())
                        .unwrap_or(&[]);
                    let interactions = res
                        .value
                        .get("interactions")
                        .and_then(|v| v.as_array())
                        .map(|a| a.as_slice())
                        .unwrap_or(&[]);
                    let states_count = res
                        .value
                        .get("states")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0);
                    let access = res
                        .value
                        .get("access")
                        .and_then(|v| v.as_str())
                        .unwrap_or("public");
                    let purpose = res
                        .value
                        .get("purpose")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");

                    let pill_row = |label: &'static str,
                                    field_key: &'static str,
                                    val: &str,
                                    initial: &str,
                                    multiline: bool| {
                        let display = div()
                            .min_w(px(72.0))
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(theme.bg_subtle)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .justify_end()
                            .text_size(scale_px(11.5, ctx.ui_scale))
                            .text_color(theme.text_primary)
                            .child(val.to_string())
                            .into_any_element();
                        let value = inline_field(
                            format!("insp-pill-{label}"),
                            &identity,
                            field_key,
                            initial,
                            multiline,
                            display,
                            &ctx,
                            theme,
                            &begin_inline_edit,
                            &save_inline_edit,
                            &cancel_inline_edit,
                        );
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(scale_px(8.0, ctx.ui_scale))
                            .child(
                                div()
                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                    .text_color(theme.text_muted)
                                    .child(label),
                            )
                            .child(value)
                    };
                    let route_edit = res
                        .value
                        .get("route")
                        .and_then(|value| value.as_str())
                        .unwrap_or("");
                    let presentation_edit = res
                        .value
                        .get("presentation")
                        .and_then(|value| value.as_str())
                        .unwrap_or("page");
                    let states_json = res
                        .value
                        .get("states")
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "[]".into());
                    let composition_key = if res.value.get("children").is_some() {
                        "children"
                    } else {
                        "composition"
                    };
                    let composition_json = res
                        .value
                        .get(composition_key)
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "[]".into());
                    let interactions_json = res
                        .value
                        .get("interactions")
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "[]".into());
                    let mut route_config = serde_json::Map::new();
                    for key in [
                        "pathParams",
                        "queryParams",
                        "redirects",
                        "data",
                        "requires",
                        "requirements",
                    ] {
                        if let Some(value) = res.value.get(key) {
                            route_config.insert(key.to_string(), value.clone());
                        }
                    }
                    let route_config_json =
                        serde_json::to_string_pretty(&route_config).unwrap_or_else(|_| "{}".into());

                    body = body
                        .child(
                            section_card("Route & Presentation", theme, ctx.ui_scale)
                                .child(pill_row("Route", "route", route, route_edit, false))
                                .child(pill_row(
                                    "Presentation",
                                    "presentation",
                                    presentation,
                                    presentation_edit,
                                    false,
                                ))
                                .child(pill_row(
                                    "States",
                                    "states",
                                    &states_count.to_string(),
                                    &states_json,
                                    true,
                                ))
                                .child(pill_row("Access", "access", access, access, false)),
                        )
                        .child({
                            let display = div()
                                    .p(scale_px(10.0, ctx.ui_scale))
                                    .rounded(px(6.0))
                                    .bg(gpui::rgb(0x13151a))
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(scale_px(10.5, ctx.ui_scale))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text_muted)
                                            .child("NOTES"),
                                    )
                                    .child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(6.0))
                                            .rounded(px(4.0))
                                            .bg(gpui::rgb(0x0E1014))
                                            .border_1()
                                            .border_color(gpui::rgb(0x22262E))
                                            .hover(|s| s.border_color(gpui::rgb(0x383E4A)))
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(if purpose.is_empty() {
                                                theme.text_muted
                                            } else {
                                                theme.text_secondary
                                            })
                                            .child(if purpose.is_empty() {
                                                "Add notes…".to_string()
                                            } else {
                                                purpose.to_string()
                                            }),
                                    )
                                    .into_any_element();
                            inline_field(
                                "insp-purpose".into(),
                                &identity,
                                "purpose",
                                purpose,
                                true,
                                display,
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            )
                        })
                        .child({
                            let raw_btn = inline_field(
                                "insp-composition-json".into(),
                                &identity,
                                composition_key,
                                &composition_json,
                                true,
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .hover(|s| s.bg(theme.bg_elevated).text_color(theme.text_primary))
                                    .text_size(scale_px(10.5, ctx.ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("{ } Raw")
                                    .into_any_element(),
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            );
                            div()
                                .p(scale_px(10.0, ctx.ui_scale))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.bg_canvas)
                                .flex()
                                .flex_col()
                                .gap(scale_px(6.0, ctx.ui_scale))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(scale_px(10.5, ctx.ui_scale))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(format!("COMPOSITION ({})", children.len())),
                                        )
                                        .child(raw_btn),
                                )
                            .when(children.is_empty(), |c| {
                                c.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No top-level elements."),
                                )
                            })
                            .children(children.iter().take(16).enumerate().map(|(index, node)| {
                                let component_id = node.get("component")
                                    .and_then(|value| value.get("id"))
                                    .and_then(|value| value.as_str());
                                let component_name = component_id.and_then(|id| ctx.resources.iter().find(|resource| {
                                    resource.kind == "component" && resource.id == id
                                }).map(|resource| resource.name.as_str()));
                                let label = node
                                    .get("name")
                                    .or_else(|| node.get("label"))
                                    .or_else(|| node.get("props").and_then(|props| props.get("label")))
                                    .or_else(|| node.get("props").and_then(|props| props.get("text")))
                                    .and_then(|v| v.as_str())
                                    .or(component_name)
                                    .unwrap_or("Unnamed element");
                                let is_component = component_id.is_some();
                                let kind = if is_component { "component" } else { node
                                    .get("kind")
                                    .or_else(|| node.get("type"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("element") };
                                div()
                                    .group(SharedString::from(format!("comp-row-{index}")))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .py(px(3.0))
                                    .px(px(4.0))
                                    .rounded(px(4.0))
                                    .hover(|s| s.bg(theme.bg_elevated))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(gpui::hsla(0.0, 0.0, 1.0, 0.0))
                                                    .group_hover(
                                                        SharedString::from(format!("comp-row-{index}")),
                                                        |s| s.text_color(theme.text_muted),
                                                    )
                                                    .child("⋮⋮"),
                                            )
                                            .child(if is_component {
                                                render_icon(IconKind::Component, px(14.0), theme.text_muted)
                                            } else {
                                                div()
                                                    .text_size(scale_px(11.0, ctx.ui_scale))
                                                    .text_color(theme.text_muted)
                                                    .child(kind.to_string())
                                                    .into_any_element()
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                                    .text_color(theme.text_primary)
                                                    .child(label.to_string()),
                                            ),
                                    )
                                    .child({
                                        let id = res.identity.clone();
                                        let callback = std::rc::Rc::clone(&patch_resource);
                                        let mut next = children.to_vec();
                                        next.remove(index);
                                        div().id(SharedString::from(format!("page-remove-element-{index}")))
                                            .px(px(4.0)).cursor_pointer().text_color(theme.text_muted)
                                            .hover(|s| s.text_color(theme.status_error))
                                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                                callback(id.clone(), serde_json::json!({"children": next.clone()}), window, cx);
                                            })
                                            .child(render_icon(IconKind::Trash, scale_px(12.0, ctx.ui_scale), theme.text_muted))
                                    })
                            }))
                            .child({
                                let toggle = std::rc::Rc::clone(&toggle_component_picker);
                                let cb_create = std::rc::Rc::clone(&create_component);
                                div()
                                    .relative()
                                    .child(
                                        div()
                                            .id("inspector-component-picker")
                                            .w_full()
                                            .h(scale_px(32.0, ctx.ui_scale))
                                            .px(scale_px(10.0, ctx.ui_scale))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_subtle)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(theme.border_strong))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .text_size(scale_px(13.0, ctx.ui_scale))
                                            .text_color(theme.text_primary)
                                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                                toggle(window, cx)
                                            })
                                            .child(
                                                div().flex().items_center().gap(scale_px(6.0, ctx.ui_scale))
                                                    .child(render_icon(IconKind::Plus, scale_px(12.0, ctx.ui_scale), theme.text_muted))
                                                    .child("Add component or element"),
                                            )
                                            .child(render_icon(
                                                IconKind::ChevronDown,
                                                px(14.0),
                                                theme.text_muted,
                                            )),
                                    )
                                    .when(ctx.component_picker_open, |wrap| {
                                        wrap.child(
                                            div()
                                                .id("inspector-component-popover")
                                                .occlude()
                                                .absolute()
                                                .top_full()
                                                .left_0()
                                                .right_0()
                                                .mt(px(4.0))
                                                .max_h(px(240.0))
                                                .overflow_y_scroll()
                                                .p(px(6.0))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_surface)
                                                .border_1()
                                                .border_color(theme.border_strong)
                                                .shadow(vec![
                                                    gpui::BoxShadow::new(
                                                        px(0.0),
                                                        px(12.0),
                                                        gpui::hsla(0.0, 0.0, 0.0, 0.75),
                                                    )
                                                    .blur_radius(px(32.0)),
                                                ])
                                                .flex()
                                                .flex_col()
                                                .gap(px(3.0))
                                                .child(crate::ui::text_input::render_input_box(
                                                    &ctx.component_picker_input,
                                                    theme,
                                                ))
                                                .children(
                                                    ctx.resources
                                                        .iter()
                                                        .filter(|r| {
                                                            r.kind == "component"
                                                                && !r.stale
                                                                && r.identity != res.identity
                                                                && r.name.to_lowercase().contains(
                                                                    &ctx.component_picker_query
                                                                        .to_lowercase(),
                                                                )
                                                        })
                                                        .map(|component| {
                                                            let target = component.identity.clone();
                                                            let callback =
                                                                std::rc::Rc::clone(&add_component);
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "page-add-{}",
                                                                    component.id
                                                                )))
                                                                .px(px(6.0))
                                                                .py(px(4.0))
                                                                .rounded(px(4.0))
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.0))
                                                                .hover(|s| {
                                                                    s.bg(theme.bg_elevated)
                                                                        .text_color(
                                                                            theme.text_primary,
                                                                        )
                                                                })
                                                                .cursor_pointer()
                                                                .text_size(scale_px(
                                                                    12.0,
                                                                    ctx.ui_scale,
                                                                ))
                                                                .text_color(theme.text_secondary)
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, window, cx| {
                                                                        callback(
                                                                            target.clone(),
                                                                            window,
                                                                            cx,
                                                                        )
                                                                    },
                                                                )
                                                                .child(render_icon(
                                                                    IconKind::Component,
                                                                    px(13.0),
                                                                    theme.text_muted,
                                                                ))
                                                                .child(component.name.clone())
                                                        }),
                                                )
                                                .children(
                                                    ["text", "heading", "button", "container"]
                                                        .into_iter()
                                                        .map(|kind| {
                                                            let id = res.identity.clone();
                                                            let callback =
                                                                std::rc::Rc::clone(&patch_resource);
                                                            let mut next = children.to_vec();
                                                            let item_id = format!(
                                                                "{}-{}",
                                                                kind,
                                                                std::time::SystemTime::now()
                                                                    .duration_since(
                                                                        std::time::UNIX_EPOCH,
                                                                    )
                                                                    .map(|d| d.as_nanos())
                                                                    .unwrap_or_default()
                                                            );
                                                            let item = if kind == "container" {
                                                                serde_json::json!({"id": item_id, "type": kind, "props": {"text": kind}, "children": []})
                                                            } else {
                                                                serde_json::json!({"id": item_id, "type": kind, "props": {"text": kind}})
                                                            };
                                                            next.push(item);
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "page-add-element-{kind}"
                                                                )))
                                                                .px(px(6.0))
                                                                .py(px(4.0))
                                                                .rounded(px(4.0))
                                                                .hover(|s| {
                                                                    s.bg(theme.bg_elevated)
                                                                        .text_color(
                                                                            theme.text_primary,
                                                                        )
                                                                })
                                                                .cursor_pointer()
                                                                .text_size(scale_px(
                                                                    12.0,
                                                                    ctx.ui_scale,
                                                                ))
                                                                .text_color(theme.text_muted)
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, window, cx| {
                                                                        callback(
                                                                            id.clone(),
                                                                            serde_json::json!({"children": next.clone()}),
                                                                            window,
                                                                            cx,
                                                                        )
                                                                    },
                                                                )
                                                                .child(kind)
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .id("page-create-component")
                                                        .mt(px(4.0))
                                                        .pt(px(6.0))
                                                        .border_t_1()
                                                        .border_color(theme.border_subtle)
                                                        .px(px(6.0))
                                                        .py(px(4.0))
                                                        .rounded(px(4.0))
                                                        .cursor_pointer()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                                        .text_color(gpui::rgb(0x9BA3B0))
                                                        .hover(|s| {
                                                            s.bg(gpui::rgb(0x181A20))
                                                                .text_color(theme.text_primary)
                                                        })
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, window, cx| {
                                                                cb_create(window, cx)
                                                            },
                                                        )
                                                        .child(render_icon(
                                                            IconKind::Plus,
                                                            px(12.0),
                                                            gpui::rgb(0x9BA3B0).into(),
                                                        ))
                                                        .child("Create new component"),
                                                ),
                                        )
                                    })
                            })
                        })
                        .child({
                            let raw_inter = inline_field(
                                "insp-interactions-json".into(),
                                &identity,
                                "interactions",
                                &interactions_json,
                                true,
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .hover(|s| s.bg(theme.bg_elevated).text_color(theme.text_primary))
                                    .text_size(scale_px(10.5, ctx.ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("{ } Raw")
                                    .into_any_element(),
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            );
                            div()
                                .p(scale_px(10.0, ctx.ui_scale))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .bg(theme.bg_canvas)
                                .flex()
                                .flex_col()
                                .gap(scale_px(6.0, ctx.ui_scale))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .text_size(scale_px(10.5, ctx.ui_scale))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(theme.text_muted)
                                                .child(format!(
                                                    "INTERACTIONS ({})",
                                                    interactions.len()
                                                )),
                                        )
                                        .child(raw_inter),
                                )
                            .when(interactions.is_empty(), |c| {
                                c.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No interactions defined."),
                                )
                            })
                            .children(interactions.iter().take(12).map(|inter| {
                                let src = inter
                                    .get("source")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("trigger");
                                let act = inter
                                    .get("action")
                                    .and_then(|a| a.get("kind").or_else(|| a.get("type")))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("action");
                                kv_row(src, act, theme, ctx.ui_scale)
                            }))
                        })
                        .child(
                            section_card("Route Configuration", theme, ctx.ui_scale).child(
                                inline_field(
                                    "insp-route-config".into(),
                                    &identity,
                                    "route-config",
                                    &route_config_json,
                                    true,
                                    div()
                                        .text_size(scale_px(10.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child(if route_config.is_empty() {
                                            "Add route configuration…"
                                        } else {
                                            "Edit route configuration…"
                                        })
                                        .into_any_element(),
                                    &ctx,
                                    theme,
                                    &begin_inline_edit,
                                    &save_inline_edit,
                                    &cancel_inline_edit,
                                ),
                            ),
                        );
                } else {
                    // Component overview
                    let props_obj = res.value.get("props").and_then(|v| v.as_object());
                    let props_json = res
                        .value
                        .get("props")
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "{}".into());
                    let variants = res
                        .value
                        .get("variants")
                        .and_then(|v| v.as_array())
                        .map(|a| a.as_slice())
                        .unwrap_or(&[]);
                    let variants_json = res
                        .value
                        .get("variants")
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "[]".into());
                    let component_composition_key = if res.value.get("composition").is_some() {
                        "composition"
                    } else {
                        "children"
                    };
                    let component_composition_json = res
                        .value
                        .get(component_composition_key)
                        .and_then(|value| serde_json::to_string_pretty(value).ok())
                        .unwrap_or_else(|| "[]".into());
                    body = body
                        .child(
                            section_card("Component Props", theme, ctx.ui_scale)
                                .child(inline_field(
                                    "insp-component-props".into(),
                                    &identity,
                                    "props",
                                    &props_json,
                                    true,
                                    div()
                                        .text_size(scale_px(10.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("Edit component props…")
                                        .into_any_element(),
                                    &ctx,
                                    theme,
                                    &begin_inline_edit,
                                    &save_inline_edit,
                                    &cancel_inline_edit,
                                ))
                                .when(props_obj.is_none_or(|m| m.is_empty()), |c| {
                                    c.child(
                                        div()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("No props defined."),
                                    )
                                })
                                .when_some(props_obj, |c, map| {
                                    c.children(map.iter().take(16).map(|(k, v)| {
                                        let ptype =
                                            v.get("type").and_then(|t| t.as_str()).unwrap_or("any");
                                        kv_row(k, ptype, theme, ctx.ui_scale)
                                    }))
                                }),
                        )
                        .child(
                            section_card(
                                &format!("Variants ({})", variants.len()),
                                theme,
                                ctx.ui_scale,
                            )
                            .child(inline_field(
                                "insp-component-variants".into(),
                                &identity,
                                "variants",
                                &variants_json,
                                true,
                                div()
                                    .text_size(scale_px(10.5, ctx.ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("Edit variants…")
                                    .into_any_element(),
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            ))
                            .when(variants.is_empty(), |c| {
                                c.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No variants defined."),
                                )
                            })
                            .children(variants.iter().take(12).map(|v| {
                                let name = v
                                    .get("name")
                                    .or_else(|| v.get("id"))
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("variant");
                                kv_row("variant", name, theme, ctx.ui_scale)
                            })),
                        )
                        .child(
                            section_card("Component Composition", theme, ctx.ui_scale).child(
                                inline_field(
                                    "insp-component-composition".into(),
                                    &identity,
                                    component_composition_key,
                                    &component_composition_json,
                                    true,
                                    div()
                                        .text_size(scale_px(10.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("Edit component composition…")
                                        .into_any_element(),
                                    &ctx,
                                    theme,
                                    &begin_inline_edit,
                                    &save_inline_edit,
                                    &cancel_inline_edit,
                                ),
                            ),
                        );
                }
            }
            ComponentEditorTab::Relations => {
                body = body.child(
                    section_card(
                        &format!("References ({})", res.references.len()),
                        theme,
                        ctx.ui_scale,
                    )
                    .when(res.references.is_empty(), |c| {
                        c.child(
                            div()
                                .text_size(scale_px(11.5, ctx.ui_scale))
                                .text_color(theme.text_muted)
                                .child("No outgoing references."),
                        )
                    })
                    .children(res.references.iter().map(|r| {
                        let target = r.clone();
                        let callback = std::rc::Rc::clone(&navigate);
                        let resource = ctx.resources.iter().find(|item| item.identity == *r);
                        let label = resource.map(|item| item.name.as_str()).unwrap_or(r);
                        let kind = resource
                            .map(|item| item.kind.as_str())
                            .unwrap_or("resource");
                        div()
                            .id(SharedString::from(format!("inspector-reference-{r}")))
                            .px(scale_px(8.0, ctx.ui_scale))
                            .py(scale_px(5.0, ctx.ui_scale))
                            .rounded(px(4.0))
                            .bg(theme.bg_surface)
                            .text_size(scale_px(11.5, ctx.ui_scale))
                            .text_color(theme.text_secondary)
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme.accent_hover))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                callback(target.clone(), window, cx)
                            })
                            .child(kv_row(kind, label, theme, ctx.ui_scale))
                    })),
                );
                if res.kind == "page" {
                    let incoming: Vec<_> = ctx
                        .resources
                        .iter()
                        .filter(|page| {
                            page.kind == "page"
                                && page.identity != res.identity
                                && page.references.iter().any(|r| r == &res.identity)
                        })
                        .collect();
                    let outgoing: Vec<_> = res
                        .references
                        .iter()
                        .filter_map(|identity| {
                            ctx.resources
                                .iter()
                                .find(|page| page.kind == "page" && &page.identity == identity)
                        })
                        .collect();
                    body = body
                        .child(
                            section_card(
                                &format!("Incoming navigation ({})", incoming.len()),
                                theme,
                                ctx.ui_scale,
                            )
                            .when(incoming.is_empty(), |card| {
                                card.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No pages navigate here."),
                                )
                            })
                            .children(incoming.into_iter().map(|page| {
                                let target = page.identity.clone();
                                let callback = std::rc::Rc::clone(&navigate);
                                div()
                                    .id(SharedString::from(format!("incoming-{}", page.id)))
                                    .cursor_pointer()
                                    .text_color(theme.accent_hover)
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        callback(target.clone(), window, cx)
                                    })
                                    .child(page.name.clone())
                            })),
                        )
                        .child(
                            section_card(
                                &format!("Outgoing navigation ({})", outgoing.len()),
                                theme,
                                ctx.ui_scale,
                            )
                            .when(outgoing.is_empty(), |card| {
                                card.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No outgoing page links."),
                                )
                            })
                            .children(outgoing.into_iter().map(|page| {
                                let target = page.identity.clone();
                                let callback = std::rc::Rc::clone(&navigate);
                                div()
                                    .id(SharedString::from(format!("outgoing-{}", page.id)))
                                    .cursor_pointer()
                                    .text_color(theme.accent_hover)
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        callback(target.clone(), window, cx)
                                    })
                                    .child(page.name.clone())
                            })),
                        );
                }
            }
            ComponentEditorTab::Instructions => {
                let prompts = res
                    .value
                    .get("prompts")
                    .and_then(|value| value.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .filter(|text| !text.is_empty());
                let instr = prompts
                    .as_deref()
                    .or_else(|| {
                        res.value
                            .get("instructions")
                            .or_else(|| res.value.get("description"))
                            .or_else(|| res.value.get("notes"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("");
                let instruction_display = div()
                    .text_size(scale_px(12.0, ctx.ui_scale))
                    .text_color(if instr.is_empty() {
                        theme.text_muted
                    } else {
                        theme.text_secondary
                    })
                    .child(if instr.is_empty() {
                        "Add instructions…".to_string()
                    } else {
                        instr.to_string()
                    })
                    .into_any_element();
                body = body
                    .child(
                        section_card("Source Path", theme, ctx.ui_scale)
                            .child(kv_row("Identity", &res.identity, theme, ctx.ui_scale))
                            .child(kv_row("File", &res.relative_path, theme, ctx.ui_scale)),
                    )
                    .child(
                        section_card("Instructions", theme, ctx.ui_scale).child(inline_field(
                            "insp-instructions".into(),
                            &identity,
                            "instructions",
                            instr,
                            true,
                            instruction_display,
                            &ctx,
                            theme,
                            &begin_inline_edit,
                            &save_inline_edit,
                            &cancel_inline_edit,
                        )),
                    );
            }
        }
    } else {
        // Non-page / non-component structured details
        body = body.child(
            section_card("Source Details", theme, ctx.ui_scale)
                .child(kv_row("Identity", &res.identity, theme, ctx.ui_scale))
                .child(kv_row("Path", &res.relative_path, theme, ctx.ui_scale)),
        );
        if let Some(obj) = res.value.as_object() {
            body = body.child(
                section_card("Properties", theme, ctx.ui_scale).children(
                    obj.iter()
                        .filter(|(k, _)| !matches!(k.as_str(), "id" | "kind" | "name"))
                        .take(20)
                        .map(|(k, v)| {
                            let val_str = match v {
                                serde_json::Value::String(s) => s.clone(),
                                serde_json::Value::Number(n) => n.to_string(),
                                serde_json::Value::Bool(b) => b.to_string(),
                                serde_json::Value::Array(a) => format!("{} items", a.len()),
                                serde_json::Value::Object(m) => format!("{} fields", m.len()),
                                serde_json::Value::Null => "null".to_string(),
                            };
                            let initial = match v {
                                serde_json::Value::String(value) => value.clone(),
                                _ => serde_json::to_string_pretty(v)
                                    .unwrap_or_else(|_| val_str.clone()),
                            };
                            inline_field(
                                format!("insp-property-{k}"),
                                &identity,
                                k,
                                &initial,
                                matches!(
                                    v,
                                    serde_json::Value::Array(_)
                                        | serde_json::Value::Object(_)
                                        | serde_json::Value::Null
                                ),
                                kv_row(k, &val_str, theme, ctx.ui_scale),
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            )
                        }),
                ),
            );
        }
        let incoming_refs: Vec<String> = ctx
            .resources
            .iter()
            .filter(|other| {
                other.identity != res.identity && other.references.contains(&res.identity)
            })
            .map(|other| other.identity.clone())
            .collect();
        body = body.child(
            section_card(
                &format!("Used by ({})", incoming_refs.len()),
                theme,
                ctx.ui_scale,
            )
            .when(incoming_refs.is_empty(), |c| {
                c.child(
                    div()
                        .text_size(scale_px(11.5, ctx.ui_scale))
                        .text_color(theme.text_muted)
                        .child("No incoming references."),
                )
            })
            .children(incoming_refs.into_iter().take(16).map(|target| {
                let target_owned = target.clone();
                let on_jump = std::rc::Rc::clone(&navigate);
                div()
                    .id(gpui::SharedString::from(format!("insp-usedby-{target}")))
                    .py(px(2.0))
                    .cursor_pointer()
                    .text_size(scale_px(11.5, ctx.ui_scale))
                    .text_color(theme.accent_hover)
                    .hover(|s| s.underline())
                    .child(target_owned.clone())
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        on_jump(target_owned.clone(), window, cx);
                    })
            })),
        );
    }

    panel.child(body).into_any_element()
}
