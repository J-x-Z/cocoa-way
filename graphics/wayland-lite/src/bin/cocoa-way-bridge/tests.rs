use super::*;
use std::{io::Cursor, os::unix::net::UnixStream};

fn args(text: &str) -> io::Result<Options> {
    // Transport fixtures exercise the common option decoder, not the game CLI.
    parse_options(text.split_whitespace().map(OsString::from))
}

#[cfg(feature = "game-session")]
#[test]
fn game_session_has_one_prepared_command() {
    let command = [
        "app",
        "--private-display",
        "--window-state",
        "--paired-motion",
        "/bin/bash",
        "/host/Ready/primary.sh",
        "--prepared",
        "umu11",
        "401",
    ];
    let launch = |words: &[&str]| parse(words.iter().map(OsString::from));
    let options = launch(&command).unwrap();
    assert!(options.private_display && options.manual_start && options.pointer);
    assert!(options.subsurfaces && !options.panel_clock && options.slot.take().is_none());
    assert!(options.source == Source::Virtio && options.rows == Rows::Rect);
    assert_eq!(options.device, Device::ManagedGame);
    assert_eq!(
        options.device.required(),
        Device::PanelWindow { paired: true }.required()
    );
    assert_eq!(options.keymap, Some(Keymap::Panel(Layout::Us)));
    assert_eq!(options.program, PathBuf::from("/bin/bash"));
    assert_eq!(options.args, command[5..]);
    for i in 0..command.len() {
        let mut missing = command.to_vec();
        missing.remove(i);
        assert!(launch(&missing).is_err());
    }
    for (i, value) in [
        (0, "slot-lab"),
        (1, "--paced"),
        (2, "--paired-motion"),
        (3, "--window-state"),
        (4, "/bin/sh"),
        (4, "/bin//bash"),
        (5, "/host/Games/fex/pe/window.sh"),
        (6, "--run"),
        (7, "fte"),
        (8, ""),
        (8, "0"),
        (8, "1"),
        (8, "0401"),
        (8, "+401"),
        (8, "-1"),
        (8, "2147483648"),
        (8, "401\n"),
    ] {
        let mut bad = command;
        bad[i] = value;
        assert!(launch(&bad).is_err(), "{bad:?}");
    }
    let mut out_of_order = command;
    out_of_order.swap(2, 3);
    assert!(launch(&out_of_order).is_err());
    for extra in ["LC_ALL=C", "CW_PRIMARY_FD=6", "LD_PRELOAD=x", "--paced"] {
        let mut bad = command.to_vec();
        bad.push(extra);
        assert!(launch(&bad).is_err());
    }
    for verb in ["run-fds", "run-virtio"] {
        assert!(launch(&[verb, "--", "/bin/bash"]).is_err());
    }
    let mut slot = vec![OsString::from("2"), OsString::from("0")];
    slot.extend(command.map(OsString::from));
    assert!(slot_options(&slot).is_err());
    assert!(check_panel(&["/bin/sh".into()]).is_err());
}

#[cfg(feature = "game-session")]
#[test]
fn game_session_requires_one_offline_namespace() {
    let cmd = "quiet g2.phase=venus-icd g2.namespace=metal-vz-graphics-app-fte-ready-a1";
    assert!(game::namespace(cmd));
    for bad in [
        format!("{cmd} g2.phase=venus-icd"),
        format!("{cmd} g2.namespace=other"),
        format!("{cmd}0"),
        cmd.replace("venus-icd", "venus"),
        cmd.replace("ready-a1", "other"),
        cmd.replace("g2.phase=venus-icd", ""),
    ] {
        assert!(!game::namespace(&bad));
    }
    let only = |names: &[&str]| game::loopback_only(names.iter().map(|s| Ok(OsString::from(s))));
    assert!(only(&["lo"]));
    assert!(!only(&[]) && !only(&["eth0"]) && !only(&["lo", "eth0"]));
    assert!(!game::loopback_only(
        [Ok("lo".into()), Err(io::Error::other("net"))].into_iter()
    ));
}

#[cfg(feature = "game-session")]
#[test]
fn game_session_uses_wine_sdr_not_the_host_desktop() {
    let mode = game::game_monitor(OutputConfig {
        width: 3840,
        height: 2160,
        scale: 2,
        refresh_millihz: 60000,
    });
    assert_eq!(
        (mode.width, mode.height, mode.scale, mode.refresh_millihz),
        (1920, 1080, 1, 74973)
    );
    assert_eq!(game::game_monitor(mode), mode);
}

#[cfg(all(feature = "app-slot", not(feature = "game-session")))]
#[test]
fn private_display_is_a_separate_lab_route() {
    let launcher = "/bin/bash /host/Games/fex/pe/window.sh --prepared";
    let base = "app --window-state --paired-motion";
    let good = format!("{base} --private-display {launcher}");
    assert!(args(&good).unwrap().private_display);
    assert!(!args(&format!("{base} {launcher}")).unwrap().private_display);
    assert!(args(&format!("{base} --private-display /arbitrary")).is_err());
    assert!(args(&format!("app --private-display {launcher}")).is_err());
    let input = format!("2 0 {good}");
    assert!(
        slot_options(
            &input
                .split_whitespace()
                .map(OsString::from)
                .collect::<Vec<_>>()
        )
        .is_err()
    );
}

