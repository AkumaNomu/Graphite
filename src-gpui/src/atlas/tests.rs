#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use graphite_core::initialize;
    use graphite_core::vault::{VaultBoard, VaultBoardPreferences};

    use crate::atlas::arrange::compute_board_arrangement;
    use crate::atlas::assets::rasterize_safe_svg;
    use crate::atlas::board::BoardScene;
    use crate::atlas::composition::{
        add_composition_element, remove_composition_element, reorder_composition_element,
    };
    use crate::atlas::design::resolve_token_value;
    use crate::atlas::presentation::AtlasLens;
    use crate::atlas::projection::project_graph;
    use crate::atlas::recovery::merge_resource_values;
    use crate::atlas::service::AtlasVaultService;
    use crate::platform::paths::isolated_test_directories;

    fn copy_dir_recursive(src: &Path, dst: &Path) {
        fs::create_dir_all(dst).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            let ty = entry.file_type().unwrap();
            let target = dst.join(entry.file_name());
            if ty.is_dir() {
                if entry.file_name() == ".graphite" {
                    continue;
                }
                copy_dir_recursive(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    #[test]
    fn projects_polebook_sample_and_arranges_deterministically() {
        let sample = PathBuf::from("../examples/polebook");
        if !sample.is_dir() {
            return;
        }
        let temp_root =
            std::env::temp_dir().join(format!("graphite_gpui_atlas_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_root);
        let vault_copy = temp_root.join("polebook");
        copy_dir_recursive(&sample, &vault_copy);

        let dirs = isolated_test_directories(&temp_root.join("profile"));
        let state = Arc::new(initialize(dirs).expect("core init"));
        let svc = AtlasVaultService::new(state);

        let snap = svc.open_vault(&vault_copy).expect("open copied polebook");
        let board = svc
            .read_board(&snap.handle)
            .map(|b| b.board)
            .unwrap_or_default();
        let proj = project_graph(
            &snap,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences::default(),
            &Default::default(),
        );
        assert!(!proj.cards.is_empty());
        assert!(!proj.wires.is_empty());

        let selected = ["page:home".to_string()].into();
        let components = project_graph(
            &snap,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences::default(),
            &selected,
        );
        // Shared global chrome (e.g. Top Bar) is pulled into the Global Layout container
        // and shown as compact badges on pages rather than spawning crossing wires.
        let top_bar_card = components
            .cards
            .iter()
            .find(|c| c.identity == "component:top-bar")
            .expect("top-bar component card");
        assert!(top_bar_card.is_global);
        assert!(components.frames.iter().any(|f| f.id == "__global-layout"));
        let home_card = components
            .cards
            .iter()
            .find(|c| c.identity == "page:home")
            .expect("home page card");
        assert!(
            home_card
                .global_badges
                .iter()
                .any(|b| b == &top_bar_card.title)
        );
        assert!(
            !components
                .wires
                .iter()
                .any(|wire| wire.to_identity == "component:top-bar")
        );

        let hidden = project_graph(
            &snap,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences {
                navigation: false,
                components: false,
                ..VaultBoardPreferences::default()
            },
            &selected,
        );
        assert_eq!(proj.cards, hidden.cards);
        assert!(
            hidden
                .wires
                .iter()
                .all(|wire| wire.is_relationship && wire.to_identity != "component:top-bar")
        );

        let no_reference_layers = project_graph(
            &snap,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences {
                navigation: false,
                components: false,
                assets: false,
                ..VaultBoardPreferences::default()
            },
            &selected,
        );
        assert!(
            no_reference_layers
                .wires
                .iter()
                .all(|wire| !wire.id.starts_with("reference-"))
        );

        let mut layered_snapshot = snap.clone();
        let mut asset = layered_snapshot
            .resources
            .iter()
            .find(|r| r.kind == "component")
            .unwrap()
            .clone();
        asset.identity = "asset:sidebar-test".into();
        asset.kind = "asset".into();
        asset.references = vec!["page:home".into()];
        layered_snapshot.resources.push(asset);
        layered_snapshot
            .reverse_references
            .entry("page:home".into())
            .or_default()
            .push("asset:sidebar-test".into());
        let home = layered_snapshot
            .resources
            .iter_mut()
            .find(|r| r.identity == "page:home")
            .unwrap();
        home.value["children"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "id": "sidebar-test-conditional", "type": "button", "condition": {},
                "action": { "type": "navigate", "target": { "id": "news" } },
            }));
        let all_layers = project_graph(
            &layered_snapshot,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences {
                assets: true,
                ..VaultBoardPreferences::default()
            },
            &selected,
        );
        assert!(all_layers.wires.iter().any(|wire| wire.is_conditional));
        assert!(
            all_layers
                .wires
                .iter()
                .any(|wire| wire.to_identity == "asset:sidebar-test")
        );
        let filtered_layers = project_graph(
            &layered_snapshot,
            &board,
            AtlasLens::All,
            &VaultBoardPreferences {
                conditions: false,
                ..VaultBoardPreferences::default()
            },
            &selected,
        );
        assert_eq!(all_layers.cards, filtered_layers.cards);
        assert!(
            filtered_layers
                .wires
                .iter()
                .any(|wire| !wire.is_relationship)
        );
        assert!(
            filtered_layers
                .wires
                .iter()
                .all(|wire| !wire.is_conditional && wire.to_identity != "asset:sidebar-test")
        );

        let scene = BoardScene::from_projection(&proj, &Default::default());
        let wire = scene.wires.first().unwrap();
        let offsets = [(wire.from_identity.clone(), (40.0, 20.0))].into();
        let drag_scene = BoardScene::from_projection(&proj, &offsets);
        let incremental = BoardScene::from_drag(&proj, &offsets, &scene);
        assert_eq!(drag_scene.cards, incremental.cards);
        assert_eq!(drag_scene.wires.len(), incremental.wires.len());
        for (full, reused) in drag_scene.wires.iter().zip(&incremental.wires) {
            assert_eq!(full.id, reused.id);
            assert_eq!(full.geometry, reused.geometry);
        }
        let dragged_wire = &drag_scene.wires[0];
        assert!((dragged_wire.geometry.start().0 - wire.geometry.start().0 - 40.0).abs() < 0.001);
        assert!((dragged_wire.geometry.start().1 - wire.geometry.start().1 - 20.0).abs() < 0.001);
        let restored_scene = BoardScene::from_projection(&proj, &Default::default());
        assert_eq!(restored_scene.cards, scene.cards);

        let arranged: VaultBoard =
            compute_board_arrangement(&scene.cards, &[], board, &[], &[], None);
        assert!(!arranged.positions.is_empty());

        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn composition_mutations_and_three_way_merge_behave_deterministically() {
        let initial = vec![
            serde_json::json!({"id": "a", "type": "heading", "label": "A"}),
            serde_json::json!({"id": "b", "type": "button", "label": "B"}),
        ];
        let added = add_composition_element(&initial, None, "c", "text", "C", None).unwrap();
        assert_eq!(added.len(), 3);
        let reordered = reorder_composition_element(&added, "c", -1);
        assert_eq!(reordered[1]["id"], "c");
        let removed = remove_composition_element(&reordered, "c");
        assert_eq!(removed.len(), 2);

        let base = serde_json::json!({"name": "Home", "route": "/home", "purpose": "Old"});
        let ours = serde_json::json!({"name": "Home Updated", "route": "/home", "purpose": "Old"});
        let theirs = serde_json::json!({"name": "Home", "route": "/home", "purpose": "New"});
        let merged = merge_resource_values(&base, &ours, &theirs);
        assert!(merged.conflicts.is_empty());
        assert_eq!(merged.merged["name"], "Home Updated");
        assert_eq!(merged.merged["purpose"], "New");
    }

    #[test]
    fn resolves_token_aliases_and_rasterizes_safe_svg() {
        let mut tokens = std::collections::HashMap::new();
        tokens.insert("accent".to_string(), "#b42335".to_string());
        tokens.insert("primary".to_string(), "{accent}".to_string());
        assert_eq!(
            resolve_token_value("{primary}", &tokens).unwrap(),
            "#b42335"
        );

        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#b42335"/></svg>"##;
        let raster = rasterize_safe_svg(svg, 64).expect("safe svg rasterizes");
        assert_eq!(raster.width, 64);
        assert_eq!(raster.height, 64);
    }

    #[test]
    fn fifteen_lenses_match_expected_kinds_and_frame_cycle_guard_works() {
        assert_eq!(AtlasLens::ALL.len(), 15);
        let mk = |kind: &str| graphite_core::vault::VaultResource {
            identity: format!("{kind}:x"),
            kind: kind.to_string(),
            id: "x".to_string(),
            name: "X".to_string(),
            relative_path: format!("{kind}/x.json"),
            fingerprint: "fp".to_string(),
            value: serde_json::json!({}),
            references: Vec::new(),
            stale: false,
        };
        assert!(crate::atlas::presentation::resource_matches_lens(
            &mk("token"),
            AtlasLens::Tokens
        ));
        assert!(crate::atlas::presentation::resource_matches_lens(
            &mk("endpoint"),
            AtlasLens::Architecture
        ));
        assert!(crate::atlas::presentation::resource_matches_lens(
            &mk("model"),
            AtlasLens::Data
        ));
        assert!(crate::atlas::presentation::resource_matches_lens(
            &mk("data"),
            AtlasLens::Data
        ));

        let frames = vec![
            graphite_core::vault::VaultBoardFrame {
                id: "f1".into(),
                name: "F1".into(),
                x: 0.0,
                y: 0.0,
                width: 200.0,
                height: 200.0,
                parent_frame_id: None,
                extra: Default::default(),
            },
            graphite_core::vault::VaultBoardFrame {
                id: "f2".into(),
                name: "F2".into(),
                x: 10.0,
                y: 10.0,
                width: 100.0,
                height: 100.0,
                parent_frame_id: Some("f1".into()),
                extra: Default::default(),
            },
        ];
        assert!(crate::atlas::frames::would_create_frame_cycle(
            &frames, "f1", "f1"
        ));
        assert!(crate::atlas::frames::would_create_frame_cycle(
            &frames, "f1", "f2"
        ));
        assert!(!crate::atlas::frames::would_create_frame_cycle(
            &frames, "f2", "f1"
        ));
    }

    #[test]
    fn diagnostics_sort_recovery_first_and_component_extraction_validates() {
        let existing = vec!["component:button".to_string()];
        let el = serde_json::json!({"id": "el-1", "type": "card", "label": "HeroCard"});
        assert!(
            crate::atlas::component_editor::validate_component_extraction("", &existing, Some(&el))
                .is_err()
        );
        assert!(
            crate::atlas::component_editor::validate_component_extraction(
                "button",
                &existing,
                Some(&el)
            )
            .is_err()
        );
        assert!(
            crate::atlas::component_editor::validate_component_extraction(
                "HeroCard", &existing, None
            )
            .is_err()
        );
        assert!(
            crate::atlas::component_editor::validate_component_extraction(
                "HeroCard",
                &existing,
                Some(&el)
            )
            .is_ok()
        );

        let snap = graphite_core::vault::VaultSnapshot {
            handle: "h".into(),
            name: "n".into(),
            entry: None,
            root_path: ".".into(),
            revision: 1,
            resources: Vec::new(),
            reverse_references: Default::default(),
            conflicts: Vec::new(),
            diagnostics: vec![
                graphite_core::vault::VaultDiagnostic {
                    code: "WARN_LOW".into(),
                    message: "warn".into(),
                    relative_path: "a.json".into(),
                    resource_identity: None,
                    recovery_id: None,
                },
                graphite_core::vault::VaultDiagnostic {
                    code: "REC_FIRST".into(),
                    message: "staged".into(),
                    relative_path: ".graphite/staging".into(),
                    resource_identity: None,
                    recovery_id: Some("op-1".into()),
                },
            ],
            can_undo: false,
            can_redo: false,
        };
        let diags = crate::atlas::diagnostics::collect_atlas_diagnostics(&snap);
        assert!(diags.len() >= 2);
        assert_eq!(diags[0].staged_operation_id.as_deref(), Some("op-1"));
    }

    #[test]
    fn parent_trigger_elements_collect_parent_and_nested_components() {
        let make_res = |kind: &str, id: &str, name: &str, value: serde_json::Value| {
            graphite_core::vault::VaultResource {
                identity: format!("{kind}:{id}"),
                kind: kind.into(),
                id: id.into(),
                name: name.into(),
                relative_path: format!("{id}.json"),
                fingerprint: "fp".into(),
                stale: false,
                references: Vec::new(),
                value,
            }
        };

        let parent = make_res(
            "page",
            "profile",
            "Profile",
            serde_json::json!({
                "kind": "page",
                "id": "profile",
                "name": "Profile",
                "children": [
                    {
                        "id": "inst-top-bar",
                        "name": "Top Bar",
                        "component": { "kind": "component", "id": "top-bar" }
                    },
                    {
                        "id": "inst-save-btn",
                        "name": "Save",
                        "type": "button"
                    }
                ]
            }),
        );
        let top_bar = make_res(
            "component",
            "top-bar",
            "Top Bar",
            serde_json::json!({
                "kind": "component",
                "id": "top-bar",
                "name": "Top Bar",
                "children": [
                    { "id": "brand-text", "type": "text", "props": { "text": "LP" } },
                    { "id": "admin-btn", "name": "Admin", "type": "iconButton" },
                    {
                        "id": "inst-search",
                        "name": "Search",
                        "component": { "kind": "component", "id": "search-button" }
                    }
                ]
            }),
        );
        let search_btn = make_res(
            "component",
            "search-button",
            "Search Button",
            serde_json::json!({
                "kind": "component",
                "id": "search-button",
                "name": "Search Button",
                "children": [
                    {
                        "id": "cycle-back",
                        "component": { "kind": "component", "id": "top-bar" }
                    }
                ]
            }),
        );
        let resources = vec![parent.clone(), top_bar, search_btn];
        let collected =
            crate::atlas::inspector::collect_parent_trigger_elements(&parent, &resources);
        let names: Vec<&str> = collected.iter().map(|c| c.name.as_str()).collect();
        assert!(names.contains(&"Save"));
        assert!(names.contains(&"Admin"));
        assert!(names.contains(&"Top Bar"));
        assert!(names.contains(&"Search"));
        assert!(
            !names.contains(&"LP"),
            "plain text inside nested component should be skipped"
        );

        let admin = collected.iter().find(|c| c.name == "Admin").unwrap();
        assert_eq!(admin.kind_label, "Top Bar · iconButton");
        let search = collected.iter().find(|c| c.name == "Search").unwrap();
        assert_eq!(
            search.component_identity.as_deref(),
            Some("component:search-button")
        );
        assert_eq!(search.kind_label, "Top Bar · component");

        // Wire labels should not double-prefix legacy "Click '...'" labels.
        let state_page_new = make_res(
            "page",
            "profile-search",
            "Profile (Search)",
            serde_json::json!({
                "kind": "page",
                "id": "profile-search",
                "name": "Profile (Search)",
                "stateOf": {
                    "page": "page:profile",
                    "trigger": "action",
                    "label": "Search",
                    "component": "component:search-button"
                }
            }),
        );
        let state_page_legacy = make_res(
            "page",
            "profile-edit",
            "Profile (Edit)",
            serde_json::json!({
                "kind": "page",
                "id": "profile-edit",
                "name": "Profile (Edit)",
                "stateOf": {
                    "page": "page:profile",
                    "trigger": "action",
                    "label": "Click 'Edit'"
                }
            }),
        );
        let pages = [&parent, &state_page_new, &state_page_legacy];
        let components = std::collections::HashMap::new();
        let wires = crate::atlas::page_flow::derive_page_flow_wires(&pages, None, &components);
        let labels: Vec<&str> = wires.iter().filter_map(|w| w.label.as_deref()).collect();
        assert!(labels.contains(&"Click: Search"));
        assert!(labels.contains(&"Click 'Edit'"));
    }
}
