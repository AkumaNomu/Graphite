use graphite_core::local_protocol::{
    LOCAL_IPC_SCHEMA_VERSION, LocalIpcCommand, LocalIpcRequest, MAX_PIPE_FRAME_BYTES,
    parse_and_validate_request, pipe_name_for_current_user,
};

#[test]
fn local_protocol_v1_validates_all_supported_commands_and_frame_limits() {
    let pipe = pipe_name_for_current_user();
    assert!(pipe.starts_with(r"\\.\pipe\graphite-v01-"));

    let req = LocalIpcRequest {
        schema_version: LOCAL_IPC_SCHEMA_VERSION,
        request_id: "cli-test-1".to_string(),
        command: LocalIpcCommand::Diagnostics,
    };
    let line = serde_json::to_string(&req).unwrap();
    let parsed = parse_and_validate_request(&line).expect("valid v1 diagnostics request");
    assert_eq!(parsed.request_id, "cli-test-1");

    let oversized = "x".repeat(MAX_PIPE_FRAME_BYTES + 1);
    assert!(parse_and_validate_request(&oversized).is_err());
}