#[cfg(all(feature = "app-slot", not(feature = "game-session")))]
#[test]
fn slot_routes_and_game_handshake() {
    use cocoa_way_core::{raster::slot::Capacity, transport::TOPLEVELS};
    let parse =
        |s: &str| slot_options(&s.split_whitespace().map(OsString::from).collect::<Vec<_>>());
    let (game, id, off, cap) =
        parse("42 0 app --window-state --paired-motion /game --paced").unwrap();
    assert_eq!((id, off, cap), (42, 0, Capacity::Small));
    assert!(game.manual_start && game.pointer && !game.panel_clock);
    assert_eq!(game.args, ["--paced"]);
    assert_eq!(game.device, Device::GameSlot);
    assert_eq!(game.device.greeting(), b"CWT1_GSLT1\n");
    assert_eq!(Device::parse(game.device.greeting()), Ok(game.device));
    assert_eq!(
        game.device.required(),
        Device::PanelWindow { paired: true }.required()
    );
    let negotiate_game = |mode: Device| {
        let lanes = LIVE | TOPLEVELS | mode.required();
        let hello = Hello {
            session: 42,
            lanes,
            required: lanes,
            max_chunk: 256 << 10,
        };
        let mut wire = Cursor::new(hello.encode().unwrap().to_vec());
        negotiate(&mut wire, true, game.device)
    };
    let link = negotiate_game(game.device).unwrap();
    assert!(link.relative_pair() && link.window_state() && link.output_mode());
    assert!(negotiate_game(Device::PanelSlot).is_err());
    for (arg, cap) in [("", Capacity::Small), ("--hd", Capacity::Hd)] {
        let (cube, _, _, size) = parse(&format!("1 4096 {arg} app --paced /cube")).unwrap();
        assert_eq!(size, cap);
        assert_eq!(cube.device.greeting(), b"CWT1_SLOT1\n");
    }
    for invalid in [
        "0 0 app --window-state --paired-motion /game",
        "1 4096 app --window-state --paired-motion /game",
        "1 0 --hd app --window-state --paired-motion /game",
        "1 0 app --window-state --paired-motion --paced /game",
        "1 0 app --window-state /game",
        "1 0 app --paired-motion /game",
        "1 0 app --paced /cube",
        "1 0 app --window-state --paired-motion relative",
    ] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn viewport_requires_a_retained_tree_and_matching_output() {
    let prefix = "run-virtio --cursor-images --subsurfaces";
    let output = "--output 1920 1080 2 75000";
    for scale in [121, 180, 240] {
        let cmd = format!("{prefix} --viewport-scale {scale} {output} -- /app");
        assert_eq!(args(&cmd).unwrap().viewport_scale, Some(scale));
    }
    for bad in ["0", "120", "241", "x", "180 --viewport-scale 180"] {
        assert!(args(&format!("{prefix} {output} --viewport-scale {bad} -- /app")).is_err());
    }
    assert!(
        args(&format!(
            "run-virtio --cursor-images {output} --viewport-scale 180 -- /app"
        ))
        .is_err()
    );
    assert!(args(&format!("{prefix} --viewport-scale 180 -- /app")).is_err());
    assert_eq!(
        args(&format!("{prefix} {output} -- /app"))
            .unwrap()
            .viewport_scale,
        None
    );
}

#[test]
fn panel_check_never_runs_a_program_or_accepts_arguments() {
    assert!(panel_program(&std::env::current_exe().unwrap()).is_ok());
    assert!(panel_program(std::path::Path::new("/")).is_err());
    assert!(panel_program(std::path::Path::new("relative/app")).is_err());
    assert!(check_panel(&["/bin/true".into(), "--flag".into()]).is_err());
    assert!(check_panel(&["/".into()]).is_err());
}

#[test]
fn panel_check_clipboard_is_opt_in_and_has_no_program_arguments() {
    let parse =
        |s: &str| check_options(&s.split_whitespace().map(OsString::from).collect::<Vec<_>>());
    for bad in [
        "--clipboard --clipboard",
        "--clipboard --layout",
        "--clipboard --paced",
        "--clipboard relative",
        "--clipboard /app arg",
        "/app --clipboard",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    if !APPLICATION_KIT {
        assert!(parse("--clipboard").is_err());
        return;
    }
    assert_eq!(parse("--clipboard").unwrap(), (Layout::Us, true));
    for args in ["--layout fr --clipboard", "--clipboard --layout fr"] {
        let mut check: Vec<_> = args.split_whitespace().map(OsString::from).collect();
        check.push(std::env::current_exe().unwrap().into_os_string());
        assert_eq!(check_options(&check).unwrap(), (Layout::Fr, true));
    }
}

#[test]
fn panel_layout_is_a_single_guest_option_before_the_program() {
    assert_eq!(check_options(&[]).unwrap(), (Layout::Us, false));
    for layout in Layout::ALL {
        let name = layout.name();
        let options = args(&format!(
            "app --paced --layout {name} --paired-motion /app --layout xy"
        ))
        .unwrap();
        assert_eq!(options.keymap, Some(Keymap::Panel(layout)));
        assert!(
            options.manual_start && options.panel_clock && options.device == Device::PanelMotion
        );
        assert!(!options.device.text() && !options.device.png());
        assert_eq!(options.args, ["--layout", "xy"]);
        let mut check = vec!["--layout".into(), name.into()];
        assert_eq!(check_options(&check).unwrap(), (layout, false));
        check.push(std::env::current_exe().unwrap().into_os_string());
        assert_eq!(check_options(&check).unwrap(), (layout, false));
        check.push("--flag".into());
        assert!(check_options(&check).is_err());
    }
    for bad in [
        "app --layout",
        "app --layout de",
        "app --layout de relative",
        "app --layout de --layout fr /app",
        "app --layout /file /app",
        "app --layout us,fr /app",
        "run-virtio --layout gb -- /app",
        "run-fds --layout gb -- /app",
    ] {
        assert!(args(bad).is_err(), "{bad}");
    }
    assert!(check_options(&["--layout".into(), "us,fr".into()]).is_err());
    assert!(check_options(&["--layout".into(), "de".into(), "/".into()]).is_err());
}

#[cfg(all(target_os = "linux", feature = "panel-keymap"))]
#[test]
fn panel_layouts_are_sealed_or_explicitly_unavailable() {
    use rustix::fs::{SealFlags, fcntl_get_seals};
    for layout in Layout::ALL {
        let map = Keymap::Panel(layout).open();
        let bytes = layout.bytes();
        if bytes.is_empty() {
            assert_ne!(layout, Layout::Us);
            assert_eq!(map.unwrap_err().kind(), ErrorKind::Unsupported);
            continue;
        }
        let mut file = map.unwrap();
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).unwrap();
        assert_eq!(contents, bytes);
        assert!(std::ffi::CStr::from_bytes_with_nul(&contents).is_ok());
        let seals = SealFlags::SEAL | SealFlags::GROW | SealFlags::SHRINK | SealFlags::WRITE;
        assert!(fcntl_get_seals(&file).unwrap().contains(seals));
    }
}

#[test]
fn native_window_state_is_an_independent_panel_option() {
    for a in [
        "--window-state --paired-motion",
        "--paired-motion --window-state --paced",
    ] {
        let o = args(&format!("app {a} /app --window-state")).unwrap();
        assert_eq!(o.device, Device::PanelWindow { paired: true });
        assert_eq!(o.args, ["--window-state"]);
    }
    assert_eq!(
        args("app --window-state /app").unwrap().device,
        Device::PanelWindow { paired: false }
    );
    assert!(args("app --window-state --window-state /app").is_err());
    assert!(args("run-virtio --window-state /app").is_err());
}

#[test]
fn paired_motion_is_opt_in_before_the_program_only() {
    for a in ["--paired-motion --paced", "--paced --paired-motion"] {
        let o = args(&format!("app {a} /app --paired-motion")).unwrap();
        assert_eq!(o.device, Device::PanelMotion);
        assert!(o.panel_clock && o.manual_start && o.pointer);
        assert_eq!(o.args, ["--paired-motion"]);
    }
    assert!(args("app --paired-motion --paired-motion /app").is_err());
    assert_eq!(
        args("app /app --paired-motion").unwrap().device,
        Device::Panel
    );
}

#[test]
fn panel_pacing_is_explicit_and_preserves_guest_arguments() {
    let opts = args("app --paced /app --flag").unwrap();
    assert!(opts.panel_clock && opts.manual_start && opts.device == Device::Panel);
    assert_eq!(opts.args, ["--flag"]);
    let plain = args("app /app --paced").unwrap();
    assert!(!plain.panel_clock);
    assert_eq!(plain.args, ["--paced"]);
    for bad in [
        "app --paced",
        "app --paced --paced /app",
        "app --paced not-absolute",
        "run-virtio --paced -- /app",
        "run-fds --paced -- /app",
    ] {
        assert!(args(bad).is_err());
    }
}

#[test]
fn app_is_a_guest_only_panel_preset() {
    let opts = args("app /usr/bin/foot --clipboard-text --manual-start").unwrap();
    assert!(opts.source == Source::Virtio && opts.manual_start);
    assert!(opts.pointer && opts.subsurfaces && opts.device == Device::Panel);
    assert!(!opts.device.text() && !opts.device.png() && !opts.stats);
    assert!(opts.rows == Rows::Rect);
    assert_eq!(opts.keymap, Some(Keymap::Panel(Layout::Us)));
    assert_eq!(opts.program, PathBuf::from("/usr/bin/foot"));
    assert_eq!(opts.args, ["--clipboard-text", "--manual-start"]);
    for bad in ["app", "app foot", "app --pointer /app", "app -- /bin/true"] {
        assert!(args(bad).is_err(), "{bad}");
    }
    #[cfg(not(all(target_os = "linux", feature = "panel-keymap")))]
    assert!(Keymap::Panel(Layout::Us).open().is_err());
}

#[test]
fn panel_clipboard_is_explicit_and_panel_only() {
    let plain = args("app /app --clipboard").unwrap();
    assert_eq!(plain.device, Device::Panel);
    assert_eq!(plain.args, ["--clipboard"]);
    for bad in [
        "app --clipboard --clipboard /app",
        "app --clipboard --window-state /app",
        "app --paired-motion --clipboard /app",
        "offer --clipboard --clipboard /bin/ls",
        "offer --clipboard --window-state /bin/ls",
        "run-virtio --clipboard -- /app",
        "run-fds --clipboard -- /app",
    ] {
        assert!(args(bad).is_err(), "{bad}");
    }
    if !APPLICATION_KIT {
        assert!(panel_capabilities().is_empty());
        assert!(args("app --clipboard /app").is_err());
        assert!(args("offer --clipboard /bin/ls").is_err());
        return;
    }
    assert_eq!(
        panel_capabilities(),
        format!(
            r#","panel_clipboard":{0},"panel_decorations":{0},"panel_clipboard_check":{0}"#,
            cfg!(target_os = "linux")
        )
    );
    let opts = args("app --layout de --clipboard --paced /app").unwrap();
    assert_eq!(opts.device, Device::PanelClipboard);
    assert_eq!(opts.keymap, Some(Keymap::Panel(Layout::De)));
    assert!(opts.manual_start && opts.pointer && opts.subsurfaces && opts.panel_clock);
    assert!(opts.source == Source::Virtio && opts.rows == Rows::Rect);
}

#[test]
fn panel_clipboard_requires_the_complete_panel_and_png() {
    use cocoa_way_core::transport::{CLIPBOARD_PNG, OUTPUT_MODE, POPUPS, TOPLEVELS};
    let device = Device::parse(b"CWT1_CLIP1\n").unwrap();
    assert_eq!(device, Device::PanelClipboard);
    assert!(device.text() && device.png());
    assert_eq!(
        device.required(),
        Device::Panel.required() | Device::TextPng.required()
    );
    let mask = LIVE | TOPLEVELS | device.required();
    let hello = |lanes| {
        let h = Hello {
            session: 42,
            lanes,
            required: lanes,
            max_chunk: 256 << 10,
        };
        Cursor::new(h.encode().unwrap().to_vec())
    };
    let link = negotiate(&mut hello(mask), true, device).unwrap();
    assert!(link.supports(Lane::Clipboard) && link.clipboard_png());
    assert!(link.toplevels() && link.window_actions() && link.popups());
    assert!(link.output_mode() && link.cursor_images());
    assert!(!link.relative_pair() && !link.window_state() && !link.managed_game());
    for lanes in [
        LIVE | TOPLEVELS | Device::Panel.required(),
        mask & !CLIPBOARD_PNG,
        mask & !OUTPUT_MODE,
        mask & !POPUPS,
    ] {
        let mut wire = hello(lanes);
        assert!(negotiate(&mut wire, true, device).is_err());
        assert_eq!(wire.get_ref().len(), 24);
    }
    assert!(negotiate(&mut hello(mask), true, Device::Panel).is_err());
}

#[cfg(all(
    feature = "panel-keymap",
    not(feature = "app-slot"),
    not(feature = "game-session")
))]
#[test]
fn panel_clipboard_missing_port_hint_survives_offer_redaction() {
    let missing = || io::Error::new(ErrorKind::NotFound, "private details");
    let hint = offer_error(port_error(Device::PanelClipboard, missing()));
    assert_eq!(hint.kind(), ErrorKind::NotFound);
    assert!(
        hint.to_string()
            .contains("Manual Clipboard in App Windows Startup Options")
    );
    assert!(!hint.to_string().contains("private details"));
    assert_eq!(
        offer_error(port_error(Device::Panel, missing())).to_string(),
        "panel offer failed"
    );
}

