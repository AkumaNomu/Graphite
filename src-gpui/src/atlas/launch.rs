use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};
use serde::{Deserialize, Serialize};

use crate::app::theme::{GraphiteTheme, display_font_family, scale_px};
use crate::ui::brand::render_trace_icon;
use crate::ui::controls::{error_banner, icon_button};
use crate::ui::icons::{IconKind, render_icon};
use crate::ui::text_input::TextInput;

const MAX_RECENT_VAULTS: usize = 10;

fn clean_vault_path(raw: &str) -> String {
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.to_string()
    }
}

fn display_vault_name(name: &str) -> String {
    if name.eq_ignore_ascii_case("Polebook") {
        "L'Pole".to_string()
    } else {
        name.to_string()
    }
}

struct LaunchTooltip(&'static str);

impl Render for LaunchTooltip {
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

fn launch_icon_button(
    id: impl Into<gpui::SharedString>,
    label: &'static str,
    icon: IconKind,
    color: gpui::Hsla,
    theme: &GraphiteTheme,
    ui_scale: u32,
) -> gpui::Stateful<gpui::Div> {
    icon_button(
        id,
        render_icon(icon, scale_px(15.0, ui_scale), color),
        false,
        theme,
        ui_scale,
    )
    .w(scale_px(32.0, ui_scale))
    .h(scale_px(32.0, ui_scale))
    .tooltip(move |_, cx| gpui::AnyView::from(cx.new(|_| LaunchTooltip(label))))
    .tooltip_show_delay(std::time::Duration::ZERO)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentVault {
    pub name: String,
    pub path: String,
}

#[derive(Serialize, Deserialize, Default)]
struct RecentVaultStore {
    vaults: Vec<RecentVault>,
}

pub fn load_recent_vaults(store_path: &std::path::Path) -> Vec<RecentVault> {
    let Ok(raw) = std::fs::read_to_string(store_path) else {
        return Vec::new();
    };
    let Ok(store) = serde_json::from_str::<RecentVaultStore>(&raw) else {
        return Vec::new();
    };

    let mut unique = Vec::<RecentVault>::new();
    for mut vault in store.vaults {
        let Ok(path) = std::fs::canonicalize(&vault.path) else {
            continue;
        };
        if !path.is_dir() {
            continue;
        }
        vault.path = clean_vault_path(&path.to_string_lossy());
        let manifest_name = std::fs::read_to_string(path.join("graphite.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|value| value.get("name")?.as_str().map(str::to_owned))
            .filter(|name| !name.trim().is_empty());
        if let Some(name) = manifest_name {
            vault.name = display_vault_name(&name);
        } else {
            vault.name = display_vault_name(&vault.name);
        }
        if unique.iter().all(|existing| existing.path != vault.path) {
            unique.push(vault);
        }
        if unique.len() == MAX_RECENT_VAULTS {
            break;
        }
    }
    unique
}

pub fn rename_vault_manifest(path: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err("Vault name must be 1–120 characters without control characters.".into());
    }

    let root = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    if !root.is_dir() {
        return Err("Vault folder is unavailable.".into());
    }
    let manifest_path = root.join("graphite.json");
    let raw = std::fs::read(&manifest_path).map_err(|error| error.to_string())?;
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|error| error.to_string())?;
    let typed: graphite_core::vault::VaultManifest =
        serde_json::from_value(manifest.clone()).map_err(|error| error.to_string())?;
    if typed.format != "graphite.blueprint" || typed.version != 1 || typed.id.trim().is_empty() {
        return Err("This folder does not contain a valid Graffiti vault manifest.".into());
    }
    manifest
        .as_object_mut()
        .ok_or_else(|| "Vault manifest must be a JSON object.".to_string())?
        .insert("name".into(), serde_json::Value::String(name.to_string()));
    let updated = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    graphite_core::storage::atomic::write_atomic(&manifest_path, &updated)
        .map_err(|error| error.to_string())?;
    Ok(name.to_string())
}

pub fn remember_recent_vault(
    store_path: &std::path::Path,
    path: &std::path::Path,
    name: &str,
) -> Result<Vec<RecentVault>, String> {
    let path = std::fs::canonicalize(path).map_err(|error| error.to_string())?;
    let path = clean_vault_path(&path.to_string_lossy());
    let mut vaults = load_recent_vaults(store_path);
    vaults.retain(|vault| clean_vault_path(&vault.path) != path);
    vaults.insert(
        0,
        RecentVault {
            name: display_vault_name(name),
            path,
        },
    );
    vaults.truncate(MAX_RECENT_VAULTS);
    write_recent_vaults(store_path, &vaults)?;
    Ok(vaults)
}

pub fn forget_recent_vault(
    store_path: &std::path::Path,
    path: &str,
) -> Result<Vec<RecentVault>, String> {
    let mut vaults = load_recent_vaults(store_path);
    let target = clean_vault_path(path);
    vaults.retain(|vault| clean_vault_path(&vault.path) != target);
    write_recent_vaults(store_path, &vaults)?;
    Ok(vaults)
}

fn write_recent_vaults(store_path: &std::path::Path, vaults: &[RecentVault]) -> Result<(), String> {
    let parent = store_path
        .parent()
        .ok_or_else(|| "Recent vault path has no parent directory.".to_string())?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let content = serde_json::to_vec_pretty(&RecentVaultStore {
        vaults: vaults.to_vec(),
    })
    .map_err(|error| error.to_string())?;
    let temporary = store_path.with_extension("json.tmp");
    std::fs::write(&temporary, content).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, store_path).map_err(|error| error.to_string())
}

pub fn render_launch_screen(
    loading: bool,
    error: Option<&str>,
    rename_error: Option<&str>,
    recent_vaults: &[RecentVault],
    rename_path: Option<&str>,
    rename_input: &Entity<TextInput>,
    ui_scale: u32,
    theme: &GraphiteTheme,
    on_open_vault: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_init_vault: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_open_recent: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static + Clone,
    on_remove_recent: impl Fn(String, &mut gpui::Window, &mut gpui::App) + 'static + Clone,
    on_begin_rename: impl Fn(String, String, &mut Window, &mut App) + 'static + Clone,
    on_save_rename: impl Fn(String, &mut Window, &mut App) + 'static + Clone,
    on_cancel_rename: impl Fn(&mut Window, &mut App) + 'static + Clone,
) -> AnyElement {
    let recent_rows = recent_vaults.iter().map(|vault| {
        let open_name = on_open_recent.clone();
        let remove = on_remove_recent.clone();
        let begin_rename = on_begin_rename.clone();
        let save_rename = on_save_rename.clone();
        let cancel_rename = on_cancel_rename.clone();
        let remove_path = vault.path.clone();
        let rename_path_owned = vault.path.clone();
        let save_path = vault.path.clone();
        let name_path = vault.path.clone();
        let is_renaming = rename_path == Some(vault.path.as_str());
        let name = if is_renaming {
            div()
                .id(format!("recent-name-input-{}", vault.path))
                .flex_1()
                .min_w_0()
                .text_color(theme.text_primary)
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .child(rename_input.clone())
                .into_any_element()
        } else {
            div()
                .id(format!("recent-name-{}", vault.path))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(theme.text_primary)
                .child(vault.name.clone())
                .into_any_element()
        };
        let edit_controls = if is_renaming {
            div()
                .flex()
                .items_center()
                .gap(scale_px(2.0, ui_scale))
                .child(
                    launch_icon_button(
                        format!("recent-save-name-{}", vault.path),
                        "Save vault name",
                        IconKind::Check,
                        theme.accent,
                        theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        if !loading {
                            save_rename(save_path.clone(), window, cx);
                        }
                    }),
                )
                .child(
                    launch_icon_button(
                        format!("recent-cancel-name-{}", vault.path),
                        "Cancel rename",
                        IconKind::Close,
                        theme.text_muted,
                        theme,
                        ui_scale,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        cancel_rename(window, cx);
                    }),
                )
        } else {
            let current_name = vault.name.clone();
            div().child(
                launch_icon_button(
                    format!("recent-edit-name-{}", vault.path),
                    "Rename vault",
                    IconKind::Edit,
                    theme.text_muted,
                    theme,
                    ui_scale,
                )
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    if !loading {
                        begin_rename(rename_path_owned.clone(), current_name.clone(), window, cx);
                    }
                }),
            )
        };
        let remove_control = launch_icon_button(
            format!("recent-remove-{}", vault.path),
            "Remove suggestion",
            IconKind::Trash,
            theme.text_muted,
            theme,
            ui_scale,
        )
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            if !loading {
                remove(remove_path.clone(), window, cx);
            }
        });
        let directory_path = div()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(scale_px(10.5, ui_scale))
            .text_color(theme.text_muted)
            .child(clean_vault_path(&vault.path));
        let name_area = if is_renaming {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(scale_px(1.0, ui_scale))
                .child(name)
                .child(directory_path)
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(scale_px(1.0, ui_scale))
                .rounded(px(4.0))
                .child(name)
                .child(directory_path)
                .into_any_element()
        };
        div()
            .id(format!("recent-vault-open-{}", vault.path))
            .flex()
            .items_center()
            .justify_between()
            .gap(scale_px(8.0, ui_scale))
            .px(scale_px(8.0, ui_scale))
            .py(scale_px(5.0, ui_scale))
            .rounded(px(4.0))
            .cursor_pointer()
            .hover(|s| s.bg(theme.bg_subtle))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                if !loading && !is_renaming {
                    open_name(name_path.clone(), window, cx);
                }
            })
            .child(name_area)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(scale_px(4.0, ui_scale))
                    .child(edit_controls)
                    .when(!is_renaming, |actions| actions.child(remove_control)),
            )
    });

    let open_button = launch_icon_button(
        "atlas-open-vault-btn",
        if loading {
            "Opening vault…"
        } else {
            "Open vault"
        },
        IconKind::Folder,
        theme.accent,
        theme,
        ui_scale,
    )
    .w(scale_px(40.0, ui_scale))
    .h(scale_px(40.0, ui_scale))
    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
        if !loading {
            on_open_vault(window, cx);
        }
    });
    let new_button = launch_icon_button(
        "atlas-init-vault-btn",
        "New vault",
        IconKind::Plus,
        theme.text_primary,
        theme,
        ui_scale,
    )
    .w(scale_px(40.0, ui_scale))
    .h(scale_px(40.0, ui_scale))
    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
        if !loading {
            on_init_vault(window, cx);
        }
    });

    div()
        .size_full()
        .relative()
        .bg(theme.bg_canvas)
        .child(crate::ui::background::dotted_background(theme.bg_canvas))
        .child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(scale_px(12.0, ui_scale))
                .child(render_trace_icon(scale_px(56.0, ui_scale)))
                .child(
                    div()
                        .font_family(display_font_family())
                        .text_size(scale_px(18.0, ui_scale))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Trace"),
                )
                .child(
                    div()
                        .text_size(scale_px(13.0, ui_scale))
                        .text_color(theme.text_secondary)
                        .child("Open or create a blueprint vault."),
                )
                .when_some(error, |el, msg| {
                    el.child(div().w(px(420.0)).child(error_banner(
                        "Could not open vault",
                        msg,
                        theme,
                        ui_scale,
                    )))
                })
                .when_some(rename_error, |el, msg| {
                    el.child(div().w(px(420.0)).child(error_banner(
                        "Could not rename vault",
                        msg,
                        theme,
                        ui_scale,
                    )))
                })
                .when(!recent_vaults.is_empty(), |el| {
                    el.child(
                        div()
                            .id("recent-vault-list")
                            .w(px(420.0))
                            .p(scale_px(10.0, ui_scale))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(theme.bg_surface)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(recent_rows),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(scale_px(10.0, ui_scale))
                        .child(open_button)
                        .child(new_button),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated_dir() -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        std::env::temp_dir().join(format!(
            "graphite-recent-vaults-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn recent_vaults_are_ordered_and_removable_without_deleting_folders() {
        assert_eq!(display_vault_name("Polebook"), "L'Pole");
        let root = isolated_dir();
        let config = root.join("config");
        let first = root.join("first-vault");
        let second = root.join("second-vault");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let store = config.join("recent.json");

        remember_recent_vault(&store, &first, "First").unwrap();
        let recent = remember_recent_vault(&store, &second, "Second").unwrap();
        assert_eq!(recent[0].name, "Second");
        assert_eq!(recent[1].name, "First");

        let remaining = forget_recent_vault(&store, &recent[0].path).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name, "First");
        assert!(second.is_dir());
        assert_eq!(load_recent_vaults(&store), remaining);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn renaming_a_vault_updates_its_manifest_and_recent_name() {
        let root = isolated_dir();
        std::fs::create_dir_all(&root).unwrap();
        let manifest_path = root.join("graphite.json");
        std::fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&serde_json::json!({
                "format": "graphite.blueprint",
                "version": 1,
                "id": "vault-test",
                "name": "Old name",
                "description": "Preserve this",
                "platforms": ["web"],
                "entry": null,
                "custom": {"retained": true}
            }))
            .unwrap(),
        )
        .unwrap();

        let store = root.join("config").join("recent.json");
        remember_recent_vault(&store, &root, "Old name").unwrap();
        assert_eq!(
            rename_vault_manifest(root.to_str().unwrap(), "New name").unwrap(),
            "New name"
        );

        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        assert_eq!(manifest["name"], "New name");
        assert_eq!(manifest["custom"]["retained"], true);
        assert_eq!(load_recent_vaults(&store)[0].name, "New name");

        std::fs::remove_dir_all(root).unwrap();
    }
}
