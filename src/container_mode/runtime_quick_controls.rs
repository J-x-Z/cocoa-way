use super::*;

const CARD_HEIGHT: f64 = 152.0;
pub(super) const RESERVED_HEIGHT: f64 = CARD_HEIGHT + 16.0;
static SELECTIONS: LazyLock<Mutex<HashMap<usize, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static OPTIONS: Mutex<Vec<SelectedRuntimeContainer>> = Mutex::new(Vec::new());

fn options(nav: usize, rows: &[RuntimeContainerRow]) -> Vec<SelectedRuntimeContainer> {
    let runtime = if nav == NAV_APPLE_CONTAINER {
        "apple"
    } else {
        // OrbStack containers use the selected Docker-compatible endpoint.
        "docker"
    };
    rows.iter()
        .filter_map(|row| {
            Some(SelectedRuntimeContainer {
                runtime: runtime.into(),
                name: row.name.as_ref()?.clone(),
                label: row.label.clone(),
                running: row.running,
                docker_target: row.docker_target.clone(),
            })
        })
        .collect()
}

fn selected_index(options: &[SelectedRuntimeContainer], name: Option<&str>) -> Option<usize> {
    options
        .iter()
        .position(|row| Some(row.name.as_str()) == name)
        .or_else(|| (!options.is_empty()).then_some(0))
}

fn button_frames(width: f64, bottom: f64) -> [NSRect; 4] {
    let columns = if width >= 650.0 { 4 } else { 2 };
    let button_width = (width - 76.0 - (columns - 1) as f64 * 10.0) / columns as f64;
    std::array::from_fn(|index| {
        rect(
            38.0 + (index % columns) as f64 * (button_width + 10.0),
            bottom
                + if columns == 2 && index < 2 {
                    56.0
                } else {
                    18.0
                },
            button_width,
            30.0,
        )
    })
}

pub(super) fn select(sender: &AnyObject) {
    let (nav, index): (isize, isize) = unsafe {
        (
            msg_send![sender, tag],
            msg_send![sender, indexOfSelectedItem],
        )
    };
    if index < 0
        || !matches!(
            nav as usize,
            NAV_APPLE_CONTAINER | NAV_DOCKER | NAV_ORBSTACK
        )
    {
        return;
    }
    let selection = OPTIONS.lock().unwrap().get(index as usize).cloned();
    if let Some(selection) = selection {
        SELECTIONS
            .lock()
            .unwrap()
            .insert(nav as usize, selection.name);
        // Changing the shortcut target must not steal focus or jump to details.
        unsafe { refresh_window_without_focus() };
    }
}