#[test]
fn manual_start_is_a_single_virtio_flag_not_a_command() {
    assert!(!args("run-fds -- /app").unwrap().manual_start);
    assert!(!args("run-virtio -- /app").unwrap().manual_start);
    let opts = args("run-virtio --pointer --manual-start -- /app --arg").unwrap();
    assert!(opts.manual_start && opts.pointer);
    assert_eq!(opts.program, PathBuf::from("/app"));
    assert_eq!(opts.args, ["--arg"]);
    for cmd in [
        "run-fds --manual-start -- /app",
        "run-virtio --manual-start --manual-start -- /app",
        "run-virtio --manual-start=1 -- /app",
        "run-virtio --manual-start /other -- /app",
        "run-virtio --manual-start --",
    ] {
        assert!(args(cmd).is_err(), "accepted {cmd}");
    }
}

#[test]
fn local_arguments_only() {
    let opts =
        args("run-fds --pointer --row-diff --keymap /opt/client.xkb --output 2560 1600 2 75000 -- /usr/bin/app --arg")
            .unwrap();
    assert!(opts.source == Source::Fds);
    assert!(opts.pointer && opts.rows == Rows::Diff);
    assert!(args("run-fds -- /app").unwrap().rows == Rows::All);
    assert!(args("run-fds --row-reuse -- /app").unwrap().rows == Rows::Reuse);
    assert!(args("run-fds --rect-diff -- /app").unwrap().rows == Rows::Rect);
    assert!(args("run-virtio --regions -- /app").unwrap().rows == Rows::Regions);
    assert!(args("run-virtio --fused -- /app").unwrap().rows == Rows::Fused);
    assert!(
        args("run-fds --regions --capture-stats -- /app")
            .unwrap()
            .stats
    );
    assert!(!args("run-fds --fused -- /app").unwrap().stats);
    assert_eq!(opts.output.unwrap().scale, 2);
    assert_eq!(opts.args, ["--arg"]);
    let named =
        args("run-virtio --pointer --row-diff --keymap /opt/client.xkb --output 2560 1600 2 75000 -- /usr/bin/app --arg")
            .unwrap();
    assert!(named.source == Source::Virtio && named.pointer && named.rows == opts.rows);
    assert_eq!(named.output.unwrap().scale, 2);
    assert_eq!(named.keymap, opts.keymap);
    assert_eq!(named.program, opts.program);
    assert_eq!(named.args, opts.args);
    assert!(!args("run-virtio -- /app").unwrap().pointer);
    assert_eq!(named.device, Device::Basic);
    let icons = args("run-virtio --cursor-images -- /app").unwrap();
    assert!(
        args("run-virtio --cursor-images --clipboard-text --keymap /map -- /app")
            .unwrap()
            .device
            .text()
    );
    assert!(icons.pointer && icons.device == Device::Icons);
    let png = "run-virtio --cursor-images --keymap /map --clipboard-png";
    assert!(args(&format!("{png} -- /app")).is_err());
    assert!(args(&format!("{png} --clipboard-text --clipboard-png -- /app")).is_err());
    assert_eq!(
        args(&format!("{png} --clipboard-text -- /app"))
            .unwrap()
            .device,
        Device::TextPng
    );
    assert_eq!(
        args(&format!("{png} --clipboard-text --popups -- /app"))
            .unwrap()
            .device,
        Device::MenusTextPng
    );
    assert_eq!(
        args("run-virtio --cursor-images --popups -- /app")
            .unwrap()
            .device,
        Device::Menus
    );
    assert_eq!(
        args("run-virtio --cursor-images --popups --keymap /map --clipboard-text -- /app")
            .unwrap()
            .device,
        Device::MenusText
    );
    assert!(args("run-fds --popups -- /app").is_err());
    assert!(args("run-virtio --pointer --popups -- /app").is_err());
    assert!(args("run-virtio --cursor-images --popups --popups -- /app").is_err());
    assert!(
        args("run-virtio --cursor-images --popups --subsurfaces -- /app")
            .unwrap()
            .subsurfaces
    );
    assert!(
        !args("run-virtio --cursor-images -- /app")
            .unwrap()
            .subsurfaces
    );
    for cmd in [
        "run-fds --subsurfaces -- /app",
        "run-virtio --pointer --subsurfaces -- /app",
        "run-virtio --cursor-images --subsurfaces --subsurfaces -- /app",
        "run-virtio --cursor-images --fused --subsurfaces -- /app",
    ] {
        assert!(args(cmd).is_err(), "accepted {cmd}");
    }
    for invalid in [
        "run-fds --cursor-images -- /app",
        "run-virtio --clipboard-text --keymap /map -- /app",
        "run-virtio --clipboard-text --cursor-images -- /app",
        "run-virtio --cursor-images --keymap /map --clipboard-text --clipboard-text -- /app",
        "run-virtio --pointer --cursor-images -- /app",
        "run-virtio --cursor-images --pointer -- /app",
        "--cmd anything",
        "run-fds -- app",
        "run-fds --output 0 1080 1 60000 -- /app",
        "run-fds --output 12 12 17 75000 -- /app",
        "run-fds --keymap map -- /app",
        "run-fds --keymap /map --keymap /other -- /app",
        "run-fds --pointer --pointer -- /app",
        "run-fds --row-diff --row-diff -- /app",
        "run-fds --row-diff --row-reuse -- /app",
        "run-fds --rect-diff --row-reuse -- /app",
        "run-fds --",
        "run-virtio --dev /tmp -- /app",
        "run-virtio --sysfs /tmp -- /app",
        "run-virtio -- app",
        "run-virtio --row-diff --rect-diff -- /app",
        "run-fds --rect-diff --regions -- /app",
        "run-fds --regions --fused -- /app",
        "run-fds --row-reuse --fused -- /app",
        "run-fds --capture-stats -- /app",
        "run-fds --capture-stats --fused --capture-stats -- /app",
    ] {
        assert!(args(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn only_private_lanes_are_negotiated() {
    let hello = Hello {
        session: 42,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 512 << 10,
    };
    let mut wire = Cursor::new(hello.encode().unwrap().to_vec());
    let link = negotiate(&mut wire, false, Device::Basic).unwrap();
    assert_eq!(link.session(), 42);
    assert_eq!(link.max_chunk(), 256 << 10);
    assert_eq!(wire.get_ref().len(), 48);
    let extra = cocoa_way_core::transport::Lane::File.bit();
    let invalid = Hello {
        lanes: LIVE | extra,
        required: LIVE | extra,
        ..hello
    };
    let mut bad = Cursor::new(invalid.encode().unwrap().to_vec());
    assert!(negotiate(&mut bad, false, Device::Basic).is_err());
    assert_eq!(bad.get_ref().len(), 24);

    let mut old = Cursor::new(hello.encode().unwrap().to_vec());
    assert!(negotiate(&mut old, true, Device::Basic).is_err());
    let extended = Hello {
        lanes: LIVE | Lane::Cursor.bit(),
        required: LIVE | Lane::Cursor.bit(),
        ..hello
    };
    let mut wire = Cursor::new(extended.encode().unwrap().to_vec());
    assert!(
        negotiate(&mut wire, true, Device::Basic)
            .unwrap()
            .bind(Lane::Cursor)
            .is_ok()
    );
    wire.set_position(0);
    assert!(negotiate(&mut wire, false, Device::Basic).is_err());
    wire.set_position(0);
    assert!(negotiate(&mut wire, true, Device::Icons).is_err());
    let mask = extended.lanes
        | cocoa_way_core::transport::TOPLEVELS
        | cocoa_way_core::transport::CURSOR_IMAGES;
    let icons = Hello {
        lanes: mask,
        required: mask,
        ..extended
    };
    let mut wire = Cursor::new(icons.encode().unwrap().to_vec());
    assert!(
        negotiate(&mut wire, true, Device::Icons)
            .unwrap()
            .cursor_images()
    );
    wire.set_position(0);
    assert!(negotiate(&mut wire, true, Device::Text).is_err());
    wire.set_position(0);
    assert!(negotiate(&mut wire, true, Device::Basic).is_err());
}

fn pair() -> (Port, UnixStream) {
    let (a, b) = UnixStream::pair().unwrap();
    (
        Port::new(File::from(std::os::fd::OwnedFd::from(a))).unwrap(),
        b,
    )
}

#[cfg(any(not(feature = "panel-keymap"), feature = "game-session"))]
#[test]
fn panel_choices_are_not_a_generic_or_game_command() {
    assert!(parse(["offer", "/bin/ls"].into_iter().map(OsString::from)).is_err());
}

#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
#[test]
fn panel_choices_bind_basenames_then_resume_the_plain_panel() {
    check_panel_offer("offer --layout fr /bin/ls /bin/cat", Device::Panel);
}

#[cfg(all(
    feature = "panel-keymap",
    not(feature = "app-slot"),
    not(feature = "game-session")
))]
#[test]
fn panel_clipboard_choices_wait_for_selection_before_greeting() {
    check_panel_offer(
        "offer --clipboard --layout fr /bin/ls /bin/cat",
        Device::PanelClipboard,
    );
}

#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
fn check_panel_offer(command: &str, device: Device) {
    let mut opts = args(command).unwrap();
    assert_eq!(opts.keymap, Some(Keymap::Panel(Layout::Fr)));
    assert!(opts.manual_start && opts.pointer && opts.subsurfaces && !opts.panel_clock);
    assert!(opts.source == Source::Virtio && opts.rows == Rows::Rect);
    assert_eq!(opts.device, device);
    assert!(opts.program.as_os_str().is_empty() && opts.args.is_empty());
    let lanes = LIVE | opts.device.required() | cocoa_way_core::transport::TOPLEVELS;
    let hello = Hello {
        session: 42,
        lanes,
        required: lanes,
        max_chunk: 256 << 10,
    }
    .encode()
    .unwrap();
    let (mut control, mut host) = pair();
    let timeout = Duration::from_secs(2);
    host.set_read_timeout(Some(timeout)).unwrap();
    let guest = std::thread::spawn(move || {
        let link = handshake(&mut control, &mut opts, timeout)
            .unwrap()
            .unwrap();
        assert_eq!(link.session(), 42);
        assert_eq!(opts.program, PathBuf::from("/bin/cat"));
        assert!(opts.args.is_empty());
        assert!(opts.offer.as_mut().unwrap().select(b'A').is_err());
    });
    let frame = b"CWT1_APPS1\n\x02\x02ls\x03cat";
    let mut received = [0; 19];
    host.read_exact(&mut received).unwrap();
    assert_eq!(&received, frame);
    host.set_nonblocking(true).unwrap();
    assert_eq!(
        host.read(&mut [0]).unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    host.set_nonblocking(false).unwrap();
    host.write_all(b"B").unwrap();
    let mut ready = vec![0; device.greeting().len()];
    host.read_exact(&mut ready).unwrap();
    assert_eq!(ready, device.greeting());
    host.write_all(&hello).unwrap();
    let mut reply = Vec::new();
    host.read_to_end(&mut reply).unwrap();
    assert_eq!(reply, hello);
    guest.join().unwrap();
}

#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
#[test]
fn panel_choices_reject_legacy_out_of_range_and_missing_decisions() {
    for response in [
        Some(0),
        Some(1),
        Some(b'@'),
        Some(b'B'),
        Some(b'I'),
        Some(255),
        None,
    ] {
        let mut opts = args("offer /bin/ls").unwrap();
        let (mut control, mut host) = pair();
        if let Some(byte) = response {
            host.write_all(&[byte]).unwrap();
        }
        let result = handshake(&mut control, &mut opts, Duration::from_millis(50));
        match response {
            None => assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut),
            Some(0) => assert_eq!(result.unwrap(), None),
            _ => assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData),
        }
        assert!(opts.program.as_os_str().is_empty());
        drop(control);
        let mut wire = Vec::new();
        host.read_to_end(&mut wire).unwrap();
        assert_eq!(wire, b"CWT1_APPS1\n\x01\x02ls");
    }
    let mut opts = args("offer /bin/ls").unwrap();
    let (mut control, host) = pair();
    host.shutdown(std::net::Shutdown::Write).unwrap();
    assert!(handshake(&mut control, &mut opts, Duration::from_secs(1)).is_err());
    assert!(opts.program.as_os_str().is_empty());
}

