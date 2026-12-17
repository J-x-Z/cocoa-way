//! Single-pane tools: commands and live diagnostics do not have an inspector.
use super::*;
use crate::diagnostics::bytes_to_gib;
use components::{button_icon, measured, section, tile};

pub(super) struct CommandItem {
    pub title: &'static str,
    symbol: &'static str,
    pub line: String,
}

impl CommandItem {
    fn new(title: &'static str, symbol: &'static str, line: impl Into<String>) -> Self {
        Self {
            title,
            symbol,
            line: line.into(),
        }
    }
}

pub(super) fn command_items() -> Vec<CommandItem> {
    let config = container_sessions::config_path();
    let mut commands = vec![
        CommandItem::new(
            "Check runtime status",
            "waveform.path.ecg",
            "container system status",
        ),
        CommandItem::new(
            "List Apple Container images",
            "square.stack.3d.up",
            "container image list",
        ),
        CommandItem::new(
            "Pull an Alpine image",
            "arrow.down.circle",
            "container image pull docker.io/library/alpine:3.20",
        ),
        CommandItem::new(
            "Import the example archive",
            "archivebox",
            "container image load --input /tmp/cocoa-way-niri.tar",
        ),
        CommandItem::new("List Docker images", "shippingbox", "docker image ls"),
        CommandItem::new(
            "Open Data Root",
            "folder",
            format!("open {}", shell_single_quote(&apple_container_data_root())),
        ),
        CommandItem::new(
            "Reveal configuration in Finder",
            "doc.text",
            format!("open -R {}", shell_single_quote(&config.to_string_lossy())),
        ),
    ];
    // Keep optional helpers last: the index is the tag of the Copy button.
    if let Ok((file, context)) =
        smoke_image_build_paths(crate::image_resources::resolve_example_image_resources())
    {
        commands.push(CommandItem::new(
            "Build Example",
            "hammer",
            smoke_image_build_command_for_paths(&file, &context),
        ));
        commands.push(CommandItem::new(
            "Export an OCI archive with Docker",
            "shippingbox",
            format!(
                "docker buildx build -f {} --output type=oci,dest=/tmp/cocoa-way-niri.tar {}",
                shell_single_quote(&file),
                shell_single_quote(&context),
            ),
        ));
    }
    commands
}

pub(super) fn commands(
    parent: &NSView,
    width: f64,
    top: f64,
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) {
    let mut y = top - 18.0;
    let color = unsafe { NSColor::controlAccentColor() };
    for (index, item) in command_items().iter().enumerate() {
        let w = width - 206.0;
        let (code, h) = measured(&item.line, TextStyle::Mono, w, mtm);
        let bottom = y - 55.0 - h;
        add_card(parent, rect(20.0, bottom, width - 40.0, y - bottom), mtm);
        tile(
            parent,
            item.symbol,
            &color,
            rect(38.0, y - 54.0, 36.0, 36.0),
            mtm,
        );
        add_label(
            parent,
            &tr(item.title),
            rect(88.0, y - 34.0, w, 22.0),
            mtm,
            TextStyle::Heading,
        );
        unsafe {
            code.setFrame(rect(88.0, bottom + 14.0, w, h));
            code.setSelectable(true);
            code.setTextColor(Some(&NSColor::secondaryLabelColor()));
            parent.addSubview(&code);
        }
        let copy = add_button(
            parent,
            "Copy",
            rect(width - 122.0, y - 50.0, 84.0, 28.0),
            handler,
            sel!(copyContainerCommand:),
            mtm,
        );
        button_icon(&copy, "doc.on.doc", "Copy", true);
        unsafe {
            let _: () = msg_send![&*copy, setTag: index as isize];
            let _: () = msg_send![&*copy, setToolTip: &*NSString::from_str(&tr("Copy this command to the clipboard"))];
        }
        y = bottom - 10.0;
    }
}

