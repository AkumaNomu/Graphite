use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use graphite_core::vault::{VaultDiagnostic, VaultResource};

use crate::app::theme::{GraphiteTheme, INSPECTOR_WIDTH_PX, scale_px};
use crate::atlas::component_editor::ComponentEditorTab;
use crate::atlas::inline::ResourceLabel;
use crate::atlas::skills::is_skill_resource;
use crate::ui::controls::icon_button;
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::text_input::TextInput;

pub struct InspectorContext<'a> {
    pub owner: gpui::Entity<crate::atlas::workspace::AtlasWorkspace>,
    pub resource: Option<&'a VaultResource>,
    pub vault_handle: &'a str,
    pub resources: &'a [VaultResource],
    pub diagnostics: &'a [VaultDiagnostic],
    pub component_tab: ComponentEditorTab,
    pub ui_scale: u32,
    pub component_picker_open: bool,
    pub component_picker_query: String,
    pub component_picker_input: gpui::Entity<crate::ui::text_input::TextInput>,
    pub font_picker_open: bool,
    pub font_picker_query: String,
    pub font_picker_input: gpui::Entity<crate::ui::text_input::TextInput>,
    pub system_fonts: &'a [String],
    pub variant_presets_open: bool,
    pub parent_page_picker_open: bool,
    pub trigger_picker_open: bool,
    pub access_picker_open: bool,
    pub color_format_mode: u8,
    pub color_copied: bool,
    pub inline_target: Option<(String, String)>,
    pub inline_input: gpui::Entity<TextInput>,
    pub inline_error: Option<String>,
    pub can_edit: bool,
}

#[derive(Clone)]
struct CompositionDrag {
    vault_handle: String,
    identity: String,
    fingerprint: String,
    field: &'static str,
    index: usize,
    label: String,
}

struct CompositionDragPreview(String);

impl Render for CompositionDragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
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

type BeginInlineEdit = dyn Fn(String, String, String, bool, &mut Window, &mut App);
type InlineEditAction = dyn Fn(&mut Window, &mut App);

