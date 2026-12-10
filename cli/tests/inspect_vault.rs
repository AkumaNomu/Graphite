use std::path::Path;
use std::process::Command;

#[test]
fn reports_resource_locations_and_references_as_json() {
    let vault = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/blueprint-vault");
    let output = Command::new(env!("CARGO_BIN_EXE_graphite-cli"))
        .args(["--json", "inspect-vault"])
        .arg(&vault)
        .output()
        .expect("run graphite-cli");
    assert!(output.status.success(), "{:?}", output.stderr);
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["ok"], true);
    assert_eq!(response["data"]["manifest"]["entry"], "page:landing");
    let resources = response["data"]["resources"].as_array().unwrap();
    let landing = resources
        .iter()
        .find(|value| value["identity"] == "page:landing")
        .expect("find the entry page");
    let relative = landing["relativePath"].as_str().unwrap();
    let (source_path, member) = relative
        .split_once('#')
        .expect("collection member location");
    assert!(vault.join(source_path).is_file());
    assert_eq!(member, "pages[0]");
    assert!(!landing["references"].as_array().unwrap().is_empty());
    assert!(response["data"]["diagnostics"].is_array());
}

#[test]
fn inspects_selected_vault_resources_and_reports_their_incoming_references() {
    let vault = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/blueprint-vault");
    let run = |resources: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_graphite-cli"))
            .args(["--json", "inspect-vault"])
            .arg(&vault)
            .args(resources.iter().flat_map(|id| ["--resource", id]))
            .output()
            .expect("inspect vault")
    };
    let output = run(&["page:landing", "component:bottom-navigation"]);
    assert!(output.status.success(), "{:?}", output.stderr);
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["data"]["resources"].as_array().unwrap().len(), 2);
    assert!(
        response["data"]["incomingReferences"]["component:bottom-navigation"]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == "page:landing")
    );
    assert!(!run(&["page:missing"]).status.success());
}

#[test]
fn previews_proposed_locations_and_relationship_changes() {
    let vault = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/blueprint-vault");
    let proposal =
        std::env::temp_dir().join(format!("graphite-proposal-{}.json", std::process::id()));
    let inspect = |target| {
        let plan = serde_json::json!({
            "schemaVersion": 1,
            "intent": "Add an onboarding guide.",
            "changes": [
                {"action": "add", "identity": "page:guide", "relativePath": "pages/guide.json",
                 "summary": "Explain the first three steps."},
                {"action": "edit", "identity": "page:landing", "references": [target],
                 "summary": "Link to the guide."}
            ]
        });
        std::fs::write(&proposal, plan.to_string()).unwrap();
        Command::new(env!("CARGO_BIN_EXE_graphite-cli"))
            .arg("preview-plan")
            .arg(&vault)
            .arg(&proposal)
            .output()
            .expect("render proposal")
    };
    let output = inspect("page:guide");
    assert!(output.status.success(), "{:?}", output.stderr);
    let markdown = String::from_utf8(output.stdout).unwrap();
    assert!(markdown.contains("Source: pages/guide.json"));
    assert!(markdown.contains("Source: pages/pages.collection.json"));
    assert!(markdown.contains("Add reference to page:guide"));
    assert!(markdown.contains("Remove reference to component:bottom-navigation"));
    let output = inspect("page:missing");
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("unavailable target 'page:missing'")
    );
    std::fs::remove_file(proposal).unwrap();
}

#[test]
fn refuses_removals_that_leave_live_references() {
    let vault = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/blueprint-vault");
    let proposal = std::env::temp_dir().join(format!(
        "graphite-proposal-removal-{}.json",
        std::process::id()
    ));
    for (id, message) in [
        (
            "component:bottom-navigation",
            "still references 'component:bottom-navigation'",
        ),
        ("page:landing", "vault entry in graphite.json"),
    ] {
        let plan = serde_json::json!({
            "schemaVersion": 1,
            "intent": "Remove the old resource.",
            "changes": [{"action": "remove", "identity": id, "summary": "Remove the resource."}]
        });
        std::fs::write(&proposal, plan.to_string()).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_graphite-cli"))
            .arg("preview-plan")
            .arg(&vault)
            .arg(&proposal)
            .output()
            .expect("render removal proposal");
        assert!(!result.status.success());
        assert!(String::from_utf8(result.stderr).unwrap().contains(message));
    }
    std::fs::remove_file(proposal).unwrap();
}