fn measurement(
    parent: &NSView,
    title: &str,
    icon: &str,
    color: &NSColor,
    rows: &[(&str, String)],
    frame: NSRect,
    mtm: MainThreadMarker,
) {
    let x = frame.origin.x + 16.0;
    let top = frame.origin.y + frame.size.height;
    let w = frame.size.width - 32.0;
    add_card(parent, frame, mtm);
    tile(parent, icon, color, rect(x, top - 45.0, 30.0, 30.0), mtm);
    add_label(
        parent,
        &tr(title),
        rect(x + 40.0, top - 41.0, w - 40.0, 22.0),
        mtm,
        TextStyle::Heading,
    );
    for (index, (key, value)) in rows.iter().enumerate() {
        let y = top - 82.0 - index as f64 * 27.0;
        let name = native_layout::single_line(&tr(key), TextStyle::Caption, mtm);
        let label = native_layout::single_line(value, TextStyle::Body, mtm);
        unsafe {
            let value_width = (label.intrinsicContentSize().width.ceil() + 4.0).min(w * 0.65);
            label.setAlignment(objc2_app_kit::NSTextAlignment::Right);
            for (v, frame) in [
                (&name, rect(x, y, w - value_width - 7.0, 17.0)),
                (&label, rect(x + w - value_width, y, value_width, 19.0)),
            ] {
                v.setTranslatesAutoresizingMaskIntoConstraints(true);
                v.setFrame(frame);
                parent.addSubview(v);
            }
        }
    }
}