fn in_place_text(
    identity: &str,
    field: &str,
    value: &str,
    placeholder: &str,
    multiline: bool,
    ctx: &InspectorContext<'_>,
    theme: &GraphiteTheme,
) -> AnyElement {
    if ctx.can_edit {
        ResourceLabel {
            owner: ctx.owner.clone(),
            identity: identity.to_string(),
            field: field.to_string(),
            value: value.to_string(),
            placeholder: placeholder.to_string(),
            rail: false,
            multiline,
        }
        .into_any_element()
    } else {
        div()
            .when(value.is_empty(), |el| el.text_color(theme.text_muted))
            .child(if value.is_empty() {
                placeholder.to_owned()
            } else {
                value.to_owned()
            })
            .into_any_element()
    }
}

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
    _on_save: &std::rc::Rc<InlineEditAction>,
    _on_cancel: &std::rc::Rc<InlineEditAction>,
) -> AnyElement {
    let editing = ctx
        .inline_target
        .as_ref()
        .is_some_and(|(target, key)| target == identity && key == field);
    if editing {
        return div()
            .w_full()
            .min_w_0()
            .font_family(crate::app::theme::mono_font_family())
            .text_size(scale_px(11.5, ctx.ui_scale))
            .text_color(theme.text_primary)
            .child(ResourceLabel {
                owner: ctx.owner.clone(),
                identity: identity.to_string(),
                field: field.to_string(),
                value: initial.to_string(),
                placeholder: String::new(),
                rail: false,
                multiline,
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
        .py(scale_px(10.0, ui_scale))
        .border_b_1()
        .border_color(theme.border_subtle)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParentTriggerComponent {
    pub name: String,
    pub kind_label: String,
    pub component_identity: Option<String>,
    pub element_id: Option<String>,
}

pub(crate) fn collect_parent_trigger_elements(
    parent: &VaultResource,
    resources: &[VaultResource],
) -> Vec<ParentTriggerComponent> {
    fn walk(
        nodes: &[serde_json::Value],
        resources: &[VaultResource],
        owner_component: Option<&str>,
        visited_components: &mut std::collections::HashSet<String>,
        seen: &mut std::collections::HashSet<String>,
        interactive: &mut Vec<ParentTriggerComponent>,
        components: &mut Vec<ParentTriggerComponent>,
        other: &mut Vec<ParentTriggerComponent>,
    ) {
        for node in nodes {
            let element_id = node
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let component_id = node
                .get("component")
                .and_then(|v| v.get("id").and_then(|s| s.as_str()).or_else(|| v.as_str()));
            let component_res = component_id.and_then(|id| {
                resources
                    .iter()
                    .find(|r| r.kind == "component" && (r.id == id || r.identity == id))
            });
            let component_name = component_res.map(|r| r.name.as_str());
            let component_identity = component_res.map(|r| r.identity.clone()).or_else(|| {
                component_id.map(|id| {
                    if id.contains(':') {
                        id.to_string()
                    } else {
                        format!("component:{id}")
                    }
                })
            });
            let label = node
                .get("name")
                .or_else(|| node.get("label"))
                .or_else(|| node.get("props").and_then(|p| p.get("label")))
                .or_else(|| node.get("props").and_then(|p| p.get("text")))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(component_name);
            let kind = if component_id.is_some() {
                "component"
            } else {
                node.get("kind")
                    .or_else(|| node.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("element")
            };
            if let Some(name) = label {
                let kind_lower = kind.to_lowercase();
                let is_interactive = matches!(
                    kind_lower.as_str(),
                    "button" | "iconbutton" | "link" | "cta" | "tab" | "nav" | "action" | "input"
                ) || name.to_lowercase().contains("button");
                // Inside nested component definitions, only surface interactive controls
                // or nested component instances (skip plain text/headings).
                let include = owner_component.is_none() || is_interactive || component_id.is_some();
                if include {
                    let key = name.to_lowercase();
                    if seen.insert(key) {
                        let kind_label = match owner_component {
                            Some(parent_comp) => format!("{parent_comp} · {kind}"),
                            None => kind.to_string(),
                        };
                        let entry = ParentTriggerComponent {
                            name: name.to_string(),
                            kind_label,
                            component_identity: component_identity.clone(),
                            element_id: element_id.clone(),
                        };
                        if is_interactive {
                            interactive.push(entry);
                        } else if component_id.is_some() {
                            components.push(entry);
                        } else {
                            other.push(entry);
                        }
                    }
                }
            }
            for child_key in ["children", "composition", "elements"] {
                if let Some(children) = node.get(child_key).and_then(|v| v.as_array()) {
                    walk(
                        children,
                        resources,
                        owner_component,
                        visited_components,
                        seen,
                        interactive,
                        components,
                        other,
                    );
                }
            }
            if let Some(comp) = component_res
                && visited_components.insert(comp.identity.clone())
            {
                let comp_label = label.unwrap_or(comp.name.as_str());
                for child_key in ["composition", "children", "elements"] {
                    if let Some(children) = comp.value.get(child_key).and_then(|v| v.as_array()) {
                        walk(
                            children,
                            resources,
                            Some(comp_label),
                            visited_components,
                            seen,
                            interactive,
                            components,
                            other,
                        );
                    }
                }
            }
        }
    }

    let mut visited_components = std::collections::HashSet::new();
    let mut seen = std::collections::HashSet::new();
    let mut interactive = Vec::new();
    let mut components = Vec::new();
    let mut other = Vec::new();
    for key in ["composition", "children", "elements"] {
        if let Some(nodes) = parent.value.get(key).and_then(|v| v.as_array()) {
            walk(
                nodes,
                resources,
                None,
                &mut visited_components,
                &mut seen,
                &mut interactive,
                &mut components,
                &mut other,
            );
        }
    }
    interactive.extend(components);
    interactive.extend(other);
    interactive
}

fn parse_hex_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let hex = raw.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
            Some((r * 17, g * 17, b * 17))
        }
        6 | 8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

fn format_color_value(r: u8, g: u8, b: u8, mode: u8) -> String {
    match mode {
        1 => format!("rgb({r}, {g}, {b})"),
        2 => {
            let rf = r as f32 / 255.0;
            let gf = g as f32 / 255.0;
            let bf = b as f32 / 255.0;
            let max = rf.max(gf).max(bf);
            let min = rf.min(gf).min(bf);
            let l = (max + min) * 0.5;
            let d = max - min;
            let s = if d < 1e-6 {
                0.0
            } else {
                d / (1.0 - (2.0 * l - 1.0).abs())
            };
            let h = if d < 1e-6 {
                0.0
            } else if (max - rf).abs() < 1e-6 {
                60.0 * (((gf - bf) / d).rem_euclid(6.0))
            } else if (max - gf).abs() < 1e-6 {
                60.0 * (((bf - rf) / d) + 2.0)
            } else {
                60.0 * (((rf - gf) / d) + 4.0)
            };
            format!(
                "hsl({}°, {}%, {}%)",
                h.round() as i32,
                (s * 100.0).round() as i32,
                (l * 100.0).round() as i32
            )
        }
        _ => format!("#{r:02X}{g:02X}{b:02X}"),
    }
}

fn kv_row(key: &str, value: &str, theme: &GraphiteTheme, ui_scale: u32) -> AnyElement {
    let is_mono = value.starts_with('#')
        || value.starts_with('/')
        || value.contains(':') && !value.contains(' ');
    div()
        .flex()
        .items_center()
        .gap(scale_px(8.0, ui_scale))
        .py(px(2.0))
        .child(
            div()
                .w(scale_px(88.0, ui_scale))
                .flex_shrink_0()
                .text_size(scale_px(11.5, ui_scale))
                .text_color(theme.text_muted)
                .child(key.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .when(is_mono, |el| {
                    el.font_family(crate::app::theme::mono_font_family())
                })
                .text_size(scale_px(11.5, ui_scale))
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
        .cursor(gpui::CursorStyle::Arrow)
        .occlude()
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

    let kind_color = theme.resource_color(&res.kind);

    let title_field = div()
        .min_w_0()
        .w_full()
        .font_family(crate::app::theme::display_font_family())
        .text_size(scale_px(15.0, ctx.ui_scale))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(in_place_text(
            &identity, "name", &res.name, "Untitled", false, &ctx, theme,
        ));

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
                        .child({
                            let header_color_rgb = (res.kind == "token")
                                .then(|| {
                                    res.value
                                        .get("value")
                                        .or_else(|| res.value.get("color"))
                                        .or_else(|| res.value.get("hex"))
                                        .and_then(|v| v.as_str())
                                        .and_then(parse_hex_rgb)
                                })
                                .flatten();
                            let header_is_typo = (res.kind == "token"
                                && (res
                                    .value
                                    .get("type")
                                    .and_then(|v| v.as_str())
                                    .is_some_and(|t| t.eq_ignore_ascii_case("typography"))
                                    || res.value.get("fontFamily").is_some()))
                                || res.kind == "theme";
                            let header_font = res
                                .value
                                .get("fontFamily")
                                .or_else(|| res.value.get("font"))
                                .or_else(|| res.value.get("value"))
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or("Inter")
                                .to_string();
                            let badge_content: AnyElement =
                                if let Some((r, g, b)) = header_color_rgb {
                                    let u = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
                                    div()
                                        .w(scale_px(14.0, ctx.ui_scale))
                                        .h(scale_px(14.0, ctx.ui_scale))
                                        .rounded(px(999.0))
                                        .bg(gpui::rgb(u))
                                        .border_1()
                                        .border_color(gpui::hsla(0.0, 0.0, 1.0, 0.25))
                                        .into_any_element()
                                } else if header_is_typo {
                                    div()
                                        .font_family(SharedString::from(header_font))
                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(kind_color)
                                        .child("Aa")
                                        .into_any_element()
                                } else {
                                    render_icon(
                                        if res.kind == "component" {
                                            IconKind::Component
                                        } else {
                                            IconKind::File
                                        },
                                        scale_px(14.0, ctx.ui_scale),
                                        kind_color,
                                    )
                                };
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
                                .child(badge_content)
                        })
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
                        .when(res.kind == "page", |el| {
                            let preview_owner = ctx.owner.clone();
                            let preview_id = identity.clone();
                            el.child(
                                div()
                                    .id("inspector-open-page-preview")
                                    .px(scale_px(8.0, ctx.ui_scale))
                                    .py(scale_px(4.0, ctx.ui_scale))
                                    .rounded(px(4.0))
                                    .cursor_pointer()
                                    .bg(theme.bg_elevated)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .hover(|s| {
                                        s.bg(theme.bg_subtle).border_color(theme.border_strong)
                                    })
                                    .text_size(scale_px(11.0, ctx.ui_scale))
                                    .text_color(theme.text_primary)
                                    .child("Open")
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        let id = preview_id.clone();
                                        preview_owner.update(cx, |ws, cx| {
                                            ws.open_page_preview(&id, cx);
                                        });
                                    }),
                            )
                        })
                        .when(
                            is_skill_resource(res)
                                || matches!(res.kind.as_str(), "documentation" | "skill"),
                            |el| {
                                let open_owner = ctx.owner.clone();
                                let open_id = identity.clone();
                                el.child(
                                    div()
                                        .id("inspector-open-in-ink")
                                        .px(scale_px(8.0, ctx.ui_scale))
                                        .py(scale_px(4.0, ctx.ui_scale))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .bg(theme.bg_elevated)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_primary)
                                        .child("Open in Ink")
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            let id = open_id.clone();
                                            open_owner.update(cx, |ws, cx| {
                                                ws.open_resource_in_ink(&id, cx);
                                            });
                                        }),
                                )
                            },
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
                    theme.text_primary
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
        .filter(|d| {
            d.resource_identity.as_deref() == Some(res.identity.as_str())
                && (is_page_or_component || d.code != "UNUSED_RESOURCE")
        })
        .collect();

    let mut body = div()
        .id("atlas-inspector-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(scale_px(14.0, ctx.ui_scale))
        .pb(scale_px(36.0, ctx.ui_scale))
        .flex()
        .flex_col()
        .gap(scale_px(14.0, ctx.ui_scale));

    if !res_diags.is_empty() {
        body = body.child(
            div()
                .p(scale_px(10.0, ctx.ui_scale))
                .rounded(px(6.0))
                .bg(theme.status_warning_bg)
                .border_1()
                .border_color(theme.status_warning.opacity(0.35))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(res_diags.into_iter().take(6).map(|d| {
                    let is_missing_states = d.code == "MISSING_STATES";
                    let title = match d.code.as_str() {
                        "MISSING_STATES" => "Missing page states".to_string(),
                        other => {
                            let lower = other.replace('_', " ").to_ascii_lowercase();
                            let mut chars = lower.chars();
                            match chars.next() {
                                Some(first) => {
                                    format!("{}{}", first.to_ascii_uppercase(), chars.as_str())
                                }
                                None => "Warning".to_string(),
                            }
                        }
                    };
                    let patch_cb = std::rc::Rc::clone(&patch_resource);
                    let fix_id = identity.clone();
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            div().pt(px(2.0)).flex_shrink_0().child(render_icon(
                                IconKind::Alert,
                                scale_px(13.0, ctx.ui_scale),
                                theme.status_warning,
                            )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.status_warning)
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .child(d.message.clone()),
                                )
                                .when(
                                    is_missing_states && res.kind == "page" && ctx.can_edit,
                                    |col| {
                                        col.child(
                                            div().flex().pt(px(2.0)).child(
                                                div()
                                                    .id("insp-quickfix-default-state")
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .px(px(8.0))
                                                    .py(px(3.0))
                                                    .rounded(px(4.0))
                                                    .bg(theme.bg_elevated)
                                                    .border_1()
                                                    .border_color(theme.status_warning.opacity(0.5))
                                                    .cursor_pointer()
                                                    .text_size(scale_px(11.0, ctx.ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .hover(|s| s.bg(theme.bg_subtle))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        move |_, window, cx| {
                                                            patch_cb(
                                                                fix_id.clone(),
                                                                serde_json::json!({ "states": ["default"] }),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )
                                                    .child(render_icon(
                                                        IconKind::Plus,
                                                        scale_px(11.0, ctx.ui_scale),
                                                        theme.status_warning,
                                                    ))
                                                    .child("Add default state"),
                                            ),
                                        )
                                    },
                                ),
                        )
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
                    let composition_key = if res.value.get("children").is_some() {
                        "children"
                    } else {
                        "composition"
                    };
                    let children = res
                        .value
                        .get(composition_key)
                        .and_then(|v| v.as_array())
                        .map(|a| a.as_slice())
                        .unwrap_or(&[]);
                    let raw_states: Vec<serde_json::Value> = res
                        .value
                        .get("states")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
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

                    let field_row = |label: &'static str,
                                     field_key: &'static str,
                                     placeholder: &str,
                                     initial: &str,
                                     mono: bool| {
                        let value = div()
                            .flex_1()
                            .min_w_0()
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .when(ctx.can_edit, |el| el.hover(|s| s.bg(theme.bg_subtle)))
                            .when(mono, |el| {
                                el.font_family(crate::app::theme::mono_font_family())
                            })
                            .text_size(scale_px(11.5, ctx.ui_scale))
                            .text_color(theme.text_primary)
                            .child(in_place_text(
                                &identity,
                                field_key,
                                initial,
                                placeholder,
                                false,
                                &ctx,
                                theme,
                            ));
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(8.0, ctx.ui_scale))
                            .child(
                                div()
                                    .w(scale_px(94.0, ctx.ui_scale))
                                    .flex_shrink_0()
                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child(label),
                            )
                            .child(value)
                    };
                    let route_edit = res
                        .value
                        .get("route")
                        .and_then(|value| value.as_str())
                        .unwrap_or("");
                    let composition_key = if res.value.get("children").is_some() {
                        "children"
                    } else {
                        "composition"
                    };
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

                    let states_section = {
                        let state_rows: Vec<_> = raw_states
                            .iter()
                            .enumerate()
                            .map(|(idx, item)| {
                                let (st_name, st_summary) = match item {
                                    serde_json::Value::String(s) => (s.clone(), String::new()),
                                    serde_json::Value::Object(map) => {
                                        let id = map
                                            .get("id")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("state")
                                            .to_string();
                                        let name = map
                                            .get("name")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or(&id)
                                            .to_string();
                                        let summary = map
                                            .get("summary")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_string();
                                        (name, summary)
                                    }
                                    _ => (format!("State {}", idx + 1), String::new()),
                                };
                                let del_owner = ctx.owner.clone();
                                let del_id = identity.clone();
                                let mut next_after_del = raw_states.clone();
                                next_after_del.remove(idx);
                                let can_delete = ctx.can_edit && raw_states.len() > 1;
                                let edit_cb = std::rc::Rc::clone(&begin_inline_edit);
                                let edit_id = identity.clone();
                                let edit_initial = st_name.clone();
                                div()
                                    .id(SharedString::from(format!("insp-state-row-{idx}")))
                                    .w_full()
                                    .px(scale_px(8.0, ctx.ui_scale))
                                    .py(scale_px(6.0, ctx.ui_scale))
                                    .rounded(px(5.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .when(ctx.can_edit, |el| {
                                        el.hover(|s| s.border_color(theme.border_strong))
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child(in_place_text(
                                                        &identity,
                                                        &format!("state-name:{idx}"),
                                                        &st_name,
                                                        "State name",
                                                        false,
                                                        &ctx,
                                                        theme,
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .when(ctx.can_edit, |el| {
                                                        el.child(
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "insp-state-edit-{idx}"
                                                                )))
                                                                .p(px(3.0))
                                                                .rounded(px(3.0))
                                                                .cursor_pointer()
                                                                .hover(|s| s.bg(theme.bg_subtle))
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, window, cx| {
                                                                        cx.stop_propagation();
                                                                        edit_cb(
                                                                            edit_id.clone(),
                                                                            format!(
                                                                                "state-name:{idx}"
                                                                            ),
                                                                            edit_initial.clone(),
                                                                            false,
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )
                                                                .child(render_icon(
                                                                    IconKind::Edit,
                                                                    scale_px(11.0, ctx.ui_scale),
                                                                    theme.text_muted,
                                                                )),
                                                        )
                                                    })
                                                    .when(can_delete, |el| {
                                                        el.child(
                                                            div()
                                                                .id(SharedString::from(format!(
                                                                    "insp-state-del-{idx}"
                                                                )))
                                                                .p(px(3.0))
                                                                .rounded(px(3.0))
                                                                .cursor_pointer()
                                                                .hover(|s| {
                                                                    s.bg(theme
                                                                        .status_error
                                                                        .opacity(0.15))
                                                                })
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, _, cx| {
                                                                        cx.stop_propagation();
                                                                        del_owner.update(
                                                                            cx,
                                                                            |ws, cx| {
                                                                                ws.patch_resource(
                                                                                &del_id,
                                                                                serde_json::json!({
                                                                                    "states": next_after_del
                                                                                }),
                                                                                cx,
                                                                            );
                                                                            },
                                                                        );
                                                                    },
                                                                )
                                                                .child(render_icon(
                                                                    IconKind::Trash,
                                                                    scale_px(11.0, ctx.ui_scale),
                                                                    theme.text_muted,
                                                                )),
                                                        )
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .min_w_0()
                                            .text_size(scale_px(11.0, ctx.ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child(in_place_text(
                                                &identity,
                                                &format!("state-summary:{idx}"),
                                                &st_summary,
                                                "Add summary…",
                                                false,
                                                &ctx,
                                                theme,
                                            )),
                                    )
                            })
                            .collect();

                        let existing_ids: std::collections::HashSet<String> = raw_states
                            .iter()
                            .filter_map(|item| {
                                item.as_str().map(|s| s.to_ascii_lowercase()).or_else(|| {
                                    item.get("id")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_ascii_lowercase())
                                })
                            })
                            .collect();
                        let add_owner = ctx.owner.clone();
                        let add_id = identity.clone();
                        let mut next_added = raw_states.clone();
                        let mut n = raw_states.len() + 1;
                        let mut new_id = format!("state-{n}");
                        while existing_ids.contains(&new_id) {
                            n += 1;
                            new_id = format!("state-{n}");
                        }
                        next_added.push(serde_json::json!({
                            "id": new_id,
                            "name": format!("State {n}"),
                        }));

                        let preset_pills: Vec<_> = [
                            ("loading", "Loading"),
                            ("empty", "Empty"),
                            ("error", "Error"),
                        ]
                        .into_iter()
                        .filter(|(pid, _)| !existing_ids.contains(*pid))
                        .map(|(pid, pname)| {
                            let p_owner = ctx.owner.clone();
                            let p_res_id = identity.clone();
                            let mut next_preset = raw_states.clone();
                            next_preset.push(serde_json::json!({
                                "id": pid,
                                "name": pname,
                            }));
                            div()
                                .id(SharedString::from(format!("insp-state-preset-{pid}")))
                                .px(px(6.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.bg_subtle).border_color(theme.border_strong))
                                .text_size(scale_px(10.5, ctx.ui_scale))
                                .text_color(theme.text_muted)
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    cx.stop_propagation();
                                    p_owner.update(cx, |ws, cx| {
                                        ws.patch_resource(
                                            &p_res_id,
                                            serde_json::json!({ "states": next_preset }),
                                            cx,
                                        );
                                    });
                                })
                                .child(format!("+ {pname}"))
                        })
                        .collect();

                        let linked_state_pages: Vec<_> = ctx
                            .resources
                            .iter()
                            .filter(|other| {
                                other.kind == "page"
                                    && other.identity != res.identity
                                    && other
                                        .value
                                        .get("stateOf")
                                        .and_then(|v| v.get("page"))
                                        .and_then(|v| v.as_str())
                                        == Some(res.identity.as_str())
                            })
                            .map(|child| {
                                let child_id = child.identity.clone();
                                let child_name = child.name.clone();
                                let trigger = child
                                    .value
                                    .get("stateOf")
                                    .and_then(|v| v.get("trigger"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("action");
                                let trig_label = if trigger == "api" { "API" } else { "Click" };
                                let cond = child
                                    .value
                                    .get("stateOf")
                                    .and_then(|v| v.get("label"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let nav_cb = std::rc::Rc::clone(&navigate);
                                div()
                                    .id(SharedString::from(format!(
                                        "insp-child-state-page-{}",
                                        child.id
                                    )))
                                    .w_full()
                                    .px(scale_px(8.0, ctx.ui_scale))
                                    .py(scale_px(6.0, ctx.ui_scale))
                                    .rounded(px(5.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(theme.accent.opacity(0.35))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme.bg_subtle).border_color(theme.accent))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                        nav_cb(child_id.clone(), window, cx);
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.0))
                                            .child(
                                                div()
                                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(theme.text_primary)
                                                    .child(child_name),
                                            )
                                            .when(!cond.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .text_size(scale_px(10.5, ctx.ui_scale))
                                                        .text_color(theme.text_muted)
                                                        .child(cond),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .rounded(px(3.0))
                                            .bg(theme.bg_elevated)
                                            .font_family(crate::app::theme::mono_font_family())
                                            .text_size(scale_px(9.5, ctx.ui_scale))
                                            .text_color(theme.accent_hover)
                                            .child(trig_label),
                                    )
                            })
                            .collect();
                        let total_states = raw_states.len() + linked_state_pages.len();

                        div()
                            .py(scale_px(10.0, ctx.ui_scale))
                            .border_b_1()
                            .border_color(theme.border_subtle)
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
                                            .child(format!("STATES ({total_states})")),
                                    )
                                    .when(ctx.can_edit, |row| {
                                        row.child(
                                            div()
                                                .id("insp-add-state-btn")
                                                .px(px(7.0))
                                                .py(px(3.0))
                                                .rounded(px(4.0))
                                                .bg(theme.bg_subtle)
                                                .border_1()
                                                .border_color(theme.border_subtle)
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    s.bg(theme.bg_elevated)
                                                        .border_color(theme.border_strong)
                                                })
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .text_size(scale_px(10.5, ctx.ui_scale))
                                                .text_color(theme.text_primary)
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        add_owner.update(cx, |ws, cx| {
                                                            ws.patch_resource(
                                                                &add_id,
                                                                serde_json::json!({
                                                                    "states": next_added
                                                                }),
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                                .child(render_icon(
                                                    IconKind::Plus,
                                                    scale_px(10.5, ctx.ui_scale),
                                                    theme.text_secondary,
                                                ))
                                                .child("Add state"),
                                        )
                                    }),
                            )
                            .when(total_states == 0, |card| {
                                card.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No states defined."),
                                )
                            })
                            .children(linked_state_pages)
                            .children(state_rows)
                            .when(ctx.can_edit && !preset_pills.is_empty(), |card| {
                                card.child(
                                    div()
                                        .pt(px(2.0))
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(5.0))
                                        .children(preset_pills),
                                )
                            })
                    };

                    let page_state_section = {
                        let state_of = res.value.get("stateOf").and_then(|v| v.as_object());
                        let parent_id = state_of
                            .and_then(|obj| obj.get("page"))
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(str::to_string);
                        let trigger = state_of
                            .and_then(|obj| obj.get("trigger"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("action")
                            .to_string();
                        let state_label = state_of
                            .and_then(|obj| obj.get("label"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let state_component = state_of
                            .and_then(|obj| obj.get("component"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string);
                        let state_element_id = state_of
                            .and_then(|obj| obj.get("elementId"))
                            .and_then(|v| v.as_str())
                            .map(str::to_string);

                        let parent_name = parent_id.as_ref().map(|pid| {
                            ctx.resources
                                .iter()
                                .find(|r| r.identity == *pid)
                                .map(|r| r.name.clone())
                                .unwrap_or_else(|| pid.clone())
                        });
                        let dropdown_label = match &parent_name {
                            Some(name) => format!("State of {name}"),
                            None => "Standalone (none)".to_string(),
                        };

                        let toggle_owner = ctx.owner.clone();
                        let picker_open = ctx.parent_page_picker_open && ctx.can_edit;
                        let candidate_pages: Vec<_> = if picker_open {
                            ctx.resources
                                .iter()
                                .filter(|other| {
                                    other.kind == "page"
                                        && other.identity != res.identity
                                        && other
                                            .value
                                            .get("stateOf")
                                            .and_then(|v| v.get("page"))
                                            .and_then(|v| v.as_str())
                                            .is_none()
                                })
                                .map(|parent| {
                                    let p_owner = ctx.owner.clone();
                                    let p_id = identity.clone();
                                    let target_parent = parent.identity.clone();
                                    let target_name = parent.name.clone();
                                    let is_selected =
                                        parent_id.as_deref() == Some(parent.identity.as_str());
                                    div()
                                        .id(SharedString::from(format!(
                                            "insp-parent-opt-{}",
                                            parent.id
                                        )))
                                        .w_full()
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .rounded(px(4.0))
                                        .when(is_selected, |el| el.bg(theme.bg_elevated))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            p_owner.update(cx, |ws, cx| {
                                                ws.parent_page_picker_open = false;
                                                ws.patch_resource(
                                                    &p_id,
                                                    serde_json::json!({
                                                        "stateOf": {
                                                            "page": target_parent,
                                                            "trigger": "action"
                                                        }
                                                    }),
                                                    cx,
                                                );
                                            });
                                        })
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(scale_px(11.5, ctx.ui_scale))
                                                .text_color(if is_selected {
                                                    theme.accent_hover
                                                } else {
                                                    theme.text_primary
                                                })
                                                .child(target_name),
                                        )
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };

                        let detach_owner = ctx.owner.clone();
                        let detach_id = identity.clone();
                        let detach_btn_owner = ctx.owner.clone();
                        let detach_btn_id = identity.clone();
                        let is_standalone = parent_id.is_none();

                        let mut card = section_card("Parent Page", theme, ctx.ui_scale).child(
                            div()
                                .relative()
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(scale_px(6.0, ctx.ui_scale))
                                .child(
                                    div()
                                        .w(scale_px(88.0, ctx.ui_scale))
                                        .flex_shrink_0()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("Parent"),
                                )
                                .child(
                                    div()
                                        .id("insp-parent-page-dropdown")
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .rounded(px(5.0))
                                        .bg(theme.bg_canvas)
                                        .border_1()
                                        .border_color(if picker_open {
                                            theme.accent
                                        } else {
                                            theme.border_subtle
                                        })
                                        .when(ctx.can_edit, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| s.border_color(theme.border_strong))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        toggle_owner.update(cx, |ws, cx| {
                                                            ws.trigger_picker_open = false;
                                                            ws.parent_page_picker_open =
                                                                !ws.parent_page_picker_open;
                                                            cx.notify();
                                                        });
                                                    },
                                                )
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(scale_px(11.5, ctx.ui_scale))
                                                .text_color(if is_standalone {
                                                    theme.text_secondary
                                                } else {
                                                    theme.accent_hover
                                                })
                                                .child(dropdown_label),
                                        )
                                        .when(ctx.can_edit, |el| {
                                            el.child(render_icon(
                                                IconKind::ChevronDown,
                                                scale_px(11.0, ctx.ui_scale),
                                                theme.text_muted,
                                            ))
                                        }),
                                )
                                .when_some(parent_id.clone(), |row, jump_parent| {
                                    let nav_cb = std::rc::Rc::clone(&navigate);
                                    row.child(
                                        div()
                                            .id("insp-stateof-parent-jump")
                                            .p(px(5.0))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_subtle)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(theme.bg_elevated)
                                                    .border_color(theme.border_strong)
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                move |_, window, cx| {
                                                    cx.stop_propagation();
                                                    nav_cb(jump_parent.clone(), window, cx);
                                                },
                                            )
                                            .child(render_icon(
                                                IconKind::ChevronRight,
                                                scale_px(11.0, ctx.ui_scale),
                                                theme.text_secondary,
                                            )),
                                    )
                                    .when(ctx.can_edit, |row| {
                                        row.child(
                                            div()
                                                .id("insp-stateof-detach")
                                                .px(px(6.0))
                                                .py(px(4.0))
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
                                                .gap(px(3.0))
                                                .text_size(scale_px(10.5, ctx.ui_scale))
                                                .text_color(theme.text_secondary)
                                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                    cx.stop_propagation();
                                                    detach_btn_owner.update(cx, |ws, cx| {
                                                        ws.parent_page_picker_open = false;
                                                        ws.trigger_picker_open = false;
                                                        ws.patch_resource(
                                                            &detach_btn_id,
                                                            serde_json::json!({
                                                                "stateOf": serde_json::Value::Null
                                                            }),
                                                            cx,
                                                        );
                                                    });
                                                })
                                                .child(render_icon(
                                                    IconKind::Close,
                                                    scale_px(10.0, ctx.ui_scale),
                                                    theme.text_muted,
                                                ))
                                                .child("Detach"),
                                        )
                                    })
                                })
                                .when(picker_open, |row| {
                                    row.child(
                                        gpui::deferred(
                                            div()
                                                .id("insp-parent-page-popover")
                                                .absolute()
                                                .top_full()
                                                .left(scale_px(96.0, ctx.ui_scale))
                                                .right_0()
                                                .mt(px(4.0))
                                                .max_h(px(220.0))
                                                .overflow_y_scroll()
                                                .p(px(4.0))
                                                .rounded(px(6.0))
                                                .bg(theme.bg_surface)
                                                .border_1()
                                                .border_color(theme.border_strong)
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .child(
                                                    div()
                                                        .id("insp-parent-opt-none")
                                                        .w_full()
                                                        .px(px(8.0))
                                                        .py(px(5.0))
                                                        .rounded(px(4.0))
                                                        .when(is_standalone, |el| {
                                                            el.bg(theme.bg_elevated)
                                                        })
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(theme.bg_subtle))
                                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                                        .text_color(if is_standalone {
                                                            theme.text_primary
                                                        } else {
                                                            theme.text_muted
                                                        })
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, _, cx| {
                                                                cx.stop_propagation();
                                                                detach_owner.update(cx, |ws, cx| {
                                                                    ws.parent_page_picker_open =
                                                                        false;
                                                                    if !is_standalone {
                                                                        ws.patch_resource(
                                                                            &detach_id,
                                                                            serde_json::json!({
                                                                                "stateOf": serde_json::Value::Null
                                                                            }),
                                                                            cx,
                                                                        );
                                                                    } else {
                                                                        cx.notify();
                                                                    }
                                                                });
                                                            },
                                                        )
                                                        .child("Standalone (none)"),
                                                )
                                                .children(candidate_pages),
                                        )
                                        .with_priority(20),
                                    )
                                }),
                        );

                        if let Some(parent) = parent_id {
                            let is_api = trigger == "api";
                            let trig_btn =
                                |id_suffix: &str,
                                 label: &'static str,
                                 kind_val: &'static str,
                                 active: bool| {
                                    let t_owner = ctx.owner.clone();
                                    let t_id = identity.clone();
                                    let t_parent = parent.clone();
                                    let t_label = state_label.clone();
                                    div()
                                        .id(SharedString::from(format!(
                                            "insp-stateof-trig-{id_suffix}"
                                        )))
                                        .flex_1()
                                        .py(px(4.0))
                                        .px(px(8.0))
                                        .rounded(px(4.0))
                                        .when(active, |el| el.bg(theme.bg_elevated))
                                        .when(ctx.can_edit, |el| {
                                            el.cursor_pointer()
                                                .hover(|s| s.bg(theme.bg_subtle))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    move |_, _, cx| {
                                                        cx.stop_propagation();
                                                        let mut obj = serde_json::Map::new();
                                                        obj.insert(
                                                            "page".into(),
                                                            serde_json::json!(t_parent),
                                                        );
                                                        obj.insert(
                                                            "trigger".into(),
                                                            serde_json::json!(kind_val),
                                                        );
                                                        if !t_label.trim().is_empty() {
                                                            obj.insert(
                                                                "label".into(),
                                                                serde_json::json!(t_label),
                                                            );
                                                        }
                                                        t_owner.update(cx, |ws, cx| {
                                                            ws.patch_resource(
                                                                &t_id,
                                                                serde_json::json!({ "stateOf": obj }),
                                                                cx,
                                                            );
                                                        });
                                                    },
                                                )
                                        })
                                        .flex()
                                        .justify_center()
                                        .text_size(scale_px(11.0, ctx.ui_scale))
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
                                        .child(label)
                                };
                            let api_presets: Vec<_> = if is_api && ctx.can_edit {
                                ["Logged in", "Logged out", "Loading", "Error"]
                                    .into_iter()
                                    .map(|preset| {
                                        let p_owner = ctx.owner.clone();
                                        let p_id = identity.clone();
                                        let p_parent = parent.clone();
                                        let is_active =
                                            state_label.trim().eq_ignore_ascii_case(preset);
                                        div()
                                            .id(SharedString::from(format!(
                                                "insp-stateof-api-{preset}"
                                            )))
                                            .px(px(7.0))
                                            .py(px(3.0))
                                            .rounded(px(4.0))
                                            .bg(if is_active {
                                                theme.accent.opacity(0.16)
                                            } else {
                                                theme.bg_canvas
                                            })
                                            .border_1()
                                            .border_color(if is_active {
                                                theme.accent
                                            } else {
                                                theme.border_subtle
                                            })
                                            .cursor_pointer()
                                            .hover(|s| {
                                                s.bg(if is_active {
                                                    theme.accent.opacity(0.22)
                                                } else {
                                                    theme.bg_subtle
                                                })
                                                .border_color(if is_active {
                                                    theme.accent
                                                } else {
                                                    theme.border_strong
                                                })
                                            })
                                            .text_size(scale_px(10.0, ctx.ui_scale))
                                            .font_weight(if is_active {
                                                gpui::FontWeight::MEDIUM
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if is_active {
                                                theme.accent_hover
                                            } else {
                                                theme.text_muted
                                            })
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                cx.stop_propagation();
                                                let mut obj = serde_json::Map::new();
                                                obj.insert(
                                                    "page".into(),
                                                    serde_json::json!(p_parent),
                                                );
                                                obj.insert(
                                                    "trigger".into(),
                                                    serde_json::json!("api"),
                                                );
                                                if !is_active {
                                                    obj.insert(
                                                        "label".into(),
                                                        serde_json::json!(preset),
                                                    );
                                                }
                                                p_owner.update(cx, |ws, cx| {
                                                    ws.patch_resource(
                                                        &p_id,
                                                        serde_json::json!({ "stateOf": obj }),
                                                        cx,
                                                    );
                                                });
                                            })
                                            .child(preset)
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            let parent_elements: Vec<ParentTriggerComponent> = if !is_api {
                                ctx.resources
                                    .iter()
                                    .find(|r| r.identity == parent)
                                    .map(|p| collect_parent_trigger_elements(p, ctx.resources))
                                    .unwrap_or_default()
                            } else {
                                Vec::new()
                            };
                            let has_trigger_suggestions =
                                !is_api && ctx.can_edit && !parent_elements.is_empty();
                            let trigger_dropdown_open =
                                has_trigger_suggestions && ctx.trigger_picker_open;
                            let label_editing = ctx.inline_target.as_ref().is_some_and(
                                |(target_id, target_field)| {
                                    target_id == &identity && target_field == "state-of-label"
                                },
                            );
                            let trig_toggle_owner = ctx.owner.clone();
                            let normalized_state_label = state_label
                                .trim()
                                .strip_prefix("Click '")
                                .and_then(|s| s.strip_suffix('\''))
                                .unwrap_or(state_label.trim());
                            let selected_component_label = parent_elements
                                .iter()
                                .find(|el| {
                                    (state_element_id.is_some()
                                        && el.element_id == state_element_id)
                                        || (state_component.is_some()
                                            && el.component_identity == state_component)
                                        || (!normalized_state_label.is_empty()
                                            && el.name.eq_ignore_ascii_case(normalized_state_label))
                                })
                                .map(|el| el.name.clone())
                                .or_else(|| {
                                    (!normalized_state_label.is_empty())
                                        .then(|| normalized_state_label.to_string())
                                });
                            let trigger_suggestion_rows: Vec<_> = if trigger_dropdown_open {
                                parent_elements
                                    .iter()
                                    .enumerate()
                                    .map(|(idx, el)| {
                                        let s_owner = ctx.owner.clone();
                                        let s_id = identity.clone();
                                        let s_parent = parent.clone();
                                        let el_name = el.name.clone();
                                        let el_comp = el.component_identity.clone();
                                        let el_id = el.element_id.clone();
                                        let is_selected = (state_element_id.is_some()
                                            && el.element_id == state_element_id)
                                            || (state_component.is_some()
                                                && el.component_identity == state_component)
                                            || (!normalized_state_label.is_empty()
                                                && el
                                                    .name
                                                    .eq_ignore_ascii_case(normalized_state_label));
                                        let display_name = el.name.clone();
                                        let display_kind = el.kind_label.clone();
                                        div()
                                            .id(SharedString::from(format!(
                                                "insp-trigger-suggest-{idx}"
                                            )))
                                            .w_full()
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(4.0))
                                            .when(is_selected, |el| el.bg(theme.bg_elevated))
                                            .cursor_pointer()
                                            .hover(|s| s.bg(theme.bg_subtle))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                cx.stop_propagation();
                                                let mut obj = serde_json::Map::new();
                                                obj.insert(
                                                    "page".into(),
                                                    serde_json::json!(s_parent),
                                                );
                                                obj.insert(
                                                    "trigger".into(),
                                                    serde_json::json!("action"),
                                                );
                                                obj.insert(
                                                    "label".into(),
                                                    serde_json::json!(el_name),
                                                );
                                                if let Some(comp) = &el_comp {
                                                    obj.insert(
                                                        "component".into(),
                                                        serde_json::json!(comp),
                                                    );
                                                }
                                                if let Some(eid) = &el_id {
                                                    obj.insert(
                                                        "elementId".into(),
                                                        serde_json::json!(eid),
                                                    );
                                                }
                                                s_owner.update(cx, |ws, cx| {
                                                    ws.trigger_picker_open = false;
                                                    ws.patch_resource(
                                                        &s_id,
                                                        serde_json::json!({ "stateOf": obj }),
                                                        cx,
                                                    );
                                                });
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                                    .text_color(if is_selected {
                                                        theme.accent_hover
                                                    } else {
                                                        theme.text_primary
                                                    })
                                                    .child(display_name),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .px(px(4.0))
                                                    .py(px(1.0))
                                                    .rounded(px(3.0))
                                                    .bg(theme.bg_subtle)
                                                    .text_size(scale_px(9.5, ctx.ui_scale))
                                                    .text_color(theme.text_muted)
                                                    .child(display_kind),
                                            )
                                    })
                                    .collect()
                            } else {
                                Vec::new()
                            };
                            let trigger_row = if is_api {
                                div()
                                    .relative()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ctx.ui_scale))
                                    .child(
                                        div()
                                            .w(scale_px(88.0, ctx.ui_scale))
                                            .flex_shrink_0()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("Condition"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(5.0))
                                            .bg(theme.bg_canvas)
                                            .border_1()
                                            .border_color(if label_editing {
                                                theme.accent
                                            } else {
                                                theme.border_subtle
                                            })
                                            .when(ctx.can_edit && !label_editing, |el| {
                                                el.hover(|s| s.border_color(theme.border_strong))
                                            })
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(in_place_text(
                                                &identity,
                                                "state-of-label",
                                                &state_label,
                                                "e.g. Logged out / 401",
                                                false,
                                                &ctx,
                                                theme,
                                            )),
                                    )
                            } else {
                                let clear_owner = ctx.owner.clone();
                                let clear_id = identity.clone();
                                let clear_parent = parent.clone();
                                let parent_header = parent_name
                                    .as_deref()
                                    .map(|n| format!("Components on {n}"))
                                    .unwrap_or_else(|| "Components on parent page".to_string());
                                let picker_text = match &selected_component_label {
                                    Some(name) => name.clone(),
                                    None if parent_elements.is_empty() => {
                                        "No components on parent".to_string()
                                    }
                                    None => "Select component…".to_string(),
                                };
                                div()
                                    .relative()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(scale_px(8.0, ctx.ui_scale))
                                    .child(
                                        div()
                                            .w(scale_px(88.0, ctx.ui_scale))
                                            .flex_shrink_0()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("Component"),
                                    )
                                    .child(
                                        div()
                                            .id("insp-trigger-suggest-toggle")
                                            .flex_1()
                                            .min_w_0()
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(5.0))
                                            .bg(theme.bg_canvas)
                                            .border_1()
                                            .border_color(if trigger_dropdown_open {
                                                theme.accent
                                            } else {
                                                theme.border_subtle
                                            })
                                            .when(has_trigger_suggestions, |el| {
                                                el.cursor_pointer()
                                                    .hover(|s| s.border_color(theme.border_strong))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        move |_, _, cx| {
                                                            cx.stop_propagation();
                                                            trig_toggle_owner.update(
                                                                cx,
                                                                |ws, cx| {
                                                                    ws.parent_page_picker_open =
                                                                        false;
                                                                    ws.trigger_picker_open =
                                                                        !ws.trigger_picker_open;
                                                                    cx.notify();
                                                                },
                                                            );
                                                        },
                                                    )
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(4.0))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                                    .text_color(if selected_component_label.is_some()
                                                    {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_muted
                                                    })
                                                    .child(picker_text),
                                            )
                                            .when(has_trigger_suggestions, |box_el| {
                                                box_el.child(render_icon(
                                                    IconKind::ChevronDown,
                                                    scale_px(11.0, ctx.ui_scale),
                                                    theme.text_muted,
                                                ))
                                            }),
                                    )
                                    .when(trigger_dropdown_open, |row| {
                                        row.child(
                                            gpui::deferred(
                                                div()
                                                    .id("insp-trigger-suggest-popover")
                                                    .absolute()
                                                    .top_full()
                                                    .left(scale_px(96.0, ctx.ui_scale))
                                                    .right_0()
                                                    .mt(px(4.0))
                                                    .max_h(px(220.0))
                                                    .overflow_y_scroll()
                                                    .p(px(4.0))
                                                    .rounded(px(6.0))
                                                    .bg(theme.bg_surface)
                                                    .border_1()
                                                    .border_color(theme.border_strong)
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        |_, _, cx| {
                                                            cx.stop_propagation();
                                                        },
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(6.0))
                                                            .py(px(2.0))
                                                            .text_size(scale_px(9.5, ctx.ui_scale))
                                                            .text_color(theme.text_muted)
                                                            .child(parent_header),
                                                    )
                                                    .when(selected_component_label.is_some(), |pop| {
                                                        pop.child(
                                                            div()
                                                                .id("insp-trigger-suggest-clear")
                                                                .w_full()
                                                                .px(px(8.0))
                                                                .py(px(4.0))
                                                                .rounded(px(4.0))
                                                                .cursor_pointer()
                                                                .hover(|s| s.bg(theme.bg_subtle))
                                                                .text_size(scale_px(
                                                                    11.0,
                                                                    ctx.ui_scale,
                                                                ))
                                                                .text_color(theme.text_muted)
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, _, cx| {
                                                                        cx.stop_propagation();
                                                                        clear_owner.update(
                                                                            cx,
                                                                            |ws, cx| {
                                                                                ws.trigger_picker_open = false;
                                                                                ws.patch_resource(
                                                                                    &clear_id,
                                                                                    serde_json::json!({
                                                                                        "stateOf": {
                                                                                            "page": clear_parent,
                                                                                            "trigger": "action"
                                                                                        }
                                                                                    }),
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        );
                                                                    },
                                                                )
                                                                .child("None"),
                                                        )
                                                    })
                                                    .children(trigger_suggestion_rows),
                                            )
                                            .with_priority(20),
                                        )
                                    })
                            };
                            card = card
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
                                        .child(trig_btn(
                                            "action",
                                            "Button click",
                                            "action",
                                            !is_api,
                                        ))
                                        .child(trig_btn("api", "App / API", "api", is_api)),
                                )
                                .child(trigger_row)
                                .when(!api_presets.is_empty(), |c| {
                                    c.child(
                                        div().flex().flex_wrap().gap(px(4.0)).children(api_presets),
                                    )
                                });
                        }
                        card
                    };

                    let access_row = {
                        let access_open = ctx.access_picker_open && ctx.can_edit;
                        let toggle_owner = ctx.owner.clone();
                        let access_options = [
                            ("public", "Public"),
                            ("authenticated", "Authenticated"),
                            ("private", "Private"),
                            ("admin", "Admin"),
                            ("guest", "Guest"),
                        ];
                        let current_label = access_options
                            .iter()
                            .find(|(val, _)| val.eq_ignore_ascii_case(access))
                            .map(|(_, lbl)| (*lbl).to_string())
                            .unwrap_or_else(|| access.to_string());
                        let option_rows: Vec<_> = if access_open {
                            access_options
                                .into_iter()
                                .map(|(val, lbl)| {
                                    let a_owner = ctx.owner.clone();
                                    let a_id = identity.clone();
                                    let is_selected = access.eq_ignore_ascii_case(val);
                                    div()
                                        .id(SharedString::from(format!("insp-access-opt-{val}")))
                                        .w_full()
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .rounded(px(4.0))
                                        .when(is_selected, |el| el.bg(theme.bg_elevated))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(theme.bg_subtle))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            a_owner.update(cx, |ws, cx| {
                                                ws.access_picker_open = false;
                                                ws.patch_resource(
                                                    &a_id,
                                                    serde_json::json!({ "access": val }),
                                                    cx,
                                                );
                                            });
                                        })
                                        .child(
                                            div()
                                                .text_size(scale_px(11.5, ctx.ui_scale))
                                                .text_color(if is_selected {
                                                    theme.accent_hover
                                                } else {
                                                    theme.text_primary
                                                })
                                                .child(lbl),
                                        )
                                        .child(
                                            div()
                                                .font_family(crate::app::theme::mono_font_family())
                                                .text_size(scale_px(9.5, ctx.ui_scale))
                                                .text_color(theme.text_muted)
                                                .child(val),
                                        )
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        div()
                            .relative()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(scale_px(8.0, ctx.ui_scale))
                            .child(
                                div()
                                    .w(scale_px(94.0, ctx.ui_scale))
                                    .flex_shrink_0()
                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                    .text_color(theme.text_secondary)
                                    .child("Access"),
                            )
                            .child(
                                div()
                                    .id("insp-access-dropdown")
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(8.0))
                                    .py(px(5.0))
                                    .rounded(px(5.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(if access_open {
                                        theme.accent
                                    } else {
                                        theme.border_subtle
                                    })
                                    .when(ctx.can_edit, |el| {
                                        el.cursor_pointer()
                                            .hover(|s| s.border_color(theme.border_strong))
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                cx.stop_propagation();
                                                toggle_owner.update(cx, |ws, cx| {
                                                    ws.parent_page_picker_open = false;
                                                    ws.trigger_picker_open = false;
                                                    ws.access_picker_open = !ws.access_picker_open;
                                                    cx.notify();
                                                });
                                            })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_primary)
                                            .child(current_label),
                                    )
                                    .when(ctx.can_edit, |el| {
                                        el.child(render_icon(
                                            IconKind::ChevronDown,
                                            scale_px(11.0, ctx.ui_scale),
                                            theme.text_muted,
                                        ))
                                    }),
                            )
                            .when(access_open, |row| {
                                row.child(
                                    gpui::deferred(
                                        div()
                                            .id("insp-access-popover")
                                            .absolute()
                                            .top_full()
                                            .left(scale_px(102.0, ctx.ui_scale))
                                            .right_0()
                                            .mt(px(4.0))
                                            .p(px(4.0))
                                            .rounded(px(6.0))
                                            .bg(theme.bg_surface)
                                            .border_1()
                                            .border_color(theme.border_strong)
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                cx.stop_propagation();
                                            })
                                            .children(option_rows),
                                    )
                                    .with_priority(20),
                                )
                            })
                    };

                    let route_free =
                        crate::atlas::page_editor::is_route_free_presentation(presentation);
                    let route_hint =
                        crate::atlas::page_editor::page_presentation_route_hint(presentation);
                    let page_type_pills: Vec<_> = crate::atlas::page_editor::PAGE_TYPE_OPTIONS
                        .iter()
                        .copied()
                        .map(|(ty, label)| {
                            let active = presentation == ty;
                            let pt_owner = ctx.owner.clone();
                            let pt_id = identity.clone();
                            let has_route = !route.trim().is_empty();
                            div()
                                .id(SharedString::from(format!("insp-page-type-{ty}")))
                                .px(px(7.0))
                                .py(px(3.0))
                                .rounded(px(4.0))
                                .bg(if active {
                                    theme.accent.opacity(0.16)
                                } else {
                                    theme.bg_canvas
                                })
                                .border_1()
                                .border_color(if active {
                                    theme.accent
                                } else {
                                    theme.border_subtle
                                })
                                .when(ctx.can_edit, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| {
                                            s.bg(if active {
                                                theme.accent.opacity(0.22)
                                            } else {
                                                theme.bg_subtle
                                            })
                                            .border_color(if active {
                                                theme.accent
                                            } else {
                                                theme.border_strong
                                            })
                                        })
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            cx.stop_propagation();
                                            let mut patch = serde_json::Map::new();
                                            patch.insert(
                                                "presentation".into(),
                                                serde_json::json!(ty),
                                            );
                                            if crate::atlas::page_editor::is_route_free_presentation(
                                                ty,
                                            ) {
                                                patch.insert(
                                                    "route".into(),
                                                    serde_json::Value::Null,
                                                );
                                            } else if ty == "not-found" && !has_route {
                                                patch.insert(
                                                    "route".into(),
                                                    serde_json::json!("/*"),
                                                );
                                            }
                                            pt_owner.update(cx, |ws, cx| {
                                                ws.patch_resource(
                                                    &pt_id,
                                                    serde_json::Value::Object(patch),
                                                    cx,
                                                );
                                            });
                                        })
                                })
                                .text_size(scale_px(10.0, ctx.ui_scale))
                                .font_weight(if active {
                                    gpui::FontWeight::MEDIUM
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if active {
                                    theme.accent_hover
                                } else {
                                    theme.text_muted
                                })
                                .child(label)
                        })
                        .collect();

                    let route_section = section_card("Route & Access", theme, ctx.ui_scale)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .child("Page Type"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(4.0))
                                        .children(page_type_pills),
                                ),
                        )
                        .when(!route_free, |card| {
                            card.child(field_row("Route", "route", route, route_edit, true))
                        })
                        .child(
                            div()
                                .text_size(scale_px(10.0, ctx.ui_scale))
                                .text_color(theme.text_muted)
                                .child(route_hint),
                        )
                        .child(access_row);

                    body = body
                        .child(route_section)
                        .child(page_state_section)
                        .child(states_section)
                        .child(
                            section_card("Notes", theme, ctx.ui_scale).child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .px(px(6.0))
                                    .py(px(4.0))
                                    .rounded(px(4.0))
                                    .when(ctx.can_edit, |el| el.hover(|s| s.bg(theme.bg_subtle)))
                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(in_place_text(
                                        &identity,
                                        "purpose",
                                        purpose,
                                        "Add notes…",
                                        true,
                                        &ctx,
                                        theme,
                                    )),
                            ),
                        )
                        .child({
                            div()
                                .py(scale_px(10.0, ctx.ui_scale))
                                .border_b_1()
                                .border_color(theme.border_subtle)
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
                                        ),
                                )
                            .when(children.is_empty(), |c| {
                                c.child(
                                    div()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child("No top-level elements."),
                                )
                            })
                            .children(children.iter().enumerate().map(|(index, node)| {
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
                                let drag = CompositionDrag {
                                    vault_handle: ctx.vault_handle.to_string(),
                                    identity: res.identity.clone(),
                                    fingerprint: res.fingerprint.clone(),
                                    field: composition_key,
                                    index,
                                    label: label.to_string(),
                                };
                                let target = drag.clone();
                                let owner = ctx.owner.clone();
                                let drop_highlight = theme.accent_subtle;
                                div()
                                    .id(SharedString::from(format!("comp-row-{index}")))
                                    .when(ctx.can_edit, |row| row
                                        .drag_over::<CompositionDrag>(move |style, drag, _, _| {
                                            if drag.vault_handle == target.vault_handle && drag.identity == target.identity && drag.index != index {
                                                style.bg(drop_highlight)
                                            } else { style }
                                        })
                                        .on_drop::<CompositionDrag>({
                                            let target_identity = res.identity.clone();
                                            let target_handle = ctx.vault_handle.to_string();
                                            let target_fingerprint = res.fingerprint.clone();
                                            move |drag, _, cx| {
                                                if drag.identity == target_identity && drag.vault_handle == target_handle && drag.fingerprint == target_fingerprint {
                                                    owner.update(cx, |ws, cx| ws.move_inspector_composition_row(
                                                        &drag.vault_handle, &drag.identity, &drag.fingerprint, drag.field, drag.index, index, cx
                                                    ));
                                                }
                                            }
                                        }))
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
                                                    .id(SharedString::from(format!("composition-drag-{index}")))
                                                    .when(ctx.can_edit, |handle| handle.cursor(gpui::CursorStyle::OpenHand).on_drag(drag, |drag, _, _, cx| {
                                                        cx.new(|_| CompositionDragPreview(drag.label.clone()))
                                                    }))
                                                    .text_size(px(11.0))
                                                    .text_color(theme.text_muted.opacity(0.45))
                                                    .group_hover(
                                                        SharedString::from(format!("comp-row-{index}")),
                                                        |s| s.text_color(theme.text_primary),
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
                                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                                    .text_color(theme.text_primary)
                                                    .child(if ctx.can_edit {
                                                        ResourceLabel {
                                                            owner: ctx.owner.clone(),
                                                            identity: res.identity.clone(),
                                                            field: format!(
                                                                "{composition_key}:{index}:name"
                                                            ),
                                                            value: label.to_string(),
                                                            placeholder: "Element name".into(),
                                                            rail: false,
                                                            multiline: false,
                                                        }
                                                        .into_any_element()
                                                    } else {
                                                        div()
                                                            .whitespace_nowrap()
                                                            .text_ellipsis()
                                                            .child(label.to_string())
                                                            .into_any_element()
                                                    }),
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
                                                callback(id.clone(), serde_json::json!({(composition_key): next.clone()}), window, cx);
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
                                        let mut added_counts: std::collections::HashMap<&str, usize> =
                                            std::collections::HashMap::new();
                                        for node in children {
                                            if let Some(cid) = node
                                                .get("component")
                                                .and_then(|v| v.get("id"))
                                                .and_then(|v| v.as_str())
                                            {
                                                *added_counts.entry(cid).or_insert(0) += 1;
                                            }
                                        }
                                        wrap.child(
                                            gpui::deferred(
                                                div()
                                                    .id("inspector-component-popover")
                                                    .occlude()
                                                    .absolute()
                                                    .top_full()
                                                    .left_0()
                                                    .right_0()
                                                    .mt(px(4.0))
                                                    .max_h(px(260.0))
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
                                                                let existing_count = added_counts
                                                                    .get(component.id.as_str())
                                                                    .copied()
                                                                    .unwrap_or(0);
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
                                                                    .justify_between()
                                                                    .gap(px(6.0))
                                                                    .hover(|s| {
                                                                        s.bg(theme.bg_subtle)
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
                                                                    .child(
                                                                        div()
                                                                            .flex_1()
                                                                            .min_w_0()
                                                                            .flex()
                                                                            .items_center()
                                                                            .gap(px(6.0))
                                                                            .child(render_icon(
                                                                                IconKind::Component,
                                                                                px(13.0),
                                                                                theme.text_muted,
                                                                            ))
                                                                            .child(component.name.clone()),
                                                                    )
                                                                    .when(existing_count > 0, |row| {
                                                                        row.child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .flex()
                                                                                .items_center()
                                                                                .gap(px(3.0))
                                                                                .px(px(5.0))
                                                                                .py(px(1.0))
                                                                                .rounded(px(3.0))
                                                                                .bg(theme.bg_surface)
                                                                                .text_size(scale_px(
                                                                                    9.5,
                                                                                    ctx.ui_scale,
                                                                                ))
                                                                                .text_color(
                                                                                    theme.text_muted,
                                                                                )
                                                                                .child(render_icon(
                                                                                    IconKind::Check,
                                                                                    scale_px(
                                                                                        9.5,
                                                                                        ctx.ui_scale,
                                                                                    ),
                                                                                    theme.text_muted,
                                                                                ))
                                                                                .child(if existing_count > 1 {
                                                                                    format!("×{existing_count}")
                                                                                } else {
                                                                                    "Added".to_string()
                                                                                }),
                                                                        )
                                                                    })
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
                                                                        s.bg(theme.bg_subtle)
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
                                                            .py(px(5.0))
                                                            .rounded(px(4.0))
                                                            .cursor_pointer()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(6.0))
                                                            .text_size(scale_px(12.0, ctx.ui_scale))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(theme.accent)
                                                            .hover(|s| s.bg(theme.bg_subtle))
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                move |_, window, cx| {
                                                                    cb_create(window, cx)
                                                                },
                                                            )
                                                            .child(render_icon(
                                                                IconKind::Plus,
                                                                px(12.0),
                                                                theme.accent,
                                                            ))
                                                            .child("Create new component"),
                                                    ),
                                            )
                                            .with_priority(10),
                                        )
                                    })
                            })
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
                                        .px(scale_px(8.0, ctx.ui_scale))
                                        .py(scale_px(5.0, ctx.ui_scale))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_canvas)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| {
                                            s.bg(theme.bg_subtle)
                                                .border_color(theme.border_strong)
                                                .text_color(theme.text_primary)
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .child(render_icon(
                                            if route_config.is_empty() {
                                                IconKind::Plus
                                            } else {
                                                IconKind::Edit
                                            },
                                            scale_px(11.0, ctx.ui_scale),
                                            theme.text_muted,
                                        ))
                                        .child(if route_config.is_empty() {
                                            "Add route configuration"
                                        } else {
                                            "Edit route configuration"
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
                    let component_composition_key = if res.value.get("composition").is_some() {
                        "composition"
                    } else {
                        "children"
                    };
                    let comp_children = res
                        .value
                        .get(component_composition_key)
                        .and_then(|v| v.as_array())
                        .map(|a| a.as_slice())
                        .unwrap_or(&[]);
                    let next_variant_idx = variants.len() + 1;
                    let existing_variant_ids: std::collections::HashSet<String> = variants
                        .iter()
                        .filter_map(|v| v.get("id").and_then(|s| s.as_str()))
                        .map(|s| s.to_ascii_lowercase())
                        .collect();
                    let variant_presets: Vec<(&str, &str)> = [
                        ("primary", "Primary"),
                        ("secondary", "Secondary"),
                        ("hover", "Hover"),
                        ("active", "Active"),
                        ("disabled", "Disabled"),
                    ]
                    .into_iter()
                    .filter(|(pid, _)| !existing_variant_ids.contains(*pid))
                    .collect();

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
                                        .px(scale_px(8.0, ctx.ui_scale))
                                        .py(scale_px(5.0, ctx.ui_scale))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_canvas)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| {
                                            s.bg(theme.bg_subtle)
                                                .border_color(theme.border_strong)
                                                .text_color(theme.text_primary)
                                        })
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .child(render_icon(
                                            IconKind::Edit,
                                            scale_px(11.0, ctx.ui_scale),
                                            theme.text_muted,
                                        ))
                                        .child("Edit component props")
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
                        .child({
                            let add_id = res.identity.clone();
                            let add_cb = std::rc::Rc::clone(&patch_resource);
                            let mut next_custom = variants.to_vec();
                            let mut num = next_variant_idx;
                            while existing_variant_ids.contains(&format!("variant-{num}")) {
                                num += 1;
                            }
                            next_custom.push(serde_json::json!({
                                "id": format!("variant-{num}"),
                                "name": format!("Variant {num}"),
                                "edits": []
                            }));
                            div()
                                .py(scale_px(10.0, ctx.ui_scale))
                                .border_b_1()
                                .border_color(theme.border_subtle)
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
                                                .child(format!("VARIANTS ({})", variants.len())),
                                        )
                                        .when(ctx.can_edit, |hdr| {
                                            let preset_owner = ctx.owner.clone();
                                            let has_presets = !variant_presets.is_empty();
                                            hdr.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .when(has_presets, |row| {
                                                        row.child(
                                                            div()
                                                                .id("comp-variant-presets-toggle")
                                                                .px(scale_px(6.0, ctx.ui_scale))
                                                                .py(scale_px(2.0, ctx.ui_scale))
                                                                .rounded(px(4.0))
                                                                .bg(if ctx.variant_presets_open {
                                                                    theme.bg_elevated
                                                                } else {
                                                                    theme.bg_canvas
                                                                })
                                                                .border_1()
                                                                .border_color(theme.border_subtle)
                                                                .cursor_pointer()
                                                                .hover(|s| {
                                                                    s.bg(theme.bg_subtle)
                                                                        .border_color(
                                                                            theme.border_strong,
                                                                        )
                                                                        .text_color(
                                                                            theme.text_primary,
                                                                        )
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(3.0))
                                                                .text_size(scale_px(
                                                                    10.5,
                                                                    ctx.ui_scale,
                                                                ))
                                                                .text_color(theme.text_muted)
                                                                .on_mouse_down(
                                                                    MouseButton::Left,
                                                                    move |_, _, cx| {
                                                                        preset_owner.update(
                                                                            cx,
                                                                            |ws, cx| {
                                                                                ws.variant_presets_open =
                                                                                    !ws.variant_presets_open;
                                                                                cx.notify();
                                                                            },
                                                                        );
                                                                    },
                                                                )
                                                                .child("Preset")
                                                                .child(render_icon(
                                                                    if ctx.variant_presets_open {
                                                                        IconKind::ChevronDown
                                                                    } else {
                                                                        IconKind::ChevronRight
                                                                    },
                                                                    scale_px(9.5, ctx.ui_scale),
                                                                    theme.text_muted,
                                                                )),
                                                        )
                                                    })
                                                    .child(
                                                        div()
                                                            .id("comp-add-variant-btn")
                                                            .px(scale_px(7.0, ctx.ui_scale))
                                                            .py(scale_px(2.0, ctx.ui_scale))
                                                            .rounded(px(4.0))
                                                            .bg(theme.bg_subtle)
                                                            .border_1()
                                                            .border_color(theme.border_subtle)
                                                            .cursor_pointer()
                                                            .hover(|s| {
                                                                s.bg(theme.bg_elevated)
                                                                    .border_color(
                                                                        theme.border_strong,
                                                                    )
                                                                    .text_color(theme.text_primary)
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .text_size(scale_px(10.5, ctx.ui_scale))
                                                            .text_color(theme.text_secondary)
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                move |_, window, cx| {
                                                                    add_cb(
                                                                        add_id.clone(),
                                                                        serde_json::json!({ "variants": next_custom.clone() }),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )
                                                            .child(render_icon(
                                                                IconKind::Plus,
                                                                scale_px(10.5, ctx.ui_scale),
                                                                theme.accent,
                                                            ))
                                                            .child("Add variant"),
                                                    ),
                                            )
                                        }),
                                )
                                .when(variants.is_empty(), |c| {
                                    c.child(
                                        div()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("No variants yet. Add a state or style variant below."),
                                    )
                                })
                                .children(variants.iter().enumerate().map(|(vidx, v)| {
                                    let vname = v
                                        .get("name")
                                        .or_else(|| v.get("id"))
                                        .and_then(|s| s.as_str())
                                        .unwrap_or("Variant")
                                        .to_string();
                                    let edit_count = v
                                        .get("edits")
                                        .and_then(|e| e.as_array())
                                        .map_or(0, Vec::len);
                                    let dup_id = res.identity.clone();
                                    let dup_cb = std::rc::Rc::clone(&patch_resource);
                                    let mut dup_list = variants.to_vec();
                                    let mut cloned = v.clone();
                                    if let Some(obj) = cloned.as_object_mut() {
                                        let base_id = obj
                                            .get("id")
                                            .and_then(|s| s.as_str())
                                            .unwrap_or("variant")
                                            .to_string();
                                        let mut suffix = 2usize;
                                        while existing_variant_ids
                                            .contains(&format!("{base_id}-{suffix}"))
                                        {
                                            suffix += 1;
                                        }
                                        obj.insert(
                                            "id".to_string(),
                                            serde_json::json!(format!("{base_id}-{suffix}")),
                                        );
                                        obj.insert(
                                            "name".to_string(),
                                            serde_json::json!(format!("{vname} {suffix}")),
                                        );
                                    }
                                    dup_list.insert(vidx + 1, cloned);

                                    let del_id = res.identity.clone();
                                    let del_cb = std::rc::Rc::clone(&patch_resource);
                                    let mut after_del = variants.to_vec();
                                    after_del.remove(vidx);

                                    div()
                                        .id(SharedString::from(format!("comp-variant-row-{vidx}")))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .px(px(7.0))
                                        .py(px(5.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_subtle)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| s.border_color(theme.border_strong))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .rounded_full()
                                                        .bg(theme.accent),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                                        .text_color(theme.text_primary)
                                                        .child(if ctx.can_edit {
                                                            ResourceLabel {
                                                                owner: ctx.owner.clone(),
                                                                identity: res.identity.clone(),
                                                                field: format!(
                                                                    "variant:{vidx}:name"
                                                                ),
                                                                value: vname.clone(),
                                                                placeholder: "Variant name".into(),
                                                                rail: false,
                                                                multiline: false,
                                                            }
                                                            .into_any_element()
                                                        } else {
                                                            div()
                                                                .whitespace_nowrap()
                                                                .text_ellipsis()
                                                                .child(vname)
                                                                .into_any_element()
                                                        }),
                                                )
                                                .when(edit_count > 0, |el| {
                                                    el.child(
                                                        div()
                                                            .px(px(5.0))
                                                            .py(px(1.0))
                                                            .rounded(px(3.0))
                                                            .bg(theme.bg_surface)
                                                            .text_size(scale_px(9.5, ctx.ui_scale))
                                                            .text_color(theme.text_muted)
                                                            .child(format!(
                                                                "{edit_count} {}",
                                                                if edit_count == 1 {
                                                                    "edit"
                                                                } else {
                                                                    "edits"
                                                                }
                                                            )),
                                                    )
                                                }),
                                        )
                                        .when(ctx.can_edit, |row| {
                                            row.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "comp-dup-variant-{vidx}"
                                                            )))
                                                            .p(px(4.0))
                                                            .rounded(px(3.0))
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(theme.bg_elevated))
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                move |_, window, cx| {
                                                                    dup_cb(
                                                                        dup_id.clone(),
                                                                        serde_json::json!({ "variants": dup_list.clone() }),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )
                                                            .child(render_icon(
                                                                IconKind::Copy,
                                                                scale_px(11.0, ctx.ui_scale),
                                                                theme.text_muted,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "comp-del-variant-{vidx}"
                                                            )))
                                                            .p(px(4.0))
                                                            .rounded(px(3.0))
                                                            .cursor_pointer()
                                                            .hover(|s| {
                                                                s.bg(theme
                                                                    .status_error
                                                                    .opacity(0.14))
                                                            })
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                move |_, window, cx| {
                                                                    del_cb(
                                                                        del_id.clone(),
                                                                        serde_json::json!({ "variants": after_del.clone() }),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )
                                                            .child(render_icon(
                                                                IconKind::Trash,
                                                                scale_px(11.0, ctx.ui_scale),
                                                                theme.text_muted,
                                                            )),
                                                    ),
                                            )
                                        })
                                }))
                                .when(
                                    ctx.can_edit
                                        && ctx.variant_presets_open
                                        && !variant_presets.is_empty(),
                                    |section| {
                                    section.child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(4.0))
                                            .mt(px(2.0))
                                            .children(variant_presets.into_iter().map(
                                                |(pid, plabel)| {
                                                    let id = res.identity.clone();
                                                    let cb = std::rc::Rc::clone(&patch_resource);
                                                    let mut next = variants.to_vec();
                                                    next.push(serde_json::json!({
                                                        "id": pid,
                                                        "name": plabel,
                                                        "edits": []
                                                    }));
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "comp-preset-variant-{pid}"
                                                        )))
                                                        .px(px(7.0))
                                                        .py(px(2.0))
                                                        .rounded(px(4.0))
                                                        .bg(theme.bg_canvas)
                                                        .border_1()
                                                        .border_color(theme.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| {
                                                            s.bg(theme.bg_subtle)
                                                                .border_color(theme.border_strong)
                                                                .text_color(theme.text_primary)
                                                        })
                                                        .text_size(scale_px(10.5, ctx.ui_scale))
                                                        .text_color(theme.text_muted)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, window, cx| {
                                                                cb(
                                                                    id.clone(),
                                                                    serde_json::json!({ "variants": next.clone() }),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )
                                                        .child(format!("+ {plabel}"))
                                                },
                                            )),
                                    )
                                })
                        })
                        .child({
                            let toggle = std::rc::Rc::clone(&toggle_component_picker);
                            let cb_create = std::rc::Rc::clone(&create_component);
                            div()
                                .py(scale_px(10.0, ctx.ui_scale))
                                .border_b_1()
                                .border_color(theme.border_subtle)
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
                                                    "COMPOSITION ({})",
                                                    comp_children.len()
                                                )),
                                        ),
                                )
                                .when(comp_children.is_empty(), |c| {
                                    c.child(
                                        div()
                                            .text_size(scale_px(11.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("No elements yet. Add elements or nested components below."),
                                    )
                                })
                                .children(comp_children.iter().enumerate().map(|(index, node)| {
                                    let comp_ref = node
                                        .get("component")
                                        .and_then(|v| v.get("id"))
                                        .and_then(|v| v.as_str());
                                    let kind = node
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(if comp_ref.is_some() {
                                            "component"
                                        } else {
                                            "element"
                                        });
                                    let resolved_comp_name = comp_ref.and_then(|cid| {
                                        ctx.resources
                                            .iter()
                                            .find(|r| r.kind == "component" && r.id == cid)
                                            .map(|r| r.name.as_str())
                                    });
                                    let label = node
                                        .get("name")
                                        .or_else(|| node.get("label"))
                                        .or_else(|| node.get("props").and_then(|p| p.get("text")))
                                        .or_else(|| node.get("props").and_then(|p| p.get("label")))
                                        .and_then(|v| v.as_str())
                                        .or(resolved_comp_name)
                                        .or(comp_ref)
                                        .or_else(|| node.get("id").and_then(|v| v.as_str()))
                                        .unwrap_or("element");
                                    let is_component = comp_ref.is_some();
                                    let drag = CompositionDrag {
                                        vault_handle: ctx.vault_handle.to_string(),
                                        identity: res.identity.clone(),
                                        fingerprint: res.fingerprint.clone(),
                                        field: component_composition_key,
                                        index,
                                        label: label.to_string(),
                                    };
                                    let target = drag.clone();
                                    let owner = ctx.owner.clone();
                                    let drop_highlight = theme.accent.opacity(0.18);
                                    div()
                                        .id(SharedString::from(format!("comp-child-row-{index}")))
                                        .when(ctx.can_edit, |row| {
                                            row.drag_over::<CompositionDrag>(
                                                move |style, drag, _, _| {
                                                    if drag.vault_handle == target.vault_handle
                                                        && drag.identity == target.identity
                                                        && drag.index != index
                                                    {
                                                        style.bg(drop_highlight)
                                                    } else {
                                                        style
                                                    }
                                                },
                                            )
                                            .on_drop::<CompositionDrag>({
                                                let target_identity = res.identity.clone();
                                                let target_handle = ctx.vault_handle.to_string();
                                                let target_fingerprint = res.fingerprint.clone();
                                                move |drag, _, cx| {
                                                    if drag.identity == target_identity
                                                        && drag.vault_handle == target_handle
                                                        && drag.fingerprint == target_fingerprint
                                                    {
                                                        owner.update(cx, |ws, cx| {
                                                            ws.move_inspector_composition_row(
                                                                &drag.vault_handle,
                                                                &drag.identity,
                                                                &drag.fingerprint,
                                                                drag.field,
                                                                drag.index,
                                                                index,
                                                                cx,
                                                            )
                                                        });
                                                    }
                                                }
                                            })
                                        })
                                        .group(SharedString::from(format!("comp-elem-{index}")))
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .py(px(4.0))
                                        .px(px(6.0))
                                        .rounded(px(4.0))
                                        .bg(theme.bg_subtle)
                                        .border_1()
                                        .border_color(theme.border_subtle)
                                        .hover(|s| s.border_color(theme.border_strong))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .id(SharedString::from(format!(
                                                            "comp-elem-drag-{index}"
                                                        )))
                                                        .when(ctx.can_edit, |handle| {
                                                            handle
                                                                .cursor(gpui::CursorStyle::OpenHand)
                                                                .on_drag(
                                                                    drag,
                                                                    |drag, _, _, cx| {
                                                                        cx.new(|_| {
                                                                            CompositionDragPreview(
                                                                                drag.label.clone(),
                                                                            )
                                                                        })
                                                                    },
                                                                )
                                                        })
                                                        .text_size(px(11.0))
                                                        .text_color(theme.text_muted.opacity(0.45))
                                                        .group_hover(
                                                            SharedString::from(format!(
                                                                "comp-elem-{index}"
                                                            )),
                                                            |s| s.text_color(theme.text_primary),
                                                        )
                                                        .child("⋮⋮"),
                                                )
                                                .child(if is_component {
                                                    render_icon(
                                                        IconKind::Component,
                                                        px(13.0),
                                                        theme.resource_color("component"),
                                                    )
                                                } else {
                                                    div()
                                                        .px(px(4.0))
                                                        .py(px(1.0))
                                                        .rounded(px(3.0))
                                                        .bg(theme.bg_surface)
                                                        .text_size(scale_px(9.5, ctx.ui_scale))
                                                        .text_color(theme.text_muted)
                                                        .child(kind.to_string())
                                                        .into_any_element()
                                                })
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                                        .text_color(theme.text_primary)
                                                        .child(if ctx.can_edit {
                                                            ResourceLabel {
                                                                owner: ctx.owner.clone(),
                                                                identity: res.identity.clone(),
                                                                field: format!(
                                                                    "{component_composition_key}:{index}:name"
                                                                ),
                                                                value: label.to_string(),
                                                                placeholder: "Element name".into(),
                                                                rail: false,
                                                                multiline: false,
                                                            }
                                                            .into_any_element()
                                                        } else {
                                                            div()
                                                                .whitespace_nowrap()
                                                                .text_ellipsis()
                                                                .child(label.to_string())
                                                                .into_any_element()
                                                        }),
                                                ),
                                        )
                                        .when(ctx.can_edit, |row| {
                                            let id = res.identity.clone();
                                            let callback = std::rc::Rc::clone(&patch_resource);
                                            let mut next = comp_children.to_vec();
                                            next.remove(index);
                                            row.child(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "comp-remove-element-{index}"
                                                    )))
                                                    .p(px(3.0))
                                                    .rounded(px(3.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(theme.bg_elevated))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        move |_, window, cx| {
                                                            callback(
                                                                id.clone(),
                                                                serde_json::json!({ (component_composition_key): next.clone() }),
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )
                                                    .child(render_icon(
                                                        IconKind::Trash,
                                                        scale_px(11.0, ctx.ui_scale),
                                                        theme.text_muted,
                                                    )),
                                            )
                                        })
                                }))
                                .when(ctx.can_edit, |section| {
                                    section
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(4.0))
                                                .mt(px(2.0))
                                                .children(
                                                    [
                                                        ("button", "Button"),
                                                        ("text", "Text"),
                                                        ("heading", "Heading"),
                                                        ("link", "Link"),
                                                        ("iconButton", "Icon"),
                                                        ("container", "Container"),
                                                    ]
                                                    .into_iter()
                                                    .map(|(ekind, elabel)| {
                                                        let id = res.identity.clone();
                                                        let cb =
                                                            std::rc::Rc::clone(&patch_resource);
                                                        let mut next = comp_children.to_vec();
                                                        let item_id = format!(
                                                            "{}-{}",
                                                            ekind,
                                                            std::time::SystemTime::now()
                                                                .duration_since(
                                                                    std::time::UNIX_EPOCH,
                                                                )
                                                                .map(|d| d.as_nanos())
                                                                .unwrap_or_default()
                                                        );
                                                        let item = if ekind == "container" {
                                                            serde_json::json!({
                                                                "id": item_id,
                                                                "type": ekind,
                                                                "name": elabel,
                                                                "children": []
                                                            })
                                                        } else {
                                                            serde_json::json!({
                                                                "id": item_id,
                                                                "type": ekind,
                                                                "name": elabel,
                                                                "props": { "text": elabel }
                                                            })
                                                        };
                                                        next.push(item);
                                                        div()
                                                            .id(SharedString::from(format!(
                                                                "comp-quick-add-{ekind}"
                                                            )))
                                                            .px(px(7.0))
                                                            .py(px(3.0))
                                                            .rounded(px(4.0))
                                                            .bg(theme.bg_canvas)
                                                            .border_1()
                                                            .border_color(theme.border_subtle)
                                                            .cursor_pointer()
                                                            .hover(|s| {
                                                                s.bg(theme.bg_subtle)
                                                                    .border_color(
                                                                        theme.border_strong,
                                                                    )
                                                                    .text_color(theme.text_primary)
                                                            })
                                                            .text_size(scale_px(10.5, ctx.ui_scale))
                                                            .text_color(theme.text_secondary)
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                move |_, window, cx| {
                                                                    cb(
                                                                        id.clone(),
                                                                        serde_json::json!({ (component_composition_key): next.clone() }),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            )
                                                            .child(format!("+ {elabel}"))
                                                    }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .mt(px(2.0))
                                                .child(
                                                    div()
                                                        .id("comp-nested-component-picker")
                                                        .w_full()
                                                        .h(scale_px(30.0, ctx.ui_scale))
                                                        .px(scale_px(9.0, ctx.ui_scale))
                                                        .rounded(px(4.0))
                                                        .bg(theme.bg_subtle)
                                                        .border_1()
                                                        .border_color(theme.border_subtle)
                                                        .cursor_pointer()
                                                        .hover(|s| {
                                                            s.border_color(theme.border_strong)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                                        .text_color(theme.text_primary)
                                                        .on_mouse_down(
                                                            MouseButton::Left,
                                                            move |_, window, cx| toggle(window, cx),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(scale_px(6.0, ctx.ui_scale))
                                                                .child(render_icon(
                                                                    IconKind::Component,
                                                                    scale_px(12.0, ctx.ui_scale),
                                                                    theme.resource_color(
                                                                        "component",
                                                                    ),
                                                                ))
                                                                .child("Add nested component"),
                                                        )
                                                        .child(render_icon(
                                                            IconKind::ChevronDown,
                                                            px(13.0),
                                                            theme.text_muted,
                                                        )),
                                                )
                                                .when(ctx.component_picker_open, |wrap| {
                                                    wrap.child(
                                                        gpui::deferred(
                                                            div()
                                                                .id("comp-nested-picker-popover")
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
                                                                .border_color(theme.border_strong)
                                                                .shadow(vec![
                                                                    gpui::BoxShadow::new(
                                                                        px(0.0),
                                                                        px(12.0),
                                                                        gpui::hsla(
                                                                            0.0, 0.0, 0.0, 0.85,
                                                                        ),
                                                                    )
                                                                    .blur_radius(px(28.0)),
                                                                ])
                                                                .flex()
                                                                .flex_col()
                                                                .gap(px(3.0))
                                                                .child(
                                                                    crate::ui::text_input::render_input_box(
                                                                        &ctx.component_picker_input,
                                                                        theme,
                                                                    ),
                                                                )
                                                                .children(
                                                                    ctx.resources
                                                                        .iter()
                                                                        .filter(|r| {
                                                                            r.kind == "component"
                                                                                && !r.stale
                                                                                && r.identity
                                                                                    != res.identity
                                                                                && r.name
                                                                                    .to_lowercase()
                                                                                    .contains(
                                                                                        &ctx.component_picker_query
                                                                                            .to_lowercase(),
                                                                                    )
                                                                        })
                                                                        .map(|component| {
                                                                            let target = component
                                                                                .identity
                                                                                .clone();
                                                                            let callback =
                                                                                std::rc::Rc::clone(
                                                                                    &add_component,
                                                                                );
                                                                            div()
                                                                                .id(SharedString::from(
                                                                                    format!(
                                                                                        "comp-nest-add-{}",
                                                                                        component.id
                                                                                    ),
                                                                                ))
                                                                                .px(px(6.0))
                                                                                .py(px(4.0))
                                                                                .rounded(px(4.0))
                                                                                .flex()
                                                                                .items_center()
                                                                                .gap(px(6.0))
                                                                                .hover(|s| {
                                                                                    s.bg(theme.bg_subtle)
                                                                                        .text_color(theme.text_primary)
                                                                                })
                                                                                .cursor_pointer()
                                                                                .text_size(scale_px(12.0, ctx.ui_scale))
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
                                                                .child(
                                                                    div()
                                                                        .id("comp-create-new-component")
                                                                        .mt(px(4.0))
                                                                        .pt(px(6.0))
                                                                        .border_t_1()
                                                                        .border_color(theme.border_subtle)
                                                                        .px(px(6.0))
                                                                        .py(px(5.0))
                                                                        .rounded(px(4.0))
                                                                        .cursor_pointer()
                                                                        .flex()
                                                                        .items_center()
                                                                        .gap(px(6.0))
                                                                        .text_size(scale_px(12.0, ctx.ui_scale))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(theme.accent)
                                                                        .hover(|s| s.bg(theme.bg_subtle))
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            move |_, window, cx| {
                                                                                cb_create(window, cx)
                                                                            },
                                                                        )
                                                                        .child(render_icon(
                                                                            IconKind::Plus,
                                                                            px(12.0),
                                                                            theme.accent,
                                                                        ))
                                                                        .child("Create new component"),
                                                                ),
                                                        )
                                                        .with_priority(10),
                                                    )
                                                }),
                                        )
                                })
                        });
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
                body = body
                    .child(
                        section_card(
                            if res.kind == "page" {
                                "Source Path"
                            } else {
                                "Resource"
                            },
                            theme,
                            ctx.ui_scale,
                        )
                        .child(kv_row("Identity", &res.identity, theme, ctx.ui_scale))
                        .when(res.kind == "page", |card| {
                            card.child(kv_row("File", &res.relative_path, theme, ctx.ui_scale))
                        }),
                    )
                    .child(
                        section_card("Instructions", theme, ctx.ui_scale).child(
                            div()
                                .w_full()
                                .min_w_0()
                                .text_size(scale_px(12., ctx.ui_scale))
                                .text_color(theme.text_primary)
                                .child(in_place_text(
                                    &identity,
                                    "instructions",
                                    instr,
                                    "Add instructions…",
                                    true,
                                    &ctx,
                                    theme,
                                )),
                        ),
                    );
            }
        }
    } else {
        // Non-page / non-component structured details
        let is_typography_or_theme = (res.kind == "token"
            && (res
                .value
                .get("type")
                .and_then(|v| v.as_str())
                .is_some_and(|t| t.eq_ignore_ascii_case("typography"))
                || res.value.get("fontFamily").is_some()))
            || res.kind == "theme";
        if is_typography_or_theme {
            let current_font = res
                .value
                .get("fontFamily")
                .or_else(|| res.value.get("font"))
                .or_else(|| {
                    (res.kind == "token")
                        .then(|| res.value.get("value"))
                        .flatten()
                })
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Inter")
                .to_string();
            let font_field = if res.kind == "theme" {
                "fontFamily"
            } else {
                "value"
            };
            let query_lower = ctx.font_picker_query.to_lowercase();
            let toggle_owner = ctx.owner.clone();
            let import_owner = ctx.owner.clone();
            let import_id = res.identity.clone();
            let font_family_shared = SharedString::from(current_font.clone());

            body = body.child(
                section_card("Typography & Font", theme, ctx.ui_scale)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .id("insp-font-dropdown-btn")
                                            .w_full()
                                            .h(scale_px(30.0, ctx.ui_scale))
                                            .px(scale_px(9.0, ctx.ui_scale))
                                            .rounded(px(4.0))
                                            .bg(theme.bg_subtle)
                                            .border_1()
                                            .border_color(theme.border_subtle)
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(theme.border_strong))
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .text_size(scale_px(12.0, ctx.ui_scale))
                                            .text_color(theme.text_primary)
                                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                                toggle_owner.update(cx, |ws, cx| {
                                                    ws.toggle_font_picker(window, cx);
                                                });
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .font_family(font_family_shared.clone())
                                                    .child(current_font.clone()),
                                            )
                                            .child(render_icon(
                                                IconKind::ChevronDown,
                                                px(13.0),
                                                theme.text_muted,
                                            )),
                                    )
                                    .when(ctx.font_picker_open, |wrap| {
                                        wrap.child(
                                            gpui::deferred(
                                                div()
                                                    .id("insp-font-dropdown-popover")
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
                                                    .gap(px(2.0))
                                                    .child(crate::ui::text_input::render_input_box(
                                                        &ctx.font_picker_input,
                                                        theme,
                                                    ))
                                                    .children(
                                                        ctx.system_fonts
                                                            .iter()
                                                            .filter(|f| {
                                                                query_lower.is_empty()
                                                                    || f.to_lowercase()
                                                                        .contains(&query_lower)
                                                            })
                                                            .take(80)
                                                            .enumerate()
                                                            .map(|(fidx, fname)| {
                                                                let chosen = fname.clone();
                                                                let id = res.identity.clone();
                                                                let cb = std::rc::Rc::clone(
                                                                    &patch_resource,
                                                                );
                                                                let close_owner = ctx.owner.clone();
                                                                let is_active =
                                                                    fname == &current_font;
                                                                div()
                                                                    .id(SharedString::from(
                                                                        format!(
                                                                            "insp-font-opt-{fidx}"
                                                                        ),
                                                                    ))
                                                                    .px(px(6.0))
                                                                    .py(px(4.0))
                                                                    .rounded(px(4.0))
                                                                    .cursor_pointer()
                                                                    .when(is_active, |s| {
                                                                        s.bg(theme.accent_subtle)
                                                                    })
                                                                    .hover(|s| {
                                                                        s.bg(theme.bg_subtle)
                                                                            .text_color(
                                                                                theme.text_primary,
                                                                            )
                                                                    })
                                                                    .font_family(
                                                                        SharedString::from(
                                                                            fname.clone(),
                                                                        ),
                                                                    )
                                                                    .text_size(scale_px(
                                                                        12.0,
                                                                        ctx.ui_scale,
                                                                    ))
                                                                    .text_color(if is_active {
                                                                        theme.text_primary
                                                                    } else {
                                                                        theme.text_secondary
                                                                    })
                                                                    .on_mouse_down(
                                                                        MouseButton::Left,
                                                                        move |_, window, cx| {
                                                                            close_owner.update(
                                                                                cx,
                                                                                |ws, _| {
                                                                                    ws.font_picker_open =
                                                                                        false;
                                                                                },
                                                                            );
                                                                            let patch = if font_field == "value" {
                                                                                serde_json::json!({
                                                                                    "type": "typography",
                                                                                    "value": chosen.clone(),
                                                                                    "fontFamily": chosen.clone()
                                                                                })
                                                                            } else {
                                                                                serde_json::json!({ "fontFamily": chosen.clone() })
                                                                            };
                                                                            cb(
                                                                                id.clone(),
                                                                                patch,
                                                                                window,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    )
                                                                    .child(fname.clone())
                                                            }),
                                                    ),
                                            )
                                            .with_priority(10),
                                        )
                                    }),
                            )
                            .when(ctx.can_edit, |row| {
                                row.child(
                                    div()
                                        .id("insp-load-font-files")
                                        .h(scale_px(30.0, ctx.ui_scale))
                                        .px(scale_px(8.0, ctx.ui_scale))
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
                                        .gap(px(4.0))
                                        .text_size(scale_px(11.0, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                            import_owner.update(cx, |ws, cx| {
                                                ws.import_font_files(
                                                    Some(import_id.clone()),
                                                    cx,
                                                );
                                            });
                                        })
                                        .child(render_icon(
                                            IconKind::Folder,
                                            scale_px(11.5, ctx.ui_scale),
                                            theme.text_muted,
                                        ))
                                        .child("Upload font"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .p(px(8.0))
                            .rounded(px(5.0))
                            .bg(theme.bg_canvas)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .font_family(font_family_shared.clone())
                                    .text_size(scale_px(20.0, ctx.ui_scale))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_primary)
                                    .child("Aa Bb Cc 123"),
                            )
                            .children(
                                [
                                    ("100 Thin", gpui::FontWeight::THIN),
                                    ("200 ExtraLight", gpui::FontWeight::EXTRA_LIGHT),
                                    ("300 Light", gpui::FontWeight::LIGHT),
                                    ("400 Regular", gpui::FontWeight::NORMAL),
                                    ("500 Medium", gpui::FontWeight::MEDIUM),
                                    ("600 SemiBold", gpui::FontWeight::SEMIBOLD),
                                    ("700 Bold", gpui::FontWeight::BOLD),
                                    ("800 ExtraBold", gpui::FontWeight::EXTRA_BOLD),
                                ]
                                .into_iter()
                                .map(|(wlabel, weight)| {
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .w(scale_px(82.0, ctx.ui_scale))
                                                .flex_shrink_0()
                                                .text_size(scale_px(9.5, ctx.ui_scale))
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
                                                .font_family(font_family_shared.clone())
                                                .font_weight(weight)
                                                .text_size(scale_px(12.0, ctx.ui_scale))
                                                .text_color(gpui::hsla(0.0, 0.0, 0.96, 1.0))
                                                .child("Sphinx of black quartz"),
                                        )
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(scale_px(82.0, ctx.ui_scale))
                                            .flex_shrink_0()
                                            .text_size(scale_px(9.5, ctx.ui_scale))
                                            .text_color(theme.text_muted)
                                            .child("Italic"),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .font_family(font_family_shared)
                                            .italic()
                                            .text_size(scale_px(12.0, ctx.ui_scale))
                                            .text_color(theme.text_secondary)
                                            .child("Sphinx of black quartz"),
                                    ),
                            ),
                    ),
            );
        }
        let color_hex_raw = (res.kind == "token" && !is_typography_or_theme)
            .then(|| {
                let is_color_type = res
                    .value
                    .get("type")
                    .and_then(|v| v.as_str())
                    .is_some_and(|t| t.eq_ignore_ascii_case("color"));
                let raw = res
                    .value
                    .get("value")
                    .or_else(|| res.value.get("color"))
                    .or_else(|| res.value.get("hex"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if is_color_type || parse_hex_rgb(raw).is_some() {
                    Some(if raw.trim().is_empty() {
                        "#82A8F5".to_string()
                    } else {
                        raw.trim().to_string()
                    })
                } else {
                    None
                }
            })
            .flatten();
        let is_color_token = color_hex_raw.is_some();
        if let Some(hex_str) = color_hex_raw {
            let (r, g, b) = parse_hex_rgb(&hex_str).unwrap_or((130, 168, 245));
            let swatch_u32 = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            let luma = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
            let swatch_fg = if luma > 155.0 {
                gpui::hsla(0.0, 0.0, 0.08, 0.92)
            } else {
                gpui::hsla(0.0, 0.0, 0.96, 0.95)
            };
            let formatted = format_color_value(r, g, b, ctx.color_format_mode);
            let copy_val = formatted.clone();
            let copy_owner = ctx.owner.clone();
            const PALETTE: &[&str] = &[
                "#F3F4F6", "#9CA3AF", "#4B5563", "#14161A", "#E6B775", "#F59E0B", "#EF4444",
                "#EC4899", "#A855F7", "#82A8F5", "#3B82F6", "#06B6D4", "#10B981", "#22C55E",
                "#84CC16", "#D97706",
            ];
            let format_pills: Vec<_> = [(0u8, "HEX"), (1u8, "RGB"), (2u8, "HSL")]
                .into_iter()
                .map(|(mode, label)| {
                    let active = ctx.color_format_mode == mode;
                    let fmt_owner = ctx.owner.clone();
                    div()
                        .id(SharedString::from(format!("insp-color-fmt-{label}")))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(3.0))
                        .cursor_pointer()
                        .when(active, |el| el.bg(theme.bg_elevated))
                        .hover(|s| s.bg(theme.bg_subtle))
                        .text_size(scale_px(10.0, ctx.ui_scale))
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
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            fmt_owner.update(cx, |ws, cx| {
                                ws.color_format_mode = mode;
                                cx.notify();
                            });
                        })
                        .child(label)
                })
                .collect();
            let swatch_grid: Vec<_> = PALETTE
                .iter()
                .map(|&hex| {
                    let (pr, pg, pb) = parse_hex_rgb(hex).unwrap_or((128, 128, 128));
                    let pu = ((pr as u32) << 16) | ((pg as u32) << 8) | (pb as u32);
                    let is_curr = hex.eq_ignore_ascii_case(&hex_str);
                    let pick_owner = ctx.owner.clone();
                    let pick_id = identity.clone();
                    div()
                        .id(SharedString::from(format!("insp-color-pick-{hex}")))
                        .w(scale_px(22.0, ctx.ui_scale))
                        .h(scale_px(22.0, ctx.ui_scale))
                        .rounded(px(4.0))
                        .bg(gpui::rgb(pu))
                        .border_1()
                        .border_color(if is_curr {
                            theme.accent
                        } else {
                            gpui::hsla(0.0, 0.0, 1.0, 0.14)
                        })
                        .when(ctx.can_edit, |el| {
                            el.cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    cx.stop_propagation();
                                    pick_owner.update(cx, |ws, cx| {
                                        ws.patch_resource(
                                            &pick_id,
                                            serde_json::json!({ "type": "color", "value": hex }),
                                            cx,
                                        );
                                    });
                                })
                        })
                })
                .collect();
            body = body.child(
                section_card("Color", theme, ctx.ui_scale)
                    .child(
                        div()
                            .w_full()
                            .h(scale_px(64.0, ctx.ui_scale))
                            .p(scale_px(10.0, ctx.ui_scale))
                            .rounded(px(6.0))
                            .bg(gpui::rgb(swatch_u32))
                            .border_1()
                            .border_color(gpui::hsla(0.0, 0.0, 1.0, 0.12))
                            .flex()
                            .items_end()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(crate::app::theme::mono_font_family())
                                    .text_size(scale_px(12.0, ctx.ui_scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(swatch_fg)
                                    .child(formatted.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .p(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .children(format_pills),
                            )
                            .child(
                                div()
                                    .id("insp-color-copy-btn")
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_subtle)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .cursor_pointer()
                                    .hover(|s| {
                                        s.bg(theme.bg_elevated).border_color(theme.border_strong)
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .text_size(scale_px(10.5, ctx.ui_scale))
                                    .text_color(if ctx.color_copied {
                                        theme.accent
                                    } else {
                                        theme.text_secondary
                                    })
                                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                        cx.stop_propagation();
                                        copy_owner.update(cx, |ws, cx| {
                                            ws.copy_color_value(&copy_val, cx);
                                        });
                                    })
                                    .child(render_icon(
                                        if ctx.color_copied {
                                            IconKind::Check
                                        } else {
                                            IconKind::Copy
                                        },
                                        scale_px(11.0, ctx.ui_scale),
                                        if ctx.color_copied {
                                            theme.accent
                                        } else {
                                            theme.text_muted
                                        },
                                    ))
                                    .child(if ctx.color_copied { "Copied" } else { "Copy" }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(scale_px(8.0, ctx.ui_scale))
                            .child(
                                div()
                                    .w(scale_px(88.0, ctx.ui_scale))
                                    .flex_shrink_0()
                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                    .text_color(theme.text_muted)
                                    .child("Hex value"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(6.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(theme.bg_canvas)
                                    .border_1()
                                    .border_color(theme.border_subtle)
                                    .font_family(crate::app::theme::mono_font_family())
                                    .text_size(scale_px(11.5, ctx.ui_scale))
                                    .text_color(theme.text_primary)
                                    .child(in_place_text(
                                        &identity, "value", &hex_str, "#82A8F5", false, &ctx, theme,
                                    )),
                            ),
                    )
                    .when(ctx.can_edit, |card| {
                        card.child(
                            div()
                                .pt(px(2.0))
                                .flex()
                                .flex_wrap()
                                .gap(px(5.0))
                                .children(swatch_grid),
                        )
                    }),
            );
        }
        body = body.child(section_card("Resource", theme, ctx.ui_scale).child(kv_row(
            "Identity",
            &res.identity,
            theme,
            ctx.ui_scale,
        )));
        if let Some(obj) = res.value.as_object() {
            let visible_props: Vec<_> = obj
                .iter()
                .filter(|(k, _)| {
                    if matches!(k.as_str(), "id" | "kind" | "name") {
                        return false;
                    }
                    if is_typography_or_theme
                        && matches!(k.as_str(), "type" | "value" | "fontFamily" | "font")
                    {
                        return false;
                    }
                    if is_color_token && matches!(k.as_str(), "type" | "value" | "color" | "hex") {
                        return false;
                    }
                    true
                })
                .take(20)
                .collect();
            if !visible_props.is_empty() {
                body = body.child(section_card("Properties", theme, ctx.ui_scale).children(
                    visible_props.into_iter().map(|(k, v)| {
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
                            _ => {
                                serde_json::to_string_pretty(v).unwrap_or_else(|_| val_str.clone())
                            }
                        };
                        let is_json = matches!(
                            v,
                            serde_json::Value::Array(_)
                                | serde_json::Value::Object(_)
                                | serde_json::Value::Null
                        );
                        let is_immutable_type =
                            matches!(k.as_str(), "type" | "kind" | "presentation");
                        let is_mono = val_str.starts_with('#')
                            || val_str.starts_with('/')
                            || (val_str.contains(':') && !val_str.contains(' '));
                        if is_immutable_type {
                            div()
                                .flex()
                                .items_center()
                                .gap(scale_px(8.0, ctx.ui_scale))
                                .py(px(2.0))
                                .child(
                                    div()
                                        .w(scale_px(88.0, ctx.ui_scale))
                                        .flex_shrink_0()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child(k.to_string()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_secondary)
                                        .child(val_str),
                                )
                                .into_any_element()
                        } else if !is_json {
                            div()
                                .flex()
                                .items_center()
                                .gap(scale_px(8.0, ctx.ui_scale))
                                .py(px(2.0))
                                .child(
                                    div()
                                        .w(scale_px(88.0, ctx.ui_scale))
                                        .flex_shrink_0()
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_muted)
                                        .child(k.to_string()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(5.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .when(ctx.can_edit, |el| {
                                            el.hover(|s| s.bg(theme.bg_subtle))
                                        })
                                        .when(is_mono, |el| {
                                            el.font_family(crate::app::theme::mono_font_family())
                                        })
                                        .text_size(scale_px(11.5, ctx.ui_scale))
                                        .text_color(theme.text_primary)
                                        .child(in_place_text(
                                            &identity, k, &initial, "Empty", false, &ctx, theme,
                                        )),
                                )
                                .into_any_element()
                        } else {
                            inline_field(
                                format!("insp-property-{k}"),
                                &identity,
                                k,
                                &initial,
                                true,
                                kv_row(k, &val_str, theme, ctx.ui_scale),
                                &ctx,
                                theme,
                                &begin_inline_edit,
                                &save_inline_edit,
                                &cancel_inline_edit,
                            )
                        }
                    }),
                ));
            }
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
                        .child("Not referenced yet."),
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

    panel
        .child(body)
        .when(is_supported, |el| {
            let del_id = identity.clone();
            el.child(
                div()
                    .flex_shrink_0()
                    .px(scale_px(14.0, ctx.ui_scale))
                    .py(scale_px(10.0, ctx.ui_scale))
                    .bg(theme.bg_surface)
                    .border_t_1()
                    .border_color(theme.border_strong)
                    .shadow_md()
                    .child(
                        div()
                            .id("inspector-delete-res")
                            .w_full()
                            .py(scale_px(6.0, ctx.ui_scale))
                            .px(scale_px(10.0, ctx.ui_scale))
                            .rounded(px(5.0))
                            .border_1()
                            .border_color(theme.status_error.opacity(0.35))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .text_size(scale_px(11.5, ctx.ui_scale))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.status_error)
                            .hover(|s| s.bg(theme.status_error.opacity(0.12)))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                on_delete(del_id.clone(), window, cx);
                            })
                            .child(render_icon(
                                IconKind::Trash,
                                scale_px(13.0, ctx.ui_scale),
                                theme.status_error,
                            ))
                            .child(format!("Delete {}", res.kind)),
                    ),
            )
        })
        .into_any_element()
}
