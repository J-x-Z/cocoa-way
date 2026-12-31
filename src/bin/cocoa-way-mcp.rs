use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[path = "../acceleration.rs"]
mod acceleration;
#[path = "../control_client.rs"]
mod control_client;
#[allow(dead_code)]
#[path = "../control_protocol.rs"]
mod control_protocol;
#[cfg(feature = "desktop-seat-lab")]
#[path = "../desktop_seat.rs"]
mod desktop_seat;
#[path = "../game_preview.rs"]
mod game_preview;
#[path = "../guest_desktop.rs"]
mod guest_desktop;
#[path = "../preview_identity.rs"]
mod preview_identity;
#[path = "../runtime_guide.rs"]
mod runtime_guide;
#[path = "../transport_plan.rs"]
mod transport_plan;

use control_protocol::ControlRequest;

const LATEST_PROTOCOL: &str = "2025-11-25";
const SUPPORTED_PROTOCOLS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_MCP_FRAME_BYTES: usize = 64 * 1024;

fn main() {
    let options = parse_arguments(std::env::args().skip(1)).unwrap_or_else(|error| fail(&error));
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    let mut initialized = false;
    let mut input = stdin.lock();

    loop {
        let line = match read_mcp_frame(&mut input) {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => {
                eprintln!("cocoa-way-mcp: failed to read stdin: {error}");
                break;
            }
        };
        let response = match line {
            line if line.trim().is_empty() => None,
            line => match serde_json::from_str::<Value>(&line) {
                Ok(message) => handle_message(
                    &message,
                    &options.socket,
                    &mut initialized,
                    options.allow_control,
                ),
                Err(error) => Some(json_rpc_error(
                    Value::Null,
                    -32700,
                    format!("Parse error: {error}"),
                )),
            },
        };
        if let Some(response) = response {
            match serde_json::to_string(&response) {
                Ok(encoded) => {
                    if writeln!(stdout, "{encoded}").is_err() || stdout.flush().is_err() {
                        break;
                    }
                }
                Err(error) => {
                    eprintln!("cocoa-way-mcp: failed to encode response: {error}");
                    break;
                }
            }
        }
    }
}

fn read_mcp_frame(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut frame = Vec::new();
    input
        .take((MAX_MCP_FRAME_BYTES + 2) as u64)
        .read_until(b'\n', &mut frame)?;
    if frame.is_empty() {
        return Ok(None);
    }
    if frame.last() == Some(&b'\n') {
        frame.pop();
    }
    if frame.len() > MAX_MCP_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "MCP frame exceeds 64 KiB",
        ));
    }
    String::from_utf8(frame)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

struct Options {
    socket: PathBuf,
    allow_control: bool,
}

fn parse_arguments(arguments: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut arguments = arguments.into_iter();
    let mut socket = None;
    let mut allow_control = false;
    let usage = "usage: cocoa-way-mcp [--socket PATH] [--allow-control] (read-only by default)";
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--socket" if socket.is_none() => {
                let path = arguments.next().ok_or(usage)?;
                if path.is_empty() || path.starts_with("--") {
                    return Err(usage.into());
                }
                socket = Some(PathBuf::from(path));
            }
            "--allow-control" if !allow_control => allow_control = true,
            _ => return Err(usage.into()),
        }
    }
    Ok(Options {
        socket: socket.unwrap_or_else(control_client::default_socket_path),
        allow_control,
    })
}

fn handle_message(
    message: &Value,
    socket: &Path,
    initialized: &mut bool,
    allow_control: bool,
) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(json_rpc_error(Value::Null, -32600, "Invalid Request"));
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Some(json_rpc_error(
            object.get("id").cloned().unwrap_or(Value::Null),
            -32600,
            "Invalid Request",
        ));
    }
    let method = object.get("method").and_then(Value::as_str)?;
    let id = object.get("id").cloned();
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));

    if id.is_none() {
        if method == "notifications/initialized" {
            *initialized = true;
        }
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    if id.is_null() {
        return Some(json_rpc_error(id, -32600, "Request id must not be null"));
    }

    match method {
        "initialize" => Some(json_rpc_success(
            id,
            initialize_result(&params, allow_control),
        )),
        "ping" => Some(json_rpc_success(id, json!({}))),
        "tools/list" if *initialized => Some(json_rpc_success(
            id,
            json!({ "tools": tools(allow_control) }),
        )),
        "tools/call" if *initialized => match call_tool(&params, socket, allow_control) {
            Ok(result) => Some(json_rpc_success(id, result)),
            Err(error) => Some(json_rpc_error(id, -32602, error)),
        },
        "tools/list" | "tools/call" => {
            Some(json_rpc_error(id, -32002, "Server is not initialized"))
        }
        _ => Some(json_rpc_error(id, -32601, "Method not found")),
    }
}

fn server_info(preview: bool) -> Value {
    let (title, version) = if preview {
        (preview_identity::LABEL, preview_identity::VERSION)
    } else {
        ("Cocoa-Way Local Control", preview_identity::BASELINE)
    };
    json!({
        "name": "cocoa-way-mcp",
        "title": title,
        "version": version,
        "description": "Local diagnostics and guided setup, with explicitly opt-in bounded application/display controls."
    })
}

fn initialize_result(params: &Value, allow_control: bool) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(LATEST_PROTOCOL);
    let protocol = if SUPPORTED_PROTOCOLS.contains(&requested) {
        requested
    } else {
        LATEST_PROTOCOL
    };
    json!({
        "protocolVersion": protocol,
        "capabilities": { "tools": {} },
        "serverInfo": server_info(preview_identity::is_preview()),
        "instructions": if allow_control {
            "Local control was explicitly enabled with --allow-control. Read-only diagnostics and templates remain available. Only the listed panel, profile check/launch/stop, and managed display controls are permitted. Profile actions require persistent 32-lowercase-hex IDs, never names, indices, commands, or config writes. Queue acceptance is not completion or success; inspect status, tasks, running, and displays afterward. No container/image/volume delete, shell execution, or file/network settings APIs are exposed."
        } else {
            "This server is local and read-only. Use diagnostics and template tools without saving or launching anything. Mutating tools are neither listed nor callable. Only an explicit server restart with --allow-control enables bounded panel/profile/display controls; tool arguments cannot enable control. Review generated setup in Cocoa-Way. No container/image/volume delete, shell execution, or file/network settings APIs are exposed."
        }
    })
}

