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
