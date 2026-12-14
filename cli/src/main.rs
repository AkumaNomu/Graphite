use std::env;
#[cfg(windows)]
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod plan;

const LOCAL_IPC_SCHEMA_VERSION: u32 = 1;
const LAUNCH_WAIT_TIMEOUT: Duration = Duration::from_secs(8);
const LAUNCH_POLL_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Debug, Parser)]
#[command(
    name = "graphite-cli",
    version,
    about = "Local CLI bridge for the Graffiti desktop workspace"
)]
struct Cli {
    /// Output machine-readable JSON
    #[arg(long, global = true)]
    json: bool,

    /// Do not auto-launch Graffiti if it is not running
    #[arg(long, global = true)]
    no_launch: bool,

    #[command(subcommand)]
    command: TopCommand,
}

#[derive(Debug, Subcommand)]
enum TopCommand {
    /// Open a document in the main Graffiti workspace
    Open {
        /// Path to the document
        path: PathBuf,
    },
    /// Open a document in a standalone Graffiti viewer window
    View {
        /// Path to the document
        path: PathBuf,
    },
    /// Sticky note commands
    Note {
        #[command(subcommand)]
        action: NoteAction,
    },
    /// Project commands
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
    /// Validate a JSON artifact or diagram spec offline
    Validate {
        /// Path to the JSON or Mermaid artifact file
        path: PathBuf,
    },
    /// List blueprint resource identities, paths, references, and diagnostics offline
    InspectVault {
        /// Directory containing graphite.json
        root: PathBuf,
        /// Limit output to an exact kind:id. Repeat to inspect multiple resources.
        #[arg(long = "resource", value_name = "KIND:ID")]
        resources: Vec<String>,
    },
    /// Check a proposal against a vault and render it as Markdown for review
    PreviewPlan {
        /// Directory containing graphite.json
        root: PathBuf,
        /// Blueprint proposal JSON file
        plan: PathBuf,
    },
    /// Check whether Graffiti is running and reachable over local IPC
    Status(StatusArgs),
    /// Fetch runtime and persistence diagnostics from the running Graffiti instance
    Diagnostics,
}

#[derive(Debug, Args)]
struct StatusArgs {
    /// Launch Graffiti if it is not currently running
    #[arg(long)]
    launch: bool,
}

#[derive(Debug, Subcommand)]
enum NoteAction {
    /// Create a persistent sticky note and open its window
    Create {
        /// Body text of the sticky note
        #[arg(long)]
        text: String,
        /// Optional title
        #[arg(long)]
        title: Option<String>,
        /// Optional associated project ID
        #[arg(long = "project")]
        project_id: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum ProjectAction {
    /// List configured projects
    List,
    /// Open a project inside the Graffiti workspace
    Open {
        /// Project ID
        id: String,
    },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum LocalIpcCommand {
    Status,
    Diagnostics,
    OpenDocument {
        path: String,
    },
    ViewDocument {
        path: String,
    },
    NoteCreate {
        title: Option<String>,
        text: String,
        project_id: Option<String>,
    },
    ProjectList,
    ProjectOpen {
        project_id: String,
    },
}

#[derive(Debug, Clone, Serialize)]
struct LocalIpcRequest {
    schema_version: u32,
    request_id: String,
    command: LocalIpcCommand,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct LocalIpcResponse {
    schema_version: u32,
    request_id: String,
    ok: bool,
    code: Option<String>,
    message: Option<String>,
    data: Option<Value>,
}

fn pipe_name_for_current_user() -> String {
    #[cfg(target_os = "linux")]
    {
        env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .map(|path| {
                path.join("graphite-v01.sock")
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let raw_user = env::var("USERNAME")
            .or_else(|_| env::var("USER"))
            .unwrap_or_else(|_| "local".to_string());
        let sanitized: String = raw_user
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        format!(r"\\.\pipe\graphite-v01-{sanitized}")
    }
}

fn next_request_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("cli-{}-{nanos}", std::process::id())
}

fn resolve_cli_path(path: &Path) -> Result<String, String> {
    if path.as_os_str().is_empty() {
        return Err("Path cannot be empty.".to_string());
    }
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|err| format!("Failed to resolve current directory: {err}"))?
            .join(path)
    };
    let canonical = std::fs::canonicalize(&joined).unwrap_or(joined);
    let raw = canonical.to_string_lossy().to_string();
    Ok(raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string())
}

fn send_pipe_request(
    pipe_name: &str,
    request: &LocalIpcRequest,
) -> Result<LocalIpcResponse, String> {
    #[cfg(windows)]
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe_name)
        .map_err(|err| format!("Failed to connect to Graphite pipe '{pipe_name}': {err}"))?;
    #[cfg(target_os = "linux")]
    let mut file = {
        if pipe_name.is_empty() {
            return Err("XDG_RUNTIME_DIR is not set; local IPC is unavailable.".to_string());
        }
        let socket = std::os::unix::net::UnixStream::connect(pipe_name)
            .map_err(|err| format!("Failed to connect to Graphite socket '{pipe_name}': {err}"))?;
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|err| err.to_string())?;
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|err| err.to_string())?;
        socket
    };