fn tools(allow_control: bool) -> Vec<Value> {
    let mut catalog = vec![
        read_only_tool(
            "cocoa_way_debug_snapshot",
            "Cocoa-Way cached debug snapshot",
            "Read a redacted cached snapshot of status, applications, running instances, displays, and features. No subprocess probes or VM startup; cached state may be stale.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_performance",
            "Cocoa-Way performance",
            "Read host/display performance, cursor paths, resources, and measurement_limits. render_progress includes worker PID, cumulative surface commits and CPU submissions containing client content, which can distinguish idle zero FPS from no content submission. surface_upload reports the active backend, kernel calls, pixel bytes and the subset written directly to shared Metal storage (not wire bytes or GPU timings). Counters cover the worker lifetime, not an individual application. Null progress means unavailable. Sampled CPU-side timings are not end-to-end latency, GPU completion, or proof of physical presentation. No invented percentiles; missing samples are not zero.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_clipboard",
            "Cocoa-Way clipboard metadata",
            "Read clipboard bridge metadata only, never clipboard contents. Does not start a VM or subprocess.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_onboarding",
            "Cocoa-Way onboarding",
            "Guide setup for a Linux virtual machine, Apple Container application, or classic Waypipe connection.",
            json!({
                "type": "object",
                "properties": {
                    "goal": {
                        "type": "string",
                        "enum": ["overview", "virtual-machine", "apple-container", "remote-ssh", "local-socket"],
                        "default": "overview"
                    }
                },
                "additionalProperties": false
            }),
        ),
        read_only_tool(
            "cocoa_way_image_sources",
            "Cocoa-Way image sources",
            "List local images and explain trusted OCI pull, OCI archive import, and bundled GUI-ready image build paths.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_application_template",
            "Cocoa-Way application template",
            "Generate a reviewable Apple Container application profile and GUI setup steps without saving or launching it.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "default": "Linux Application" },
                    "image": { "type": "string", "minLength": 1 },
                    "command": { "type": "string", "minLength": 1 },
                    "presentation": { "type": "string", "enum": ["desktop", "rootless"], "default": "rootless" },
                    "display": { "type": "string", "default": "auto" },
                    "audio": { "type": "boolean", "default": true }
                },
                "required": ["image", "command"],
                "additionalProperties": false
            }),
        ),
        read_only_tool(
            "cocoa_way_connection_template",
            "Cocoa-Way connection template",
            "Generate a saved SSH or local Unix-socket connection block and the equivalent run_waypipe.sh command without connecting.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "minLength": 1, "default": "Linux Machine" },
                    "type": { "type": "string", "enum": ["ssh", "local"], "default": "ssh" },
                    "host": { "type": "string", "description": "Required for SSH." },
                    "user": { "type": "string" },
                    "port": { "type": "integer", "minimum": 1, "maximum": 65535, "default": 22 },
                    "identity": { "type": "string" },
                    "socket": { "type": "string", "description": "Required for a local Unix-socket connection." },
                    "command": { "type": "string", "minLength": 1, "default": "foot" },
                    "display": { "type": "string", "default": "default" },
                    "compression": { "type": "string", "enum": ["none", "lz4", "zstd"], "default": "zstd" }
                },
                "additionalProperties": false
            }),
        ),
        read_only_tool(
            "cocoa_way_status",
            "Cocoa-Way status",
            "Read the running app's version, preview channel and baseline when applicable, compositor, transport, performance, and recent activity.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_applications",
            "Cocoa-Way applications",
            "List saved application profiles and their active instance/display state.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_sessions",
            "Cocoa-Way sessions (compatibility)",
            "Compatibility alias for cocoa_way_applications.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_running",
            "Running Cocoa-Way instances",
            "List active application instances and their runtime processes and display attachments.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_displays",
            "Cocoa-Way displays",
            "List the default and active dedicated display assignments.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_machines",
            "Virtual machine inventory",
            "Read cached VM inventory, read-only data ISO attachment status, limits, console visibility and optional catalog counts. Optional sopwith_preview, librequake_preview and librequake_x64_preview report local game trials. LibreQuake RX-to-presentation is host-only in ns, not input latency. Viewer seat ACK round trips are in microseconds. Missing or null means unmeasured. Reload Virtual Machines to refresh. No boot, disk scan, guest app names, console contents or container CLI calls.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_transport_plan",
            "Plan a graphics transport",
            "Offline route and prerequisites. Omit arguments for choices. Null selection means no product route. VM includes opt-in GTK, Qt, Linux playback, Weston, PTY, Waypipe and HVF/Metal lab recipes, not results. No file access, probes, preference changes or execution.",
            json!({"type":"object", "additionalProperties":false, "properties":{
                "target":{"type":"string", "enum":transport_plan::TARGETS, "maxLength":16},
                "presentation":{"type":"string", "enum":transport_plan::PRESENTATIONS, "maxLength":8, "description":"Defaults to desktop; requires target."},
                "provider":{"type":"string", "enum":transport_plan::PROVIDERS, "maxLength":16, "description":"Defaults to automatic; requires target. Native is not an app launcher."}
            }}),
        ),
        read_only_tool(
            "cocoa_way_acceleration_plan",
            "Plan an acceleration comparison",
            "Offline development guide to modes, native fallback, ABI and pins. Choose game-pacing for a macOS arm64 D9 replay plan, not measured game performance. No SDK or trace access, runtime changes or execution.",
            json!({"type":"object", "additionalProperties":false, "properties":{
                "workload":{"type":"string", "enum":acceleration::WORKLOADS},
                "mode":{"type":"string", "enum":acceleration::MODES}
            }}),
        ),
        read_only_tool(
            "cocoa_way_app_preview",
            "Check local Direct3D previews and sessions and catalog entries",
            "Check optional offline DX11 and DX12 entries via Proton and FEX (silent preview or session with audio output and optional gamepad, no microphone). Standalone x86 EXEs need session.x86_dx11. Check session.local_saves for opt-in save support; the owner must approve it locally each time. The separate Heaven 4.0 Basic catalog checks runtime availability, not game compatibility. Storage is not checked: run cocoa-wayctl app-preview locally. Does not take a path, inspect applications, install or launch anything.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_game_preview",
            "Check optional game previews",
            "Check local Sopwith kits (Linux, Q2, controller and Windows console with optional prewarmed window), a separate Scene12 x64 D3D12 entry on Linux, and LibreQuake play, QA, matched x64 kits via Proton, 92-step frame pacing and muted audio QA entries. The x64 kit, virtio_decoder and projected_guest_payload identify installed components, not performance or launch success. Includes input troubleshooting, timing_coverage, x64 presentation metrics and the longest frame gap when adjacent host arrivals can be matched. Lists manual instructions, not connected devices. No guest, child process, download or path argument.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_machine_plan",
            "Plan a virtual machine",
            "Offline guide to installers, GUI-only one-time installer selection, read-only data ISOs, architecture and provider limits. Omit profile to list options. No availability probe; use cocoa_way_machines to inspect the host cache.",
            json!({"type":"object", "additionalProperties":false, "properties":{
                "profile":{"type":"string", "enum":runtime_guide::MACHINES}
            }}),
        ),
        read_only_tool(
            "cocoa_way_app_plan",
            "Plan an application runtime",
            "Describe unverified candidates without inspecting files or executing them. Omit both arguments for the catalog. File inspection is local CLI only.",
            json!({"type":"object", "additionalProperties":false, "properties":{
                "format":{"type":"string", "enum":runtime_guide::FORMATS},
                "arch":{"type":"string", "enum":runtime_guide::ARCHES}
            }}),
        ),
        read_only_tool(
            "cocoa_way_guest_desktops",
            "Guest desktop guide",
            "Offline desktop and window recipes. Omit arguments for the catalog. Not a check of installed software; no guest login, command execution or profile changes.",
            json!({"type":"object", "additionalProperties":false, "properties":{
                "desktop":{"type":"string", "enum":guest_desktop::DESKTOPS.map(|entry|entry.0)},
                "mode":{"type":"string","enum":guest_desktop::MODES,"default":"window"},
                "layout":{"type":"string","enum":guest_desktop::LAYOUTS,"default":"auto"}
            }}),
        ),
        read_only_tool(
            "cocoa_way_images",
            "Cocoa-Way images",
            "List local Apple Container and Docker-compatible images.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_volumes",
            "Cocoa-Way volumes",
            "List Apple Container and Docker-compatible volumes.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_runtimes",
            "Cocoa-Way runtimes",
            "Inspect Apple Container, Docker-compatible contexts, and the optional OrbStack provider.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_tasks",
            "Cocoa-Way tasks",
            "List recent launch, stop, image, volume, and runtime operation tasks.",
            diagnostics_schema(),
        ),
        read_only_tool(
            "cocoa_way_environment",
            "Cocoa-Way environment",
            "Inspect host architecture and local Apple Container, waypipe, Docker, and OrbStack command availability and versions.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_features",
            "Cocoa-Way feature matrix",
            "Read supported presentation, transport, runtime-control, and automation capabilities with known limitations.",
            empty_schema(),
        ),
        read_only_tool(
            "cocoa_way_diagnostics",
            "Cocoa-Way diagnostics bundle",
            "Collect redacted, read-only diagnostics including the running app's version in status and environment.cocoa_way. Optionally include recent logs for one session.",
            diagnostics_schema(),
        ),
        read_only_tool(
            "cocoa_way_issue_draft",
            "Draft a Cocoa-Way issue",
            "Build a redacted Markdown issue draft from local diagnostics without writing a file or posting it anywhere.",
            json!({
                "type": "object",
                "properties": {
                    "summary": { "type": "string", "minLength": 1, "description": "Short factual problem summary." },
                    "session": { "type": "string", "description": "Optional exact session name or zero-based index." },
                    "steps": { "type": "array", "items": { "type": "string" }, "description": "Reproduction steps in order." },
                    "expected": { "type": "string" },
                    "actual": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "default": 100 }
                },
                "required": ["summary"],
                "additionalProperties": false
            }),
        ),
        read_only_tool(
            "cocoa_way_logs",
            "Cocoa-Way session logs",
            "Read recent captured logs for one configured GUI session.",
            json!({
                "type": "object",
                "properties": {
                    "session": {
                        "type": "string",
                        "description": "Exact session name or zero-based session index."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 1000,
                        "default": 100
                    }
                },
                "required": ["session"],
                "additionalProperties": false
            }),
        ),
    ];
    if allow_control {
        catalog.extend(control_tools());
    }
    for tool in &mut catalog {
        #[cfg(feature = "desktop-seat-lab")]
        match tool["name"].as_str() {
            Some("cocoa_way_onboarding") => {
                let goals = &mut tool["inputSchema"]["properties"]["goal"]["enum"];
                if let Some(values) = goals.as_array_mut() {
                    values.push(json!("desktop-seat"));
                }
                tool["description"] = json!(
                    "Guide VM, Container and Waypipe setup. Goal desktop-seat gives offline developer guidance only."
                );
            }
            Some("cocoa_way_guest_desktops") => {
                tool["description"] = json!(
                    "Offline desktop recipes. Omit arguments for the catalog and developer window guide. No installation check, login or execution."
                );
            }
            _ => {}
        }
        bound_schema(&mut tool["inputSchema"]);
    }
    catalog
}

const PROFILE_PATTERN: &str = "^[0-9a-f]{32}$";
const DISPLAY_PATTERN: &str = "^[a-z0-9]+(-[a-z0-9]+)*$";

fn control_tools() -> Vec<Value> {
    let mut catalog = vec![action_tool(
        "cocoa_way_open_panel",
        "Open Cocoa-Way panel",
        "Open applications, displays, machines, windows-apps (offline Proton library and local EXE picker), or diagnostics. No machine or app is started and no files are selected. Queue acceptance is not completion or success.",
        json!({"type": "object", "properties": {
            "page": {"type": "string", "enum": ["applications", "displays", "machines", "windows-apps", "diagnostics"], "default": "applications"}
        }, "additionalProperties": false}),
    )];
    for (name, title, description) in [
        (
            "cocoa_way_check",
            "Check Cocoa-Way profile",
            "Queue a profile readiness check, which may start runtime work. Queue acceptance is not readiness or success.",
        ),
        (
            "cocoa_way_launch",
            "Launch Cocoa-Way profile",
            "Queue launching an existing profile; may start a VM/application. Queue acceptance is not launch success.",
        ),
        (
            "cocoa_way_stop",
            "Stop Cocoa-Way profile",
            "Queue stopping a profile's active instances; unsaved application work may be lost. Queue acceptance is not stop success.",
        ),
    ] {
        catalog.push(action_tool(name, title, description, json!({
            "type": "object", "properties": {
                "profile_id": {"type": "string", "minLength": 32, "maxLength": 32,
                    "pattern": PROFILE_PATTERN, "description": "Persistent profile ID from cocoa_way_applications; names and indices are forbidden."}
            }, "required": ["profile_id"], "additionalProperties": false
        })));
    }
    for (name, title, description, required) in [
        (
            "cocoa_way_display_create",
            "Create Cocoa-Way display",
            "Queue creating a managed display, automatically named if name is omitted. Queue acceptance is not creation success.",
            false,
        ),
        (
            "cocoa_way_display_close",
            "Close Cocoa-Way display",
            "Queue closing a named managed display; may disrupt attached applications. Queue acceptance is not closure success.",
            true,
        ),
    ] {
        let mut schema = json!({"type": "object", "properties": {
            "name": {"type": "string", "minLength": 1, "maxLength": 64, "pattern": DISPLAY_PATTERN,
                "description": "Canonical lowercase alphanumeric slot with single internal hyphens; auto, default, dedicated are forbidden."}
        }, "additionalProperties": false});
        if required {
            schema["required"] = json!(["name"]);
        }
        catalog.push(action_tool(name, title, description, schema));
    }
    catalog
}

fn action_tool(name: &str, title: &str, description: &str, schema: Value) -> Value {
    let mut tool = read_only_tool(name, title, description, schema);
    tool["annotations"]["readOnlyHint"] = json!(false);
    tool["annotations"]["idempotentHint"] = json!(false);
    tool["annotations"]["openWorldHint"] = json!(true);
    tool["annotations"]["destructiveHint"] =
        json!(matches!(name, "cocoa_way_stop" | "cocoa_way_display_close"));
    tool
}

fn bound_schema(schema: &mut Value) {
    if schema["type"] == "string" && schema.get("maxLength").is_none() {
        schema["maxLength"] = json!(4096);
    }
    if schema["type"] == "array" {
        schema["maxItems"] = json!(32);
        bound_schema(&mut schema["items"]);
    }
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for property in properties.values_mut() {
            bound_schema(property);
        }
    }
}

fn read_only_tool(name: &str, title: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input_schema,
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false
        }
    })
}

fn empty_schema() -> Value {
    json!({ "type": "object", "additionalProperties": false })
}

fn diagnostics_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "session": { "type": "string", "description": "Optional exact session name or zero-based index." },
            "limit": { "type": "integer", "minimum": 1, "maximum": 1000, "default": 100 }
        },
        "additionalProperties": false
    })
}

fn validate_arguments(value: &Value, schema: &Value, field: &str) -> Result<(), String> {
    let invalid = || format!("invalid {field}: arguments must match the tool input schema");
    match schema["type"].as_str() {
        Some("object") => {
            let object = value.as_object().ok_or_else(invalid)?;
            if let Some(required) = schema["required"].as_array() {
                for key in required.iter().filter_map(Value::as_str) {
                    if !object.contains_key(key) {
                        return Err(format!("{field}.{key} is required"));
                    }
                }
            }
            for (key, value) in object {
                let property = schema["properties"]
                    .get(key)
                    .ok_or_else(|| format!("unknown argument: {field}.{key}"))?;
                validate_arguments(value, property, key)?;
            }
        }
        Some("string") => {
            let text = value.as_str().ok_or_else(invalid)?;
            let length = text.chars().count() as u64;
            if text.contains('\0')
                || length < schema["minLength"].as_u64().unwrap_or(0)
                || length > schema["maxLength"].as_u64().unwrap_or(4096)
            {
                return Err(invalid());
            }
            match schema["pattern"].as_str() {
                Some(PROFILE_PATTERN)
                    if !text
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) =>
                {
                    return Err(invalid());
                }
                Some(DISPLAY_PATTERN)
                    if matches!(text, "auto" | "default" | "dedicated")
                        || !text.split('-').all(|part| {
                            !part.is_empty()
                                && part
                                    .bytes()
                                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                        }) =>
                {
                    return Err(invalid());
                }
                _ => {}
            }
        }
        Some("integer") => {
            let number = value.as_u64().ok_or_else(invalid)?;
            if number < schema["minimum"].as_u64().unwrap_or(0)
                || number > schema["maximum"].as_u64().unwrap_or(u64::MAX)
            {
                return Err(invalid());
            }
        }
        Some("boolean") if value.is_boolean() => {}
        Some("array") => {
            let values = value.as_array().ok_or_else(invalid)?;
            if values.len() as u64 > schema["maxItems"].as_u64().unwrap_or(32) {
                return Err(invalid());
            }
            for value in values {
                validate_arguments(value, &schema["items"], field)?;
            }
        }
        _ => return Err(invalid()),
    }
    if let Some(choices) = schema["enum"].as_array()
        && !choices.contains(value)
    {
        return Err(invalid());
    }
    Ok(())
}