pub(super) fn add(
    parent: &NSView,
    width: f64,
    y: f64,
    nav: usize,
    rows: &[RuntimeContainerRow],
    handler: *mut AnyObject,
    mtm: MainThreadMarker,
) -> f64 {
    let options = options(nav, rows);
    let index = {
        let mut selections = SELECTIONS.lock().unwrap();
        let index = selected_index(&options, selections.get(&nav).map(String::as_str));
        if let Some(index) = index {
            selections.insert(nav, options[index].name.clone());
        } else {
            selections.remove(&nav);
        }
        index
    };
    let Some(index) = index else {
        OPTIONS.lock().unwrap().clear();
        return y;
    };
    let top = y + 30.0;
    let extra = if width < 650.0 { 38.0 } else { 0.0 };
    let bottom = top - CARD_HEIGHT - extra;
    add_card(parent, rect(24.0, bottom, width - 48.0, top - bottom), mtm);
    components::section(
        parent,
        "Container Quick Controls",
        "switch.2",
        rect(38.0, top - 39.0, width - 76.0, 22.0),
        mtm,
    );
    let names: Vec<&str> = options.iter().map(|row| row.name.as_str()).collect();
    let popup = add_popup(
        parent,
        rect(38.0, top - 86.0, width - 186.0, 30.0),
        &names,
        index,
        mtm,
    );
    unsafe {
        let _: () = msg_send![&*popup, setTarget: handler];
        let _: () = msg_send![&*popup, setAction: sel!(selectQuickRuntimeContainer:)];
        let _: () = msg_send![&*popup, setTag: nav as isize];
        let _: () = msg_send![&*popup, setToolTip: &*NSString::from_str(&tr("Select a container"))];
    }
    let row = &options[index];
    let running = row.running;
    let color = unsafe {
        if running {
            NSColor::systemGreenColor()
        } else {
            NSColor::secondaryLabelColor()
        }
    };
    components::badge(
        parent,
        if running { "Running" } else { "Stopped" },
        &color,
        width - 134.0,
        top - 81.0,
        96.0,
        mtm,
    );
    let action_index =
        push_runtime_container_action(&row.runtime, &row.name, row.docker_target.clone());
    let detail_index = {
        let mut actions = RUNTIME_CONTAINER_SELECT_ACTIONS.lock().unwrap();
        let index = actions.len();
        actions.push(row.clone());
        index
    };
    let actions = [
        (
            if running { "Stop" } else { "Start" },
            if running {
                sel!(stopRuntimeContainer:)
            } else {
                sel!(startRuntimeContainer:)
            },
            action_index,
            true,
        ),
        (
            "Restart",
            sel!(restartRuntimeContainer:),
            action_index,
            running,
        ),
        (
            "Terminal",
            sel!(openRuntimeContainerTerminal:),
            action_index,
            running,
        ),
        ("Details", sel!(selectRuntimeContainer:), detail_index, true),
    ];
    for ((title, action, tag, enabled), frame) in
        actions.into_iter().zip(button_frames(width, bottom))
    {
        let button = add_button(parent, title, frame, handler, action, mtm);
        let symbol = match title {
            "Stop" => "stop.fill",
            "Start" => "play.fill",
            "Restart" => "arrow.clockwise",
            "Terminal" => "terminal",
            _ => "info.circle",
        };
        components::button_icon(&button, symbol, title, true);
        unsafe {
            let _: () = msg_send![&*button, setTag: tag as isize];
            let _: () = msg_send![&*button, setEnabled: enabled];
        }
    }
    *OPTIONS.lock().unwrap() = options;
    y - RESERVED_HEIGHT - extra
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: Option<&str>, running: bool) -> RuntimeContainerRow {
        RuntimeContainerRow {
            name: name.map(str::to_owned),
            label: "raw label".into(),
            running,
            docker_target: None,
        }
    }

    #[test]
    fn notices_and_helpers_are_not_action_targets() {
        let items = options(
            NAV_APPLE_CONTAINER,
            &[row(None, false), row(Some("vm"), true)],
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].runtime, "apple");
        assert_eq!(items[0].name, "vm");
        assert!(items[0].running);
        assert!(options(NAV_DOCKER, &[row(None, false)]).is_empty());
        assert_eq!(
            options(NAV_ORBSTACK, &[row(Some("vm"), false)])[0].runtime,
            "docker"
        );
    }

    #[test]
    fn selection_tracks_identity_not_inventory_order() {
        let items = options(NAV_DOCKER, &[row(Some("b"), false), row(Some("a"), true)]);
        assert_eq!(selected_index(&items, Some("a")), Some(1));
        assert_eq!(selected_index(&items, Some("removed")), Some(0));
        assert_eq!(selected_index(&[], Some("a")), None);
    }

    #[test]
    fn shortcuts_include_containers_beyond_inventory_preview() {
        let rows: Vec<_> = (0..24)
            .map(|i| row(Some(&format!("vm-{i}")), false))
            .collect();
        let items = options(NAV_APPLE_CONTAINER, &rows);
        assert_eq!(items.len(), 24);
        assert_eq!(selected_index(&items, Some("vm-23")), Some(23));
    }

    #[test]
    fn narrow_and_wide_button_frames_stay_in_card_without_overlap() {
        for width in [LIST_MIN_WIDTH, 400.0, 520.0, 900.0] {
            let frames = button_frames(width, 100.0);
            for frame in frames {
                assert!(frame.size.width >= 129.0);
                assert!(frame.origin.x >= 38.0);
                assert!(frame.origin.x + frame.size.width <= width - 38.0);
                assert!(frame.origin.y >= 118.0);
                assert!(frame.origin.y + frame.size.height <= 186.0);
            }
            assert!(frames[0].origin.x + frames[0].size.width < frames[1].origin.x);
            if width >= 650.0 {
                assert!(frames[1].origin.x + frames[1].size.width < frames[2].origin.x);
                assert_eq!(frames[0].origin.y, frames[3].origin.y);
            } else {
                assert!(frames[2].origin.y + frames[2].size.height < frames[0].origin.y);
            }
        }
        assert!(RESERVED_HEIGHT > CARD_HEIGHT);
    }
}
