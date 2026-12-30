//! Static only. Discovery must not probe a developer kit or contact the host.
use serde_json::{Value, json};

pub(crate) fn guide() -> Value {
    json!({
        "desktop": "plyra-desktop",
        "status": "guide_only",
        "local_info": "cocoa-wayctl desktop-seat info",
        "local_inspect": "cocoa-wayctl desktop-seat inspect DIR",
        "inspect_scope": "Choose the developer kit parent locally. No paths or pins are accepted by MCP.",
        "read_only": true,
        "execution": "none",
        "auto_run": false,
        "preflight": {"checked": false, "available": null},
        "launch": null,
        "scope": "Separate developer window, not a login, session or preview. No installation or VM state was checked.",
        "manual": {
            "description": "Two Wayland clients in one temporary window. Focused pointer and left button only.",
            "local_foreground_owner_required": true,
            "intent": "The separate developer kit requires confirmation before guest boot and a fresh one-use terminal ticket before opening the window. Neither is granted here.",
            "ticket_scope": "window_only",
            "physical_input_verified": false
        },
        "synthetic_qa": {"separate": true, "establishes_manual_acceptance": false},
        "pin_review": "Local verify-pin compares content only. It establishes neither trust nor external drive identity."
    })
}