fn call_tool(params: &Value, socket: &Path, allow_control: bool) -> Result<Value, String> {
    let object = params
        .as_object()
        .ok_or("tools/call params must be an object")?;
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "name" | "arguments" | "_meta"))
    {
        return Err("unknown tools/call parameter".into());
    }
    if let Some(meta) = object.get("_meta")
        && !meta.is_object()
    {
        return Err("tools/call _meta must be an object".into());
    }
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "tools/call requires a tool name".to_string())?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let tool = tools(allow_control)
        .into_iter()
        .find(|tool| tool["name"] == name)
        .ok_or_else(|| {
            format!("Unknown or disabled tool: {name}; controls require --allow-control")
        })?;
    if serde_json::to_vec(&arguments)
        .map_err(|error| error.to_string())?
        .len()
        > 16 * 1024
    {
        return Err("tool arguments exceed the 16 KiB limit".into());
    }
    validate_arguments(&arguments, &tool["inputSchema"], "arguments")?;
    if name == "cocoa_way_issue_draft" {
        return issue_draft(&arguments, socket);
    }
    match name {
        "cocoa_way_transport_plan" => {
            return guided_result(transport_plan::plan(
                optional_text(&arguments, "target"),
                optional_text(&arguments, "presentation"),
                optional_text(&arguments, "provider"),
            )?);
        }
        "cocoa_way_acceleration_plan" => {
            return guided_result(acceleration::plan(
                optional_text(&arguments, "workload"),
                optional_text(&arguments, "mode"),
            )?);
        }
        "cocoa_way_app_preview" => {
            use game_preview::library;
            let library::Selection { root, selected } = library::selection();
            return guided_result(runtime_guide::app_preview(
                library::Entries::scan(root.as_deref()),
                selected,
                None, // Entry discovery only; no volume probe in MCP.
            ));
        }
        "cocoa_way_game_preview" => {
            return guided_result(runtime_guide::game_preview(
                &game_preview::available(),
                game_preview::LibreKits::available(),
                runtime_guide::windows_qa::WindowsKits::available(),
                game_preview::ProtonKit::available(),
                game_preview::scene12_runner().is_some(),
            ));
        }
        "cocoa_way_machine_plan" => {
            return guided_result(runtime_guide::machine(optional_text(
                &arguments, "profile",
            ))?);
        }
        "cocoa_way_app_plan" => {
            return guided_result(
                match (
                    optional_text(&arguments, "format"),
                    optional_text(&arguments, "arch"),
                ) {
                    (None, None) => runtime_guide::catalog(),
                    (Some(format), Some(arch)) => runtime_guide::plan(format, arch)?,
                    _ => {
                        return Err(
                            "Supply both format and arch, or omit both for the catalog.".into()
                        );
                    }
                },
            );
        }
        "cocoa_way_guest_desktops" => {
            if arguments.as_object().is_some_and(|map| map.is_empty()) {
                #[cfg(feature = "desktop-seat-lab")]
                {
                    let mut catalog = guest_desktop::catalog();
                    catalog["developer_window"] = desktop_seat::guide();
                    return guided_result(catalog);
                }
                #[cfg(not(feature = "desktop-seat-lab"))]
                return guided_result(guest_desktop::catalog());
            }
            return guided_result(guest_desktop::plan(
                required_text(&arguments, "desktop")?,
                optional_text(&arguments, "mode").unwrap_or("window"),
                optional_text(&arguments, "layout").unwrap_or("auto"),
            )?);
        }
        "cocoa_way_onboarding" => return onboarding(&arguments, socket),
        "cocoa_way_image_sources" => return image_sources(socket),
        "cocoa_way_application_template" => return application_template(&arguments),
        "cocoa_way_connection_template" => return connection_template(&arguments),
        _ => {}
    }
    let (command, session, limit) = match name {
        "cocoa_way_debug_snapshot" => ("debug-snapshot", None, 100),
        "cocoa_way_performance" => ("performance", None, 100),
        "cocoa_way_clipboard" => ("clipboard", None, 100),
        "cocoa_way_open_panel" => (
            "open-panel",
            Some(
                arguments
                    .get("page")
                    .and_then(Value::as_str)
                    .unwrap_or("applications")
                    .into(),
            ),
            100,
        ),
        "cocoa_way_check" | "cocoa_way_launch" | "cocoa_way_stop" => (
            match name {
                "cocoa_way_check" => "check",
                "cocoa_way_launch" => "launch",
                _ => "stop",
            },
            Some(
                arguments["profile_id"]
                    .as_str()
                    .ok_or("profile_id is required")?
                    .into(),
            ),
            100,
        ),
        "cocoa_way_display_create" | "cocoa_way_display_close" => (
            if name == "cocoa_way_display_create" {
                "display-create"
            } else {
                "display-close"
            },
            arguments
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string),
            100,
        ),
        "cocoa_way_status" => ("status", None, 10),
        "cocoa_way_applications" => ("applications", None, 100),
        "cocoa_way_sessions" => ("applications", None, 100),
        "cocoa_way_running" => ("running", None, 100),
        "cocoa_way_displays" => ("displays", None, 100),
        "cocoa_way_machines" => ("machines", None, 100),
        "cocoa_way_images" => ("images", None, 100),
        "cocoa_way_volumes" => ("volumes", None, 100),
        "cocoa_way_runtimes" => ("runtimes", None, 100),
        "cocoa_way_tasks" => ("tasks", None, tool_limit(&arguments)),
        "cocoa_way_environment" => ("environment", None, 100),
        "cocoa_way_features" => ("features", None, 100),
        "cocoa_way_diagnostics" => (
            "diagnostics",
            arguments
                .get("session")
                .and_then(Value::as_str)
                .map(str::to_string),
            tool_limit(&arguments),
        ),
        "cocoa_way_logs" => {
            let session = arguments
                .get("session")
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| "cocoa_way_logs requires a string session argument".to_string())?;
            let limit = tool_limit(&arguments);
            ("logs", Some(session), limit)
        }
        _ => return Err(format!("Unknown tool: {name}")),
    };

    let request = ControlRequest {
        command: command.into(),
        session,
        limit,
    };
    send_control_tool(socket, &request)
}

fn onboarding(arguments: &Value, socket: &Path) -> Result<Value, String> {
    let goal = arguments
        .get("goal")
        .and_then(Value::as_str)
        .unwrap_or("overview");
    #[cfg(feature = "desktop-seat-lab")]
    if goal == "desktop-seat" {
        return guided_result(json!({"goal":goal, "developer_window":desktop_seat::guide()}));
    }
    if goal == "virtual-machine" {
        return guided_result(json!({
            "goal":goal,
            "inventory":control_data(socket,"machines")?,
            "next_steps":[
                "Open Virtual Machines from the Cocoa-Way menu. Reload for host limits and errors. No container runtime or Waypipe is needed.",
                "For a trusted standalone x64 or x86 EXE call cocoa_way_app_preview without arguments. For x86 check session.x86_dx11 (32-bit DX11 only, 512 MiB, no DLLs). Sessions are temporary unless the owner chooses local saves for this run. The owner selects preview or session, a file and graphics API locally in Windows Apps (page: windows-apps). Never send paths, files or arguments to MCP.",
                "For Scene12, Sopwith or LibreQuake call cocoa_way_game_preview. Only the local panel or CLI can launch. The optional prewarmed Windows window is for interactive play only. The LibreQuake x64 sustain check requires its own kit. Sopwith via Proton is a scripted check only.",
                "LibreQuake x64 checks FTEPayload3, FTEPayload2, FTEVenus, then FTEJournal. Each installed kit needs its own matching play and QA entries. Repair an incomplete kit before launching.",
                "Call cocoa_way_machine_plan. Use an EFI Linux ISO for host_arch, a compatible macOS restore IPSW on Apple silicon, or a matching Windows ISO or bootable FAT32 setup disk (.raw) for an experimental offline QEMU profile. Do not select an existing system disk or OCI archive.",
                "For an existing machine, select its Cocoa-Way folder. Keep the original backend and identity files. Windows profiles have no TPM or Secure Boot and do not meet Windows 11 requirements.",
                "Choose a location with room for the disk and at least 1 GiB to spare. Reconnect a missing drive and choose Locate rather than creating a replacement.",
                "Wait until installation finishes. Start from disk after shutdown. Closing a Virtualization.framework console leaves the guest running; use Open Console to reconnect. Closing the separate QEMU window may stop the machine.",
                "To deliver files to installed Linux or Windows, check limits.data_iso. Use Start + Data ISO… in the local panel with a non-bootable ISO 9660 image. It is read-only for one session. No folders or media paths are shared by MCP.",
                "For a new VM leave the full disk size plus 1 GiB free. If saved_installer_failed is true, use the existing machine to retry locally, not a new disk.",
                "If installer_replacement_offered is true, the saved Linux or Windows media is unavailable. For installed systems use Start from Disk. For setup or repair check installer_once_available and choose Boot from Another Installer… locally. Back up before confirming: setup can erase guest data. The saved installer is unchanged.",
                "If the console has black borders after resizing on macOS 14 or later, select the preferred resolution in Linux display settings. Not every desktop applies a new display mode automatically. Do not force-stop a running guest to resize it.",
                "shutdown_requested means the power button was sent, not that the guest stopped. If still running, save work and shut down inside the guest. Force Stop can lose data."
            ],
            "safety":"Read-only guidance. Creation, boot, power controls and deletion are never run by MCP."
        }));
    }
    let environment = control_data(socket, "environment")?;
    let features = control_data(socket, "features")?;
    let applications = control_data(socket, "applications")?;
    let next_tools = match goal {
        "apple-container" => vec![
            "Confirm Apple's separate Container runtime is installed. If it is missing, install the latest official release from https://github.com/apple/container/releases/latest, then start it from Container > Apple Container.",
            "Call cocoa_way_image_sources and choose a trusted GUI-ready image path.",
            "Call cocoa_way_application_template with the image and application command.",
            "Review CPU, memory, shared memory, platform, and Rosetta in Applications > More... > Resources & Platform...; changes apply to the next launch, not a running VM.",
            "After a runtime update, allow Apple Container to finish kernel/init-image downloads. A bootstrap timeout is not proof that the application image lacks GUI tools; retry Check after the runtime is ready.",
            "Review the generated profile in Applications > New Application, run Check, then launch explicitly.",
        ],
        "remote-ssh" | "local-socket" => vec![
            "Create a managed Display when the default display is already occupied.",
            "Call cocoa_way_connection_template and review the generated saved connection.",
            "Save it through Connections > Connect to Machine, or run the generated run_waypipe.sh command explicitly.",
        ],
        _ => vec![
            "Use Apple Container applications for managed local GUI workloads.",
            "For a full Linux system, choose the virtual-machine goal instead. No separate container tools are needed.",
            "Use saved Connections or run_waypipe.sh for SSH, OrbStack, Docker, and existing local sockets.",
            "Use cocoa_way_diagnostics before reporting a failure; destructive operations are never exposed by MCP.",
        ],
    };
    guided_result(json!({
        "goal": goal,
        "environment": environment,
        "features": features,
        "applications": applications,
        "next_steps": next_tools,
        "safety": "Generated setup is read-only. Review it in Cocoa-Way before launching anything."
    }))
}

