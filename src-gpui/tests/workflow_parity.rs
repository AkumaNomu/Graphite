use std::fs;
use std::path::{Path, PathBuf};

use graphite_core::initialize;
use graphite_core::storage::paths::AppDirectories;
use graphite_core::vault::VaultManifest;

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
fn opening_vault_does_not_rewrite_source_files_and_supports_undo_redo() {
    let sample = PathBuf::from("../examples/blueprint-vault");
    if !sample.is_dir() {
        return;
    }

    let root =
        std::env::temp_dir().join(format!("graphite_workflow_parity_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let vault_copy = root.join("vault");
    copy_dir_recursive(&sample, &vault_copy);

    let manifest_before = fs::read(vault_copy.join("graphite.json")).unwrap();
    let dirs = AppDirectories::from_roots(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("logs"),
        root.join("temp"),
    );
    let state = initialize(dirs).expect("core init");

    let snap = state.vaults.open_vault(&vault_copy).expect("open vault");
    assert!(!snap.resources.is_empty());

    // Opening must not rewrite graphite.json
    let manifest_after = fs::read(vault_copy.join("graphite.json")).unwrap();
    assert_eq!(manifest_before, manifest_after);

    // Create, undo, redo on a new resource
    let created = state
        .vaults
        .create_resource(
            &snap.handle,
            serde_json::json!({
                "kind": "page",
                "id": "parity-test-page",
                "name": "Parity Test Page",
                "route": "/parity-test"
            }),
        )
        .expect("create page");
    assert_eq!(created.identity, "page:parity-test-page");

    let undone = state.vaults.undo_resource_edit(&snap.handle).expect("undo");
    assert!(
        !undone
            .snapshot
            .resources
            .iter()
            .any(|r| r.identity == "page:parity-test-page")
    );

    let redone = state.vaults.redo_resource_edit(&snap.handle).expect("redo");
    assert!(
        redone
            .snapshot
            .resources
            .iter()
            .any(|r| r.identity == "page:parity-test-page")
    );

    let _ = VaultManifest {
        format: "graphite.blueprint".into(),
        version: 1,
        id: "x".into(),
        name: "x".into(),
        description: None,
        platforms: vec![],
        entry: None,
    };

    let _ = fs::remove_dir_all(&root);
}