#[cfg(all(feature = "panel-keymap", not(feature = "game-session")))]
#[test]
fn panel_choices_require_a_bounded_explicit_list_and_unchanged_executables() {
    use std::os::unix::fs::symlink;
    for bad in [
        "offer",
        "offer --layout gb",
        "offer --layout us --layout fr /bin/ls",
        "offer --paced /bin/ls",
        "offer /bin/ls --arg",
        "offer /bin/ls relative",
        "offer /bin/ls /bin",
        "offer /bin/ls /somewhere/LS",
        "offer /bin/ls /bin/ls",
        "offer /bin/ls/",
        "offer /bin/ls/.",
    ] {
        assert!(args(bad).is_err());
    }
    #[cfg(feature = "app-slot")]
    assert!(slot_options(&["1".into(), "4096".into(), "offer".into(), "/bin/ls".into()]).is_err());

    // Links let us exercise real resolver changes without executing anything.
    let root = env::temp_dir().join(format!("cw-panel-choices-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut paths = vec![OsString::from("offer")];
    for i in 0..9 {
        let path = root.join(format!("{i}._+-{}", "x".repeat(43)));
        symlink("/bin/ls", &path).unwrap();
        paths.push(path.into_os_string());
    }
    let offered = |n| parse(paths[..=n].iter().cloned());
    assert!(offered(9).is_err());
    let mut eight = offered(8).unwrap().offer.unwrap();
    assert_eq!(eight.frame().unwrap().len(), 11 + 1 + 8 * 49);
    assert_eq!(eight.select(b'H').unwrap(), PathBuf::from(&paths[8]));
    for bad in [
        ".hidden",
        "_bad",
        "-bad",
        "+bad",
        "a b",
        "a:b",
        "a\nb",
        &"x".repeat(49),
    ] {
        let path = root.join(bad);
        symlink("/bin/ls", &path).unwrap();
        assert!(parse(["offer".into(), path.into_os_string()].into_iter()).is_err());
    }
    let mut changed = offered(1).unwrap();
    let mut picked = offered(1).unwrap().offer.unwrap();
    assert_eq!(picked.select(b'A').unwrap(), PathBuf::from(&paths[1]));
    let (mut control, mut host) = pair();
    let timeout = Duration::from_secs(2);
    host.set_read_timeout(Some(timeout)).unwrap();
    let guest = std::thread::spawn(move || {
        let result = handshake(&mut control, &mut changed, timeout);
        assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidInput);
        assert!(changed.program.as_os_str().is_empty());
    });
    let mut frame = [0; 11 + 1 + 1 + 48];
    host.read_exact(&mut frame).unwrap();
    std::fs::remove_file(&paths[1]).unwrap();
    symlink("/bin/cat", &paths[1]).unwrap();
    host.write_all(b"A").unwrap();
    guest.join().unwrap();
    assert_eq!(host.read(&mut [0]).unwrap(), 0);
    #[cfg(target_os = "linux")]
    assert!(
        picked
            .bind(&mut std::process::Command::new(&paths[1]))
            .is_err()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn legacy_and_manual_handshakes_preserve_greeting_and_hello() {
    for (cmd, greeting, manual) in [
        ("run-fds -- /app", &b""[..], false),
        ("run-virtio -- /app", b"CWT1_READY\n", false),
        ("run-virtio --cursor-images -- /app", b"CWT1_ICONS\n", false),
        #[cfg(all(
            feature = "panel-keymap",
            not(feature = "app-slot"),
            not(feature = "game-session")
        ))]
        ("app --clipboard /app", b"CWT1_CLIP1\n", true),
        (
            "run-virtio --manual-start --cursor-images -- /app",
            b"CWT1_ICONS\n",
            true,
        ),
    ] {
        let mut opts = args(cmd).unwrap();
        let lanes = LIVE | opts.device.required() | cocoa_way_core::transport::TOPLEVELS;
        let hello = Hello {
            session: 42,
            lanes,
            required: lanes,
            max_chunk: 256 << 10,
        }
        .encode()
        .unwrap();
        let (mut control, mut host) = pair();
        let timeout = Duration::from_secs(2);
        host.set_read_timeout(Some(timeout)).unwrap();
        let guest = std::thread::spawn(move || handshake(&mut control, &mut opts, timeout));
        if manual {
            let mut offer = [0; 11];
            host.read_exact(&mut offer).unwrap();
            assert_eq!(&offer, b"CWT1_OFFER\n");
            host.set_nonblocking(true).unwrap();
            assert_eq!(
                host.read(&mut [0]).unwrap_err().kind(),
                ErrorKind::WouldBlock
            );
            host.set_nonblocking(false).unwrap();
            host.write_all(&[0x01]).unwrap();
        }
        let mut ready = vec![0; greeting.len()];
        host.read_exact(&mut ready).unwrap();
        assert_eq!(ready, greeting);
        host.write_all(&hello).unwrap();
        let mut reply = Vec::new();
        host.read_to_end(&mut reply).unwrap();
        assert_eq!(reply, hello);
        assert_eq!(guest.join().unwrap().unwrap().unwrap().session(), 42);
    }
}