fn image_sources(socket: &Path) -> Result<Value, String> {
    let local = control_data(socket, "images")?;
    guided_result(json!({
        "local_images": local,
        "sources": [
            {
                "kind": "oci-registry",
                "action": "Images > Pull from Source...",
                "example": "registry.fedoraproject.org/fedora:<release>",
                "note": "Pull only a registry and tag you trust. A base image is not GUI-ready until it contains Waypipe and the requested application."
            },
            {
                "kind": "oci-archive",
                "action": "Images > Import OCI Archive...",
                "note": "Import an OCI archive produced by another trusted runtime."
            },
            {
                "kind": "bundled-gui-image",
                "action": "Images > Build Example",
                "note": "Build Cocoa-Way's example image locally when a ready-to-test Waypipe, clipboard, audio, and GUI stack is needed."
            }
        ],
        "next_step": "After the image exists locally, call cocoa_way_application_template, create the profile in the GUI, and run Check before Launch."
    }))
}

fn application_template(arguments: &Value) -> Result<Value, String> {
    let image = required_text(arguments, "image")?;
    let command = required_text(arguments, "command")?;
    let name = optional_text(arguments, "name").unwrap_or("Linux Application");
    let presentation = optional_text(arguments, "presentation").unwrap_or("rootless");
    if !matches!(presentation, "desktop" | "rootless") {
        return Err("presentation must be desktop or rootless".into());
    }
    let display = optional_text(arguments, "display").unwrap_or("auto");
    let audio = arguments
        .get("audio")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let profile = if presentation == "desktop" {
        "desktop"
    } else {
        "single-app"
    };
    let toml = format!(
        "[[session]]\nname = {}\nruntime = \"container\"\nimage = {}\ndisplay = {}\npresentation = {}\nprofile = {}\ncommand = {}\naudio = {}\n",
        toml_string(name),
        toml_string(image),
        toml_string(display),
        toml_string(presentation),
        toml_string(profile),
        toml_string(command),
        audio
    );
    guided_result(json!({
        "profile": toml,
        "fields": {
            "name": name,
            "runtime": "container",
            "image": image,
            "command": command,
            "presentation": presentation,
            "display": display,
            "audio": audio
        },
        "steps": [
            "Confirm the image is local in Images; pull, load, or build it if needed.",
            "Open Applications > New Application and enter these fields, or append the reviewed block to container-sessions.toml.",
            "Review next-launch limits in Applications > More... > Resources & Platform... when needed.",
            "Run Check. Resolve missing Waypipe or application tools in the image; audio is optional. For kernel/init-image download failures, finish runtime setup and retry rather than rebuilding the application image.",
            "Launch explicitly from Cocoa-Way after Check reports Ready."
        ],
        "note": "Use desktop for nested compositors such as niri or Hyprland; use rootless for regular xdg-shell applications such as Foot or Firefox."
    }))
}

fn connection_template(arguments: &Value) -> Result<Value, String> {
    let connection_type = optional_text(arguments, "type").unwrap_or("ssh");
    if !matches!(connection_type, "ssh" | "local") {
        return Err("connection type must be ssh or local".into());
    }
    let name = optional_text(arguments, "name").unwrap_or("Linux Machine");
    let command = optional_text(arguments, "command").unwrap_or("foot");
    let display = optional_text(arguments, "display").unwrap_or("default");
    let compression = optional_text(arguments, "compression").unwrap_or("zstd");
    let mut lines = vec![
        "[[connection]]".to_string(),
        format!("name = {}", toml_string(name)),
        format!("type = {}", toml_string(connection_type)),
    ];
    let run_command = if connection_type == "ssh" {
        let host = required_text(arguments, "host")?;
        let user = optional_text(arguments, "user");
        let target = user
            .map(|user| format!("{user}@{host}"))
            .unwrap_or_else(|| host.to_string());
        let port = arguments.get("port").and_then(Value::as_u64).unwrap_or(22);
        if !(1..=65535).contains(&port) {
            return Err("port must be between 1 and 65535".into());
        }
        lines.push(format!("host = {}", toml_string(host)));
        if let Some(user) = user {
            lines.push(format!("user = {}", toml_string(user)));
        }
        lines.push(format!("port = {port}"));
        let identity_argument = if let Some(identity) = optional_text(arguments, "identity") {
            lines.push(format!("identity = {}", toml_string(identity)));
            format!(" -i {}", shell_quote(identity))
        } else {
            String::new()
        };
        format!(
            "COCOA_WAY_COMPRESS={} ./run_waypipe.sh --display {} ssh -p {}{} {} {}",
            shell_quote(compression),
            shell_quote(display),
            port,
            identity_argument,
            shell_quote(&target),
            shell_quote(command)
        )
    } else {
        let socket = required_text(arguments, "socket")?;
        lines.push(format!("socket = {}", toml_string(socket)));
        format!(
            "./run_waypipe.sh --display {} --socket {} client",
            shell_quote(display),
            shell_quote(socket)
        )
    };
    lines.push(format!("app = {}", toml_string(command)));
    lines.push(format!("display = {}", toml_string(display)));
    lines.push(format!("compression = {}", toml_string(compression)));
    guided_result(json!({
        "connection": lines.join("\n") + "\n",
        "run_waypipe": run_command,
        "transport_note": if connection_type == "local" {
            "Local client mode only attaches to the socket; app and compression must be configured on its existing Waypipe server."
        } else {
            "The shell command preserves the saved SSH identity and compression settings."
        },
        "steps": [
            "Start Cocoa-Way and create the requested managed Display if it is not default.",
            "Review and save this entry in Connections > Connect to Machine; passwords are intentionally never stored.",
            "Connect explicitly from the Connections menu, or run the generated command from the repository."
        ]
    }))
}

fn control_data(socket: &Path, command: &str) -> Result<Value, String> {
    let response = control_client::send_request(
        socket,
        &ControlRequest {
            command: command.into(),
            session: None,
            limit: 100,
        },
    )
    .map_err(|error| format!("failed to query Cocoa-Way {command}: {error}"))?;
    if response.ok {
        Ok(response.data)
    } else {
        Err(response
            .error
            .unwrap_or_else(|| format!("Cocoa-Way {command} query failed")))
    }
}

fn guided_result(structured: Value) -> Result<Value, String> {
    let text = serde_json::to_string_pretty(&structured)
        .map_err(|error| format!("failed to format guided setup: {error}"))?;
    Ok(json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": structured,
        "isError": false
    }))
}

fn required_text<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, String> {
    optional_text(arguments, key).ok_or_else(|| format!("{key} is required"))
}

fn optional_text<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn toml_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn tool_limit(arguments: &Value) -> usize {
    arguments
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(100) as usize
}

fn send_control_tool(socket: &Path, request: &ControlRequest) -> Result<Value, String> {
    match control_client::send_request(socket, request) {
        Ok(response) => {
            let structured = serde_json::to_value(&response)
                .map_err(|error| format!("failed to encode Cocoa-Way response: {error}"))?;
            let text = serde_json::to_string_pretty(&structured)
                .map_err(|error| format!("failed to format Cocoa-Way response: {error}"))?;
            Ok(json!({
                "content": [{ "type": "text", "text": text }],
                "structuredContent": structured,
                "isError": !response.ok
            }))
        }
        Err(error) => Ok(json!({
            "content": [{ "type": "text", "text": error }],
            "structuredContent": { "error": error },
            "isError": true
        })),
    }
}

fn issue_draft(arguments: &Value, socket: &Path) -> Result<Value, String> {
    let summary = arguments
        .get("summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "cocoa_way_issue_draft requires a non-empty summary".to_string())?;
    let request = ControlRequest {
        command: "diagnostics".into(),
        session: arguments
            .get("session")
            .and_then(Value::as_str)
            .map(str::to_string),
        limit: tool_limit(arguments),
    };
    let response = control_client::send_request(socket, &request)
        .map_err(|error| format!("failed to collect Cocoa-Way diagnostics: {error}"))?;
    if !response.ok {
        return send_control_tool(socket, &request);
    }

    let steps = arguments
        .get("steps")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .enumerate()
                .map(|(index, value)| format!("{}. {value}", index + 1))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "1. Add the exact reproduction steps before submitting.".into());
    let expected = issue_field(arguments, "expected", "Describe the expected result.");
    let actual = issue_field(arguments, "actual", "Describe the actual result.");
    let diagnostics = serde_json::to_string_pretty(&response.data)
        .map_err(|error| format!("failed to format diagnostics: {error}"))?;
    let markdown = format!(
        "## Summary\n\n{summary}\n\n## Steps to reproduce\n\n{steps}\n\n## Expected behavior\n\n{expected}\n\n## Actual behavior\n\n{actual}\n\n## Diagnostics\n\n```json\n{diagnostics}\n```\n\n> Generated locally. Review for private data and remove irrelevant logs before submitting."
    );
    Ok(json!({
        "content": [{ "type": "text", "text": markdown }],
        "structuredContent": { "markdown": markdown, "diagnostics": response.data },
        "isError": false
    }))
}

fn issue_field(arguments: &Value, name: &str, fallback: &str) -> String {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn json_rpc_success(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn json_rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message.into() }
    })
}