    let mut payload =
        serde_json::to_string(request).map_err(|err| format!("Serialize error: {err}"))?;
    payload.push('\n');
    file.write_all(payload.as_bytes())
        .map_err(|err| format!("Write error on Graphite pipe: {err}"))?;
    file.flush()
        .map_err(|err| format!("Flush error on Graphite pipe: {err}"))?;

    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let bytes = reader
        .read_line(&mut line)
        .map_err(|err| format!("Read error from Graphite pipe: {err}"))?;
    if bytes == 0 {
        return Err("Graphite closed the IPC connection without responding.".to_string());
    }
    serde_json::from_str::<LocalIpcResponse>(line.trim())
        .map_err(|err| format!("Invalid IPC response JSON: {err}"))
}

fn find_desktop_executable() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("GRAPHITE_EXE") {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Ok(current_exe) = env::current_exe()
        && let Some(dir) = current_exe.parent()
    {
        for name in if cfg!(windows) {
            [
                "Graffiti.exe",
                "graffiti.exe",
                "graphite.exe",
                "Graphite.exe",
            ]
        } else {
            ["graffiti", "Graffiti", "graphite", "Graphite"]
        } {
            let sibling = dir.join(name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }

    if let Ok(cwd) = env::current_dir() {
        let candidates: &[&str] = if cfg!(windows) {
            &[
                "src-gpui/target/release/graphite.exe",
                "src-gpui/target/debug/graphite.exe",
                "src-tauri/target/release/graphite.exe",
                "src-tauri/target/debug/graphite.exe",
            ]
        } else {
            &[
                "src-tauri/target/release/graphite",
                "src-tauri/target/debug/graphite",
                "src-gpui/target/release/graphite",
                "src-gpui/target/debug/graphite",
            ]
        };
        for rel in candidates {
            let candidate = cwd.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(windows)]
    {
        for env_key in ["LOCALAPPDATA", "ProgramFiles", "PROGRAMFILES(X86)"] {
            if let Ok(base) = env::var(env_key) {
                let base_path = PathBuf::from(base);
                for rel in [
                    "Programs/Graffiti/Graffiti.exe",
                    "Programs/Graffiti/graffiti.exe",
                    "Graffiti/Graffiti.exe",
                    "Graffiti/graffiti.exe",
                    "Programs/Graphite/Graphite.exe",
                    "Programs/Graphite/graphite.exe",
                    "Graphite/Graphite.exe",
                    "Graphite/graphite.exe",
                ] {
                    let candidate = base_path.join(rel);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

fn launch_desktop_app() -> Result<(), String> {
    let exe = find_desktop_executable().ok_or_else(|| {
        "Could not locate Graffiti (set GRAPHITE_EXE if installed elsewhere).".to_string()
    })?;
    Command::new(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("Failed to launch '{}': {err}", exe.display()))?;
    Ok(())
}

fn send_with_optional_launch(
    command: LocalIpcCommand,
    allow_launch: bool,
) -> Result<LocalIpcResponse, String> {
    let pipe_name = pipe_name_for_current_user();
    let request = LocalIpcRequest {
        schema_version: LOCAL_IPC_SCHEMA_VERSION,
        request_id: next_request_id(),
        command,
    };

    match send_pipe_request(&pipe_name, &request) {
        Ok(resp) => Ok(resp),
        Err(first_err) => {
            if !allow_launch {
                return Err(first_err);
            }
            launch_desktop_app()?;
            let deadline = Instant::now() + LAUNCH_WAIT_TIMEOUT;
            loop {
                thread::sleep(LAUNCH_POLL_INTERVAL);
                if let Ok(resp) = send_pipe_request(&pipe_name, &request) {
                    return Ok(resp);
                }
                if Instant::now() >= deadline {
                    return Err(format!(
                        "Launched Graphite, but local IPC pipe '{pipe_name}' did not become ready within {}s.",
                        LAUNCH_WAIT_TIMEOUT.as_secs()
                    ));
                }
            }
        }
    }
}

fn print_human_output(command: &TopCommand, data: &Value) {
    match command {
        TopCommand::Project {
            action: ProjectAction::List,
        } => {
            if let Some(items) = data.as_array() {
                if items.is_empty() {
                    println!("No projects registered.");
                    return;
                }
                for item in items {
                    let id = item.get("id").and_then(Value::as_str).unwrap_or("-");
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("-");
                    let status = item.get("status").and_then(Value::as_str).unwrap_or("-");
                    println!("{id}\t{name}\t[{status}]");
                }
                return;
            }
        }
        TopCommand::Status(_) => {
            let running = data
                .get("running")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if running {
                let version = data.get("version").and_then(Value::as_str).unwrap_or("?");
                println!("Graffiti is running (v{version}).");
                if let Some(inbox_dir) = data.get("inboxDir").and_then(Value::as_str) {
                    println!("Inbox: {inbox_dir}");
                }
            } else {
                println!("Graffiti is not running.");
            }
            return;
        }
        _ => {}
    }

    if let Ok(pretty) = serde_json::to_string_pretty(data) {
        println!("{pretty}");
    }
}

fn validate_local_artifact_file(path: &Path) -> Result<Value, String> {
    let raw =
        std::fs::read(path).map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    if raw.len() > 2 * 1024 * 1024 {
        return Err("Artifact file exceeds 2 MiB size limit.".to_string());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if ext == "mmd" {
        let txt = std::str::from_utf8(&raw)
            .map_err(|_| "Mermaid file must be valid UTF-8.".to_string())?;
        if txt.trim().is_empty() {
            return Err("Mermaid file cannot be empty.".to_string());
        }
        return Ok(serde_json::json!({
            "kind": "mermaid",
            "valid": true,
            "bytes": raw.len(),
        }));
    }

    let val: Value = serde_json::from_slice(&raw).map_err(|e| format!("Invalid JSON: {e}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Artifact JSON root must be an object.".to_string())?;

    if path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("manifest.json"))
    {
        if obj.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err("manifest.json requires schema_version: 1".to_string());
        }
        for req_key in ["source", "title", "document"] {
            if obj
                .get(req_key)
                .and_then(Value::as_str)
                .map(str::trim)
                .is_none_or(str::is_empty)
            {
                return Err(format!("manifest.json missing non-empty '{req_key}'"));
            }
        }
        return Ok(serde_json::json!({ "kind": "agent_manifest_v1", "valid": true }));
    }

    if obj.get("schemaVersion").and_then(Value::as_u64) != Some(1) {
        return Err("Artifact requires schemaVersion: 1".to_string());
    }

    let kind = if obj.get("output").is_some() && obj.get("inputs").is_some() {
        let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
        if id.is_empty() || id.starts_with("builtin.") {
            return Err("template_definition requires a non-empty non-builtin id".to_string());
        }
        "template_definition"
    } else if obj.get("nodes").is_some() && obj.get("edges").is_some() {
        "diagram_spec"
    } else if obj.get("events").is_some() && obj.get("pseudocode").is_some() {
        let events = obj.get("events").and_then(Value::as_array);
        if events.is_none_or(Vec::is_empty) {
            return Err("trace artifact requires non-empty events array".to_string());
        }
        "trace"
    } else if obj.get("presetId").is_some() {
        "visualization_spec"
    } else if obj.get("algorithmId").is_some() {
        "algorithm_config"
    } else {
        return Err("Unrecognized Graphite artifact JSON schema".to_string());
    };

    Ok(serde_json::json!({
        "kind": kind,
        "valid": true,
        "bytes": raw.len(),
    }))
}

fn run(cli: Cli) -> Result<(), (String, bool)> {
    if let TopCommand::PreviewPlan { ref root, ref plan } = cli.command {
        let inventory = graphite_core::vault::inspect_vault(root)
            .map_err(|error| (error.to_string(), cli.json))?;
        let markdown =
            plan::preview_plan(root, &inventory, plan).map_err(|error| (error, cli.json))?;
        if cli.json {
            println!(
                "{}",
                serde_json::json!({"ok": true, "data": {"markdown": markdown}})
            );
        } else {
            print!("{markdown}");
        }
        return Ok(());
    }
    if let TopCommand::InspectVault {
        ref root,
        ref resources,
    } = cli.command
    {
        let mut inventory = graphite_core::vault::inspect_vault(root)
            .map_err(|error| (error.to_string(), cli.json))?;
        let mut incoming = std::collections::BTreeMap::<String, Vec<String>>::new();
        if !resources.is_empty() {
            for id in resources {
                if !inventory.resources.iter().any(|item| &item.identity == id) {
                    return Err((
                        format!("Resource '{id}' was not found in the vault."),
                        cli.json,
                    ));
                }
                incoming.entry(id.clone()).or_default();
            }
            for resource in &inventory.resources {
                for target in &resource.references {
                    if let Some(sources) = incoming.get_mut(target) {
                        sources.push(resource.identity.clone());
                    }
                }
            }
            inventory
                .resources
                .retain(|item| incoming.contains_key(&item.identity));
            inventory.diagnostics.retain(|diagnostic| {
                if let Some(id) = &diagnostic.resource_identity {
                    return incoming.contains_key(id);
                }
                inventory.resources.iter().any(|item| {
                    item.relative_path == diagnostic.relative_path
                        || item
                            .relative_path
                            .strip_prefix(diagnostic.relative_path.as_str())
                            .is_some_and(|suffix| suffix.starts_with('#'))
                })
            });
        }
        if cli.json {
            let mut result =
                serde_json::to_value(&inventory).map_err(|error| (error.to_string(), true))?;
            if !incoming.is_empty() {
                result["incomingReferences"] = serde_json::json!(incoming);
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({"ok": true, "data": result}))
                    .map_err(|error| (error.to_string(), true))?
            );
        } else {
            println!(
                "{} ({} resources)",
                inventory.manifest.name,
                inventory.resources.len()
            );
            for resource in inventory.resources {
                println!(
                    "{}\t{}\t{}",
                    resource.identity, resource.relative_path, resource.name
                );
                if let Some(sources) = incoming.get(&resource.identity) {
                    for target in resource.references {
                        println!("  references\t{target}");
                    }
                    for source in sources {
                        println!("  referenced by\t{source}");
                    }
                }
            }
            for diagnostic in inventory.diagnostics {
                println!(
                    "{}\t{}\t{}",
                    diagnostic.code, diagnostic.relative_path, diagnostic.message
                );
            }
        }
        return Ok(());
    }
    if let TopCommand::Validate { ref path } = cli.command {
        match validate_local_artifact_file(path) {
            Ok(info) => {
                if cli.json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "ok": true,
                            "data": info,
                        }))
                        .unwrap_or_default()
                    );
                } else {
                    println!(
                        "Valid {} artifact ({})",
                        info.get("kind")
                            .and_then(Value::as_str)
                            .unwrap_or("artifact"),
                        path.display()
                    );
                }
                return Ok(());
            }
            Err(msg) => {
                if cli.json {
                    let err_json = serde_json::json!({
                        "ok": false,
                        "code": "ARTIFACT_VALIDATION_FAILED",
                        "message": msg,
                    });
                    eprintln!(
                        "{}",
                        serde_json::to_string_pretty(&err_json).unwrap_or_default()
                    );
                    return Err(("".to_string(), true));
                }
                return Err((msg, false));
            }
        }
    }

    let pipe_name = pipe_name_for_current_user();
    let (ipc_command, should_launch) = match &cli.command {
        TopCommand::Open { path } => (
            LocalIpcCommand::OpenDocument {
                path: resolve_cli_path(path).map_err(|e| (e, cli.json))?,
            },
            !cli.no_launch,
        ),
        TopCommand::View { path } => (
            LocalIpcCommand::ViewDocument {
                path: resolve_cli_path(path).map_err(|e| (e, cli.json))?,
            },
            !cli.no_launch,
        ),
        TopCommand::Note {
            action:
                NoteAction::Create {
                    text,
                    title,
                    project_id,
                },
        } => (
            LocalIpcCommand::NoteCreate {
                title: title.clone(),
                text: text.clone(),
                project_id: project_id.clone(),
            },
            !cli.no_launch,
        ),
        TopCommand::Project {
            action: ProjectAction::List,
        } => (LocalIpcCommand::ProjectList, !cli.no_launch),
        TopCommand::Project {
            action: ProjectAction::Open { id },
        } => (
            LocalIpcCommand::ProjectOpen {
                project_id: id.clone(),
            },
            !cli.no_launch,
        ),
        TopCommand::Status(args) => {
            if !args.launch {
                let req = LocalIpcRequest {
                    schema_version: LOCAL_IPC_SCHEMA_VERSION,
                    request_id: next_request_id(),
                    command: LocalIpcCommand::Status,
                };
                match send_pipe_request(&pipe_name, &req) {
                    Ok(resp) if resp.ok => {
                        let data = resp.data.unwrap_or(Value::Null);
                        if cli.json {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&serde_json::json!({
                                    "ok": true,
                                    "data": data,
                                }))
                                .unwrap_or_default()
                            );
                        } else {
                            print_human_output(&cli.command, &data);
                        }
                        return Ok(());
                    }
                    Ok(resp) => {
                        return Err((
                            resp.message
                                .unwrap_or_else(|| "Unknown IPC error".to_string()),
                            cli.json,
                        ));
                    }
                    Err(_) => {
                        let offline = serde_json::json!({
                            "running": false,
                            "pipe": pipe_name,
                        });
                        if cli.json {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&serde_json::json!({
                                    "ok": true,
                                    "data": offline,
                                }))
                                .unwrap_or_default()
                            );
                        } else {
                            print_human_output(&cli.command, &offline);
                        }
                        return Ok(());
                    }
                }
            }
            (LocalIpcCommand::Status, !cli.no_launch)
        }
        TopCommand::Diagnostics => (LocalIpcCommand::Diagnostics, !cli.no_launch),
        TopCommand::Validate { .. }
        | TopCommand::InspectVault { .. }
        | TopCommand::PreviewPlan { .. } => {
            unreachable!("handled above")
        }
    };

    let response =
        send_with_optional_launch(ipc_command, should_launch).map_err(|msg| (msg, cli.json))?;

    if !response.ok {
        let code = response.code.unwrap_or_else(|| "IPC_ERROR".to_string());
        let message = response
            .message
            .unwrap_or_else(|| "Graphite returned an error.".to_string());
        if cli.json {
            let err_json = serde_json::json!({
                "ok": false,
                "code": code,
                "message": message,
            });
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&err_json).unwrap_or_default()
            );
            return Err(("".to_string(), true));
        }
        return Err((format!("[{code}] {message}"), false));
    }

    let data = response.data.unwrap_or(Value::Null);
    if cli.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "data": data,
            }))
            .unwrap_or_default()
        );
    } else {
        print_human_output(&cli.command, &data);
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err((msg, already_printed_json)) => {
            if !already_printed_json {
                eprintln!("{msg}");
            } else if !msg.is_empty() {
                let err_json = serde_json::json!({
                    "ok": false,
                    "code": "CLI_RUNTIME_ERROR",
                    "message": msg,
                });
                eprintln!(
                    "{}",
                    serde_json::to_string_pretty(&err_json).unwrap_or_default()
                );
            }
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn exchanges_json_over_unix_socket() {
        use std::os::unix::net::UnixListener;
        let path = env::temp_dir().join(format!("graphite-cli-test-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&path).expect("bind socket");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept client");
            let mut line = String::new();
            BufReader::new(stream.try_clone().expect("clone socket"))
                .read_line(&mut line)
                .expect("read request");
            let request: serde_json::Value = serde_json::from_str(&line).expect("request JSON");
            assert_eq!(request["command"]["action"], "status");
            writeln!(stream, "{}", serde_json::json!({"schema_version":1,"request_id":"test","ok":true,"code":null,"message":null,"data":{}})).expect("write response");
        });
        let request = LocalIpcRequest {
            schema_version: 1,
            request_id: "test".into(),
            command: LocalIpcCommand::Status,
        };
        assert!(
            send_pipe_request(path.to_str().expect("socket path"), &request)
                .expect("response")
                .ok
        );
        server.join().expect("server thread");
        std::fs::remove_file(path).expect("remove socket");
    }

    #[test]
    fn parses_expected_subcommands_and_flags() {
        let cli = Cli::try_parse_from([
            "graphite-cli",
            "--json",
            "note",
            "create",
            "--title",
            "Quick",
            "--text",
            "Check parser",
            "--project",
            "proj-1",
        ])
        .expect("note create should parse");
        assert!(cli.json);
        match cli.command {
            TopCommand::Note {
                action:
                    NoteAction::Create {
                        title,
                        text,
                        project_id,
                    },
            } => {
                assert_eq!(title.as_deref(), Some("Quick"));
                assert_eq!(text, "Check parser");
                assert_eq!(project_id.as_deref(), Some("proj-1"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let open =
            Cli::try_parse_from(["graphite-cli", "open", "README.md"]).expect("open should parse");
        assert!(matches!(open.command, TopCommand::Open { .. }));

        let val = Cli::try_parse_from(["graphite-cli", "validate", "diagram.json"])
            .expect("validate should parse");
        assert!(matches!(val.command, TopCommand::Validate { .. }));
    }

    #[test]
    fn rejects_invalid_args_cleanly() {
        let err = Cli::try_parse_from(["graphite-cli", "note", "create"])
            .expect_err("missing --text should fail");
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn resolves_relative_paths_against_cwd() {
        let resolved = resolve_cli_path(Path::new("Cargo.toml")).expect("path resolves");
        assert!(Path::new(&resolved).is_absolute());
        assert!(resolved.ends_with("Cargo.toml"));
    }

    #[test]
    fn validates_offline_artifact_schemas() {
        let dir = env::temp_dir().join(format!("graphite_cli_val_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("diagram.json");
        std::fs::write(
            &good,
            r#"{"schemaVersion":1,"id":"agent.d1","title":"Demo","nodes":[],"edges":[]}"#,
        )
        .unwrap();
        let ok = validate_local_artifact_file(&good).expect("diagram should validate");
        assert_eq!(ok.get("kind").and_then(Value::as_str), Some("diagram_spec"));

        let bad = dir.join("bad.json");
        std::fs::write(&bad, r#"{"schemaVersion":99}"#).unwrap();
        assert!(validate_local_artifact_file(&bad).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