fn stopped_start(response: Option<u8>, timeout: Duration) -> io::Result<Option<Link>> {
    let mut opts = args("run-virtio --manual-start -- /app").unwrap();
    let (mut control, mut host) = pair();
    if let Some(byte) = response {
        host.write_all(&[byte]).unwrap();
    }
    let result = handshake(&mut control, &mut opts, timeout);
    drop(control);
    let mut sent = Vec::new();
    host.read_to_end(&mut sent).unwrap();
    assert_eq!(sent, b"CWT1_OFFER\n");
    result
}

#[test]
fn manual_start_cancel_and_unknown_bytes_never_send_readiness() {
    let timeout = Duration::from_secs(1);
    assert_eq!(stopped_start(Some(0x00), timeout).unwrap(), None);
    assert!(
        stopped_start(Some(START_UNSUPPORTED), timeout)
            .unwrap_err()
            .to_string()
            .contains("--manual-start")
    );
    for byte in [0x02, b'1', b'/', b'A', b'H', 0xff] {
        assert_eq!(
            stopped_start(Some(byte), timeout).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}

#[test]
fn manual_start_disconnect_after_offer_is_not_approval_or_cancellation() {
    let mut opts = args("run-virtio --manual-start -- /app").unwrap();
    let (mut control, mut host) = pair();
    let timeout = Duration::from_secs(2);
    host.set_read_timeout(Some(timeout)).unwrap();
    let guest = std::thread::spawn(move || handshake(&mut control, &mut opts, timeout));
    let mut offer = [0; 11];
    host.read_exact(&mut offer).unwrap();
    assert_eq!(&offer, b"CWT1_OFFER\n");
    drop(host);
    assert!(matches!(
        guest.join().unwrap().unwrap_err().kind(),
        ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
    ));
}

#[test]
fn manual_start_uses_its_own_deadline() {
    assert_eq!(START_TIMEOUT, Duration::from_secs(300));
    let start = Instant::now();
    let result = stopped_start(None, Duration::from_millis(15));
    assert_eq!(result.unwrap_err().kind(), ErrorKind::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn ports_reject_regular_files_and_terminate_on_eof() {
    use rustix::{
        fs::{OFlags, fcntl_getfl},
        io::{FdFlags, fcntl_getfd},
    };

    assert!(Port::new(File::open("Cargo.toml").unwrap()).is_err());
    assert!(Port::new(File::open("/dev/null").unwrap()).is_err());
    let (mut port, mut remote) = pair();
    assert!(fcntl_getfd(&port).unwrap().contains(FdFlags::CLOEXEC));
    assert!(fcntl_getfl(&port).unwrap().contains(OFlags::NONBLOCK));
    remote.write_all(b"state").unwrap();
    drop(remote);
    let mut bytes = [0; 5];
    port.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"state");
    assert!(port.read_exact(&mut bytes[..1]).is_err());
}

#[cfg(not(feature = "game-session"))]
#[test]
fn child_exit_closes_an_empty_session_without_graphics_credit() {
    let (control, _c) = pair();
    let (input, mut host) = pair();
    let (graphics, _g) = pair();
    let hello = Hello {
        session: 41,
        lanes: LIVE,
        required: LIVE,
        max_chunk: 4096,
    };
    let link = hello.agree(hello).unwrap();
    let mut lane = link.bind(cocoa_way_core::transport::Lane::Input).unwrap();
    session::run(
        args("run-fds -- /usr/bin/true").unwrap(),
        None,
        link,
        control,
        input,
        graphics,
        [None, None],
    )
    .unwrap();
    let mut goodbye = [1; 8];
    let message = lane.receive(&mut host, &mut goodbye).unwrap();
    assert_eq!((message.kind, message.length, goodbye), (3, 8, [0; 8]));
}