fn fail(message: &str) -> ! {
    eprintln!("cocoa-way-mcp: {message}");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_identity_in_mcp_handshake_keeps_server_name_and_baseline() {
        let baseline = env!("CARGO_PKG_VERSION");
        let stable = server_info(false);
        assert_eq!(stable["version"], baseline);
        assert_eq!(stable["title"], "Cocoa-Way Local Control");
        let preview = server_info(true);
        assert_eq!(preview["name"], "cocoa-way-mcp");
        assert_eq!(preview["version"], "3.0.0");
        assert_eq!(
            preview["title"],
            format!("Cocoa-Way 3.0 Developer Preview (baseline {baseline})")
        );
        assert_eq!(initialize_result(&json!({}), false)["serverInfo"], stable);
    }

    #[test]
    fn initialize_negotiates_the_current_protocol() {
        let mut initialized = false;
        let response = handle_message(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2025-11-25" }
            }),
            Path::new("/tmp/missing.sock"),
            &mut initialized,
            false,
        )
        .unwrap();
        assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
        assert!(response["result"]["capabilities"]["tools"].is_object());
    }

    #[test]
    fn desktop_seat_is_opt_in_and_read_only() {
        for control in [false, true] {
            let query = |name: &str, args: Value| {
                call_tool(
                    &json!({"name":name, "arguments":args}),
                    Path::new("/absent/cw.sock"),
                    control,
                )
                .map(|response| response["structuredContent"].clone())
            };
            let tool = "cocoa_way_guest_desktops";
            let setup = "cocoa_way_onboarding";
            let catalog = query(tool, json!({})).unwrap();
            let guide = query(setup, json!({"goal":"desktop-seat"}));
            #[cfg(not(feature = "desktop-seat-lab"))]
            {
                assert_eq!(catalog, guest_desktop::catalog());
                assert!(guide.is_err());
                assert!(
                    !serde_json::to_string(&tools(control))
                        .unwrap()
                        .contains("desktop-seat")
                );
            }
            #[cfg(feature = "desktop-seat-lab")]
            {
                let mut catalog = catalog;
                let note = catalog
                    .as_object_mut()
                    .unwrap()
                    .remove("developer_window")
                    .unwrap();
                assert_eq!(catalog, guest_desktop::catalog());
                assert_eq!(note, guide.unwrap()["developer_window"]);
                assert_eq!(note["execution"], "none");
                assert_eq!(
                    note["local_inspect"],
                    "cocoa-wayctl desktop-seat inspect DIR"
                );
                assert_eq!(note["synthetic_qa"]["establishes_manual_acceptance"], false);
            }
            for mode in guest_desktop::MODES {
                let args = json!({"desktop":"plyra-desktop", "mode":mode});
                assert_eq!(
                    query(tool, args).unwrap(),
                    guest_desktop::plan("plyra-desktop", mode, "auto").unwrap()
                );
            }
            assert!(
                query(
                    tool,
                    json!({"desktop":"plyra-desktop","mode":"desktop-seat"})
                )
                .is_err()
            );
            for key in [
                "path",
                "pin",
                "verify-pin",
                "ticket",
                "run",
                "synthetic",
                "owner_fd",
            ] {
                assert!(query(tool, json!({"desktop":"plyra-desktop", (key):"x"})).is_err());
                assert!(query(setup, json!({"goal":"desktop-seat", (key):"x"})).is_err());
            }
        }
    }

    #[test]
    fn spool24_guide_requires_both_seats_and_cannot_select_or_run_them() {
        use game_preview::FteKit::{
            AetherVenus1, AetherVenus2, FTEPayload2, FTEPayload3, GameCapacity24, GameSpool24,
        };
        let preview = |fte_play, fte_qa| {
            runtime_guide::game_preview(
                &[],
                game_preview::LibreKits {
                    fte_play,
                    fte_qa,
                    ..Default::default()
                },
                Default::default(),
                None,
                false,
            )["librequake"]["x64"]
                .clone()
        };
        for kit in [AetherVenus2, FTEPayload2, FTEPayload3] {
            let paired = preview(Some(kit), Some(kit));
            assert_eq!(paired["virtio_decoder"], "AetherLang ABI 1");
            assert_eq!(paired["projected_guest_payload"], kit != AetherVenus2);
            assert_eq!(paired["kit_local_inputs"], kit == FTEPayload3);
            assert_eq!(paired["virtual_monitor"].is_string(), kit != AetherVenus2);
            assert_eq!(paired["mcp_can_launch"], false);
            for other in [Some(AetherVenus1), None] {
                let mixed = preview(Some(kit), other);
                assert!(mixed["kit"].is_null() && mixed["virtio_decoder"].is_null());
                assert_eq!(mixed["projected_guest_payload"], false);
            }
        }
        let journal = Some(GameSpool24);
        let x64 = preview(journal, journal);
        let venus = Some(AetherVenus1);
        let paired = preview(venus, venus);
        assert_eq!(paired["virtio_decoder"], "AetherLang ABI 1");
        assert_eq!(paired["bounded_host_journal"], true);
        assert_eq!(paired["mcp_can_launch"], false);
        assert!(x64["virtio_decoder"].is_null());
        assert!(preview(venus, journal)["launch"].is_null());
        assert_eq!(x64["kit"], "GameSpool24");
        assert_eq!(x64["launch"], "cocoa-wayctl game-run librequake play x64");
        assert_eq!(x64["qa"], "cocoa-wayctl game-run librequake qa x64");
        for field in [
            "pinned_entry",
            "qa_entry",
            "requires_pair",
            "bounded_host_journal",
        ] {
            assert_eq!(x64[field], true);
        }
        for field in ["payload_verified", "vm_started", "mcp_can_launch"] {
            assert_eq!(x64[field], false);
        }
        let old = Some(GameCapacity24);
        assert_eq!(preview(old, old)["bounded_host_journal"], false);
        for other in [None, old] {
            for blocked in [preview(journal, other), preview(other, journal)] {
                assert!(
                    blocked["kit"].is_null()
                        && blocked["launch"].is_null()
                        && blocked["qa"].is_null()
                );
                assert_eq!(blocked["pinned_entry"], false);
                assert_eq!(blocked["qa_entry"], false);
            }
        }
        for control in [false, true] {
            let request =
                json!({"name":"cocoa_way_game_preview","arguments":{"kit":"GameSpool24"}});
            assert!(call_tool(&request, Path::new("/absent/cw.sock"), control).is_err());
        }
    }

    #[test]
    fn offline_guides_never_need_a_live_socket_or_file_path() {
        let query = |name: &str, arguments: Value| {
            call_tool(
                &json!({"name":name,"arguments":arguments}),
                Path::new("/absent/cw.sock"),
                false,
            )
            .map(|v| v["structuredContent"].clone())
        };
        let app = query("cocoa_way_app_preview", json!({})).unwrap();
        assert_eq!(app["vm_preview"], cfg!(feature = "vm-preview"));
        assert_eq!(app["library"]["storage"], "not_checked");
        assert_eq!(app["graphics_hint"]["mcp_reads_files"], false);
        assert_eq!(app["panel"]["page"], "windows-apps");
        assert_eq!(app["panel"]["requires_registered_vm"], false);
        assert_eq!(app["panel"]["local_approval_required"], true);
        assert_eq!(app["graphics_hint"]["auto_run"], false);
        let hints = &app["graphics_hint"]["import_hints"];
        assert!(
            hints["dcomp"]
                .as_str()
                .unwrap()
                .contains("session.dx12.direct_composition_single_opaque_root")
        );
        assert!(hints["sdl"].as_str().unwrap().contains("official_x64_sdl"));
        for key in [
            "vm_started",
            "network",
            "mcp_can_launch",
            "payload_verified",
            "persistent_disk",
        ] {
            assert_eq!(app[key], false);
        }
        for args in [
            json!({"path":"demo.exe"}),
            json!({"api":"dx12"}),
            json!({"launch":true}),
            json!({"asset_dir":"maps"}),
            json!({"check_storage":true}),
        ] {
            assert!(query("cocoa_way_app_preview", args).is_err());
        }
        let pe32 = runtime_guide::app_preview(
            game_preview::library::Entries {
                x86: true,
                ..Default::default()
            },
            false,
            None,
        );
        assert_eq!(pe32["session"]["x86_dx11"]["pinned_entry"], true);
        assert_eq!(
            pe32["session"]["x86_dx11"]["launch"],
            "cocoa-wayctl app-run --session dx11 FILE.exe"
        );
        assert!(pe32["session"]["dx11"]["launch"].is_null());
        assert!(pe32["catalog"]["heaven-4.0"]["launch"].is_null());
        assert!(!pe32["next"].as_str().unwrap().contains("Heaven"));
        assert_eq!(pe32["mcp_can_launch"], false);
        let book = runtime_guide::app_preview(
            game_preview::library::Entries {
                heaven: true,
                ..Default::default()
            },
            false,
            None,
        );
        let offline = runtime_guide::app_preview(Default::default(), true, None);
        assert_eq!(offline["library"]["readiness"], "selected_unavailable");
        assert_eq!(offline["library"]["user_selected"], true);
        assert_eq!(offline["library"]["matching_entries"], false);
        assert_eq!(offline["library"]["mcp_can_change"], false);
        assert!(offline["next"].as_str().unwrap().contains("Reconnect"));
        let heaven = &book["catalog"]["heaven-4.0"];
        assert_eq!(
            heaven["launch"],
            "cocoa-wayctl app-run --catalog heaven-4.0 INSTALL_DIRECTORY"
        );
        assert_eq!(heaven["install_checked"], false);
        assert_eq!(heaven["performance_verified"], false);
        assert!(book["next"].as_str().unwrap().contains("Heaven"));
        assert!(book["session"]["dx11"]["launch"].is_null());
        let optional = runtime_guide::app_preview(
            game_preview::library::Entries {
                preview: [true, false],
                session: [false, true],
                save_slots: [false, true, false],
                ..Default::default()
            },
            false,
            None,
        );
        assert_eq!(optional["library"]["readiness"], "entry_matched");
        assert_eq!(optional["library"]["storage"], "not_checked");
        assert!(
            optional["next"]
                .as_str()
                .unwrap()
                .contains("cocoa-wayctl app-preview")
        );
        assert!(optional["catalog"]["heaven-4.0"]["launch"].is_null());
        assert!(
            optional["next"]
                .as_str()
                .unwrap()
                .contains("--asset-dir SUBFOLDER")
        );
        assert_eq!(optional["max_data_files"], 2047);
        let sdl = &optional["official_x64_sdl"];
        assert_eq!(sdl.as_object().unwrap().len(), 2);
        assert_eq!(sdl["SDL2.dll"]["version"], "2.32.10");
        assert_eq!(sdl["SDL3.dll"]["version"], "3.4.22");
        assert_eq!(optional["mcp_can_launch"], false);
        assert_eq!(optional["max_total_bytes"], 8_u64 << 30);
        assert_eq!(optional["large_assets"]["max_inline_bytes"], 512 << 20);
        assert_eq!(optional["large_assets"]["max_read_only_assets"], 64);
        assert_eq!(optional["large_assets"]["host_directory_shared"], false);
        assert_eq!(optional["godot_pack"]["automatic"], false);
        assert_eq!(
            optional["godot_pack"]["cli_suffix"],
            "--asset Game.pck -- --main-pack Game.pck"
        );
        assert_eq!(
            optional["godot_pack"]["dx12_cli_suffix"],
            "--asset Game.pck -- --main-pack Game.pck --rendering-driver d3d12"
        );
        assert!(optional["session"]["dx11"]["launch"].is_null());
        assert_eq!(
            optional["session"]["dx12"]["launch"],
            "cocoa-wayctl app-run --session dx12 FILE.exe"
        );
        let saves = &optional["session"]["local_saves"];
        assert_eq!(saves["x64_dx12"], true);
        assert_eq!(saves["x64_dx11"], false);
        assert_eq!(saves["x86_dx11"], false);
        assert_eq!(saves["enabled_by_default"], false);
        assert_eq!(saves["mcp_can_enable"], false);
        assert!(query("cocoa_way_app_preview", json!({"local_saves":true})).is_err());
        assert_eq!(
            optional["session"]["dx12"]["direct_composition_single_opaque_root"],
            false
        );
        assert!(
            optional["session"]["dx11"]
                .get("direct_composition_single_opaque_root")
                .is_none()
        );
        assert!(
            optional["panel_stop"]
                .as_str()
                .unwrap()
                .contains("preparation")
        );
        assert!(
            optional["session"]["pointer"]
                .as_str()
                .unwrap()
                .contains("window title")
        );
        assert_eq!(optional["max_seconds"], 78);
        assert!(optional["session"]["max_seconds"].is_null());
        assert_eq!(optional["audio"], false);
        assert_eq!(optional["session"]["audio"], true);
        assert_eq!(optional["session"]["microphone"], false);
        let view = &optional["session"]["view"];
        assert_eq!(view["pinned_entry"], true);
        assert_eq!(view["automatic_fullscreen"], false);
        assert_eq!(view["mcp_can_change"], false);
        let pad = &optional["session"]["controller"];
        assert_eq!(pad["pinned_entry"], true);
        for key in ["enabled_by_default", "device_checked", "mcp_can_enable"] {
            assert_eq!(pad[key], false);
        }
        assert_eq!(pad["focus_only"], true);
        let preview_only = runtime_guide::app_preview(
            game_preview::library::Entries {
                preview: [true, true],
                ..Default::default()
            },
            false,
            None,
        );
        assert_eq!(preview_only["session"]["audio"], false);
        assert_eq!(preview_only["session"]["controller"]["pinned_entry"], false);
        assert_eq!(preview_only["session"]["view"]["pinned_entry"], false);
        let pointer = optional["session"]["pointer"].as_str().unwrap();
        assert!(pointer.contains("F8") && pointer.contains("Esc") && pointer.contains("focus"));
        assert!(optional["dx12"]["launch"].is_null());
        assert_eq!(
            optional["dx11"]["launch"],
            "cocoa-wayctl app-run dx11 FILE.exe"
        );
        let demo = query("cocoa_way_game_preview", json!({})).unwrap();
        assert!(demo["available_transports"].is_array());
        assert_eq!(
            demo["controller"]["pinned_entry"],
            demo["controller"]["launch"].is_string()
        );
        assert_eq!(demo["controller"]["device_checked"], false);
        let pad = runtime_guide::game_preview(
            &[game_preview::Kit::Gamepad],
            game_preview::LibreKits {
                play: false,
                qa: true,
                audio_qa: true,
                x64_audio_qa: true,
                x64_sustain_qa: true,
                fte_play: Some(game_preview::FteKit::ReadyJournal),
                fte_qa: None,
            },
            runtime_guide::windows_qa::WindowsKits {
                window: true,
                ready_window: true,
                owner_qa: true,
                direct: true,
            },
            Some(game_preview::ProtonKit::R26),
            true,
        );
        assert_eq!(pad["sopwith_proton"]["experiment"], "R26");
        assert_eq!(pad["sopwith_proton"]["checks_static_topology"], true);
        assert_eq!(
            pad["scene12"]["launch"],
            "cocoa-wayctl game-run scene12 play linux-x64-umu"
        );
        assert_eq!(pad["scene12"]["mcp_can_launch"], false);
        assert_eq!(pad["scene12"]["payload_verified"], false);
        assert!(
            query(
                "cocoa_way_game_preview",
                json!({"game":"scene12","launch":true})
            )
            .is_err()
        );
        assert_eq!(
            pad["sopwith_proton"]["qa"],
            "cocoa-wayctl game-run sopwith qa proton"
        );
        assert_eq!(pad["sopwith_proton"]["mcp_can_launch"], false);
        assert_eq!(pad["sopwith_proton"]["interactive"], false);
        assert!(query("cocoa_way_game_preview", json!({"kit":"proton","qa":true})).is_err());
        let windows = &pad["windows_sopwith"];
        assert_eq!(
            windows["launch"],
            "cocoa-wayctl game-run sopwith play windows"
        );
        assert_eq!(windows["manual_console"], true);
        assert_eq!(
            windows["owner_qa"],
            "cocoa-wayctl game-run sopwith qa windows --owner-console"
        );
        assert_eq!(windows["vm_started"], false);
        assert_eq!(windows["mcp_can_launch"], false);
        assert_eq!(
            windows["prewarmed"]["launch"],
            "cocoa-wayctl game-run sopwith play windows-ready"
        );
        assert_eq!(windows["prewarmed"]["interactive_only"], true);
        assert_eq!(windows["prewarmed"]["mcp_can_launch"], false);
        assert!(query("cocoa_way_game_preview", json!({"kit":"windows-ready"})).is_err());
        assert_eq!(
            windows["direct"]["launch"],
            "cocoa-wayctl game-run sopwith play windows-direct"
        );
        assert_eq!(windows["direct"]["local_approval_required"], true);
        assert_eq!(windows["direct"]["mcp_can_launch"], false);
        assert!(
            query(
                "cocoa_way_game_preview",
                json!({"kit":"windows-direct","approve":true})
            )
            .is_err()
        );
        assert!(query("cocoa_way_game_preview", json!({"kit":"windows"})).is_err());
        let missing =
            runtime_guide::game_preview(&[], Default::default(), Default::default(), None, false);
        assert!(missing["scene12"]["launch"].is_null());
        assert!(missing["sopwith_proton"]["experiment"].is_null());
        assert!(missing["sopwith_proton"]["qa"].is_null());
        assert!(missing["windows_sopwith"]["owner_qa"].is_null());
        assert!(missing["windows_sopwith"]["qa"].is_null());
        assert!(missing["windows_sopwith"]["launch"].is_null());
        assert!(missing["windows_sopwith"]["direct"]["launch"].is_null());
        assert!(missing["windows_sopwith"]["prewarmed"]["launch"].is_null());
        let prewarmed = runtime_guide::game_preview(
            &[],
            Default::default(),
            runtime_guide::windows_qa::WindowsKits {
                ready_window: true,
                ..Default::default()
            },
            None,
            false,
        );
        let window = &prewarmed["windows_sopwith"];
        assert!(
            window["launch"].is_null()
                && window["qa"].is_null()
                && window["direct"]["launch"].is_null()
        );
        assert_eq!(window["prewarmed"]["pinned_entry"], true);
        assert!(missing["windows_sopwith"]["direct"]["qa"].is_null());
        let libre = &pad["librequake"];
        let help = &pad["troubleshooting"];
        assert!(help["input"].as_str().unwrap().contains("play"));
        for coverage in ["none", "partial", "complete"] {
            assert!(help["timing_coverage"][coverage].is_string());
        }
        assert_eq!(
            libre["audio_qa"]["command"],
            "cocoa-wayctl game-run librequake qa audio"
        );
        assert_eq!(libre["audio_qa"]["mcp_can_launch"], false);
        assert!(missing["librequake"]["audio_qa"]["command"].is_null());
        assert!(query("cocoa_way_game_preview", json!({"audio":true})).is_err());
        assert_eq!(libre["launch"], Value::Null);
        assert_eq!(libre["qa"], "cocoa-wayctl game-run librequake qa");
        assert_eq!(
            libre["x64"]["launch"],
            "cocoa-wayctl game-run librequake play x64"
        );
        assert!(libre["x64"]["qa"].is_null());
        assert_eq!(libre["x64"]["kit"], "ReadyJournal");
        let stream = &libre["x64"]["audio_qa"];
        assert_eq!(
            stream["command"],
            "cocoa-wayctl game-run librequake qa x64-audio"
        );
        assert_eq!(stream["mcp_can_launch"], false);
        assert_eq!(stream["playback"], false);
        assert_eq!(stream["capture"], false);
        assert!(missing["librequake"]["x64"]["audio_qa"]["command"].is_null());
        assert!(query("cocoa_way_game_preview", json!({"x64_audio":true})).is_err());
        let sustain = &libre["x64"]["sustain_qa"];
        assert_eq!(
            sustain["command"],
            "cocoa-wayctl game-run librequake qa x64-sustain"
        );
        assert_eq!(sustain["mcp_can_launch"], false);
        assert_eq!(sustain["steps"], 92);
        assert!(missing["librequake"]["x64"]["sustain_qa"]["command"].is_null());
        assert!(query("cocoa_way_game_preview", json!({"x64_sustain":true})).is_err());
        assert_eq!(libre["x64"]["requires_pair"], false);
        let paired = runtime_guide::game_preview(
            &[],
            game_preview::LibreKits {
                fte_play: Some(game_preview::FteKit::GameCapacity24),
                fte_qa: Some(game_preview::FteKit::GameCapacity24),
                ..Default::default()
            },
            runtime_guide::windows_qa::WindowsKits {
                window: false,
                ready_window: false,
                owner_qa: false,
                direct: false,
            },
            None,
            false,
        );
        let pair = &paired["librequake"]["x64"];
        assert_eq!(pair["kit"], "GameCapacity24");
        assert_eq!(pair["timing"]["low_1pct_min_intervals"], 100);
        let detail = pair["timing"]["longest_gap_endpoints"].as_str().unwrap();
        assert!(detail.contains("rx_interval_ns"));
        assert!(detail.contains("not just transport"));
        assert_eq!(pair["timing"]["physical_scanout_measured"], false);
        assert_eq!(pair["requires_pair"], true);
        assert_eq!(pair["qa"], "cocoa-wayctl game-run librequake qa x64");
        assert_eq!(pair["mcp_can_launch"], false);
        assert!(missing["librequake"]["x64"]["launch"].is_null());
        assert_eq!(libre["x64"]["mcp_can_launch"], false);
        assert_eq!(libre["x64"]["vm_started"], false);
        let controls = libre["x64"]["controls"].as_str().unwrap();
        for key in ["F8", "Esc", "F10"] {
            assert!(controls.contains(key));
        }
        assert!(query("cocoa_way_game_preview", json!({"x64":true})).is_err());
        assert_eq!(libre["mcp_can_launch"], false);
        assert_eq!(libre["payload_verified"], false);
        assert!(
            query(
                "cocoa_way_game_preview",
                json!({"game":"librequake","mode":"play"})
            )
            .is_err()
        );
        assert_eq!(pad["available_kits"], json!(["gamepad"]));
        assert_eq!(pad["available_transports"], json!(["portable"]));
        assert_eq!(pad["pinned_entry"], false);
        assert!(pad["next"].as_str().unwrap().contains("play gamepad"));
        assert!(query("cocoa_way_game_preview", json!({"controller":true})).is_err());
        assert_eq!(
            demo["delta_transfer"]["pinned_entry"],
            demo["delta_transfer"]["launch"].is_string()
        );
        assert!(query("cocoa_way_game_preview", json!({"transport":"q2"})).is_err());
        assert_eq!(demo["mcp_can_launch"], false);
        assert_eq!(demo["vm_started"], false);
        assert!(query("cocoa_way_game_preview", json!({"launch":true})).is_err());
        assert!(query("cocoa_way_game_run", json!({})).is_err());
        let vm = query("cocoa_way_machine_plan", json!({"profile":"windows-hvf"})).unwrap();
        assert_eq!(vm["profiles"][0]["arch"], "arm64");
        assert_eq!(vm["creation"]["free_margin_gib"], 1);
        assert!(
            vm["creation"]["recovery"]
                .as_str()
                .unwrap()
                .contains("saved_installer_failed")
        );
        assert_eq!(vm["profiles"][0]["hardware_3d_verified"], false);
        let media = &vm["profiles"][0]["data_iso"];
        assert_eq!(media["read_only"], true);
        assert_eq!(media["disk_boot_only"], true);
        assert_eq!(media["persistent"], false);
        assert_eq!(media["mcp_can_attach"], false);
        let once = &vm["profiles"][0]["installer_once"];
        assert_eq!(once["requires_local_confirmation"], true);
        assert_eq!(once["mcp_can_attach"], false);
        assert_eq!(once["persistent"], false);
        assert!(
            query(
                "cocoa_way_machine_plan",
                json!({"profile":"linux","installer_once":true})
            )
            .is_err()
        );
        let mac = query("cocoa_way_machine_plan", json!({"profile":"macos"})).unwrap();
        assert!(mac["profiles"][0].get("data_iso").is_none());
        assert!(mac["profiles"][0].get("installer_once").is_none());
        assert!(
            query(
                "cocoa_way_machine_plan",
                json!({"profile":"linux","path":"/tmp/disk.iso"})
            )
            .is_err()
        );
        let diagnostics = &vm["profiles"][0]["guest_diagnostics"];
        assert_eq!(diagnostics["default"], false);
        assert_eq!(diagnostics["mcp_can_start"], false);
        assert_eq!(diagnostics["disk_boot_only"], true);
        assert_eq!(
            diagnostics["guest"],
            "cocoa-way-guest-windows-arm64.exe --virtio-diagnostics"
        );
        assert_eq!(diagnostics["tools_iso"]["mcp_can_attach"], false);
        assert_eq!(diagnostics["tools_iso"]["read_only"], true);
        assert_eq!(
            diagnostics["tools_iso"]["paired_build"],
            crate::game_preview::library::windows_tools().is_some()
        );
        assert!(
            diagnostics["tools_iso"]["included"]
                .as_str()
                .unwrap()
                .contains("Diagnostics.cmd")
        );
        let local = &diagnostics["tools_iso"]["guest_only"];
        assert_eq!(local["launcher"], "Graphics.cmd");
        assert_eq!(local["requires_serial"], false);
        assert_eq!(local["reports_to_host"], false);
        assert_eq!(diagnostics["tools_iso"]["persistent"], false);
        assert!(
            diagnostics["tools_iso"]["preflight"]
                .as_str()
                .unwrap()
                .contains("windows_diagnostics_iso_available")
        );
        assert_eq!(
            diagnostics["guest_with_d3d12"],
            "cocoa-way-guest-windows-arm64.exe --virtio-diagnostics-d3d12"
        );
        let tcg = query("cocoa_way_machine_plan", json!({"profile":"windows-tcg"})).unwrap();
        assert!(tcg["profiles"][0].get("guest_diagnostics").is_none());
        assert_eq!(vm["host_probed"], false);
        assert!(vm["profiles"][0].get("guest_catalog").is_none());
        assert!(vm["profiles"][0].get("viewer").is_none());
        for profile in ["linux", "linux-rosetta"] {
            let plan = query("cocoa_way_machine_plan", json!({"profile":profile})).unwrap();
            let net = &plan["profiles"][0]["network_policy"];
            assert_eq!(net["default"], "nat");
            assert_eq!(net["mcp_can_change"], false);
            assert!(
                query(
                    "cocoa_way_machine_plan",
                    json!({"profile": profile, "offline": true})
                )
                .is_err()
            );
            let viewer = &plan["profiles"][0]["viewer"];
            assert_eq!(viewer["default"], false);
            assert_eq!(viewer["source_only"], true);
            assert!(
                viewer["preview_build"]
                    .as_str()
                    .unwrap()
                    .contains("--surface-kit-sha256")
            );
            assert_eq!(viewer["with_catalog"], false);
            assert_eq!(viewer["requires_local_confirmation"], true);
            assert_eq!(viewer["mcp_can_approve"], false);
            assert_eq!(
                viewer["panel_guest"],
                "./cocoa-way-bridge app /absolute/program"
            );
            assert_eq!(viewer["panel_choices"]["mcp_launch"], false);
            assert_eq!(viewer["panel_decorations"]["crop_client_frame"], false);
            assert_eq!(viewer["panel_clipboard"]["mcp_transfer"], false);
            assert_eq!(
                viewer["panel_clipboard"]["check"],
                "./cocoa-way-bridge check --clipboard /absolute/program"
            );
            assert!(
                viewer["panel_check_scope"]
                    .as_str()
                    .unwrap()
                    .contains("four VirtIO ports")
            );
            assert!(
                viewer["panel_clipboard"]["require"]
                    .as_str()
                    .unwrap()
                    .contains("limits.viewer_clipboard")
            );
            assert_eq!(viewer["panel_playback"]["mcp_enable"], false);
            assert_eq!(viewer["panel_playback"]["microphone"], false);
            assert!(
                viewer["panel_playback"]["require"]
                    .as_str()
                    .unwrap()
                    .contains("limits.viewer_playback")
            );
            assert_eq!(
                viewer["panel_choices"]["guest"],
                "./cocoa-way-bridge offer /absolute/first /absolute/second"
            );
            let shortcut = &viewer["panel_choices"]["menu"];
            assert_eq!(
                shortcut["guest"],
                "sh ./install.sh --menu /absolute/first /absolute/second"
            );
            assert_eq!(
                shortcut["system_program"]["example"],
                "sh ./install.sh --menu foot"
            );
            assert!(
                shortcut["system_program"]["require"]
                    .as_str()
                    .unwrap()
                    .contains("/usr/bin")
            );
            for key in ["automatic_launch", "saved_approval", "clipboard"] {
                assert_eq!(shortcut[key], false);
            }
            assert!(
                viewer["panel_animation"]
                    .as_str()
                    .unwrap()
                    .contains("app --paced /absolute/program")
            );
            assert!(
                viewer["panel_motion"]
                    .as_str()
                    .unwrap()
                    .contains("app --paired-motion /absolute/program")
            );
            assert!(
                viewer["panel_window"]
                    .as_str()
                    .unwrap()
                    .contains("app --window-state /absolute/program")
            );
            assert_eq!(
                viewer["panel_check"],
                "./cocoa-way-bridge check /absolute/program"
            );
            assert!(
                viewer["panel_keyboard"]
                    .as_str()
                    .unwrap()
                    .contains("panel_layouts")
            );
            assert_eq!(plan["profiles"][0]["data_iso"], *media);
            assert_eq!(plan["profiles"][0]["installer_once"], *once);
            assert!(
                viewer["panel_scaling"]
                    .as_str()
                    .unwrap()
                    .contains("wp_viewporter")
            );
            assert!(
                viewer["panel_media"]
                    .as_str()
                    .unwrap()
                    .contains("COCOA_WAY")
            );
            let setup = viewer["panel_setup"].as_str().unwrap();
            assert!(
                setup.contains("sh ./install.sh") && setup.contains("chmod u+x ./cocoa-way-bridge")
            );
            assert!(
                viewer["panel"]
                    .as_str()
                    .unwrap()
                    .contains("Start + App Windows")
            );
            let catalog = &plan["profiles"][0]["guest_catalog"];
            assert_eq!(catalog["default"], false);
            assert_eq!(catalog["read_only"], true);
            assert_eq!(catalog["guest_command"], "cocoa-way-guest --publish-apps");
        }
        let app = query("cocoa_way_app_plan", json!({"format":"pe","arch":"x86_64"})).unwrap();
        assert_eq!(app["policy"]["auto_run"], false);
        let desk = query(
            "cocoa_way_guest_desktops",
            json!({"desktop":"plyra-mobile","mode":"login"}),
        )
        .unwrap();
        assert_eq!(desk["status"], "not_implemented");
        assert!(desk["launch"].is_null());
        for &workload in acceleration::WORKLOADS {
            for &mode in acceleration::MODES {
                let entry = query(
                    "cocoa_way_acceleration_plan",
                    json!({"workload":workload,"mode":mode}),
                )
                .unwrap();
                assert_eq!(entry["execution"], "none");
                assert_eq!(entry["experiment"]["abi"], 1);
                assert_eq!(
                    entry["experiment"]["manifest_sha256"]
                        .as_str()
                        .unwrap()
                        .len(),
                    64
                );
                assert_eq!(entry["fallback"], "native");
                if workload == "wayland-motion" {
                    assert_eq!(entry["experiment"]["build"], "37895bd");
                    assert_eq!(entry["product_backend_changed"], false);
                }
            }
        }
        assert!(
            query(
                "cocoa_way_acceleration_plan",
                json!({"mode":"experimental"})
            )
            .is_err()
        );
        assert!(query("cocoa_way_acceleration_check", json!({"path":"/tmp"})).is_err());
        for name in [
            "cocoa_way_transport_plan",
            "cocoa_way_acceleration_plan",
            "cocoa_way_app_plan",
            "cocoa_way_machine_plan",
            "cocoa_way_guest_desktops",
        ] {
            assert!(query(name, json!({})).is_ok());
            assert!(query(name, json!({"path":"/absent/data"})).is_err());
        }
        assert!(query("cocoa_way_app_plan", json!({"format":"elf"})).is_err());
        assert!(query("cocoa_way_guest_desktops", json!({"mode":"login"})).is_err());
        assert!(query("cocoa_way_machine_plan", json!({"profile":"unsupported"})).is_err());
    }

    #[test]
    fn acceleration_plan_game_pacing_stays_offline_with_control() {
        let query = |arguments| {
            call_tool(
                &json!({"name":"cocoa_way_acceleration_plan","arguments":arguments}),
                Path::new("/absent/cw.sock"),
                true,
            )
            .map(|v| v["structuredContent"].clone())
        };
        let catalog = query(json!({})).unwrap();
        let workloads = catalog["workloads"].as_array().unwrap();
        assert!(workloads.contains(&json!("game-pacing")));
        let plan = query(json!({"workload":"game-pacing","mode":"diagnostic"})).unwrap();
        assert_eq!(plan["selection"], "compare-only");
        assert_eq!(plan["experiment"]["build"], "83fd9e4");
        assert_eq!(plan["product_backend_changed"], false);
        assert_eq!(plan["sdk_checked"], false);
        assert_eq!(plan["execution"], "none");
        let visibility = plan["comparison"]["visibility"].as_str().unwrap();
        assert!(visibility.contains("presentedTime"));
        assert!(query(json!({"workload":"game-pacing","timeline":"trace.csv"})).is_err());
        assert!(query(json!({"workload":"game-pacing","execute":true})).is_err());
    }

    #[test]
    fn transport_plan_is_offline_even_with_control_and_rejects_unknown_inputs() {
        let query = |arguments: Value, control| {
            call_tool(
                &json!({"name":"cocoa_way_transport_plan","arguments":arguments}),
                Path::new("/absent/cw.sock"),
                control,
            )
            .map(|v| v["structuredContent"].clone())
        };
        let args = json!({"target":"apple-container","presentation":"rootless","provider":"waypipe-stdio"});
        let plan = query(args.clone(), false).unwrap();
        assert_eq!(query(args, true).unwrap(), plan);
        assert_eq!(plan["selection"], "waypipe-stdio");
        assert_eq!(plan["relay"]["mode"], "stdio");
        assert_eq!(plan["preferences_changed"], false);
        assert_eq!(plan["runtime_probed"], false);
        assert_eq!(plan["execution"], "none");
        assert!(plan.get("comparison").is_none());
        let args = json!({"target":"vm","presentation":"desktop","provider":"native"});
        let vm = query(args.clone(), false).unwrap();
        assert_eq!(query(args, true).unwrap(), vm);
        assert!(vm["selection"].is_null());
        assert_eq!(vm["execution"], "none");
        assert_eq!(vm["runtime_probed"], false);
        assert_eq!(vm["preferences_changed"], false);
        let lab = &vm["comparison"];
        let keyboard = &lab["viewer_kit"]["panel_keyboard"];
        assert_eq!(
            keyboard["capabilities"],
            "./cocoa-way-bridge --capabilities"
        );
        assert!(
            keyboard["require"]
                .as_str()
                .unwrap()
                .contains("panel_layouts")
        );
        assert!(keyboard.get("panel_layouts").is_none());
        assert!(
            keyboard["fallback"]
                .as_str()
                .unwrap()
                .contains("omit --layout")
        );
        let metrics = &lab["viewer_kit"]["panel_metrics"];
        assert!(
            metrics["source"]
                .as_str()
                .unwrap()
                .contains("cocoa_way_machines")
        );
        assert!(
            metrics["timing"]
                .as_str()
                .unwrap()
                .contains("seat_ack_rtt_us")
        );
        for (section, field, term) in [
            ("weston", "translation", "--x86-bridge"),
            ("weston", "presentation", "presentedTime"),
            ("weston", "preview_double", "--preview-drawables 2"),
            (
                "terminal",
                "preview",
                "--terminal-pair waypipe-fused --preview --preview-drawables 2",
            ),
            ("terminal", "paced", "--terminal-pair waypipe-fused --paced"),
            ("terminal", "presentation", "key_to_present"),
            ("gtk", "scope", "Ctrl+D"),
            ("gtk", "viewer", "--gtk --viewer"),
            ("gtk", "viewer_pointer", "--viewer-pointer"),
            (
                "gtk",
                "two_windows_pointer",
                "--two-windows --viewer-pointer",
            ),
            ("viewer_kit", "host", "--surface-viewer"),
            ("viewer_kit", "panel_build", "--panel"),
            (
                "viewer_kit",
                "panel_guest",
                "./cocoa-way-bridge app /absolute/program",
            ),
            (
                "viewer_kit",
                "panel_animation",
                "./cocoa-way-bridge app --paced /absolute/program",
            ),
            (
                "viewer_kit",
                "panel_motion",
                "./cocoa-way-bridge app --paired-motion /absolute/program",
            ),
            (
                "viewer_kit",
                "panel_window",
                "./cocoa-way-bridge app --window-state /absolute/program",
            ),
            (
                "viewer_kit",
                "panel_pacing",
                "Optional in the matched OUT1 kit",
            ),
            (
                "viewer_kit",
                "panel_check",
                "./cocoa-way-bridge check /absolute/program",
            ),
            (
                "viewer_kit",
                "panel_custom_keyboard",
                "run-virtio --manual-start",
            ),
            ("viewer_kit", "panel", "Allow Once or Skip Request"),
            ("viewer_kit", "panel", "Receive Next App"),
            ("viewer_kit", "catalog", "--guest-tools --surface-viewer"),
            ("viewer_kit", "catalog", "cocoa-way-guest --publish-apps"),
            ("viewer_kit", "catalog", "No app launch permission"),
            ("viewer_kit", "guest", "run-virtio"),
            ("viewer_kit", "cursor", "--pointer"),
            ("viewer_kit", "cursor", "--cursor-images"),
            ("viewer_kit", "capture", "Esc or F8"),
            ("viewer_kit", "clipboard", "Cmd+Shift+V"),
            ("viewer_kit", "clipboard", "Cmd+Shift+C"),
            ("viewer_kit", "clipboard", "--clipboard-text"),
            ("gtk", "two_windows_text", "--viewer-text"),
            ("gtk", "two_windows_png", "--viewer-png"),
            ("gtk", "playback", "--viewer-audio"),
            ("gtk", "recover", "--viewer-recover"),
            ("gtk", "manual_start", "--viewer-manual"),
            ("viewer_kit", "manual_start", "viewer-start TICKET"),
            ("viewer_kit", "manual_start", "viewer-skip TICKET"),
            ("viewer_kit", "restart", "viewer-rearm"),
            ("viewer_kit", "audio", "--audio-output"),
            ("gtk", "image_check", "private named pasteboard"),
            ("viewer_kit", "clipboard_png", "--clipboard-png"),
            ("viewer_kit", "clipboard_png", "Cmd+Shift+Option+C"),
            ("gtk", "menu", "--viewer-menu"),
            ("gtk", "subsurface", "--viewer-tree"),
            ("qt", "native", "--qt 1 --viewer --viewer-pointer"),
            ("qt", "hidpi", "--qt 2 --viewer --viewer-pointer"),
            ("qt", "fractional", "--qt 1.5 --viewer --viewer-pointer"),
            ("viewer_kit", "viewports", "--viewport-scale 180"),
            ("qt", "scope", "nonzero Metal presentations"),
            ("firefox", "native", "--firefox --viewer --viewer-pointer"),
            (
                "firefox",
                "drawables",
                "--firefox --viewer --viewer-pointer --abba",
            ),
            ("firefox", "timing", "3/2/2/3"),
            (
                "firefox",
                "resources",
                "--preview-drawables 2 --viewer-resources",
            ),
            (
                "firefox",
                "panel",
                "--viewer-pointer --viewer-manual --viewer-on-demand",
            ),
            ("firefox", "panel_scope", "one-time main display mode"),
            (
                "firefox",
                "regions",
                "--viewer-pointer --abba --firefox-regions",
            ),
            (
                "firefox",
                "regions_scope",
                "guest confirms rect-diff / regions / regions / rect-diff",
            ),
            (
                "firefox",
                "resource_scope",
                "Guest wait4 is a separate lifetime",
            ),
            (
                "firefox",
                "scheduler",
                "--viewer-on-demand --preview-drawables 2",
            ),
            ("firefox", "scope", "No network, user profile"),
            ("firefox", "scope", "two animation frames"),
            ("firefox", "scope", "hover, click"),
            ("viewer_kit", "subsurfaces", "--subsurfaces"),
            ("viewer_kit", "on_demand", "--on-demand"),
            ("viewer_kit", "popups", "--popups"),
            ("gtk", "text_check", "private named pasteboard"),
            ("guest_bridge", "damage", "--regions"),
            ("guest_bridge", "damage", "--fused"),
            ("guest_bridge", "selection", "Guest-local"),
            ("terminal", "timing", "host raster"),
            ("terminal", "bytes", "wire_bytes"),
            ("terminal", "profile", "--capture-stats"),
            ("terminal", "profile", "guest_stages"),
            ("terminal", "vsock", "terminal_pairs.py"),
            ("terminal", "repaint", "12 distributed"),
        ] {
            assert!(lab[section][field].as_str().unwrap().contains(term));
        }
        for name in ["fused", "waypipe-fused", "fused-profile", "waypipe-repaint"] {
            assert!(
                lab["terminal"]["pairs"][name]["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("--terminal --abba --terminal-pair {name}"))
            );
        }
        for name in ["vsock", "vsock-repaint"] {
            assert!(
                lab["terminal"]["pairs"][name]["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("--terminal-pair {name} --vsock-modules MODULES"))
            );
        }
        assert!(lab["hvf_surface"]["pipeline"].is_string());
        for bad in [
            json!({"provider":"automatic"}),
            json!({"presentation":"rootless"}),
            json!({"target":"other"}),
            json!({"target":["vm"]}),
            json!({"target":"vm","presentation":"auto"}),
            json!({"target":"vm","provider":null}),
            json!({"target":"vm","provider":"run"}),
            json!({"target":"vm","kernel":"/tmp/Image"}),
            json!({"target":"vm","execute":true}),
            json!({"target":"vm","preview":true}),
            json!({"target":"vm","live":true}),
            json!({"target":"vm","terminal_pair":"waypipe"}),
            json!({"target":"vm","vsock_modules":"/tmp/modules"}),
        ] {
            assert!(query(bad, true).is_err());
        }
    }

    #[test]
    fn windows_apps_panel_requires_control_and_never_accepts_a_path() {
        let name = "cocoa_way_open_panel";
        assert!(!tools(false).iter().any(|tool| tool["name"] == name));
        let panel = tools(true)
            .into_iter()
            .find(|tool| tool["name"] == name)
            .unwrap();
        let schema = &panel["inputSchema"];
        assert!(validate_arguments(&json!({"page":"windows-apps"}), schema, name).is_ok());
        assert!(
            validate_arguments(
                &json!({"page":"windows-apps", "path":"demo.exe"}),
                schema,
                name,
            )
            .is_err()
        );
    }

    #[test]
    fn tool_catalog_is_read_only() {
        let catalog = tools(false);
        assert!(catalog.iter().all(|tool| {
            tool["annotations"]["readOnlyHint"] == true
                && tool["annotations"]["destructiveHint"] == false
        }));
        assert!(
            catalog.iter().all(|tool| {
                !matches!(tool["name"].as_str(), Some("launch" | "stop" | "delete"))
            })
        );
        for name in [
            "cocoa_way_onboarding",
            "cocoa_way_image_sources",
            "cocoa_way_application_template",
            "cocoa_way_connection_template",
            "cocoa_way_applications",
            "cocoa_way_running",
            "cocoa_way_displays",
            "cocoa_way_machines",
            "cocoa_way_transport_plan",
            "cocoa_way_acceleration_plan",
            "cocoa_way_machine_plan",
            "cocoa_way_guest_desktops",
            "cocoa_way_app_plan",
            "cocoa_way_images",
            "cocoa_way_volumes",
            "cocoa_way_runtimes",
            "cocoa_way_tasks",
        ] {
            assert!(
                catalog.iter().any(|tool| tool["name"] == name),
                "missing {name}"
            );
        }
    }

    #[test]
    fn issue_draft_is_declared_read_only() {
        let tool = tools(false)
            .into_iter()
            .find(|tool| tool["name"] == "cocoa_way_issue_draft")
            .unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        assert_eq!(tool["inputSchema"]["required"][0], "summary");
    }

    #[test]
    fn application_template_keeps_launch_explicit() {
        let result = application_template(&json!({
            "name": "Browser",
            "image": "localhost/example:latest",
            "command": "firefox",
            "presentation": "rootless"
        }))
        .unwrap();
        let structured = &result["structuredContent"];
        assert!(
            structured["profile"]
                .as_str()
                .unwrap()
                .contains("command = \"firefox\"")
        );
        assert_eq!(structured["fields"]["presentation"], "rootless");
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Run Check")
        );
    }

    #[test]
    fn connection_template_does_not_store_passwords() {
        let result = connection_template(&json!({
            "name": "Server",
            "type": "ssh",
            "host": "linux.example",
            "user": "guest",
            "command": "foot",
            "display": "display-1"
        }))
        .unwrap();
        let structured = &result["structuredContent"];
        let connection = structured["connection"].as_str().unwrap();
        assert!(connection.contains("host = \"linux.example\""));
        assert!(!connection.contains("password"));
        assert!(
            structured["run_waypipe"]
                .as_str()
                .unwrap()
                .contains("--display 'display-1' ssh")
        );
    }

    #[test]
    fn ssh_template_preserves_quoted_identity_compression_and_argv() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("run_waypipe.sh");
        std::fs::write(
            &stub,
            "#!/bin/sh\nprintf '%s\\n' \"$COCOA_WAY_COMPRESS\" \"$@\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700)).unwrap();
        let identity = "/keys/a b's;$HOME";
        let command = "foot --title 'a b'; echo literal";
        let result = connection_template(&json!({
            "host": "linux.example", "user": "guest", "port": 2222,
            "identity": identity, "compression": "none", "command": command,
            "display": "display-1"
        }))
        .unwrap();
        let generated = result["structuredContent"]["run_waypipe"].as_str().unwrap();
        let output = std::process::Command::new("/bin/sh")
            .args(["-c", generated])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                "none",
                "--display",
                "display-1",
                "ssh",
                "-p",
                "2222",
                "-i",
                identity,
                "guest@linux.example",
                command
            ]
        );
        let saved: toml::Value =
            toml::from_str(result["structuredContent"]["connection"].as_str().unwrap()).unwrap();
        assert_eq!(saved["connection"][0]["identity"].as_str(), Some(identity));
        assert_eq!(saved["connection"][0]["compression"].as_str(), Some("none"));
    }

    #[test]
    fn local_template_explains_server_side_settings() {
        let result = connection_template(&json!({
            "type": "local", "socket": "/tmp/a b's.sock", "compression": "none"
        }))
        .unwrap();
        let structured = &result["structuredContent"];
        assert!(
            structured["run_waypipe"]
                .as_str()
                .unwrap()
                .ends_with("'/tmp/a b'\\''s.sock' client")
        );
        assert!(
            structured["transport_note"]
                .as_str()
                .unwrap()
                .contains("existing Waypipe server")
        );
    }

    #[test]
    fn malformed_control_response_does_not_prevent_a_later_ping() {
        use std::io::{BufReader, Write};
        use std::os::unix::net::UnixListener;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(2)))
                .unwrap();
            BufReader::new(&stream)
                .read_line(&mut String::new())
                .unwrap();
            stream.write_all(b"not-json\n").unwrap();
        });
        let mut initialized = true;
        let response = handle_message(
            &json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "cocoa_way_status", "arguments": {}}
            }),
            &path,
            &mut initialized,
            false,
        )
        .unwrap();
        assert_eq!(response["result"]["isError"], true);
        let ping = handle_message(
            &json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
            &path,
            &mut initialized,
            false,
        )
        .unwrap();
        assert!(ping["result"].is_object());
        worker.join().unwrap();
    }

    #[test]
    fn tools_are_blocked_until_initialized_notification() {
        let mut initialized = false;
        let response = handle_message(
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            Path::new("/tmp/missing.sock"),
            &mut initialized,
            false,
        )
        .unwrap();
        assert_eq!(response["error"]["code"], -32002);
    }
}

#[cfg(test)]
#[path = "../../tests/cocoa_way_mcp/control.rs"]
mod mcp_control;