fn local_event(line: &str) -> (String, &str) {
    let Some((timestamp, text)) = line.strip_prefix('[').and_then(|s| s.split_once("] ")) else {
        return (String::new(), line);
    };
    let Ok(time) = timestamp.parse::<libc::time_t>() else {
        return (String::new(), line);
    };
    // Activity records use Unix seconds; keep the full original on the tooltip.
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    let parts = unsafe {
        if libc::localtime_r(&time, tm.as_mut_ptr()).is_null() {
            return (String::new(), line);
        }
        tm.assume_init()
    };
    (
        format!(
            "{:02}:{:02}:{:02}",
            parts.tm_hour, parts.tm_min, parts.tm_sec
        ),
        text,
    )
}
pub(super) fn activity(parent: &NSView, width: f64, top: f64, mtm: MainThreadMarker) {
    let resources = crate::diagnostics::resource_snapshot();
    let clipboard = crate::diagnostics::clipboard_snapshot();
    let pending = || tr("Waiting").into_owned();
    let rendering = if let Some(s) = summary_performance_snapshot() {
        vec![
            ("Display FPS", format!("{:.1} fps", s.redraw_fps)),
            ("Surface commits", format!("{:.1}/s", s.commits_per_second)),
            ("Late frames", format!("{:.1}/s", s.late_redraws_per_second)),
            ("Max redraw wait", format!("{:.1} ms", s.max_redraw_wait_ms)),
            (
                "Input to CPU submit",
                s.input_to_present_ms
                    .map(|v| format!("~{v:.1} ms"))
                    .unwrap_or_else(pending),
            ),
            (
                "Tiles / callbacks",
                format!(
                    "{}{} / {}",
                    s.tiles,
                    if s.dirty { " *" } else { "" },
                    s.pending_frame_callbacks
                ),
            ),
        ]
    } else {
        vec![("Display FPS", pending())]
    };
    let memory = if resources.available {
        let used = bytes_to_gib(resources.total_memory_usage_bytes);
        if resources.total_memory_limit_bytes == 0 {
            format!("{used:.2} GiB")
        } else {
            format!(
                "{used:.2} / {:.2} GiB",
                bytes_to_gib(resources.total_memory_limit_bytes)
            )
        }
    } else {
        pending()
    };
    let containers = vec![
        (
            "Containers",
            if resources.available {
                resources.containers.len().to_string()
            } else {
                tr("Unavailable").into_owned()
            },
        ),
        (
            "CPU",
            resources
                .total_cpu_percent
                .map(|v| format!("{v:.1}%"))
                .unwrap_or_else(pending),
        ),
        ("Memory", memory),
        (
            "Apple Free",
            resources
                .disk_available_bytes
                .map(|b| format!("{:.1} GiB", bytes_to_gib(b)))
                .unwrap_or_else(pending),
        ),
    ];
    let transfers = vec![
        ("Status", tr(&clipboard.state).into_owned()),
        (
            "Last transfer",
            clipboard.last_direction.unwrap_or_else(pending),
        ),
        ("Mac to Linux", clipboard.host_to_guest_events.to_string()),
        ("Linux to Mac", clipboard.guest_to_host_events.to_string()),
        ("Errors", clipboard.failures.to_string()),
    ];
    let col = (width - 64.0) / 3.0;
    let mut y = top - 18.0;
    let colors = unsafe {
        [
            NSColor::systemBlueColor(),
            NSColor::systemTealColor(),
            NSColor::systemIndigoColor(),
        ]
    };
    for (i, (title, glyph, rows)) in [
        ("Performance", "waveform.path.ecg", rendering),
        ("Apple Container", "shippingbox", containers),
        ("Clipboard", "doc.on.clipboard", transfers),
    ]
    .into_iter()
    .enumerate()
    {
        let frame = rect(20.0 + i as f64 * (col + 12.0), y - 232.0, col, 232.0);
        measurement(parent, title, glyph, &colors[i], &rows, frame, mtm);
        if i == 1
            && let Some(message) = resources.error.as_deref()
        {
            add_label(
                parent,
                &short_text(message, 180),
                rect(frame.origin.x + 16.0, y - 220.0, col - 32.0, 51.0),
                mtm,
                TextStyle::Caption,
            );
        }
    }
    y -= 256.0;
    let tasks = operation_tasks_snapshot();
    if !tasks.is_empty() {
        section(
            parent,
            "Operations",
            "checklist",
            rect(22.0, y - 22.0, width - 44.0, 22.0),
            mtm,
        );
        y -= 34.0;
        for task in tasks.iter().rev().take(4) {
            let count = task
                .steps
                .iter()
                .filter(|s| s.status == TaskStepStatus::Completed)
                .count();
            let step = task
                .steps
                .iter()
                .find(|s| matches!(s.status, TaskStepStatus::Running | TaskStepStatus::Failed))
                .map(|s| s.name.as_str())
                .unwrap_or(task.status.label());
            let detail = task.detail.as_deref().filter(|s| !s.is_empty());
            let height = if detail.is_some() { 94.0 } else { 72.0 };
            add_card(parent, rect(20.0, y - height, width - 40.0, height), mtm);
            add_label(
                parent,
                &format!("{} · {}", tr(&task.operation), task.subject),
                rect(38.0, y - 33.0, width - 224.0, 21.0),
                mtm,
                TextStyle::Heading,
            );
            let tint = unsafe {
                match task.status {
                    TaskStatus::Completed => NSColor::systemGreenColor(),
                    TaskStatus::Failed => NSColor::systemRedColor(),
                    _ => NSColor::systemBlueColor(),
                }
            };
            components::badge(
                parent,
                task.status.label(),
                &tint,
                width - 164.0,
                y - 35.0,
                126.0,
                mtm,
            );
            add_label(
                parent,
                &format!("{}/{}  ·  {}", count, task.steps.len(), tr(step)),
                rect(38.0, y - 56.0, width - 76.0, 18.0),
                mtm,
                TextStyle::Caption,
            );
            if let Some(message) = detail {
                add_label(
                    parent,
                    message,
                    rect(38.0, y - 78.0, width - 76.0, 18.0),
                    mtm,
                    TextStyle::Caption,
                );
            }
            y -= height + 10.0;
        }
        y -= 10.0;
    }
    let entries = activity_snapshot();
    section(
        parent,
        if entries.is_empty() {
            "No recent activity"
        } else {
            "Recent Activity"
        },
        "clock",
        rect(22.0, y - 22.0, width - 44.0, 22.0),
        mtm,
    );
    y -= 34.0;
    for entry in entries.iter().rev().take(12) {
        let (stamp, text) = local_event(entry);
        let (icon, color) = unsafe {
            if text.contains("failed") || text.contains("Error:") {
                ("exclamationmark.triangle", NSColor::systemOrangeColor())
            } else {
                ("circle.fill", NSColor::secondaryLabelColor())
            }
        };
        components::symbol(
            parent,
            icon,
            &color,
            rect(22.0, y - 25.0, 18.0, 18.0),
            if icon == "circle.fill" { 6.0 } else { 12.0 },
            mtm,
        );
        add_label(
            parent,
            &stamp,
            rect(48.0, y - 26.0, 78.0, 20.0),
            mtm,
            TextStyle::Mono,
        );
        let description = if let Some((profile, reason)) = text.split_once(" check failed: ")
            && reason.contains("not available locally")
        {
            format!("{profile}  ·  {}", tr("Missing image"))
        } else {
            short_text(text, 360)
        };
        let (label, height) = measured(&description, TextStyle::Body, width - 158.0, mtm);
        unsafe {
            label.setFrame(rect(136.0, y - height - 7.0, width - 158.0, height));
            label.setSelectable(true);
            let _: () = msg_send![&*label, setToolTip: &*NSString::from_str(entry)];
            parent.addSubview(&label);
        }
        y -= height + 16.0;
        add_separator(parent, rect(24.0, y, width - 48.0, 0.5), mtm);
    }
}
