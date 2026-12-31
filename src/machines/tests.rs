use super::*;
use std::fs::{self, File};
use std::os::unix::fs::{FileExt, MetadataExt, symlink};

const PREVIEW_ONLY: LocalModes = LocalModes {
    preview: true,
    session: false,
};
const DX12_PREVIEW: LocalMode = LocalMode {
    x86: false,
    dx12: true,
    continuous: false,
};

#[test]
fn quit_confirmation_covers_preparation_and_previews_without_machine_rows() {
    let mut view = View::default();
    let mode = LocalMode {
        x86: false,
        dx12: false,
        continuous: false,
    };
    view.set_local_modes(false, PREVIEW_ONLY);
    assert!(!view.needs_quit_confirmation());
    view.local_run = Some((
        LocalTarget::App(mode),
        LocalPhase::Preparing(PreviewToken::preparing(), None),
    ));
    assert!(view.needs_quit_confirmation());
    view.begin_local(LocalTarget::App(mode), Arc::default());
    assert!(view.needs_quit_confirmation());
    view.finish_preview(Err(io::Error::other("cancelled")));
    assert!(!view.needs_quit_confirmation());
    view.begin_preview(Game::Scene12);
    assert!(view.needs_quit_confirmation());
    view.finish_preview(Err(io::Error::other("cancelled")));
    view.working = true;
    assert!(view.needs_quit_confirmation());
}

#[test]
fn local_app_diagnostics_require_exact_matches_and_never_echo_details() {
    use crate::game_session::local_app::SPACE_REQUIRED;
    use crate::i18n::{Language, tr_for};
    for space in [
        SPACE_REQUIRED,
        "Insufficient free space for a temporary app preview.",
    ] {
        assert_eq!(
            app_start_failure(&io::Error::other(space)),
            "Not enough free space on the app preview volume."
        );
        assert_eq!(
            app_start_failure(&io::Error::other(format!("{space} /private/data"))),
            LOCAL_APP_START
        );
    }

    let mut view = View::default();
    let mode = DX12_PREVIEW;
    view.set_local_modes(true, PREVIEW_ONLY);
    let shutdown = "The app ran, but guest shutdown was not confirmed.";
    for (raw, expected) in [
        (
            SPACE_REQUIRED,
            "Not enough free space on the app preview volume.",
        ),
        (
            shutdown,
            "The app ran, but the guest did not confirm shutdown.",
        ),
        (
            "The local Vulkan provider did not pass preflight.",
            "The local Vulkan runtime failed its startup checks.",
        ),
        (
            crate::game_session::local_app::VOLUME_BUSY,
            crate::game_session::local_app::VOLUME_BUSY,
        ),
        (
            crate::game_session::local_app::GRAPHICS_ALLOCATION,
            crate::game_session::local_app::GRAPHICS_ALLOCATION,
        ),
        (
            crate::game_session::local_app::GRAPHICS_TIMEOUT,
            crate::game_session::local_app::GRAPHICS_TIMEOUT,
        ),
        (
            crate::game_session::local_app::GRAPHICS_LOST,
            crate::game_session::local_app::GRAPHICS_LOST,
        ),
        (
            crate::game_session::local_app::PROBE_TIMED_OUT,
            crate::game_session::local_app::PROBE_TIMED_OUT,
        ),
        (
            crate::game_session::local_app::PROBE_STOPPED,
            crate::game_session::local_app::PROBE_STOPPED,
        ),
    ] {
        view.begin_local(LocalTarget::App(mode), Arc::default());
        view.finish_preview(Err(io::Error::other(raw)));
        assert_eq!(view.local_app_error.as_deref(), Some(expected));
        assert_ne!(tr_for(Language::SimplifiedChinese, expected), expected);
        assert!(!view.summary(true).to_string().contains(expected));
        assert!(view.can_pick_app(mode));
    }
    view.begin_local(LocalTarget::App(mode), Arc::default());
    let unsafe_message = format!("{shutdown}\n/private/game.exe");
    view.finish_preview(Err(io::Error::other(unsafe_message)));
    assert_eq!(view.local_app_error.as_deref(), Some(LOCAL_APP_FAILED));
    assert!(!view.summary(true).to_string().contains("private"));
}

#[test]
fn launch_checks_keep_catalog_and_executable_errors_distinct() {
    for (cause, expected) in [
        (
            "Select a local x64 PE32+ Windows application.",
            LOCAL_APP_BAD_PE,
        ),
        (
            "The installation does not match the bundled catalog.",
            HEAVEN_MISMATCH,
        ),
        ("Expected an i386 PE32 application.", HEAVEN_MISMATCH),
    ] {
        let message = format!("Cannot prepare the Windows application: {cause}");
        assert_eq!(
            app_start_failure(&io::Error::other(message.clone())),
            expected
        );
        assert_eq!(
            app_start_failure(&io::Error::other(format!("{message} /private/game.exe"))),
            LOCAL_APP_START
        );
    }
}

#[test]
fn preparation_progress_coalesces_without_changing_control_or_cancellation() {
    use PackProgress::{Copying, Verifying};
    let mut view = View::default();
    view.set_local_modes(true, PREVIEW_ONLY);
    let token = PreviewToken::preparing();
    let updates = std::cell::RefCell::new(Vec::new());
    let report = view.preparation_updates(LocalTarget::App(DX12_PREVIEW), &token, |next| {
        let Some((_, LocalPhase::Preparing(current, step))) = &next.local_run else {
            panic!("expected a preparation snapshot");
        };
        assert!(Arc::ptr_eq(current, &token));
        assert!(!next.can_pick_app(DX12_PREVIEW));
        assert_eq!(
            next.summary(true)["local_dx12_preview"],
            serde_json::json!({"state":"preparing", "local_saves_available":false})
        );
        updates.borrow_mut().push(*step);
    });
    let at = Duration::from_millis;
    report(Copying(0), at(0));
    report(Copying(15), at(149));
    report(Copying(20), at(150));
    report(Copying(100), at(349));
    report(Verifying(0), at(350));
    report(Verifying(0), at(600));
    report(Verifying(75), at(601));
    assert!(token.cancel_preparation());
    report(Verifying(100), at(900));
    assert_eq!(
        *updates.borrow(),
        [
            None,
            Some(Copying(20)),
            Some(Verifying(0)),
            Some(Verifying(75))
        ]
    );
    assert!(view.local_run.is_none());
}

#[test]
fn preparation_stop_and_spawn_have_one_winner_per_launch() {
    let mut view = View::default();
    view.set_local_modes(true, PREVIEW_ONLY);
    let old = PreviewToken::preparing();
    view.local_run = Some((
        LocalTarget::App(DX12_PREVIEW),
        LocalPhase::Preparing(old.clone(), Some(PackProgress::Copying(40))),
    ));
    let snapshot = view.clone();
    stop_local(old.clone()).unwrap();
    stop_local(old.clone()).unwrap();
    assert!(!old.commit());
    assert!(snapshot.needs_quit_confirmation());
    assert!(!snapshot.can_pick_app(DX12_PREVIEW));
    assert_eq!(
        snapshot.summary(true)["local_dx12_preview"]["state"],
        "stopping"
    );

    let current = PreviewToken::preparing();
    assert!(current.commit());
    assert!(!current.commit());
    // A Stop button retained across the handoff must now use the child route.
    assert!(!current.cancel_preparation());
    view.begin_local(LocalTarget::App(DX12_PREVIEW), current.clone());
    view.stop_local(&old, || panic!("stale button"));
    view.stop_local(&current, || Ok(()));
    assert!(matches!(view.local_run, Some((_, LocalPhase::Stopping))));
}

fn session_stats(dx12: bool) -> crate::game_session::local_app::Stats {
    crate::game_session::local_app::Stats {
        dx12,
        continuous: true,
        local_saves: false,
        gpu_frames: 2,
        presented_frames: 1,
        pointer_protocols_advertised: true,
        primitive_restart_warnings: 0,
        shared: None,
        playback: None,
        rx_to_presented: None,
        observed_cadence: None,
    }
}

#[test]
fn local_stop_is_bound_to_one_run_and_cannot_publish_a_racing_success() {
    let mut view = View::default();
    let mode = LocalMode {
        x86: false,
        dx12: true,
        continuous: true,
    };
    let long_only = LocalModes {
        preview: false,
        session: true,
    };
    view.set_local_modes(true, long_only);
    assert!(view.can_pick_app(mode) && !view.can_pick_app(DX12_PREVIEW));
    assert!(view.summary(true).get("local_dx12_preview").is_none());
    assert!(view.summary(false).get("local_dx12_session").is_none());
    let stats = session_stats(true);
    let old = Arc::<PreviewToken>::default();
    view.begin_local(LocalTarget::App(mode), old.clone());
    view.finish_preview(Ok(Played::LocalApp(stats)));
    let key = "local_dx12_session";
    assert_eq!(view.summary(true)[key]["state"], "finished");

    let current = Arc::<PreviewToken>::default();
    let mut owned = Some((current.clone(), ()));
    view.begin_local(LocalTarget::App(mode), current.clone());
    assert!(take_finished(&mut owned, &old).is_none());
    assert!(!view.update_local_stage(&old, AppStage::Active));
    assert!(view.update_local_stage(&current, AppStage::Disk(30)));
    assert!(!view.update_local_stage(&current, AppStage::Disk(10)));
    assert_eq!(view.summary(true)[key]["phase"], "checking_base");
    assert_eq!(view.summary(true)[key]["base_percent"], 30);
    assert!(view.update_local_stage(&current, AppStage::Active));
    assert_eq!(view.summary(true)[key]["phase"], "running");
    assert!(view.summary(true)[key].get("base_percent").is_none());
    view.stop_local(&old, || panic!("an old button reached a later session"));
    view.stop_local(&current, || Err(io::Error::other("/private/app.exe")));
    assert_eq!(view.local_app_error.as_deref(), Some(LOCAL_APP_STOP_FAILED));
    assert_eq!(view.summary(true)[key]["state"], "active");
    view.stop_local(&current, || Ok(()));
    view.stop_local(&current, || panic!("duplicate stop"));
    assert!(view.local_app_error.is_none() && view.needs_quit_confirmation());
    assert!(!view.can_pick_app(mode));
    assert!(!view.update_local_stage(&current, AppStage::Closing));
    assert_eq!(view.summary(true)[key]["state"], "stopping");
    assert!(take_finished(&mut owned, &current).is_some());
    assert!(take_finished(&mut owned, &current).is_none());
    view.finish_preview(Ok(Played::LocalApp(stats)));
    let stopped = &view.summary(true)["local_dx12_session"];
    assert_eq!(
        stopped,
        &serde_json::json!({"state":"stopped", "local_saves_available":false})
    );
    view.local_save_slots[1] = true;
    assert_eq!(view.summary(true)[key]["local_saves_available"], true);
    assert!(!DX12_PREVIEW.supports_saves(view.local_save_slots));
    assert!(!LocalMode::X86.supports_saves(view.local_save_slots));
    assert!(view.can_pick_app(mode) && !view.needs_quit_confirmation());
    view.set_local_modes(
        true,
        LocalModes {
            preview: true,
            session: true,
        },
    );
    view.begin_local(LocalTarget::App(DX12_PREVIEW), Arc::default());
    view.finish_preview(Ok(Played::LocalApp(stats)));
    assert_eq!(view.local_app_error.as_deref(), Some(LOCAL_APP_FAILED));
    assert_eq!(view.summary(true)["local_dx12_preview"]["state"], "ready");
    assert_eq!(view.summary(true)["local_dx12_session"]["state"], "ready");
}

#[test]
fn app_library_switch_is_independent_of_vm_limits_and_clears_previous_results() {
    use crate::game_preview::library::Selection;
    let selected = Selection {
        root: None,
        selected: true,
    };
    let mut view = View::default();
    assert!(view.limits.is_none() && view.can_change_app_library());
    view.working = true;
    assert!(!view.can_change_app_library());
    view.working = false;
    view.update_app_library(&selected, true);
    // A disconnected selection remains resettable even when no runner matches.
    assert!(view.app_library_selected && view.can_change_app_library());
    assert!(view.summary(true).get("app_library_selected").is_none());
    view.set_heaven(true);
    view.local_run = Some((
        LocalTarget::Heaven,
        LocalPhase::Preparing(PreviewToken::preparing(), None),
    ));
    assert!(!view.can_change_app_library());
    view.begin_local(LocalTarget::Heaven, Arc::default());
    assert!(!view.can_change_app_library());
    view.finish_preview(Ok(Played::LocalApp(session_stats(false))));
    view.update_app_library(&selected, false);
    assert!(matches!(view.heaven, Some(Preview::Finished(_))));
    view.set_local_modes(true, PREVIEW_ONLY);
    view.app_storage_error = Some(io::ErrorKind::StorageFull);
    assert!(!view.can_pick_heaven() && !view.can_pick_app(DX12_PREVIEW));
    assert!(view.can_change_app_library());
    view.update_app_library(&selected, false);
    assert!(view.can_pick_heaven() && view.can_pick_app(DX12_PREVIEW));
    assert!(matches!(view.heaven, Some(Preview::Finished(_))));
    view.update_app_library(&selected, true);
    assert!(view.heaven.is_none() && view.local_apps == [None, None]);
    assert!(!view.can_pick_app(DX12_PREVIEW));
    view.update_app_library(
        &Selection {
            root: None,
            selected: false,
        },
        true,
    );
    assert!(!view.app_library_selected && view.can_change_app_library());
    view.begin_preview(Game::Scene12);
    assert!(!view.can_change_app_library());
}

#[test]
fn local_app_reload_distinguishes_libraries_with_the_same_modes() {
    use crate::game_preview::library::Selection;
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let a = dir.path().join("first");
    let b = dir.path().join("second");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let reload = |view: &mut View, root: &Path| {
        view.update_app_library(
            &Selection {
                root: Some(root.to_owned()),
                selected: true,
            },
            false,
        );
        view.set_local_modes(
            true,
            LocalModes {
                preview: false,
                session: true,
            },
        );
    };
    let mut view = View::default();
    reload(&mut view, &a);
    view.local_apps[1] = Some(Preview::Finished(session_stats(true)));
    fs::write(a.join("session.log"), b"changed").unwrap();
    reload(&mut view, &a);
    assert!(matches!(view.local_apps[1], Some(Preview::Finished(_))));
    reload(&mut view, &b);
    assert_eq!(view.local_apps[1], Some(Preview::Ready));
    view.local_apps[1] = Some(Preview::Finished(session_stats(true)));
    fs::rename(&b, dir.path().join("old")).unwrap();
    fs::create_dir(&b).unwrap();
    reload(&mut view, &b);
    assert_eq!(view.local_apps[1], Some(Preview::Ready));
}

#[test]
fn pe32_sessions_share_the_lock_but_not_x64_or_catalog_results() {
    let mut view = View::default();
    let mode = LocalMode::X86;
    view.set_heaven(true);
    view.set_local_modes(
        false,
        LocalModes {
            preview: true,
            session: true,
        },
    );
    assert!(!view.can_pick_app(mode));
    view.set_x86(true);
    assert!(view.can_pick_app(mode));
    assert!(!view.can_pick_app(LocalMode {
        continuous: false,
        ..mode
    }));
    assert!(!view.can_pick_app(LocalMode { dx12: true, ..mode }));
    view.begin_local(LocalTarget::App(mode), Arc::default());
    assert!(view.needs_quit_confirmation() && !view.can_pick_heaven());
    assert_eq!(
        view.summary(true)["local_x86_dx11_session"]["state"],
        "active"
    );
    assert_eq!(view.summary(true)["local_dx11_session"]["state"], "ready");
    view.finish_preview(Ok(Played::LocalApp(session_stats(false))));
    assert_eq!(
        view.summary(true)["local_x86_dx11_session"]["state"],
        "finished"
    );
    assert_eq!(view.heaven, Some(Preview::Ready));
    assert!(view.summary(false).get("local_x86_dx11_session").is_none());
    view.update_app_library(
        &crate::game_preview::library::Selection {
            root: None,
            selected: true,
        },
        true,
    );
    assert!(view.x86.is_none());
    assert!(view.summary(true).get("local_x86_dx11_session").is_none());
}

#[test]
fn heaven_uses_its_own_kit_and_result_but_shares_session_exclusion() {
    let mut view = View::default();
    let target = LocalTarget::Heaven;
    let dx11 = LocalMode {
        dx12: false,
        continuous: true,
        x86: false,
    };
    assert!(!view.can_pick_heaven());
    view.set_heaven(true);
    assert!(view.can_pick_heaven() && !view.can_pick_app(dx11));
    let old = PreviewToken::preparing();
    view.local_run = Some((
        target,
        LocalPhase::Preparing(old.clone(), Some(PackProgress::Verifying(5))),
    ));
    assert!(view.needs_quit_confirmation() && !view.can_pick_heaven());
    stop_local(old.clone()).unwrap();
    assert!(!old.commit());
    view.local_run = None;
    view.set_local_modes(
        false,
        LocalModes {
            preview: false,
            session: true,
        },
    );
    let stats = session_stats(false);
    let current = Arc::<PreviewToken>::default();
    view.begin_local(target, current.clone());
    assert!(!view.can_pick_app(dx11));
    assert_eq!(view.summary(true)["local_dx11_session"]["state"], "ready");
    view.stop_local(&old, || panic!("stale stop"));
    view.stop_local(&current, || Ok(()));
    view.finish_preview(Ok(Played::LocalApp(stats)));
    assert!(matches!(
        view.local_run,
        Some((LocalTarget::Heaven, LocalPhase::Stopped))
    ));
    assert_eq!(view.heaven, Some(Preview::Ready));
    view.begin_local(target, Arc::default());
    view.finish_preview(Ok(Played::LocalApp(stats)));
    assert_eq!(view.heaven, Some(Preview::Finished(stats)));
    assert_eq!(view.summary(true)["local_dx11_session"]["state"], "ready");
    view.begin_local(LocalTarget::App(dx11), Arc::default());
    assert!(!view.can_pick_heaven());
    view.finish_preview(Ok(Played::LocalApp(stats)));
    view.begin_local(target, Arc::default());
    view.finish_preview(Ok(Played::LocalApp(session_stats(true))));
    assert_eq!(view.local_app_error.as_deref(), Some(LOCAL_APP_FAILED));
    assert_eq!(view.heaven, Some(Preview::Ready));
    assert_eq!(
        view.summary(true)["local_dx11_session"]["state"],
        "finished"
    );
    view.set_heaven(false);
    assert!(!view.can_pick_heaven() && view.can_pick_app(dx11));
}

#[test]
fn heaven_pins_local_directories_and_redacts_the_selection() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::tempdir_in(scratch).unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("private-install");
    fs::create_dir_all(root.join("bin")).unwrap();
    assert!(SelectedHeaven::open(root.clone()).is_none());
    fs::create_dir(root.join("data")).unwrap();
    symlink(&root, base.join("alias")).unwrap();
    assert!(SelectedHeaven::open(base.join("alias")).is_none());
    let install = Arc::new(SelectedHeaven::open(root.clone()).unwrap());
    assert!(install.unchanged());
    let selection = LocalSelection::Heaven(install.clone());
    let request = Request::LocalApp(selection.clone(), PreviewToken::preparing());
    assert!(!format!("{request:?}").contains("private-install"));
    assert_eq!(
        selection.start_failure(&io::Error::other("private-install")),
        HEAVEN_START
    );
    fs::rename(root.join("data"), root.join("old")).unwrap();
    fs::create_dir(root.join("data")).unwrap();
    assert!(!install.unchanged());
    fs::remove_dir(root.join("data")).unwrap();
    symlink(root.join("old"), root.join("data")).unwrap();
    assert!(SelectedHeaven::open(root).is_none());
}

impl SelectedApp {
    fn unchanged(&self) -> bool {
        self.unchanged_while(|| true)
    }

    fn add_assets(
        &mut self,
        paths: Vec<PathBuf>,
        folders: Vec<PathBuf>,
    ) -> Result<(), &'static str> {
        self.add_assets_while(paths, folders, || true)
    }
}

#[test]
fn local_app_review_keeps_stamps_not_open_files_or_an_approval() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let exe = root.join("example.exe");
    let data = root.join("level.dat");
    fs::write(&exe, b"exe").unwrap();
    fs::write(&data, b"one").unwrap();
    let mut app = SelectedApp::open(exe.clone()).unwrap();
    let descriptor = Arc::downgrade(&app.exe);
    app.set_arguments("--video\n x y \n").unwrap();
    app.add_assets(vec![data.clone()], vec![]).unwrap();
    let review = app.review(DX12_PREVIEW);
    drop(app);
    assert!(descriptor.upgrade().is_none());
    assert_eq!(review.mode, DX12_PREVIEW);

    let mut cancelled = review.clone().reopen().unwrap();
    assert!(cancelled.unchanged());
    cancelled.clear_assets();
    cancelled.set_arguments("different").unwrap();
    let again = review.clone().reopen().unwrap();
    assert_eq!(again.argument_text(), "--video\n x y ");
    assert_eq!(again.assets().len(), 1);
    fs::write(root.join("replacement"), b"two").unwrap();
    fs::rename(root.join("replacement"), data).unwrap();
    assert!(!review.clone().reopen().unwrap().unchanged());
    fs::write(root.join("other"), b"exe").unwrap();
    fs::rename(root.join("other"), exe).unwrap();
    assert!(review.reopen().is_none());
}

#[test]
fn local_app_offers_only_one_explicit_godot_pack_and_preserves_argument_boundaries() {
    use GodotArgs::{Manual, Pack, PackDx12};
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let exe = root.join("game.exe");
    let data = root.join("Night Train.PCK");
    let next = root.join("Overpass.pck");
    let nested = root.join("levels/bonus.pck");
    let audio = root.join("audio.pck");
    fs::create_dir(root.join("levels")).unwrap();
    fs::write(&exe, b"exe").unwrap();
    fs::write(&audio, [0; 128]).unwrap();
    let mut header = [0; 128];
    header[..12].copy_from_slice(b"GDPC\x04\0\0\0\x04\0\0\0");
    for name in [&data, &next, &nested] {
        fs::write(name, header).unwrap();
    }
    let mut app = SelectedApp::open(exe).unwrap();
    app.add_assets(vec![audio, nested], vec![]).unwrap();
    assert_eq!(app.godot_pack(""), None);
    assert_eq!(
        app.approve_arguments("", Pack, DX12_PREVIEW),
        Err(LOCAL_APP_PACK)
    );
    app.add_assets(vec![data.clone()], vec![]).unwrap();
    assert_eq!(app.godot_pack(""), Some("Night Train.PCK"));
    app.approve_arguments("--fullscreen", Manual, DX12_PREVIEW)
        .unwrap();
    assert_eq!(app.argument_text(), "--fullscreen");
    for duplicate in ["--main-pack\nnight.pck", "--main-pack=other.pck"] {
        assert_eq!(
            app.approve_arguments(duplicate, Pack, DX12_PREVIEW),
            Err(LOCAL_APP_PACK)
        );
    }
    assert_eq!(
        app.approve_arguments(&"x\n".repeat(63), Pack, DX12_PREVIEW),
        Err(LOCAL_APP_ARGS)
    );
    assert_eq!(app.argument_text(), "--fullscreen");
    assert_eq!(
        app.approve_arguments("", PackDx12, DX12_PREVIEW),
        Err(LOCAL_APP_GODOT_DX12)
    );
    app.approve_arguments("--\n--main-pack", Pack, DX12_PREVIEW)
        .unwrap();
    assert_eq!(
        app.argv,
        ["--main-pack", "Night Train.PCK", "--", "--main-pack"]
    );
    let mut reopened = app.review(DX12_PREVIEW).reopen().unwrap();
    assert_eq!(reopened.godot_pack(&reopened.argument_text()), None);
    assert_eq!(reopened.godot_pack(""), Some("Night Train.PCK"));
    reopened.clear_assets();
    assert_eq!(reopened.godot_pack(""), None);
    assert_eq!(reopened.argument_text(), "--\n--main-pack");
    assert!(reopened.review_arguments().1.is_none());
    let before_retry = reopened.argv.clone();
    header[12] = 7;
    let recent = root.join("Mission.pck");
    fs::write(&recent, header).unwrap();
    reopened.add_assets(vec![recent], vec![]).unwrap();
    let dx11 = LocalMode {
        dx12: false,
        ..DX12_PREVIEW
    };
    assert_eq!(
        reopened.approve_arguments("", PackDx12, dx11),
        Err(LOCAL_APP_GODOT_DX12)
    );
    for opt in [
        "--rendering-driver\nvulkan",
        "--rendering-driver=d3d12",
        "--headless",
        "--display-driver\nheadless",
        "--rendering-method=gl_compatibility",
    ] {
        assert!(!reopened.godot_dx12_available(opt));
        assert_eq!(
            reopened.approve_arguments(opt, PackDx12, DX12_PREVIEW),
            Err(LOCAL_APP_GODOT_DX12)
        );
    }
    assert_eq!(
        reopened.approve_arguments(&"x\n".repeat(61), PackDx12, DX12_PREVIEW),
        Err(LOCAL_APP_ARGS)
    );
    assert_eq!(reopened.argv, before_retry);
    let text = "--fullscreen\n++\n--rendering-driver\nother";
    reopened
        .approve_arguments(text, PackDx12, DX12_PREVIEW)
        .unwrap();
    assert_eq!(
        reopened.argv,
        [
            "--main-pack",
            "Mission.pck",
            "--rendering-driver",
            "d3d12",
            "--fullscreen",
            "++",
            "--rendering-driver",
            "other"
        ]
    );
    assert!(!reopened.godot_dx12_available(&reopened.argument_text()));
    let mut again = reopened.review(DX12_PREVIEW).reopen().unwrap();
    let (literal, generated) = again.review_arguments();
    assert_eq!(literal, text);
    let (name, choice) = generated.unwrap();
    assert_eq!(name, "Mission.pck");
    assert!(choice == PackDx12);
    again
        .approve_arguments(&literal, choice, DX12_PREVIEW)
        .unwrap();
    assert_eq!(again.argv, reopened.argv);
    assert_eq!(
        again.approve_arguments(&literal, choice, dx11),
        Err(LOCAL_APP_GODOT_DX12)
    );
    again.approve_arguments(&literal, Pack, dx11).unwrap();
    assert_eq!(
        again.argv,
        [
            "--main-pack",
            "Mission.pck",
            "--fullscreen",
            "++",
            "--rendering-driver",
            "other"
        ]
    );
    let manual = "--main-pack\nMission.pck\n--rendering-driver\nd3d12";
    again
        .approve_arguments(manual, Manual, DX12_PREVIEW)
        .unwrap();
    let (literal, generated) = again
        .review(DX12_PREVIEW)
        .reopen()
        .unwrap()
        .review_arguments();
    assert_eq!(literal, manual);
    assert!(generated.is_none());
    again.clear_assets();
    assert_eq!(again.argument_text(), manual);
    app.add_assets(vec![next], vec![]).unwrap();
    assert_eq!(app.godot_pack(""), None);
    fs::write(data, b"new").unwrap();
    assert!(!app.unchanged());
}

#[test]
fn local_app_keeps_only_explicit_files_and_literal_arguments() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let dir = tempfile::tempdir_in(scratch).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let exe = root.join("private.EXE");
    let data = root.join("maps/level 1.dat");
    let sibling = root.join("config.ini");
    fs::create_dir(root.join("maps")).unwrap();
    for path in [&exe, &data, &sibling, &root.join("maps/other.dat")] {
        fs::write(path, b"old").unwrap();
    }
    let mut app = SelectedApp::open(exe.clone()).unwrap();
    assert!(app.unchanged() && app.assets().len() == 0 && app.argv.is_empty());
    assert!(!app.local_saves);
    app.local_saves = true;
    let replay = app.review(LocalMode::X86).reopen().unwrap();
    assert!(!replay.local_saves);
    app.local_saves = false;
    symlink(root.join("maps"), root.join("alias")).unwrap();
    for bad in [
        exe.clone(),
        root.join("alias/level 1.dat"),
        root.join("maps/../config.ini"),
        root.join("maps"),
        root.with_extension("other").join("config.ini"),
    ] {
        assert!(app.add_assets(vec![data.clone(), bad], vec![]).is_err());
        assert_eq!(app.assets().len(), 0);
    }
    app.add_assets(vec![data.clone()], vec![]).unwrap();
    assert!(app.add_assets(vec![data.clone()], vec![]).is_err());
    app.add_assets(vec![sibling.clone()], vec![]).unwrap();
    assert_eq!(
        app.assets().cloned().collect::<Vec<_>>(),
        [
            PathBuf::from("config.ini"),
            PathBuf::from("maps/level 1.dat")
        ]
    );
    let stamp = fs::metadata(&sibling).unwrap();
    assert!(app.matches_source(Path::new("config.ini"), &stamp));
    assert!(!app.matches_source(Path::new("game.exe"), &stamp));
    assert!(!app.matches_source(Path::new("maps/other.dat"), &stamp));
    app.set_arguments("  two words  \r\n\"$HOME\"; *\n")
        .unwrap();
    assert_eq!(app.argv, ["  two words  ", "\"$HOME\"; *"]);
    for bad in ["a\n\nb", "x\ty", &"x".repeat(513), &"a\n".repeat(65)] {
        assert_eq!(app.set_arguments(bad), Err(LOCAL_APP_ARGS));
    }
    assert!(app.unchanged());
    fs::write(root.join("replacement"), b"new").unwrap();
    fs::rename(root.join("replacement"), data).unwrap();
    assert!(!app.unchanged());
    app.clear_assets();
    assert!(app.unchanged());
    let mut mode = fs::metadata(&exe).unwrap().permissions();
    mode.set_readonly(true);
    fs::set_permissions(&exe, mode).unwrap();
    assert!(!app.unchanged());
    let request = Request::LocalApp(
        LocalSelection::App(DX12_PREVIEW, Arc::new(app)),
        PreviewToken::preparing(),
    );
    let debug = format!("{request:?}");
    assert!(
        debug.contains("SelectedApp") && !debug.contains("private") && !debug.contains("$HOME")
    );
}

#[test]
fn local_app_folder_confirmations_pin_only_listed_files() {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::tempdir_in(scratch).unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("maps");
    fs::create_dir(&dir).unwrap();
    let exe = root.join("demo.exe");
    let map = dir.join("a.dat");
    let optional = root.join("options.ini");
    for path in [&exe, &map, &optional] {
        fs::write(path, b"test").unwrap();
    }
    let mut app = SelectedApp::open(exe).unwrap();
    assert!(app.add_assets(vec![], vec![root.clone()]).is_err());
    assert!(
        app.add_assets(vec![map.clone()], vec![dir.clone()])
            .is_err()
    );
    assert!(app.assets().len() == 0);
    let checks = std::cell::Cell::new(0);
    let cancelled = app.add_assets_while(vec![map.clone(), optional.clone()], vec![], || {
        checks.set(checks.get() + 1);
        checks.get() <= 2
    });
    assert!(cancelled.is_err());
    assert_eq!(app.assets().len(), 0);
    app.add_assets(vec![optional], vec![dir.clone()]).unwrap();
    assert_eq!(app.total_bytes(), 12);
    fs::write(dir.join("b.dat"), b"more").unwrap();
    assert!(app.unchanged());
    assert_eq!(app.assets().len(), 2);
    assert!(
        app.add_assets(vec![root.join("MAPS/b.dat")], vec![])
            .is_err()
    );
    let extra = root.join("more.dat");
    fs::File::create(&extra)
        .unwrap()
        .set_len(512 << 20)
        .unwrap();
    app.add_assets(vec![extra], vec![]).unwrap();
    assert_eq!(app.total_bytes(), 12 + (512 << 20));
    let reopened = app.review(DX12_PREVIEW).reopen().unwrap();
    assert_eq!(reopened.check_review_files(), Ok(()));
    assert!(!x86_data_allowed(
        reopened.total_bytes(),
        reopened.assets().map(PathBuf::as_path)
    ));
    let large_exe = root.join("oversized.exe");
    File::create(&large_exe)
        .unwrap()
        .set_len((512 << 20) + 1)
        .unwrap();
    assert_eq!(
        SelectedApp::open(large_exe).unwrap().check_review_files(),
        Err(LOCAL_APP_SIZE)
    );
    fs::write(map, b"changed").unwrap();
    assert_eq!(
        app.add_assets(vec![dir.join("b.dat")], vec![]),
        Err(LOCAL_APP_SELECTION)
    );
    assert_eq!(app.assets().len(), 3);
    assert!(!app.unchanged());
}

#[test]
fn local_app_folder_matches_cwa1_data_limit_without_holding_all_files_open() {
    assert_eq!(LOCAL_APP_MAX_DATA, 2047);
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    fs::create_dir_all(&scratch).unwrap();
    let temp = tempfile::tempdir_in(scratch).unwrap();
    let root = temp.path().canonicalize().unwrap();
    let dir = root.join("data");
    fs::create_dir(&dir).unwrap();
    let exe = root.join("demo.exe");
    fs::write(&exe, b"test").unwrap();
    let mut original = SelectedApp::open(exe).unwrap();
    File::create(dir.join(".hidden.dll")).unwrap();
    for index in 1..=2047 {
        File::create(dir.join(format!("{index:04}.dat"))).unwrap();
    }
    let mut candidate = original.clone();
    candidate.add_assets(vec![], vec![dir.clone()]).unwrap();
    assert_eq!(candidate.assets().len(), 2047);
    assert_eq!(
        candidate.assets().last().unwrap(),
        Path::new("data/2047.dat")
    );
    assert_eq!(original.assets().len(), 0);
    File::create(dir.join("2048.dat")).unwrap();
    assert_eq!(original.add_assets(vec![], vec![dir]), Err(LOCAL_APP_DATA));
    assert_eq!(original.assets().len(), 0);
    assert!(candidate.unchanged());
}

#[test]
fn windows_routes_share_a_card_not_an_outcome() {
    use crate::game_session::{DisplayTiming, windows::WindowsStats};
    let prior = Preview::Finished(WindowsStats {
        display: DisplayTiming::checked(45, 44, 1).unwrap(),
        input_edges: 5,
        transfer_bytes: 1024,
    });
    let mut view = View {
        windows_game: Some(prior),
        windows_ready: Some(Preview::Ready),
        ..Default::default()
    };
    view.begin_preview(Game::WindowsReady);
    assert!(view.preview_busy());
    assert_eq!(view.windows_game, Some(Preview::Ready));
    assert_eq!(
        view.summary(true)["windows_sopwith_ready"]["state"],
        "active"
    );
    assert!(view.summary(false).get("windows_sopwith_ready").is_none());
    assert!(view.windows_direct.is_none());
    view.finish_preview(Err(io::Error::other("preview stopped")));
    assert!(!view.preview_busy());
    assert_eq!(view.windows_ready, Some(Preview::Ready));
    view.windows_ready = Some(prior);
    view.begin_preview(Game::WindowsScanout);
    assert_eq!(view.windows_ready, Some(Preview::Ready));
    assert_eq!(view.windows_direct, Some(Preview::Active));
}

#[test]
fn game_preview_inventory_is_optional_and_keeps_unreported_frames_separate() {
    let mut view = View::default();
    assert!(view.summary(true).get("librequake_preview").is_none());
    assert!(view.summary(true).get("sopwith_preview").is_none());
    view.preview = Some(Preview::Active);
    assert_eq!(
        view.summary(true)["sopwith_preview"],
        serde_json::json!({"state":"active"})
    );
    view.preview = Some(Preview::Finished(GameStats {
        input_pairs: 0,
        display: crate::game_session::DisplayTiming::checked(189, 188, 1).unwrap(),
        transfer_bytes: None,
    }));
    assert_eq!(
        view.summary(true)["sopwith_preview"],
        serde_json::json!({
            "state":"finished", "input_pairs":0, "gpu_frames":189,
            "presented_timestamps":188, "unreported":1, "timing_coverage":"partial",
        })
    );
    assert!(view.summary(false).get("sopwith_preview").is_none());
    view.libre = Some(Preview::Active);
    assert!(view.summary(false).get("librequake_preview").is_none());
    assert_eq!(view.summary(true)["librequake_preview"]["state"], "active");
    assert!(view.preview_busy());
    view.finish_preview(Err(io::Error::other("cancelled")));
    assert!(!view.preview_busy());
    assert_eq!(view.error.as_deref(), Some("cancelled"));
    assert_eq!(view.libre, Some(Preview::Ready));
    assert!(view.summary(true).get("librequake_x64_preview").is_none());
    let kit = crate::game_preview::FteKit::Play358;
    view.fte = Some((kit, Preview::Active));
    assert!(view.preview_busy());
    assert!(view.summary(false).get("librequake_x64_preview").is_none());
    assert_eq!(
        view.summary(true)["librequake_x64_preview"]["state"],
        "active"
    );
    view.finish_preview(Err(io::Error::other("x64 stopped")));
    assert_eq!(view.fte, Some((kit, Preview::Ready)));
    assert_eq!(
        view.summary(true)["librequake_x64_preview"]["kit"],
        "Play358"
    );
    assert_eq!(view.libre, Some(Preview::Ready));
    assert!(!view.preview_busy());
    view.begin_preview(crate::game_session::Game::Scene12);
    assert!(view.preview_busy());
    assert!(view.summary(false).get("scene12_preview").is_none());
    assert_eq!(view.summary(true)["scene12_preview"]["state"], "active");
    view.finish_preview(Err(io::Error::other("scene closed")));
    assert_eq!(view.scene12, Some(Preview::Ready));
    assert_eq!(view.fte, Some((kit, Preview::Ready)));
    assert!(!view.preview_busy());
    view.fte_sustain = Some(Preview::Active);
    assert!(view.preview_busy());
    assert_eq!(
        view.summary(true)["librequake_x64_sustain"]["state"],
        "active"
    );
    assert!(view.summary(false).get("librequake_x64_sustain").is_none());
    view.finish_preview(Err(io::Error::other("cancelled")));
    assert_eq!(view.fte_sustain, Some(Preview::Ready));
    assert_eq!(view.fte, Some((kit, Preview::Ready)));
    assert!(!view.preview_busy());
    assert!(view.summary(true).get("windows_sopwith_preview").is_none());
    view.windows_game = Some(Preview::Active);
    assert!(view.preview_busy());
    assert!(view.summary(false).get("windows_sopwith_preview").is_none());
    assert_eq!(
        view.summary(true)["windows_sopwith_preview"]["state"],
        "active"
    );
    view.finish_preview(Err(io::Error::other("guest still running")));
    assert_eq!(view.windows_game, Some(Preview::Ready));
    assert!(!view.preview_busy());
    assert!(view.summary(true).get("windows_sopwith_direct").is_none());
    view.windows_direct = Some(Preview::Active);
    assert!(view.preview_busy());
    assert!(view.summary(false).get("windows_sopwith_direct").is_none());
    assert_eq!(
        view.summary(true)["windows_sopwith_direct"]["state"],
        "active"
    );
    view.finish_preview(Err(io::Error::other("approval expired")));
    assert_eq!(view.windows_direct, Some(Preview::Ready));
    assert_eq!(view.windows_game, Some(Preview::Ready));
    assert!(!view.preview_busy());
    assert_eq!(view.summary(true)["sopwith_preview"]["gpu_frames"], 189);
    view.proton_qa = Some((ProtonKit::R26, Preview::Active));
    assert!(view.preview_busy());
    assert!(view.summary(false).get("sopwith_proton").is_none());
    assert_eq!(view.summary(true)["sopwith_proton"]["state"], "active");
    assert_eq!(view.summary(true)["sopwith_proton"]["experiment"], "R26");
    view.finish_preview(Err(io::Error::other("missing test receipt")));
    assert_eq!(view.proton_qa, Some((ProtonKit::R26, Preview::Ready)));
    assert!(!view.preview_busy());
    assert_eq!(view.summary(true)["registered"], 0);
}

fn fixture() -> (tempfile::TempDir, PathBuf, Draft, Limits) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let installer = root.join("Linux 安装盘.iso");
    let iso = File::create(&installer).unwrap();
    iso.set_len(65536).unwrap();
    iso.write_all_at(b"CD001", 16 * 2048 + 1).unwrap();
    let library = root.join("VM Library");
    fs::create_dir(&library).unwrap();
    (
        dir,
        root.join("index.json"),
        Draft {
            provider: Provider::Linux,
            translation: Translation::Native,
            offline: false,
            name: "Linux".into(),
            cpus: 2,
            memory_mib: 2048,
            disk_gib: 1,
            installer,
            library,
        },
        Limits {
            arch: library::architecture().into(),
            min_cpus: 1,
            max_cpus: 8,
            min_memory_mib: 512,
            max_memory_mib: 8192,
            ..Default::default()
        },
    )
}

fn prepare(folder: &Path, id: ProfileId) -> io::Result<[u64; 2]> {
    fs::write(folder.join("MachineID.bin"), id.to_string())?;
    fs::write(folder.join("EFI.bin"), [0; 1024])?;
    Ok([
        folder.join("MachineID.bin").metadata()?.ino(),
        folder.join("EFI.bin").metadata()?.ino(),
    ])
}

fn resources_fixture() -> (tempfile::TempDir, Owner, Entry) {
    let (dir, index, draft, limits) = fixture();
    let vm = library::create(&index, draft, &limits, prepare).unwrap();
    let mut owner = Owner {
        helper: Helper(index.with_extension("missing-helper")),
        index,
        sender: mpsc::sync_channel(1).0,
        sessions: HashMap::new(),
        installer_failure: None,
        serial: 0,
        preview: None,
        view: View {
            limits: Some(limits),
            ..View::default()
        },
    };
    owner.scan_catalog().unwrap();
    (dir, owner, vm)
}

#[test]
fn stopped_resources_require_a_clean_reaped_row() {
    let (_dir, mut owner, vm) = resources_fixture();
    let row = &mut owner.view.rows[0];
    assert!(row.can_edit_resources());
    for state in [
        State::Starting,
        State::Running,
        State::Paused,
        State::Stopping,
        State::Failed,
    ] {
        row.state = state;
        assert!(!row.can_edit_resources());
    }
    row.state = State::Stopped;
    row.issue = Some("inspection failed".into());
    assert!(!row.can_edit_resources());
    row.issue = None;
    row.busy = true;
    assert!(!row.can_edit_resources());
    row.busy = false;
    row.generation = Some(1);
    assert!(!row.can_edit_resources());
    let request = Request::SetResources(
        vm,
        Resources {
            cpus: 4,
            memory_mib: 4096,
        },
    );
    let error = owner.action(request, |_| {}).unwrap_err();
    assert_eq!(
        error.to_string(),
        "The machine state changed. Reload and try again."
    );
}

#[test]
fn stopped_resources_recover_after_a_verified_failure() {
    let (_dir, mut owner, vm) = resources_fixture();
    owner.installer_failure = Some((vm.clone(), "launch failed".into()));
    owner.scan_catalog().unwrap();
    let row = &mut owner.view.rows[0];
    assert_eq!(row.state, State::Failed);
    assert!(row.attention_required() && row.can_edit_resources());
    row.generation = Some(1);
    assert!(!row.can_edit_resources());
    row.generation = None;
    row.shutdown_requested = true;
    assert!(!row.can_edit_resources());
    row.shutdown_requested = false;
    row.owned = false;
    assert!(!row.can_edit_resources());

    let lease = File::open(vm.bundle.join("MachineID.bin")).unwrap();
    lease.try_lock().unwrap();
    row.inspect_after_exit();
    assert!(row.owned && row.busy && !row.can_edit_resources());
    lease.unlock().unwrap();
    row.inspect_after_exit();
    assert!(row.can_edit_resources());
    assert_eq!(row.issue.as_deref(), Some("launch failed"));
    let values = Resources {
        cpus: 4,
        memory_mib: 4096,
    };
    Library::set_resources(
        &owner.index,
        &row.entry,
        values,
        owner.view.limits.as_ref().unwrap(),
    )
    .unwrap();
    owner.scan_catalog().unwrap();
    let updated = &owner.view.rows[0];
    assert_eq!(
        (updated.entry.spec.cpus, updated.entry.spec.memory_mib),
        (4, 4096)
    );
    assert_eq!(updated.state, State::Stopped);
    assert!(!updated.active());
}

#[test]
fn stopped_resources_discard_stale_inspection_after_exit() {
    let (_dir, mut owner, vm) = resources_fixture();
    let row = &mut owner.view.rows[0];
    row.state = State::Failed;
    row.issue = Some("disconnected".into());
    fs::write(vm.bundle.join("MachineID.bin"), "changed").unwrap();
    row.inspect_after_exit();
    assert!(!row.owned && row.allocated.is_none() && !row.can_install);
    assert!(!row.can_edit_resources());
    let request = Request::SetResources(
        vm,
        Resources {
            cpus: 4,
            memory_mib: 4096,
        },
    );
    let error = owner.action(request, |_| {}).unwrap_err();
    assert_eq!(
        error.to_string(),
        "The machine state changed. Reload and try again."
    );
}

#[test]
fn stopped_resources_change_only_the_approved_pair() {
    let (_dir, index, mut draft, mut limits) = fixture();
    draft.offline = true;
    limits.linux_offline = true;
    let vm = library::create(&index, draft, &limits, prepare).unwrap();
    let machine = vm.bundle.join("machine.json");
    let mut legacy = serde_json::to_value(&vm.spec).unwrap();
    legacy.as_object_mut().unwrap().remove("provider");
    legacy.as_object_mut().unwrap().remove("translation");
    fs::write(&machine, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let storage = || {
        ["Disk.raw", "MachineID.bin", "EFI.bin"].map(|name| {
            let m = vm.bundle.join(name).metadata().unwrap();
            (m.ino(), m.len(), m.modified().unwrap())
        })
    };
    let before = storage();
    let original = [index.clone(), machine.clone()].map(|p| p.metadata().unwrap().ino());
    let save = |cpus, memory_mib| {
        Library::set_resources(&index, &vm, Resources { cpus, memory_mib }, &limits)
    };
    save(2, 2048).unwrap();
    assert_eq!(
        [&index, &machine].map(|p| p.metadata().unwrap().ino()),
        original
    );
    fs::remove_file(vm.spec.installer.as_ref().unwrap()).unwrap();
    save(4, 4096).unwrap();
    let mut expected = vm.clone();
    expected.spec.cpus = 4;
    expected.spec.memory_mib = 4096;
    legacy["cpus"] = 4.into();
    legacy["memory_mib"] = 4096.into();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&machine).unwrap()).unwrap(),
        legacy
    );
    assert_eq!(Library::load(&index).unwrap().entries, [expected.clone()]);
    assert!(expected.inspect().unwrap().owned);
    assert!(
        !fs::read_to_string(&index)
            .unwrap()
            .contains("pending_resources")
    );
    assert_eq!(storage(), before);
    assert!(save(3, 3072).is_err()); // stale dialog
    assert!(expected.inspect().is_ok());
}

#[test]
fn stopped_resources_refuse_busy_unowned_changed_or_out_of_range() {
    let (_dir, index, draft, limits) = fixture();
    let vm = library::create(&index, draft, &limits, prepare).unwrap();
    let machine = vm.bundle.join("machine.json");
    let before = fs::read(&machine).unwrap();
    let catalog = fs::read(&index).unwrap();
    let values = Resources {
        cpus: 4,
        memory_mib: 4096,
    };
    for path in [vm.bundle.clone(), vm.bundle.join("MachineID.bin")] {
        let lease = File::open(path).unwrap();
        lease.try_lock().unwrap();
        assert!(Library::set_resources(&index, &vm, values, &limits).is_err());
        lease.unlock().unwrap();
    }
    for (cpus, memory_mib) in [(0, 2048), (9, 2048), (2, 511), (2, 8193)] {
        assert!(
            Library::set_resources(&index, &vm, Resources { cpus, memory_mib }, &limits).is_err()
        );
    }
    let second = index.with_file_name("import.json");
    Library::edit(&second, |s| s.register(&vm.bundle, None)).unwrap();
    let imported = Library::load(&second).unwrap().entries.remove(0);
    assert!(Library::set_resources(&second, &imported, values, &limits).is_err());
    assert_eq!(fs::read(&machine).unwrap(), before);
    fs::write(vm.bundle.join("MachineID.bin"), "changed").unwrap();
    assert!(Library::set_resources(&index, &vm, values, &limits).is_err());
    assert_eq!(fs::read(&machine).unwrap(), before);
    assert_eq!(fs::read(&index).unwrap(), catalog);
}

#[test]
fn stopped_resources_interruption_only_recognizes_the_two_exact_images() {
    let (_dir, index, draft, limits) = fixture();
    let vm = library::create(&index, draft, &limits, prepare).unwrap();
    let machine = vm.bundle.join("machine.json");
    let mut intent: serde_json::Value = serde_json::from_slice(&fs::read(&index).unwrap()).unwrap();
    intent["entries"][0]["pending_resources"] = serde_json::json!({"cpus":4,"memory_mib":4096});
    fs::write(&index, serde_json::to_vec(&intent).unwrap()).unwrap();
    let load = || Library::load(&index).unwrap().entries.remove(0);
    assert_eq!(load(), vm);
    let mut next = vm.clone();
    next.spec.cpus = 4;
    fs::write(&machine, serde_json::to_vec(&next.spec).unwrap()).unwrap();
    let partial = load();
    assert!(partial.inspect().is_err() && !partial.editable_resources());
    next.spec.memory_mib = 4096;
    fs::write(&machine, serde_json::to_vec(&next.spec).unwrap()).unwrap();
    assert_eq!(load(), next);
    Library::edit(&index, |s| s.current(&next).map(|_| ())).unwrap();
    assert!(
        !fs::read_to_string(&index)
            .unwrap()
            .contains("pending_resources")
    );
    assert_eq!(load(), next);
}

#[test]
fn only_fresh_validated_storage_is_created() {
    let (_dir, index, spec, limits) = fixture();
    for bad in [
        Draft {
            cpus: 9,
            ..spec.clone()
        },
        Draft {
            memory_mib: 0,
            ..spec.clone()
        },
        Draft {
            disk_gib: u64::MAX,
            ..spec.clone()
        },
        Draft {
            name: "bad\nname".into(),
            ..spec.clone()
        },
        Draft {
            library: spec.library.join("missing"),
            ..spec.clone()
        },
    ] {
        assert!(
            library::create(&index, bad, &limits, |_, _| panic!("no vm files expected")).is_err()
        );
    }
    let err = library::create(&index, spec.clone(), &limits, |_, _| {
        Err(invalid("EFI failed"))
    })
    .unwrap_err();
    assert_eq!(err.to_string(), "EFI failed");
    fs::write(&spec.installer, [0; 65536]).unwrap();
    assert!(library::create(&index, spec.clone(), &limits, prepare).is_err());
    assert!(fs::read_dir(&spec.library).unwrap().next().is_none());
    assert!(!index.exists());
    assert!(library::check_space(None, 0).is_err());
    assert!(library::check_space(Some((2 << 30) - 1), 1 << 30).is_err());
    assert!(library::check_space(Some(2 << 30), 1 << 30).is_ok());
}

#[test]
fn rollback_only_removes_files_created_by_this_transaction() {
    let (_dir, index, spec, limits) = fixture();
    let mut path = PathBuf::new();
    let result = library::create(&index, spec.clone(), &limits, |p, id| {
        path = p.to_owned();
        let inodes = prepare(p, id)?;
        fs::rename(p.join("Disk.raw"), p.join("detached"))?;
        File::create(p.join("Disk.raw"))?.set_len(1 << 30)?;
        Ok(inodes)
    });
    assert!(result.is_err());
    assert!(!index.exists());
    assert_eq!(path.join("Disk.raw").metadata().unwrap().len(), 1 << 30);
    assert!(path.join("detached").exists());
    assert!(!path.join("machine.json").exists());
    assert!(!path.join("EFI.bin").exists());

    let result = library::create(&index, spec, &limits, |p, _| {
        path = p.to_owned();
        fs::write(p.join("EFI.bin"), b"not from the helper")?;
        Err(invalid("incomplete prepare"))
    });
    assert!(result.is_err());
    assert_eq!(
        fs::read(path.join("EFI.bin")).unwrap(),
        b"not from the helper"
    );
    assert!(!path.join("Disk.raw").exists());
}

#[test]
fn directory_lease_survives_replacement_of_machine_id() {
    let (_dir, index, spec, limits) = fixture();
    let vm = library::create(&index, spec, &limits, prepare).unwrap();
    let folder = File::open(&vm.bundle).unwrap();
    folder.try_lock().unwrap();
    let id = vm.bundle.join("MachineID.bin");
    fs::rename(&id, index.with_file_name("old-id")).unwrap();
    fs::write(&id, vm.spec.id.to_string()).unwrap();
    assert!(vm.inspect().unwrap().busy);
    assert!(vm.check_boot(false).is_err());
    assert!(vm.trash(|_| panic!("directory is leased")).is_err());
    // A concurrent fork may briefly share this descriptor before exec.
    folder.unlock().unwrap();
    drop(folder);
    assert!(!vm.inspect().unwrap().busy);
}

#[test]
fn identity_and_disk_are_preserved_across_unmount_import_and_forget() {
    let (_dir, index, spec, limits) = fixture();
    let vm = library::create(&index, spec.clone(), &limits, prepare).unwrap();
    assert!(vm.inspect().unwrap().owned);
    let disk = vm.bundle.join("Disk.raw");
    assert_eq!(disk.metadata().unwrap().len(), 1 << 30);
    let moved = spec.library.with_file_name("reconnected");
    fs::rename(&spec.library, &moved).unwrap();
    let saved = Library::load(&index).unwrap();
    assert_eq!(saved.folder.as_ref(), Some(&spec.library));
    assert_eq!(&saved.entries, [vm.clone()].as_slice());
    assert!(vm.check_boot(false).is_err());
    assert!(library::create(&index, spec.clone(), &limits, prepare).is_err());
    assert!(!spec.library.exists());
    let folder = moved.join(vm.bundle.file_name().unwrap());
    Library::edit(&index, |l| l.register(&folder, Some(&vm))).unwrap();
    let vm = Library::load(&index).unwrap().entries.remove(0);
    assert!(vm.inspect().unwrap().owned);
    assert!(Library::edit(&index, |l| l.register(&folder, None)).is_err());
    let second = index.with_file_name("new.json");
    Library::edit(&second, |l| l.register(&folder, None)).unwrap();
    let imported = Library::load(&second).unwrap().entries.remove(0);
    assert!(!imported.inspect().unwrap().owned);
    imported.check_boot(false).unwrap();
    assert!(imported.trash(|_| panic!("not owned")).is_err());
    Library::edit(&second, |l| l.remove(&imported)).unwrap();
    assert!(folder.join("Disk.raw").exists());
    assert!(spec.installer.exists());
    fs::remove_file(spec.installer).unwrap();
    assert!(!vm.inspect().unwrap().can_install);
    vm.check_boot(false).unwrap();
    assert!(vm.check_boot(true).is_err());
}

#[test]
fn refuse_duplicate_start_replaced_disk_links_and_unknown_files() {
    let (_dir, index, spec, limits) = fixture();
    let vm = library::create(&index, spec.clone(), &limits, prepare).unwrap();
    let handle = File::open(vm.bundle.join("MachineID.bin")).unwrap();
    handle.try_lock().unwrap();
    assert!(vm.inspect().unwrap().busy);
    assert!(vm.check_boot(false).is_err());
    assert!(vm.trash(|_| panic!("busy")).is_err());
    handle.unlock().unwrap();
    drop(handle);
    let extra = vm.bundle.join("personal.txt");
    fs::write(&extra, "keep").unwrap();
    assert!(vm.trash(|_| panic!("unowned file")).is_err());
    fs::remove_file(extra).unwrap();
    let disk = vm.bundle.join("Disk.raw");
    let other = index.with_file_name("original");
    fs::rename(&disk, &other).unwrap();
    symlink(&other, &disk).unwrap();
    assert!(vm.check_boot(false).is_err());
    fs::remove_file(&disk).unwrap();
    fs::hard_link(&other, &disk).unwrap();
    assert!(vm.inspect().is_err());
    fs::remove_file(&disk).unwrap();
    File::create(&disk).unwrap().set_len(1 << 30).unwrap();
    assert!(vm.inspect().is_err());
    assert!(vm.check_boot(false).is_err());
    assert!(vm.storage_binding().is_err());
    assert!(vm.trash(|_| panic!("replacement disk")).is_err());
    fs::write(vm.bundle.join("MachineID.bin"), "altered").unwrap();
    assert!(vm.check_boot(true).is_err());
}

#[test]
fn failed_trash_or_invalid_index_never_erase_data() {
    let (_dir, index, spec, limits) = fixture();
    let vm = library::create(&index, spec.clone(), &limits, prepare).unwrap();
    let before = fs::read(&index).unwrap();
    assert!(
        Library::edit(&index, |catalog| catalog
            .remove(&vm)?
            .trash(|_| Err(invalid("no Trash"))))
        .is_err()
    );
    assert_eq!(fs::read(&index).unwrap(), before);
    assert!(library::create(&index, spec.clone(), &limits, prepare).is_err());
    assert_eq!(fs::read_dir(&spec.library).unwrap().count(), 1);
    fs::write(&index, "broken").unwrap();
    assert!(library::create(&index, spec.clone(), &limits, prepare).is_err());
    assert_eq!(fs::read(&index).unwrap(), b"broken");
    assert!(vm.bundle.join("Disk.raw").exists());
}

#[test]
fn event_stream_is_bounded_and_commands_are_state_checked() {
    let mut source = &b"{\"state\":\"running\",\"console\":true}\n{\"state\":\"paused\"}\n"[..];
    let initial = worker::read_event(&mut source, Boot::Disk, "arm64", false)
        .unwrap()
        .unwrap();
    assert!(initial.console);
    assert!(!initial.shutdown_requested);
    assert_eq!(
        worker::read_event(&mut source, Boot::Disk, "arm64", false)
            .unwrap()
            .unwrap()
            .state,
        State::Paused
    );
    assert!(
        worker::read_event(&mut source, Boot::Disk, "arm64", false)
            .unwrap()
            .is_none()
    );
    for bytes in [
        b"{\"state\":\"bogus\"}\n".to_vec(),
        b"{}".to_vec(),
        vec![b' '; 16 * 1024],
    ] {
        assert!(worker::read_event(&mut bytes.as_slice(), Boot::Disk, "arm64", false).is_err());
    }
    assert!(Op::Pause.wire(State::Paused).is_err());
    assert!(Op::Resume.wire(State::Running).is_err());
    assert!(Op::Shutdown.wire(State::Stopped).is_err());
    assert_eq!(Op::Force.wire(State::Stopping).unwrap(), "force");
    assert_eq!(Op::Hide.wire(State::Running).unwrap(), "hide");
}

#[test]
fn offline_linux_stays_with_the_registration_and_requires_a_matching_helper() {
    let (_root, index, mut draft, mut limits) = fixture();
    let helper = Helper(index.clone());
    draft.offline = true;
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    limits.linux_offline = true;
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    assert!(entry.offline);
    let original = fs::read(entry.bundle.join("machine.json")).unwrap();
    // The registered path must not traverse macOS's /var -> /private/var link.
    let dest = index.with_file_name("move.cwvm");
    fs::rename(&entry.bundle, &dest).unwrap();
    Library::edit(&index, |s| s.register(&dest, Some(&entry))).unwrap();
    let moved = Library::load(&index).unwrap().entries.remove(0);
    assert!(moved.offline);
    assert_eq!(fs::read(dest.join("machine.json")).unwrap(), original);
    assert!(Library::edit(&index, |s| s.set_offline(&entry, false)).is_err());
    for boot in [Boot::Installer, Boot::Disk, Boot::Viewer, Boot::GuestTools] {
        let mut spec = moved.clone();
        spec.spec.arch = "arm64".into();
        spec.spec.translation = Translation::Rosetta;
        let cmd = helper.run_command(&spec, boot, &limits, None).unwrap();
        let args: Vec<_> = cmd.get_args().skip(3).collect();
        assert_eq!(args[0], "--linux-rosetta");
        assert_eq!(args[1], "--linux-offline-v1");
    }
    limits.linux_offline = false;
    assert!(
        helper
            .run_command(&moved, Boot::Disk, &limits, None)
            .is_err()
    );
    Library::edit(&index, |s| s.set_offline(&moved, false)).unwrap();
    assert!(Library::edit(&index, |s| s.set_offline(&moved, false)).is_err());
    let shared = Library::load(&index).unwrap().entries.remove(0);
    assert!(!shared.offline);
    assert_eq!(
        helper
            .run_command(&shared, Boot::Disk, &limits, None)
            .unwrap()
            .get_args()
            .len(),
        3
    );
    assert_eq!(fs::read(dest.join("machine.json")).unwrap(), original);
}

#[test]
fn offline_linux_acknowledges_the_live_network_mode_only() {
    let read = |line: &str, offline| {
        worker::read_event(&mut line.as_bytes(), Boot::Disk, "arm64", offline)
    };
    let ack = "{\"state\":\"running\",\"linux_offline\":true}\n";
    assert!(read(ack, true).is_ok());
    assert!(read(ack, false).is_err());
    assert!(read("{\"state\":\"running\"}\n", true).is_err());
    assert!(read("{\"state\":\"paused\",\"linux_offline\":false}\n", true).is_err());
    assert!(read("{\"state\":\"stopped\"}\n", true).is_ok());
    assert!(read("{\"state\":\"stopped\",\"linux_offline\":true}\n", true).is_err());
}

#[test]
fn guest_tools_and_viewer_are_separate_one_shot_linux_disk_boots() {
    let (_root, index, draft, limits) = fixture();
    let mut entry = library::create(&index, draft, &limits, prepare).unwrap();
    // Only inspect Command arguments. The stand-in file must never be executed.
    let helper = Helper(index.clone());
    let before = fs::read(&index).unwrap();
    entry.spec.arch = "arm64".into();
    let kit = Limits {
        arch: "arm64".into(),
        surface_viewer: true,
        bridge_media: true,
        viewer_choices: true,
        viewer_clipboard: true,
        viewer_playback: true,
        ..limits.clone()
    };
    for translation in [Translation::Native, Translation::Rosetta] {
        entry.spec.translation = translation;
        for boot in [Boot::GuestTools, Boot::Viewer, Boot::Disk, Boot::Installer] {
            let cmd = helper.run_command(&entry, boot, &limits, None).unwrap();
            let mut expected = vec![
                "--run".to_string(),
                entry.bundle.display().to_string(),
                entry.spec.id.to_string(),
            ];
            if translation == Translation::Rosetta {
                expected.push("--linux-rosetta".into());
            }
            match boot {
                Boot::GuestTools => expected.push("--guest-tools".into()),
                Boot::WindowsDiagnostics
                | Boot::WindowsDiagnosticsIso
                | Boot::DataIso
                | Boot::InstallerOnce
                | Boot::ViewerClipboard
                | Boot::ViewerAudio { .. } => unreachable!(),
                Boot::Viewer => expected.extend(
                    ["--surface-viewer", "--on-demand", "--manual-start"].map(String::from),
                ),
                Boot::Installer => expected.push("--installer".into()),
                Boot::Disk => {}
            }
            assert!(cmd.get_args().eq(expected.iter().map(std::ffi::OsStr::new)));
            let with_disk = helper.run_command(&entry, boot, &kit, None).unwrap();
            if boot == Boot::Viewer {
                expected.insert(expected.len() - 1, "--bridge-media".into());
            }
            assert!(
                with_disk
                    .get_args()
                    .eq(expected.iter().map(std::ffi::OsStr::new))
            );
        }
        let cmd = helper
            .run_command(&entry, Boot::ViewerClipboard, &kit, None)
            .unwrap();
        let mut args = cmd.get_args().skip(3);
        if translation == Translation::Rosetta {
            assert_eq!(args.next(), Some(std::ffi::OsStr::new("--linux-rosetta")));
        }
        assert!(
            args.eq([
                "--surface-viewer",
                "--clipboard-text",
                "--clipboard-png",
                "--on-demand",
                "--bridge-media",
                "--manual-start",
            ]
            .map(std::ffi::OsStr::new))
        );
        for clipboard in [false, true] {
            let boot = Boot::ViewerAudio { clipboard };
            let cmd = helper.run_command(&entry, boot, &kit, None).unwrap();
            let mut expected = vec!["--surface-viewer"];
            if clipboard {
                expected.extend(["--clipboard-text", "--clipboard-png"]);
            }
            expected.extend([
                "--on-demand",
                "--audio-output",
                "--bridge-media",
                "--manual-start",
            ]);
            assert!(
                cmd.get_args()
                    .skip(3 + usize::from(translation == Translation::Rosetta))
                    .eq(expected.into_iter().map(std::ffi::OsStr::new))
            );
            let session = viewer::Viewer::initial(boot, true).unwrap();
            assert!(session.playback);
            assert_eq!(session.clipboard, clipboard);
            let silent = Limits {
                viewer_playback: false,
                ..kit.clone()
            };
            assert!(helper.run_command(&entry, boot, &silent, None).is_err());
        }
    }
    entry.spec.translation = Translation::Native;
    for unsupported in [
        Limits {
            viewer_clipboard: false,
            ..kit.clone()
        },
        Limits {
            viewer_choices: false,
            ..kit.clone()
        },
        Limits {
            surface_viewer: false,
            ..kit.clone()
        },
        Limits {
            bridge_media: false,
            ..kit.clone()
        },
        Limits {
            arch: "x86_64".into(),
            ..kit.clone()
        },
    ] {
        assert!(
            helper
                .run_command(&entry, Boot::ViewerClipboard, &unsupported, None)
                .is_err()
        );
        assert!(
            helper
                .run_command(
                    &entry,
                    Boot::ViewerAudio { clipboard: true },
                    &unsupported,
                    None
                )
                .is_err()
        );
        let playback = helper.run_command(
            &entry,
            Boot::ViewerAudio { clipboard: false },
            &unsupported,
            None,
        );
        assert_eq!(playback.is_ok(), unsupported.supports_viewer_playback());
    }
    for provider in [Provider::MacOS, Provider::WindowsHvf, Provider::WindowsTcg] {
        entry.spec.provider = provider;
        assert!(
            helper
                .run_command(&entry, Boot::GuestTools, &limits, None)
                .is_err()
        );
        assert!(
            helper
                .run_command(&entry, Boot::Viewer, &limits, None)
                .is_err()
        );
        assert!(
            helper
                .run_command(&entry, Boot::ViewerClipboard, &kit, None)
                .is_err()
        );
        assert!(
            helper
                .run_command(&entry, Boot::ViewerAudio { clipboard: false }, &kit, None)
                .is_err()
        );
    }
    entry.spec.provider = Provider::Linux;
    entry.spec.arch = "x86_64".into();
    assert!(
        helper
            .run_command(&entry, Boot::Viewer, &limits, None)
            .is_err()
    );
    assert!(
        helper
            .run_command(&entry, Boot::ViewerClipboard, &kit, None)
            .is_err()
    );
    assert!(
        helper
            .run_command(&entry, Boot::GuestTools, &limits, None)
            .is_ok()
    );
    assert_eq!(fs::read(index).unwrap(), before);
}

#[test]
fn data_iso_is_one_local_descriptor_not_an_installer_or_profile_setting() {
    let (_root, index, draft, mut limits) = fixture();
    let mut entry = library::create(&index, draft, &limits, prepare).unwrap();
    let path = index.with_file_name("private data.iso");
    File::create(&path).unwrap().set_len(65536).unwrap();
    let link = index.with_file_name("alias.iso");
    symlink(&path, &link).unwrap();
    assert!(worker::SelectedMedia::open(&link, None).is_err());
    assert!(worker::SelectedMedia::open(&link, Some(&entry)).is_err());
    fs::remove_file(&link).unwrap();
    fs::hard_link(&path, &link).unwrap();
    assert!(worker::SelectedMedia::open(&path, None).is_err());
    fs::remove_file(&link).unwrap();
    let iso = worker::SelectedMedia::open(&path, None).unwrap();
    let before = fs::read(&index).unwrap();
    let helper = Helper(index.clone());
    assert!(
        helper
            .run_command(&entry, Boot::DataIso, &limits, Some(&iso))
            .is_err()
    );
    limits.data_iso = true;
    assert!(
        helper
            .run_command(&entry, Boot::DataIso, &limits, None)
            .is_err()
    );
    for other in [
        Boot::Installer,
        Boot::Viewer,
        Boot::Disk,
        Boot::GuestTools,
        Boot::WindowsDiagnostics,
    ] {
        assert!(
            helper
                .run_command(&entry, other, &limits, Some(&iso))
                .is_err()
        );
    }
    entry.spec.provider = Provider::MacOS;
    assert!(
        helper
            .run_command(&entry, Boot::DataIso, &limits, Some(&iso))
            .is_err()
    );
    for provider in [Provider::Linux, Provider::WindowsHvf, Provider::WindowsTcg] {
        entry.spec.provider = provider;
        entry.spec.arch = provider.guest_arch(&limits.arch).into();
        let cmd = helper
            .run_command(&entry, Boot::DataIso, &limits, Some(&iso))
            .unwrap();
        let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(args[0], "--run-data-iso-v1");
        assert_eq!(args.last().unwrap().split(':').count(), 8);
        assert!(!args.contains(&"--installer"));
        assert!(!format!("{cmd:?} {iso:?}").contains("private data"));
    }
    File::create(&path).unwrap();
    assert!(
        helper
            .run_command(&entry, Boot::DataIso, &limits, Some(&iso))
            .is_err()
    );
    assert_eq!(fs::read(index).unwrap(), before);
}

#[test]
fn installer_once_requires_consent_matching_disk_and_a_distinct_worker_verb() {
    let (_root, index, draft, mut limits) = fixture();
    let entry = library::create(&index, draft.clone(), &limits, prepare).unwrap();
    let path = index.with_file_name("private replacement.iso");
    fs::rename(draft.installer, &path).unwrap();
    let before = fs::read(&index).unwrap();
    let metadata = fs::read(entry.bundle.join("machine.json")).unwrap();
    assert!(!entry.inspect().unwrap().can_install);
    assert!(entry.check_boot(true).is_err());
    entry.check_boot(false).unwrap();
    // Cancellation must not touch the manager, even when no service exists.
    start_with_installer_once(entry.clone(), &path, || false).unwrap();
    let grant = worker::SelectedMedia::open(&path, Some(&entry)).unwrap();
    let data = worker::SelectedMedia::open(&path, None).unwrap();
    let helper = Helper(index.clone());
    let once = Boot::InstallerOnce;
    limits.data_iso = true;
    assert!(
        helper
            .run_command(&entry, once, &limits, Some(&grant))
            .is_err()
    );
    limits.installer_once = true;
    assert!(helper.run_command(&entry, once, &limits, None).is_err());
    assert!(
        helper
            .run_command(&entry, once, &limits, Some(&data))
            .is_err()
    );
    for other in [
        Boot::Disk,
        Boot::Installer,
        Boot::DataIso,
        Boot::GuestTools,
        Boot::Viewer,
        Boot::WindowsDiagnostics,
    ] {
        assert!(
            helper
                .run_command(&entry, other, &limits, Some(&grant))
                .is_err()
        );
    }
    let mut vm = entry.clone();
    vm.spec.provider = Provider::MacOS;
    assert!(worker::SelectedMedia::open(&path, Some(&vm)).is_err());
    for provider in [Provider::Linux, Provider::WindowsHvf, Provider::WindowsTcg] {
        vm.spec.provider = provider;
        vm.spec.arch = provider.guest_arch(&limits.arch).into();
        let cmd = helper
            .run_command(&vm, once, &limits, Some(&grant))
            .unwrap();
        let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(args[0], "--run-installer-once-v1");
        assert_eq!(args.last().unwrap().split(':').count(), 8);
        assert!(!args.contains(&"--installer"));
        assert!(!format!("{cmd:?} {grant:?}").contains("private replacement"));
    }
    assert_eq!(fs::read(&index).unwrap(), before);
    assert_eq!(
        fs::read(entry.bundle.join("machine.json")).unwrap(),
        metadata
    );
    // A registered (not owned) VM still has to match the disk confirmed in the GUI.
    let mut library = Library::default();
    library.register(&entry.bundle, None).unwrap();
    let imported = &library.entries[0];
    let bound = worker::SelectedMedia::open(&path, Some(imported)).unwrap();
    let disk = entry.bundle.join("Disk.raw");
    fs::rename(&disk, index.with_file_name("original.raw")).unwrap();
    File::create(disk).unwrap();
    assert!(
        helper
            .run_command(imported, once, &limits, Some(&bound))
            .is_err()
    );
}

#[test]
fn installer_once_does_not_accept_an_unconfirmed_or_mixed_session() {
    let read = |mode, line: &str| worker::read_event(&mut line.as_bytes(), mode, "arm64", false);
    let live = "{\"state\":\"running\",\"installer_once\":true}\n";
    assert!(
        read(Boot::InstallerOnce, live)
            .unwrap()
            .unwrap()
            .installer_once
    );
    for other in [Boot::Disk, Boot::Installer, Boot::DataIso] {
        assert!(read(other, live).is_err());
    }
    for invalid in [
        "{\"state\":\"running\"}\n",
        "{\"state\":\"running\",\"installer_once\":true,\"data_iso_attached\":true}\n",
        "{\"state\":\"installing\"}\n",
    ] {
        assert!(read(Boot::InstallerOnce, invalid).is_err());
    }
}

#[test]
fn data_iso_requires_explicit_live_worker_acknowledgement() {
    let read = |mode, line: &str| worker::read_event(&mut line.as_bytes(), mode, "arm64", false);
    let live = "{\"state\":\"running\",\"data_iso_attached\":true}\n";
    assert!(
        read(Boot::DataIso, live)
            .unwrap()
            .unwrap()
            .data_iso_attached
    );
    assert!(read(Boot::Disk, live).is_err());
    assert!(read(Boot::Installer, live).is_err());
    assert!(read(Boot::DataIso, "{\"state\":\"running\"}\n").is_err());
    assert!(read(Boot::DataIso, "{\"state\":\"installing\"}\n").is_err());
    for state in ["starting", "failed", "stopped"] {
        let line = format!("{{\"state\":\"{state}\"}}\n");
        assert!(
            !read(Boot::DataIso, &line)
                .unwrap()
                .unwrap()
                .data_iso_attached
        );
    }
}

#[test]
fn windows_diagnostics_iso_requires_a_paired_helper_and_a_dedicated_grant() {
    let (_root, index, draft, mut limits) = fixture();
    let mut entry = library::create(&index, draft, &limits, prepare).unwrap();
    let path = index.with_file_name("private tools.iso");
    File::create(&path).unwrap().set_len(65536).unwrap();
    let helper = Helper(index.clone());
    let boot = Boot::WindowsDiagnosticsIso;
    assert!(worker::SelectedMedia::open_windows_diagnostics(&path, &entry, None).is_err());
    entry.spec.provider = Provider::WindowsHvf;
    entry.spec.arch = "arm64".into();
    limits.arch = "arm64".into();
    limits.windows_hvf.available = true;
    limits.data_iso = true;
    let grant = worker::SelectedMedia::open_windows_diagnostics(&path, &entry, None).unwrap();
    assert_eq!(grant.boot(), boot);
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&grant))
            .is_err()
    );
    limits.windows_diagnostics_iso = true;
    limits.data_iso = false;
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&grant))
            .is_err()
    );
    limits.data_iso = true;
    limits.windows_hvf.available = false;
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&grant))
            .is_err()
    );
    limits.windows_hvf.available = true;
    let paired =
        |pin| worker::SelectedMedia::open_windows_diagnostics(&path, &entry, Some(pin)).unwrap();
    let matching = paired("de2f256064a0af797747c2b97505dc0b9f3df0de4f489eac731c23ae9ca9cc31");
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&matching))
            .is_ok()
    );
    let wrong = paired("de2f256064a0af797747c2b97505dc0b9f3df0de4f489eac731c23ae9ca9cc32");
    let error = helper
        .run_command(&entry, boot, &limits, Some(&wrong))
        .unwrap_err();
    assert!(error.to_string().contains("does not match this build"));
    let ordinary = worker::SelectedMedia::open(&path, None).unwrap();
    assert!(helper.run_command(&entry, boot, &limits, None).is_err());
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&ordinary))
            .is_err()
    );
    for other in [
        Boot::DataIso,
        Boot::WindowsDiagnostics,
        Boot::Installer,
        Boot::Disk,
    ] {
        assert!(
            helper
                .run_command(&entry, other, &limits, Some(&grant))
                .is_err()
        );
    }
    let cmd = helper
        .run_command(&entry, boot, &limits, Some(&grant))
        .unwrap();
    let args: Vec<_> = cmd.get_args().map(|arg| arg.to_str().unwrap()).collect();
    assert_eq!(args.len(), 5);
    assert_eq!(args[0], "--run-windows-diagnostics-iso-v1");
    assert_eq!(args[3], "--windows-hvf");
    assert_eq!(args[4].split(':').count(), 8);
    assert!(!format!("{cmd:?} {grant:?}").contains("private tools"));
    // A same-length edit after confirmation must invalidate the grant.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .write_all_at(b"changed", 0)
        .unwrap();
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&matching))
            .is_err()
    );
    entry.spec.translation = Translation::Rosetta;
    assert!(
        helper
            .run_command(&entry, boot, &limits, Some(&grant))
            .is_err()
    );
    entry.spec.translation = Translation::Native;
    entry.spec.provider = Provider::WindowsTcg;
    entry.spec.arch = "x86_64".into();
    assert!(worker::SelectedMedia::open_windows_diagnostics(&path, &entry, None).is_err());
}

#[test]
fn windows_diagnostics_iso_requires_both_live_acknowledgements_not_a_guest_report() {
    let boot = Boot::WindowsDiagnosticsIso;
    let read = |mode, line: &str| worker::read_event(&mut line.as_bytes(), mode, "arm64", false);
    let live =
        "{\"state\":\"running\",\"data_iso_attached\":true,\"windows_diagnostics_iso\":true}\n";
    let event = read(boot, live).unwrap().unwrap();
    assert!(event.data_iso_attached && event.windows_graphics.is_none());
    let report = live.replace(
        '}',
        ",\"windows_graphics\":\"11_1\",\"windows_d3d12\":\"created\"}",
    );
    assert_eq!(
        read(boot, &report).unwrap().unwrap().windows_graphics,
        Some(WindowsReport {
            d3d11: WindowsGraphics::Level111,
            d3d12: Some(WindowsD3D12::Created),
        })
    );
    for other in [
        Boot::Disk,
        Boot::WindowsDiagnostics,
        Boot::DataIso,
        Boot::InstallerOnce,
    ] {
        assert!(read(other, live).is_err());
    }
    for invalid in [
        "{\"state\":\"running\",\"data_iso_attached\":true}\n",
        "{\"state\":\"running\",\"windows_diagnostics_iso\":true}\n",
        "{\"state\":\"installing\",\"data_iso_attached\":true,\"windows_diagnostics_iso\":true}\n",
        "{\"state\":\"running\",\"installer_once\":true,\"data_iso_attached\":true,\"windows_diagnostics_iso\":true}\n",
    ] {
        assert!(read(boot, invalid).is_err());
    }
    for state in ["starting", "failed", "stopped"] {
        assert!(read(boot, &live.replace("running", state)).is_err());
        assert!(
            read(boot, &format!("{{\"state\":\"{state}\"}}\n"))
                .unwrap()
                .is_some()
        );
    }
}

#[test]
fn windows_report_requires_explicit_arm_disk_boot_and_lasts_one_session() {
    use WindowsGraphics::*;
    let (_root, index, draft, limits) = fixture();
    let mut entry = library::create(&index, draft, &limits, prepare).unwrap();
    let helper = Helper(index.clone());
    let before = fs::read(&index).unwrap();
    for (provider, arch) in [
        (Provider::Linux, "arm64"),
        (Provider::MacOS, "arm64"),
        (Provider::WindowsTcg, "x86_64"),
        (Provider::WindowsHvf, "x86_64"),
    ] {
        entry.spec.provider = provider;
        entry.spec.arch = arch.into();
        assert!(
            helper
                .run_command(&entry, Boot::WindowsDiagnostics, &limits, None)
                .is_err()
        );
    }
    entry.spec.arch = "arm64".into();
    let cmd = helper
        .run_command(&entry, Boot::WindowsDiagnostics, &limits, None)
        .unwrap();
    assert!(
        cmd.get_args()
            .skip(3)
            .eq(["--windows-hvf", "--windows-diagnostics"].map(std::ffi::OsStr::new))
    );
    assert_eq!(fs::read(index).unwrap(), before);
    let read = |boot, arch: &str, payload: &str| {
        let line = format!("{{\"state\":\"running\",\"windows_graphics\":{payload}}}\n");
        let e = worker::read_event(&mut line.as_bytes(), boot, arch, false)
            .unwrap()
            .unwrap();
        assert_eq!(e.state, State::Running);
        assert!(e.viewer.is_none() && e.guest_catalog.is_none());
        e.windows_graphics
    };
    for boot in [Boot::Disk, Boot::Installer, Boot::GuestTools, Boot::Viewer] {
        assert!(read(boot, "arm64", "\"11_1\"").is_none());
    }
    let boot = Boot::WindowsDiagnostics;
    assert!(read(boot, "x86_64", "\"11_1\"").is_none());
    let legacy = WindowsReport {
        d3d11: Level111,
        d3d12: None,
    };
    let combined = WindowsReport {
        d3d12: Some(WindowsD3D12::Created),
        ..legacy
    };
    let new_payload = r#""11_1","windows_d3d12":"created""#;
    assert_eq!(read(boot, "arm64", new_payload), Some(combined));
    assert_eq!(read(boot, "arm64", "\"11_1\""), Some(legacy));
    assert!(read(Boot::Disk, "arm64", new_payload).is_none());
    assert!(read(boot, "x86_64", new_payload).is_none());
    for value in [
        r#""spoof""#,
        r#""11_0","windows_graphics":"11_1""#,
        r#"{"path":"private"}"#,
    ] {
        let report = read(
            boot,
            "arm64",
            &format!(r#"{value},"windows_d3d12":"created""#),
        )
        .unwrap();
        assert_eq!(
            report,
            WindowsReport {
                d3d11: Unavailable,
                d3d12: None
            }
        );
    }
    for value in [
        r#""11_1""#,
        r#""created","windows_d3d12":"failed""#,
        r#"{"path":"private"}"#,
    ] {
        let payload = format!(r#""11_1","windows_d3d12":{value}"#);
        assert_eq!(read(boot, "arm64", &payload), Some(legacy));
    }
    for (name, result) in [
        ("missing_runtime", WindowsD3D12::MissingRuntime),
        ("untested", WindowsD3D12::Untested),
        ("failed", WindowsD3D12::Failed),
        ("created", WindowsD3D12::Created),
        ("no_candidate", WindowsD3D12::NoCandidate),
    ] {
        let payload = format!(r#""untested","windows_d3d12":"{name}""#);
        let report = read(boot, "arm64", &payload).unwrap();
        assert_eq!(report.d3d12, Some(result));
        assert_eq!(report.summary()["d3d12"], name);
    }
    assert_eq!(
        legacy.summary(),
        serde_json::json!({"source": "guest", "d3d11": "11_1"})
    );
    let mut current = Some(WindowsReport::WAITING);
    WindowsReport::update(&mut current, State::Running, Some(combined));
    WindowsReport::update(&mut current, State::Paused, Some(legacy));
    assert_eq!(current, Some(combined));
    WindowsReport::update(&mut current, State::Stopped, None);
    WindowsReport::update(&mut current, State::Running, Some(legacy));
    assert_eq!(current, None);
}

fn viewer_event(fields: &str) -> worker::Event {
    let line = format!(r#"{{"state":"running","console":true,{fields}}}"#) + "\n";
    let event = worker::read_event(&mut line.as_bytes(), Boot::Viewer, "arm64", false)
        .unwrap()
        .unwrap();
    assert_eq!(event.state, State::Running);
    assert!(event.console);
    assert!(event.guest_catalog.is_none());
    event
}

const OFFER: &str =
    r#""viewer_phase":"offered","viewer_round":37,"viewer_offer":"0123456789ABCDEF""#;
const CHOICES: &str = r#""viewer_choices":["First-1","Second.app"]"#;

fn viewer_entry() -> Entry {
    serde_json::from_value(serde_json::json!({
        "spec":{"version":1,"id":ProfileId::new().unwrap(),"name":"Linux","arch":"arm64",
                "cpus":2,"memory_mib":2048,"disk_gib":1,"installer":"/private/installer.iso"},
        "bundle":"/private/testing.cwvm","seal":"unused","owned_inodes":null
    }))
    .unwrap()
}

#[test]
fn viewer_requires_a_supported_boot_and_a_complete_running_event() {
    let mut probe = serde_json::json!({"arch":"arm64","min_cpus":1,"max_cpus":8,
        "min_memory_mib":512,"max_memory_mib":8192});
    let limits: Limits = serde_json::from_value(probe.clone()).unwrap();
    assert!(
        !limits.surface_viewer
            && !limits.bridge_media
            && !limits.viewer_choices
            && !limits.viewer_clipboard
    );
    probe["surface_viewer"] = true.into();
    assert!(
        serde_json::from_value::<Limits>(probe)
            .unwrap()
            .surface_viewer
    );
    let mut owner = Owner {
        helper: Helper(PathBuf::new()),
        index: PathBuf::new(),
        sender: mpsc::sync_channel(1).0,
        sessions: HashMap::new(),
        installer_failure: None,
        serial: 0,
        preview: None,
        view: View {
            limits: Some(limits),
            ..View::default()
        },
    };
    fn no_progress(_: View) {
        panic!("unexpected app preparation")
    }
    assert!(
        owner
            .action(Request::Start(viewer_entry(), Boot::Viewer), no_progress)
            .unwrap_err()
            .to_string()
            .contains("Window reception is unavailable")
    );
    assert_eq!(
        owner
            .action(
                Request::Start(viewer_entry(), Boot::ViewerClipboard),
                no_progress
            )
            .unwrap_err()
            .to_string(),
        viewer::NO_CLIPBOARD
    );
    assert!(viewer::Viewer::initial(Boot::ViewerClipboard, false).is_none());
    let audio = Boot::ViewerAudio { clipboard: false };
    assert!(!owner.view.limits.as_ref().unwrap().viewer_playback);
    assert!(viewer::Viewer::initial(audio, false).is_none());
    assert_eq!(
        owner
            .action(Request::Start(viewer_entry(), audio), no_progress)
            .unwrap_err()
            .to_string(),
        viewer::NO_PLAYBACK
    );
    assert_eq!(owner.serial, 0);
    for boot in [Boot::Disk, Boot::Installer, Boot::GuestTools] {
        let line = format!("{{\"state\":\"running\",{OFFER}}}\n");
        let event = worker::read_event(&mut line.as_bytes(), boot, "arm64", false)
            .unwrap()
            .unwrap();
        assert!(event.viewer.is_none());
        assert!(viewer::Viewer::initial(boot, false).is_none());
    }
    for state in [
        r#""state":"paused""#,
        r#""state":"stopping""#,
        r#""state":"failed""#,
        r#""state":"running","shutdown_requested":true"#,
    ] {
        let line = format!("{{{state},{OFFER}}}\n");
        let event = worker::read_event(&mut line.as_bytes(), Boot::Viewer, "arm64", false)
            .unwrap()
            .unwrap();
        assert!(event.viewer.is_none());
    }
    let waiting =
        viewer_event(r#""viewer_phase":"waiting","viewer_round":37,"message":"Could not pause""#);
    assert!(waiting.viewer.is_some());
    assert_eq!(waiting.message.as_deref(), Some("Could not pause"));
    for fields in [
        OFFER,
        r#""viewer_phase":"released","viewer_round":37"#,
        r#""viewer_phase":"waiting","viewer_round":38"#,
        r#""console_hint":"ready""#,
    ] {
        let event = viewer_event(&format!(
            r#"{fields},"viewer_notice":true,"message":"Viewer exited""#
        ));
        assert!(event.message.is_none());
    }
    let mut failed = br#"{"state":"failed","viewer_notice":true,"message":"Boot failure"}
"#
    .as_slice();
    let event = worker::read_event(&mut failed, Boot::Viewer, "arm64", false)
        .unwrap()
        .unwrap();
    assert_eq!(event.message.as_deref(), Some("Boot failure"));
}

#[test]
fn viewer_release_does_not_erase_the_failure_that_preceded_it() {
    let mut failed =
        viewer_event(r#""viewer_phase":"draining","viewer_round":1,"message":"Viewer failed""#);
    let mut release = viewer_event(
        r#""viewer_phase":"released","viewer_round":1,"message":"Released","viewer_notice":true"#,
    );
    let mut ready = viewer_event(r#""viewer_phase":"waiting","viewer_round":2"#);
    let issue = release.issue(failed.issue(None));
    assert_eq!(issue.as_deref(), Some("Viewer failed"));
    assert!(ready.issue(issue).is_none());
}

#[test]
fn malformed_viewer_fields_revoke_only_the_offer() {
    for fields in [
        r#""message":"No fields""#,
        r#""viewer_phase":"waiting""#,
        r#""viewer_round":37"#,
        r#""viewer_phase":"offered","viewer_round":37"#,
        r#""viewer_phase":"waiting","viewer_round":37,"viewer_offer":null"#,
        r#""viewer_phase":"released","viewer_round":37,"viewer_offer":"0123456789ABCDEF""#,
        r#""viewer_phase":"offered","viewer_round":37,"viewer_offer":12"#,
        r#""viewer_phase":"WAITING","viewer_round":37"#,
        r#""viewer_phase":{"waiting":null},"viewer_round":37"#,
        r#""viewer_phase":"waiting","viewer_round":37,"viewer_round":37"#,
        r#""viewer_phase":"waiting","viewer_phase":"released","viewer_round":37"#,
        &format!(r#"{OFFER},"viewer_offer":"0123456789ABCDEF""#),
    ] {
        assert!(viewer_event(fields).viewer.is_none(), "{fields}");
    }
    for bad in [
        "0",
        "-1",
        "37.0",
        "1e2",
        "null",
        "false",
        r#""37""#,
        "18446744073709551616",
    ] {
        assert!(
            viewer_event(&OFFER.replace("37", bad)).viewer.is_none(),
            "{bad}"
        );
    }
    for bad in [
        "",
        "0123456789ABCDE",
        "0123456789ABCDEFF",
        "0123456789abcdef",
        "0123456789ABCDEG",
        "0123456789ABCDE ",
        r#"0123456789ABCDE\n"#,
    ] {
        assert!(
            viewer_event(&OFFER.replace("0123456789ABCDEF", bad))
                .viewer
                .is_none(),
            "{bad}"
        );
    }
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    viewer.update(viewer_event(OFFER).viewer);
    let expired = viewer.snapshot().unwrap();
    viewer.update(viewer_event(r#""viewer_phase":false"#).viewer);
    assert!(viewer.snapshot().is_none());
    viewer.update(viewer_event(OFFER).viewer);
    assert!(
        viewer
            .send(&expired, ViewerAction::Accept, |_| panic!("expired"))
            .is_err()
    );
}

#[test]
fn viewer_choices_require_a_capable_viewer_and_strict_offered_basenames() {
    let mut probe = probe_limits();
    probe["surface_viewer"] = true.into();
    probe["viewer_clipboard"] = true.into();
    probe["viewer_playback"] = true.into();
    probe["bridge_media"] = true.into();
    assert!(!Limits::from_probe(probe.clone()).unwrap().viewer_clipboard);
    probe["bridge_media"] = false.into();
    probe["viewer_choices"] = true.into();
    let missing_media = Limits::from_probe(probe.clone()).unwrap();
    assert!(!missing_media.viewer_choices && !missing_media.viewer_clipboard);
    assert!(!missing_media.viewer_playback);
    probe["bridge_media"] = true.into();
    let caps = Limits::from_probe(probe.clone()).unwrap();
    assert_eq!(caps.viewer_choices, caps.arch == "arm64");
    assert_eq!(caps.viewer_clipboard, caps.viewer_choices);
    assert_eq!(caps.viewer_playback, caps.viewer_choices);
    probe["viewer_clipboard"] = serde_json::Value::Null;
    assert!(Limits::from_probe(probe.clone()).is_err());
    probe["viewer_clipboard"] = false.into();
    probe["viewer_choices"] = serde_json::Value::Null;
    assert!(Limits::from_probe(probe).is_err());

    let fields = format!(r#"{OFFER},{CHOICES}"#);
    let mut legacy = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    assert!(!legacy.refresh_choices(true));
    legacy.update(viewer_event(&fields).viewer);
    assert!(legacy.snapshot().is_none());
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, true).unwrap();
    viewer.update(viewer_event(OFFER).viewer);
    let plain = viewer.snapshot().unwrap();
    assert!(
        viewer
            .send(&plain, ViewerAction::Pick(0), |_| panic!("legacy"))
            .is_err()
    );
    for bad in [
        "null",
        "true",
        "[]",
        "{}",
        r#""App""#,
        r#"[null]"#,
        r#"["a",1]"#,
        r#"[""]"#,
        r#"[".hidden"]"#,
        r#"["_app"]"#,
        r#"["-a"]"#,
        r#"["+a"]"#,
        r#"["a/b"]"#,
        r#"["a\\b"]"#,
        r#"["a b"]"#,
        r#"["a\n"]"#,
        r#"["a\u0000"]"#,
        r#"["aé"]"#,
        r#"["One","Two","oNE"]"#,
        r#"["1","2","3","4","5","6","7","8","9"]"#,
        &format!(r#"["{}"]"#, "a".repeat(49)),
    ] {
        assert!(
            viewer_event(&format!(r#"{OFFER},"viewer_choices":{bad}"#))
                .viewer
                .is_none()
        );
    }
    assert!(
        viewer_event(&format!("{fields},{CHOICES}"))
            .viewer
            .is_none()
    );
    for phase in ["waiting", "accepted", "draining", "released"] {
        let other = format!(r#""viewer_phase":"{phase}","viewer_round":37,{CHOICES}"#);
        assert!(viewer_event(&other).viewer.is_none());
    }
    let single = format!(r#"{OFFER},"viewer_choices":["{}"]"#, "A".repeat(48));
    viewer = viewer::Viewer::initial(Boot::Viewer, true).unwrap();
    viewer.update(viewer_event(&single).viewer);
    let token = viewer.snapshot().unwrap();
    viewer
        .send(&token, ViewerAction::Pick(0), |cmd| {
            assert_eq!(cmd, "viewer-pick 0123456789ABCDEF 0");
            Ok(())
        })
        .unwrap();
    let eight = format!(r#"{OFFER},"viewer_choices":["0._+-","1","2","3","4","5","6","7"]"#);
    viewer = viewer::Viewer::initial(Boot::Viewer, true).unwrap();
    viewer.update(viewer_event(&eight).viewer);
    let token = viewer.snapshot().unwrap();
    assert!(
        viewer
            .send(&token, ViewerAction::Pick(8), |_| panic!("overflow"))
            .is_err()
    );
    viewer
        .send(&token, ViewerAction::Pick(7), |cmd| {
            assert_eq!(cmd, "viewer-pick 0123456789ABCDEF 7");
            Ok(())
        })
        .unwrap();
}

#[test]
fn viewer_pick_binds_ticket_and_order_and_retries_only_after_explicit_rejection() {
    use ViewerAction::*;
    let offer = format!("{OFFER},{CHOICES}");
    let reordered = format!(r#"{OFFER},"viewer_choices":["Second.app","First-1"]"#);
    let replaced = offer.replace("ABCDEF", "000001");
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, true).unwrap();
    viewer.update(viewer_event(&offer).viewer);
    let revoked = viewer.snapshot().unwrap();
    assert!(!viewer.refresh_choices(false));
    assert!(viewer.snapshot().is_none());
    viewer.update(viewer_event(&offer).viewer);
    assert!(viewer.snapshot().is_none());
    assert!(viewer.refresh_choices(true));
    assert!(!viewer.refresh_choices(true));
    assert!(viewer.snapshot().is_none());
    viewer.update(viewer_event(&offer).viewer);
    assert!(
        viewer
            .send(&revoked, Pick(0), |_| panic!("revoked capability"))
            .is_err()
    );
    let old = viewer.snapshot().unwrap();
    for changed in [reordered.as_str(), OFFER] {
        viewer.update(viewer_event(changed).viewer);
        assert!(viewer.snapshot().is_none());
    }
    viewer.update(viewer_event(&offer).viewer);
    assert!(viewer.send(&old, Pick(0), |_| panic!("revoked")).is_err());
    let old = viewer.snapshot().unwrap();
    viewer.update(viewer_event(&replaced).viewer);
    assert!(viewer.send(&old, Pick(0), |_| panic!("replaced")).is_err());

    for (action, command) in [
        (Pick(1), "viewer-pick 0123456789ABCDEF 1"),
        (Skip, "viewer-skip 0123456789ABCDEF"),
    ] {
        let mut viewer = viewer::Viewer::initial(Boot::Viewer, true).unwrap();
        viewer.update(viewer_event(&offer).viewer);
        let first = viewer.snapshot().unwrap();
        viewer.update(viewer_event(&offer).viewer);
        for invalid in [Accept, Pick(2), Pick(255), Rearm] {
            assert!(
                viewer
                    .send(&first, invalid, |_| panic!("invalid action"))
                    .is_err()
            );
        }
        viewer
            .send(&first, action, |cmd| {
                assert_eq!(cmd, command);
                Ok(())
            })
            .unwrap();
        viewer.update(None);
        viewer.update(viewer_event(&offer).viewer);
        for stale in [replaced.as_str(), reordered.as_str(), OFFER] {
            viewer.update(viewer_event(&format!(r#"{stale},"viewer_retry_round":37"#)).viewer);
            assert!(viewer.snapshot().is_none());
        }
        viewer.update(viewer_event(&format!(r#"{offer},"viewer_retry_round":37"#)).viewer);
        let fresh = viewer.snapshot().unwrap();
        viewer.update(viewer_event(&offer).viewer);
        assert!(
            viewer
                .send(&first, action, |_| panic!("stale click"))
                .is_err()
        );
        viewer.send(&fresh, action, |_| Ok(())).unwrap();
        assert!(
            viewer
                .send(&fresh, action, |_| panic!("double click"))
                .is_err()
        );
    }
}

#[test]
fn viewer_commands_are_single_use_and_rearm_only_the_next_round() {
    use ViewerAction::*;
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    let offer = || viewer_event(OFFER).viewer;
    let released = || viewer_event(r#""viewer_phase":"released","viewer_round":37"#).viewer;
    let next = || viewer_event(&OFFER.replace("37", "38")).viewer;
    viewer.update(offer());
    let old = viewer.snapshot().unwrap();
    viewer.update(viewer_event(&OFFER.replace("ABCDEF", "000001")).viewer);
    assert!(viewer.send(&old, Accept, |_| panic!("replaced")).is_err());
    viewer.update(offer());
    let first = viewer.snapshot().unwrap();
    viewer.update(offer());
    assert!(
        viewer
            .send(&first, Rearm, |_| panic!("not released"))
            .is_err()
    );
    assert!(
        viewer
            .send(&first, Accept, |_| Err(io::ErrorKind::WouldBlock.into()))
            .is_err()
    );
    viewer
        .send(&first, Accept, |cmd| {
            assert_eq!(cmd, "viewer-start 0123456789ABCDEF");
            Ok(())
        })
        .unwrap();
    assert!(viewer.snapshot().is_none());
    viewer.update(None);
    viewer.update(offer());
    viewer.update(next());
    assert!(viewer.snapshot().is_none());
    for action in [Accept, Skip] {
        assert!(
            viewer
                .send(&first, action, |_| panic!("already sent"))
                .is_err()
        );
    }
    for phase in ["accepted", "draining"] {
        viewer
            .update(viewer_event(&format!(r#""viewer_phase":"{phase}","viewer_round":37"#)).viewer);
        let pending = viewer.snapshot().unwrap();
        for action in [Accept, Skip, Rearm] {
            assert!(
                viewer
                    .send(&pending, action, |_| panic!("not actionable"))
                    .is_err()
            );
        }
    }
    viewer.update(released());
    let release = viewer.snapshot().unwrap();
    viewer.update(offer());
    assert!(viewer.send(&release, Skip, |_| panic!("released")).is_err());
    viewer
        .send(&release, Rearm, |cmd| {
            assert_eq!(cmd, "viewer-rearm 37");
            Ok(())
        })
        .unwrap();
    viewer.update(released());
    viewer.update(offer());
    viewer.update(viewer_event(&OFFER.replace("37", "39")).viewer);
    assert!(viewer.snapshot().is_none());
    assert!(viewer.send(&release, Rearm, |_| panic!("rearmed")).is_err());
    viewer.update(next());
    let second = viewer.snapshot().unwrap();
    assert!(
        viewer
            .send(&first, Skip, |_| panic!("previous round"))
            .is_err()
    );
    viewer
        .send(&second, Skip, |cmd| {
            assert_eq!(cmd, "viewer-skip 0123456789ABCDEF");
            Ok(())
        })
        .unwrap();
    viewer.update(next());
    assert!(viewer.snapshot().is_none());
}

#[test]
fn viewer_resume_retries_only_the_declined_action_and_requires_another_click() {
    use ViewerAction::*;
    let retry = format!(r#"{OFFER},"viewer_retry_round":37"#);
    for action in [Accept, Skip] {
        let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
        viewer.update(viewer_event(OFFER).viewer);
        let old = viewer.snapshot().unwrap();
        viewer.send(&old, action, |_| Ok(())).unwrap();
        viewer.update(None); // paused
        for stale in [
            OFFER.to_owned(),
            retry.replace("37", "38"),
            r#""viewer_phase":"released","viewer_round":37,"viewer_retry_round":37"#.into(),
        ] {
            viewer.update(viewer_event(&stale).viewer);
            assert!(viewer.snapshot().is_none());
        }
        viewer.update(viewer_event(&retry).viewer);
        let fresh = viewer.snapshot().unwrap();
        viewer.update(viewer_event(OFFER).viewer);
        assert!(
            viewer
                .send(&old, action, |_| panic!("old request"))
                .is_err()
        );
        viewer.send(&fresh, action, |_| Ok(())).unwrap();
        viewer.update(viewer_event(r#""viewer_phase":"draining","viewer_round":37"#).viewer);
        viewer.update(viewer_event(&retry).viewer);
        assert!(
            viewer
                .send(&fresh, action, |_| panic!("already draining"))
                .is_err()
        );
        assert!(viewer.snapshot().is_some());
    }
}

#[test]
fn viewer_only_retries_an_explicitly_rejected_pending_rearm_with_a_fresh_snapshot() {
    use ViewerAction::Rearm;
    const RELEASED: &str = r#""viewer_phase":"released","viewer_round":37"#;
    const REJECTED: &str = r#""viewer_phase":"released","viewer_round":37,"viewer_retry_round":37"#;
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    viewer.update(viewer_event(REJECTED).viewer);
    assert!(viewer.snapshot().is_none());
    viewer.update(viewer_event(RELEASED).viewer);
    let old = viewer.snapshot().unwrap();
    viewer.send(&old, Rearm, |_| Ok(())).unwrap();
    for fields in [
        RELEASED,
        r#""viewer_phase":"released","viewer_round":37,"viewer_retry_round":36"#,
        r#""viewer_phase":"released","viewer_round":36,"viewer_retry_round":36"#,
        r#""viewer_phase":"released","viewer_round":38,"viewer_retry_round":38"#,
        r#""viewer_phase":"waiting","viewer_round":37,"viewer_retry_round":37"#,
        r#""viewer_phase":"released","viewer_round":37,"viewer_retry_round":"37""#,
        r#""viewer_phase":"released","viewer_round":37,"viewer_retry_round":null"#,
        RELEASED,
    ] {
        viewer.update(viewer_event(fields).viewer);
        assert!(viewer.snapshot().is_none(), "{fields}");
    }
    let rejection = viewer_event(&format!(r#"{REJECTED},"message":"Could not reset""#));
    assert_eq!(rejection.message.as_deref(), Some("Could not reset"));
    viewer.update(rejection.viewer);
    let retry = viewer.snapshot().unwrap();
    viewer.update(viewer_event(RELEASED).viewer);
    assert!(viewer.send(&old, Rearm, |_| panic!("stale retry")).is_err());
    viewer
        .send(&retry, Rearm, |cmd| {
            assert_eq!(cmd, "viewer-rearm 37");
            Ok(())
        })
        .unwrap();
    viewer.update(viewer_event(RELEASED).viewer);
    assert!(viewer.snapshot().is_none());
    viewer.update(viewer_event(&OFFER.replace("37", "38")).viewer);
    let next = viewer.snapshot().unwrap();
    viewer.update(viewer_event(REJECTED).viewer);
    assert!(viewer.send(&retry, Rearm, |_| panic!("old round")).is_err());
    viewer
        .send(&next, ViewerAction::Accept, |_| Ok(()))
        .unwrap();
}

#[test]
fn viewer_counters_never_grant_access_or_replace_a_valid_rearm() {
    const LIVE: &str = "[1,0,10,4,6,120,100,110,7,4,2,3,15,40,90]";
    let report = |phase: &str, counters: &str| {
        viewer_event(&format!(
            r#""viewer_phase":"{phase}","viewer_round":2,"viewer_counters":{counters}"#
        ))
        .viewer
    };
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    viewer.update(report("accepted", LIVE));
    let data = viewer
        .counters()
        .unwrap()
        .summary(ViewerPhase::Accepted)
        .unwrap();
    assert_eq!(data["seat_ack_rtt_us"]["p95"], 40);
    assert_eq!(data["input_lane"]["rejected"], 2);
    assert_eq!(data["metal_staging_bytes"], 120);
    assert_eq!(data["final"], false);
    viewer.update(report("released", LIVE));
    let token = viewer.snapshot().unwrap();
    assert!(
        viewer
            .counters()
            .unwrap()
            .summary(ViewerPhase::Released)
            .is_none()
    );
    for invalid in [
        "null",
        "[1]",
        r#"{"title":"private"}"#,
        "[1,1,1,1,1,4,1,2,0,0,0,0,0,0,0]",
        "[1,1,1,0,1,4,1,2,1,2,0,1,1,1,1]",
        "[1,1,1,0,1,4,1,2,1,1,0,2,1,1,1]",
        "[1,1,1,0,1,4,1,2,1,1,0,1,9,2,3]",
    ] {
        viewer.update(report("released", invalid));
        assert!(
            viewer
                .counters()
                .and_then(|c| c.summary(ViewerPhase::Released))
                .is_none()
        );
        assert!(Arc::ptr_eq(&token, &viewer.snapshot().unwrap()));
    }
    viewer.update(report("released", "[1,1,1,0,1,4,1,2,0,0,0,0,0,0,0]"));
    let data = viewer
        .counters()
        .unwrap()
        .summary(ViewerPhase::Released)
        .unwrap();
    assert_eq!(data["final"], true);
    assert!(data["seat_ack_rtt_us"].is_null());
    viewer
        .send(&token, ViewerAction::Rearm, |_| Ok(()))
        .unwrap();
    assert!(viewer.counters().is_none());
    viewer.update(report("released", LIVE));
    assert!(viewer.counters().is_none());
}

#[test]
fn viewer_rows_bind_requests_to_the_session_and_keep_offers_out_of_mcp() {
    use ViewerAction::*;
    let mut viewer = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    let event = viewer_event(OFFER);
    assert!(!format!("{event:?}").contains("0123456789ABCDEF"));
    viewer.update(event.viewer);
    let mut view = View {
        rows: vec![Row {
            entry: viewer_entry(),
            state: State::Running,
            issue: None,
            busy: false,
            owned: true,
            allocated: Some(1024),
            can_install: true,
            saved_installer_failed: false,
            installer: false,
            data_iso_attached: false,
            install_percent: None,
            console: true,
            shutdown_requested: false,
            guest_catalog: None,
            windows_graphics: None,
            viewer: viewer.snapshot(),
            viewer_counters: viewer.counters(),
            viewer_clipboard: viewer.clipboard,
            viewer_playback: viewer.playback,
            generation: Some(41),
        }],
        limits: Some(Limits {
            arch: "arm64".into(),
            surface_viewer: true,
            ..Limits::default()
        }),
        ..View::default()
    };
    let row = &view.rows[0];
    assert_eq!(row.viewer_phase(), Some(ViewerPhase::Offered));
    assert!(!row.viewer_clipboard());
    assert!(!row.viewer_playback());
    assert!(row.viewer_choices().is_none() && row.viewer_request(Pick(0)).is_none());
    assert!(row.viewer_request(Skip).is_some());
    assert!(row.viewer_request(Rearm).is_none());
    let request = row.viewer_request(Accept).unwrap();
    assert!(!format!("{request:?} {row:?}").contains("0123456789ABCDEF"));
    let Request::Viewer(id, 41, token, Accept) = request else {
        panic!("wrong session")
    };
    assert_eq!(id, row.entry.spec.id);
    let mut restarted = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    restarted.update(viewer_event(OFFER).viewer);
    assert!(
        restarted
            .send(&token, Accept, |_| panic!("old boot"))
            .is_err()
    );
    let data = view.summary(true);
    assert_eq!(data["limits"]["surface_viewer"], true);
    assert_eq!(data["machines"][0]["viewer_phase"], "offered");
    assert!(data["machines"][0].get("viewer_choice_count").is_none());
    assert_eq!(data["attention_required"], false);
    assert!(!view.summary(false).to_string().contains("viewer_phase"));
    let text = data.to_string();
    for omitted in [
        "viewer_round",
        "viewer_offer",
        "0123456789ABCDEF",
        "/private/",
        &id.to_string(),
    ] {
        assert!(!text.contains(omitted));
    }
    let limits = view.limits.as_mut().unwrap();
    limits.bridge_media = true;
    limits.viewer_choices = true;
    limits.viewer_clipboard = true;
    assert!(!view.rows[0].viewer_clipboard()); // Probing does not change the current boot.
    limits.viewer_playback = true;
    assert!(!view.rows[0].viewer_playback());
    let combined = Boot::ViewerAudio { clipboard: true };
    let mut picker = viewer::Viewer::initial(combined, true).unwrap();
    let line = format!("{{\"state\":\"running\",{OFFER},{CHOICES}}}\n");
    let event = worker::read_event(&mut line.as_bytes(), combined, "arm64", false)
        .unwrap()
        .unwrap();
    let debug = format!("{event:?}");
    picker.update(event.viewer);
    view.rows[0].viewer = picker.snapshot();
    view.rows[0].viewer_clipboard = picker.clipboard;
    view.rows[0].viewer_playback = picker.playback;
    let row = &view.rows[0];
    assert!(row.viewer_clipboard());
    assert_eq!(row.viewer_choices().unwrap(), ["First-1", "Second.app"]);
    assert!(row.viewer_request(Accept).is_none() && row.viewer_request(Pick(2)).is_none());
    assert!(row.viewer_request(Skip).is_some());
    let request = row.viewer_request(Pick(1)).unwrap();
    let data = view.summary(true);
    assert_eq!(data["limits"]["viewer_choices"], true);
    assert_eq!(data["limits"]["viewer_clipboard"], true);
    assert_eq!(data["machines"][0]["viewer_clipboard_available"], false);
    assert_eq!(data["machines"][0]["viewer_playback_requested"], true);
    assert_eq!(data["machines"][0]["viewer_playback_available"], false);
    assert!(data["machines"][0].get("viewer_clipboard").is_none());
    assert_eq!(data["machines"][0]["viewer_choice_count"], 2);
    let redacted = format!("{debug} {row:?} {request:?} {data} {}", view.summary(false));
    for private in ["First-1", "Second.app", "0123456789ABCDEF", "viewer-pick"] {
        assert!(!redacted.contains(private));
    }
    assert!(
        !view
            .summary(false)
            .to_string()
            .contains("viewer_choice_count")
    );
    let Request::Viewer(owner, 41, token, Pick(1)) = request else {
        panic!("wrong choice")
    };
    assert_eq!(owner, id);
    assert!(
        restarted
            .send(&token, Pick(1), |_| panic!("wrong session"))
            .is_err()
    );
    let row = &mut view.rows[0];
    row.state = State::Paused;
    assert!(row.viewer_clipboard()); // Still opted in for this boot, not an input permission.
    assert!(row.viewer_choices().is_none() && row.viewer_request(Pick(0)).is_none());
    assert!(row.viewer_request(Accept).is_none());
    row.state = State::Running;
    row.shutdown_requested = true;
    assert!(row.viewer_choices().is_none());
    assert!(row.viewer_phase().is_none());
    row.shutdown_requested = false;
    let sample = r#"[1,1,10,4,6,120,100,110,7,4,2,3,15,40,90]"#;
    let status =
        format!(r#""viewer_phase":"released","viewer_round":37,"viewer_counters":{sample}"#);
    viewer.update(viewer_event(&status).viewer);
    row.viewer = viewer.snapshot();
    row.viewer_counters = viewer.counters();
    assert_eq!(row.viewer_phase(), Some(ViewerPhase::Released));
    assert!(row.viewer_choices().is_none());
    assert!(row.viewer_request(Rearm).is_some());
    assert!(row.viewer_request(Skip).is_none());
    let data = view.summary(true);
    let metrics = &data["machines"][0]["viewer_metrics"];
    assert_eq!(metrics["seat_ack_rtt_us"]["samples"], 3);
    assert_eq!(metrics["graphics_rx_bytes"], 110);
    assert!(!data.to_string().contains("viewer_counters"));
    assert!(!view.summary(false).to_string().contains("viewer_metrics"));
    let row = &mut view.rows[0];
    restarted = viewer::Viewer::initial(Boot::Viewer, false).unwrap();
    restarted.update(
        viewer_event(r#""viewer_phase":"released","viewer_round":18446744073709551615"#).viewer,
    );
    row.viewer = restarted.snapshot();
    assert_eq!(row.viewer_phase(), Some(ViewerPhase::Released));
    assert!(row.viewer_request(Rearm).is_none());
    row.generation = None;
    assert!(row.viewer_phase().is_none());
    assert!(!row.viewer_clipboard());
    assert!(!row.viewer_playback());
    row.state = State::Stopped;
    assert!(matches!(
        row.shortcut(true),
        Some(Request::Start(_, Boot::Disk))
    ));
    assert_eq!(
        view.summary(true)["machines"][0]["viewer_clipboard_available"],
        true
    );
    assert_eq!(
        view.summary(true)["machines"][0]["viewer_playback_available"],
        true
    );
    view.working = true;
    assert!(!view.viewer_clipboard_available(&view.rows[0]));
    view.working = false;
    view.limits.as_mut().unwrap().viewer_clipboard = false;
    assert!(!view.viewer_clipboard_available(&view.rows[0]));
    assert!(
        view.summary(true)["machines"][0]
            .get("viewer_phase")
            .is_none()
    );
    assert!(
        view.summary(true)["machines"][0]
            .get("viewer_metrics")
            .is_none()
    );
}

fn catalog_event(payload: &str, arch: Option<&str>) -> worker::Event {
    let line = format!("{{\"state\":\"running\",\"console\":true,\"guest_catalog\":{payload}}}\n");
    let boot = if arch.is_some() {
        Boot::GuestTools
    } else {
        Boot::Disk
    };
    let event = worker::read_event(&mut line.as_bytes(), boot, arch.unwrap_or("arm64"), false)
        .unwrap()
        .unwrap();
    assert_eq!(event.state, State::Running);
    assert!(event.console);
    event
}

#[test]
fn guest_catalog_rejects_wrong_sources_and_bad_data_without_losing_vm_events() {
    use serde_json::json;
    let ready =
        |names| json!({"phase":"ready","arch":"arm64","names":names,"truncated":false}).to_string();
    let valid = ready(vec!["文".repeat(32); 64]);
    assert!(matches!(catalog_event(&valid, Some("arm64")).guest_catalog,
        Some(GuestCatalog::Ready { names, .. }) if names.len() == 64));
    assert!(catalog_event(&valid, None).guest_catalog.is_none());
    assert!(
        catalog_event(&valid, Some("x86_64"))
            .guest_catalog
            .is_none()
    );
    let amd = valid.replace("arm64", "amd64");
    assert!(catalog_event(&amd, Some("arm64")).guest_catalog.is_none());
    assert!(catalog_event(&amd, Some("x86_64")).guest_catalog.is_some());
    for bad in [
        "null",
        "false",
        "42",
        "[]",
        "{}",
        r#"{"phase":"unknown"}"#,
        r#"["waiting"]"#,
        r#"["ready","arm64",["App"],true]"#,
        r#"{"phase":"waiting","id":1}"#,
        r#"{"phase":"failed","message":"detail"}"#,
        r#"{"phase":"waiting","phase":"failed"}"#,
        r#"{"phase":"waiting"},"guest_catalog":{"phase":"waiting"}"#,
        r#"{"phase":"ready","arch":"x86_64","names":[],"truncated":false}"#,
        r#"{"phase":"ready","arch":"arm64","names":[null],"truncated":false}"#,
        r#"{"phase":"ready","arch":"arm64","names":[],"truncated":0}"#,
        r#"{"phase":"ready","arch":"arm64","names":[]}"#,
        r#"{"phase":"ready","arch":"arm64","names":[],"names":["App"],"truncated":true}"#,
        r#"{"phase":"ready","arch":"arm64","names":[],"truncated":true,"exec":"hidden"}"#,
        &ready(vec!["App".into(); 65]),
    ] {
        assert!(
            catalog_event(bad, Some("arm64")).guest_catalog.is_none(),
            "{bad}"
        );
    }
    for name in [
        "",
        " ",
        " App",
        "App ",
        "-App",
        "App -flag",
        "..",
        "A..B",
        "/tmp/app",
        "App\nname",
        "App\u{202e}name",
        "App;run",
        "\u{301}",
        "_&()",
        "A\u{200b}B",
        "A💻",
        "App²",
        &format!("{}x", "文".repeat(32)),
    ] {
        assert!(
            catalog_event(&ready(vec!["Valid".into(), name.into()]), Some("arm64"))
                .guest_catalog
                .is_none(),
            "{name:?}"
        );
    }
    for names in [
        vec![],
        vec!["浏览器".into(), "Cafe\u{301} 2.0 (A+B) & x_y-z".into()],
    ] {
        assert!(
            catalog_event(&ready(names), Some("arm64"))
                .guest_catalog
                .is_some()
        );
    }
    assert!(matches!(
        catalog_event(r#"{"phase":"waiting"}"#, Some("arm64")).guest_catalog,
        Some(GuestCatalog::Waiting)
    ));
    let mut line = format!(r#"{{"state":"running","guest_catalog":{valid}}}"#).into_bytes();
    line.resize(16 * 1024 - 1, b' ');
    line.push(b'\n');
    assert!(
        worker::read_event(&mut line.as_slice(), Boot::GuestTools, "arm64", false)
            .unwrap()
            .unwrap()
            .guest_catalog
            .is_some()
    );
    line.insert(0, b' ');
    assert!(worker::read_event(&mut line.as_slice(), Boot::GuestTools, "arm64", false).is_err());
}

#[test]
fn cold_scan_can_offer_another_installer_without_an_error() {
    let (_root, index, draft, mut limits) = fixture();
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    limits.installer_once = true;
    let mut owner = Owner {
        helper: Helper(index.with_extension("missing-helper")),
        index,
        sender: mpsc::sync_channel(1).0,
        sessions: HashMap::new(),
        installer_failure: None,
        serial: 0,
        preview: None,
        view: View {
            limits: Some(limits),
            ..View::default()
        },
    };
    owner.scan().unwrap();
    assert!(!owner.view.offer_replacement(&owner.view.rows[0]));
    fs::remove_file(entry.spec.installer.as_ref().unwrap()).unwrap();
    owner.scan().unwrap();
    let view = &mut owner.view;
    let snapshot = view.summary(true);
    let machine = &snapshot["machines"][0];
    assert_eq!(machine["installer_replacement_offered"], true);
    assert_eq!(machine["saved_installer_failed"], false);
    assert_eq!(machine["attention_required"], false);
    entry.check_boot(false).unwrap();
    assert!(owner.sessions.is_empty());

    let limits = view.limits.as_mut().unwrap();
    limits.arch = "arm64".into();
    limits.windows_tcg.available = true;
    limits.windows_hvf.available = true;
    for provider in [Provider::WindowsHvf, Provider::WindowsTcg] {
        view.rows[0].entry.spec.provider = provider;
        view.rows[0].entry.spec.arch = provider.guest_arch("arm64").into();
        assert!(view.offer_replacement(&view.rows[0]));
        view.rows[0].generation = Some(1);
        assert!(!view.offer_replacement(&view.rows[0]));
        view.rows[0].generation = None;
    }
    view.limits.as_mut().unwrap().installer_once = false;
    assert!(!view.offer_replacement(&view.rows[0]));
    view.limits.as_mut().unwrap().installer_once = true;
    view.rows[0].allocated = None;
    assert!(!view.offer_replacement(&view.rows[0]));
    view.rows[0].allocated = Some(1);
    view.rows[0].entry.spec.installer = None;
    assert!(!view.offer_replacement(&view.rows[0]));
}

#[test]
fn failed_saved_installer_is_bound_to_the_registered_machine() {
    let (_root, index, draft, limits) = fixture();
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    let mut owner = Owner {
        helper: Helper(index.with_extension("missing-helper")),
        index,
        sender: mpsc::sync_channel(1).0,
        sessions: HashMap::new(),
        installer_failure: None,
        serial: 0,
        preview: None,
        view: View {
            limits: Some(limits),
            ..View::default()
        },
    };
    fs::remove_file(entry.spec.installer.as_ref().unwrap()).unwrap();
    assert!(owner.boot_installer(entry.clone()).is_err());
    assert!(owner.sessions.is_empty());
    for _ in 0..2 {
        owner.scan().unwrap();
        let row = &owner.view.rows[0];
        assert_eq!(row.state, State::Failed);
        assert!(row.issue.is_some() && row.saved_installer_failed && !row.can_install);
        let data = owner.view.summary(true);
        assert_eq!(data["machines"][0]["saved_installer_failed"], true);
        assert!(
            !data
                .to_string()
                .contains(&entry.bundle.display().to_string())
        );
    }
    Library::edit(&owner.index, |list| list.remove(&entry).map(drop)).unwrap();
    owner.scan().unwrap();
    assert!(owner.view.rows.is_empty());
}

#[test]
fn guest_catalog_survives_transient_events_but_not_exit_or_a_new_generation() {
    use serde_json::json;
    let (_root, index, draft, limits) = fixture();
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    let mut owner = Owner {
        helper: Helper(index.clone()),
        index,
        sender: mpsc::sync_channel(1).0,
        sessions: HashMap::new(),
        installer_failure: None,
        serial: 0,
        preview: None,
        view: View::default(),
    };
    owner.scan().unwrap();
    let view = &mut owner.view;
    let row = &mut view.rows[0];
    assert!(matches!(
        row.shortcut(true),
        Some(Request::Start(_, Boot::Disk))
    ));
    assert!(row.shortcut(false).is_none());
    let ready = || {
        catalog_event(
            r#"{"phase":"ready","arch":"arm64","names":["Private App"],"truncated":true}"#,
            Some("arm64"),
        )
        .guest_catalog
    };
    for boot in [Boot::Disk, Boot::Installer, Boot::Viewer] {
        let mut slot = GuestCatalog::initial(boot);
        GuestCatalog::update(&mut slot, State::Running, ready());
        assert!(slot.is_none());
    }
    row.generation = Some(41);
    row.state = State::Running;
    row.guest_catalog = GuestCatalog::initial(Boot::GuestTools);
    let source = row.catalog_source().unwrap();
    assert_eq!(source, (entry.spec.id, 41));
    assert!(matches!(
        row.shortcut(true),
        Some(Request::Control(_, 41, Op::Show))
    ));
    let slot = &mut row.guest_catalog;
    assert_eq!(
        slot.as_ref().unwrap().summary(),
        json!({"status":"waiting","count":0,"truncated":false})
    );
    GuestCatalog::update(slot, State::Running, ready());
    let mut events = br#"{"state":"paused"}
{"state":"resuming","guest_catalog":{"phase":"ready"}}
{"state":"running","shutdown_requested":true}
"#
    .as_slice();
    while let Some(event) =
        worker::read_event(&mut events, Boot::GuestTools, "arm64", false).unwrap()
    {
        GuestCatalog::update(slot, event.state, event.guest_catalog);
    }
    assert!(matches!(view.guest_catalog(source),
        Some(GuestCatalog::Ready { names, truncated: true }) if names == &["Private App"]));
    assert!(
        view.guest_catalog((ProfileId::new().unwrap(), 41))
            .is_none()
    );
    assert!(view.guest_catalog((entry.spec.id, 40)).is_none());
    let data = view.summary(true);
    assert_eq!(
        data["machines"][0]["guest_catalog"],
        json!({"status":"ready","count":1,"truncated":true})
    );
    assert!(!view.summary(false).to_string().contains("guest_catalog"));
    assert!(!format!("{:?}", view.rows[0].guest_catalog).contains("Private App"));
    let text = data.to_string();
    for omitted in [
        "Private App",
        "names",
        "cocoa-way-guest",
        entry.bundle.to_str().unwrap(),
        &entry.spec.id.to_string(),
    ] {
        assert!(!text.contains(omitted));
    }
    GuestCatalog::update(&mut view.rows[0].guest_catalog, State::Stopped, ready());
    assert!(view.guest_catalog(source).is_none());
    assert!(
        view.summary(true)["machines"][0]
            .get("guest_catalog")
            .is_none()
    );
    view.rows[0].generation = Some(42);
    view.rows[0].guest_catalog = GuestCatalog::initial(Boot::GuestTools);
    assert!(view.guest_catalog(source).is_none());
    let failed = catalog_event(r#"{"phase":"failed"}"#, Some("arm64"));
    GuestCatalog::update(
        &mut view.rows[0].guest_catalog,
        failed.state,
        failed.guest_catalog,
    );
    let data = view.summary(true);
    assert_eq!(
        data["machines"][0]["guest_catalog"],
        json!({"status":"failed","count":0,"truncated":false})
    );
    assert_eq!(data["machines"][0]["state"], "running");
    assert_eq!(data["attention_required"], false);
    GuestCatalog::update(&mut view.rows[0].guest_catalog, State::Failed, None);
    assert!(view.rows[0].guest_catalog.is_none());
}

// Opt-in only. Use a trusted, host-native unattended ISO that powers off.
// CW_QA_ARCH_RECORD opts the blank-disk fixture into marker verification and
// reclamation. Keep unrecognized media, failures, or CW_QA_KEEP=1 for inspection.
#[test]
#[ignore = "boots an actual VM in a fresh external target directory"]
fn install_external_linux() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .canonicalize()
        .unwrap();
    let env_path = |key| {
        PathBuf::from(std::env::var_os(key).expect("pass an explicit path"))
            .canonicalize()
            .unwrap()
    };
    let iso = env_path("CW_QA_INSTALLER");
    let helper = env_path("CW_QA_HELPER");
    assert!(root.starts_with("/Volumes") && iso.starts_with(&root) && helper.starts_with(&root));
    assert_ne!(
        root.metadata().unwrap().dev(),
        fs::metadata("/").unwrap().dev()
    );
    let disk_gib = 8;
    assert!(
        crate::diagnostics::filesystem_available_bytes(&root)
            .is_some_and(|free| free > ((300 + disk_gib) << 30))
    );
    let install = std::env::var("CW_QA_ARCH_RECORD").ok();
    let keep = install.is_none() || std::env::var_os("CW_QA_KEEP").is_some_and(|v| v == "1");
    let shelf = tempfile::Builder::new()
        .prefix("vm-acceptance-")
        .tempdir_in(&root)
        .unwrap()
        .keep();
    let original = File::open(&shelf).unwrap();
    eprintln!("Test library: {}", shelf.display());
    let (tx, rx) = mpsc::channel();
    struct Scope(Controller);
    impl Drop for Scope {
        fn drop(&mut self) {
            self.0.exit();
        }
    }
    let scope = Scope(
        Controller::init(shelf.join("index.json"), helper.clone(), move || {
            let _ = tx.send(());
        })
        .unwrap(),
    );
    let controller = &scope.0;
    let send = |msg| controller.sender.try_send(Message::Action(msg)).unwrap();
    let start = Instant::now();
    let wait = |secs, condition: fn(&View) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(secs);
        loop {
            rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("deadline waiting on VM");
            let v = controller.view.lock().unwrap().clone();
            eprintln!(
                "{:.3}s {:?} {:?}",
                start.elapsed().as_secs_f64(),
                v.rows
                    .iter()
                    .map(|r| (r.state, r.active(), r.console, r.issue.clone()))
                    .collect::<Vec<_>>(),
                v.error
            );
            assert!(!v.rows.iter().any(|r| r.state == State::Failed), "{v:?}");
            if !v.working && condition(&v) {
                return v;
            }
            if !v.working && v.error.is_some() {
                panic!("{v:?}");
            }
        }
    };
    send(Request::Create(Draft {
        provider: Provider::Linux,
        offline: std::env::var_os("CW_QA_OFFLINE").is_some_and(|v| v == "1"),
        translation: match std::env::var("CW_QA_TRANSLATION").as_deref() {
            Ok("rosetta") => Translation::Rosetta,
            Err(std::env::VarError::NotPresent) | Ok("native") => Translation::Native,
            _ => panic!("expected native or rosetta"),
        },
        name: "Cocoa-Way Linux QA".into(),
        cpus: 2,
        memory_mib: 4096,
        disk_gib,
        installer: iso,
        library: shelf.clone(),
    }));
    let ready = wait(60, |v| {
        v.rows
            .first()
            .is_some_and(|r| r.state == State::Running && r.console)
    });
    let row = &ready.rows[0];
    assert!(row.installer);
    assert!(row.entry.inspect().unwrap().busy);
    // A second process must be refused even if the UI's start guard is bypassed.
    let mut other = Helper(helper)
        .start(
            &row.entry,
            Boot::Disk,
            ready.limits.as_ref().unwrap(),
            None,
            |_| true,
        )
        .unwrap();
    assert!(
        other
            .finish(Instant::now() + Duration::from_secs(3))
            .is_err()
    );
    send(Request::Start(row.entry.clone(), Boot::Disk));
    wait(10, |v| {
        v.error
            .as_ref()
            .is_some_and(|s| s.contains("already in use"))
    });
    send(row.command(Op::Hide));
    wait(10, |v| {
        v.error.is_none() && v.rows[0].active() && !v.rows[0].console
    });
    send(row.command(Op::Show));
    wait(10, |v| v.rows[0].console);
    send(row.command(Op::Pause));
    wait(10, |v| v.rows[0].state == State::Paused);
    send(row.command(Op::Resume));
    wait(10, |v| v.rows[0].state == State::Running);
    let done = wait(240, |v| !v.rows[0].active());
    assert_eq!(done.rows[0].state, State::Stopped);
    if row.entry.spec.translation == Translation::Rosetta {
        send(Request::Start(row.entry.clone(), Boot::Disk));
        let boot = wait(60, |v| v.rows[0].state == State::Running);
        assert!(!boot.rows[0].installer);
        assert_eq!(boot.rows[0].entry.spec.translation, Translation::Rosetta);
        let done = wait(180, |v| !v.rows[0].active());
        assert_eq!(done.rows[0].state, State::Stopped);
    }
    assert!(done.rows[0].allocated.unwrap() > 1 << 20);
    assert!(done.rows[0].entry.check_boot(false).is_ok());
    drop(scope);
    let entry = &done.rows[0].entry;
    if let Some(record) = install {
        // A failed installer also powers off. Only its final, post-unmount
        // marker binds success to this media's ID, root hash and EFI hash.
        assert!(record.starts_with("CWQA1 INSTALLED ") && record.len() < 4096);
        let mut page = [0u8; 4096];
        File::open(entry.bundle.join("Disk.raw"))
            .unwrap()
            .read_exact_at(&mut page, 8190 << 20)
            .unwrap();
        let mut expected = format!("{record}\n").into_bytes();
        expected.resize(page.len(), 0);
        assert!(page.as_slice() == expected, "unconfirmed Arch installation");
        eprintln!("Verified Arch install record.");
    }
    if keep {
        eprintln!("Disk: {}", entry.bundle.join("Disk.raw").display());
        return;
    }
    // Reuse the production identity, inventory and lock checks. Never walk
    // the shelf recursively or delete the ISO, helper or a failed session.
    let before = original.metadata().unwrap();
    let after = shelf.symlink_metadata().unwrap();
    assert!(after.is_dir() && before.dev() == after.dev() && before.ino() == after.ino());
    assert_eq!(entry.bundle.parent(), Some(shelf.as_path()));
    entry
        .trash(|bundle| {
            for name in ["Disk.raw", "EFI.bin", "MachineID.bin", "machine.json"] {
                fs::remove_file(bundle.join(name))?;
            }
            fs::remove_dir(bundle)
        })
        .unwrap();
    for name in ["index.json", "index.json.lock"] {
        fs::remove_file(shelf.join(name)).unwrap();
    }
    fs::remove_dir(shelf).unwrap();
}

#[test]
fn shutdown_request_remains_distinct_from_a_stopped_machine() {
    let (_root, index, draft, limits) = fixture();
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    let mut source = br#"{"state":"running","shutdown_requested":true}
{"state":"running","shutdown_requested":true,"console":true}
{"state":"stopped"}
"#
    .as_slice();
    for (visible, requested) in [(false, true), (true, true), (false, false)] {
        let event = worker::read_event(&mut source, Boot::Disk, "arm64", false)
            .unwrap()
            .unwrap();
        let row = Row {
            entry: entry.clone(),
            state: event.state,
            issue: event.message,
            busy: false,
            owned: true,
            allocated: Some(1024),
            can_install: true,
            saved_installer_failed: false,
            installer: false,
            data_iso_attached: false,
            install_percent: None,
            console: event.console,
            shutdown_requested: event.shutdown_requested,
            guest_catalog: None,
            windows_graphics: None,
            viewer: None,
            viewer_counters: None,
            viewer_clipboard: false,
            viewer_playback: false,
            generation: (event.state != State::Stopped).then_some(1),
        };
        let data = View {
            rows: vec![row],
            ..View::default()
        }
        .summary(true);
        assert_eq!(data["attention_required"], requested);
        assert_eq!(data["active_here"], u64::from(requested));
        let machine = &data["machines"][0];
        assert_eq!(
            machine.get("provider_available"),
            Some(&serde_json::Value::Null)
        );
        assert_eq!(machine["console_visible"], visible);
        assert_eq!(machine["shutdown_requested"], requested);
        assert_eq!(machine["attention_required"], requested);
        assert_eq!(
            machine["state"],
            if requested { "running" } else { "stopped" }
        );
    }
}

#[test]
fn control_snapshot_exposes_neither_paths_nor_raw_guest_details() {
    let (_root, index, draft, mut limits) = fixture();
    limits.macos.reason = Some("private path".into());
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    let view = View {
        rows: vec![Row {
            entry: entry.clone(),
            state: State::Stopped,
            issue: Some("private output".to_string()),
            busy: true,
            owned: true,
            allocated: Some(1024),
            can_install: true,
            saved_installer_failed: false,
            installer: false,
            data_iso_attached: false,
            install_percent: None,
            console: false,
            shutdown_requested: false,
            guest_catalog: None,
            windows_graphics: None,
            viewer: None,
            viewer_counters: None,
            viewer_clipboard: false,
            viewer_playback: false,
            generation: None,
        }],
        limits: Some(limits),
        folder: Some(entry.bundle.clone()),
        error: Some("private error".to_string()),
        preview: None,
        libre: None,
        fte: None,
        fte_sustain: None,
        scene12: None,
        app_library_selected: false,
        app_library_id: None,
        app_library_error: None,
        app_storage_error: None,
        local_app_error: Some("private Windows app failure".into()),
        local_apps: [None, None],
        local_modes: Default::default(),
        local_save_slots: Default::default(),
        dx12_opaque_root: false,
        x86: None,
        heaven: None,
        local_run: None,
        windows_game: None,
        windows_ready: None,
        windows_direct: None,
        proton_qa: None,
        preview_kits: Vec::new(),
        working: false,
    };
    let data = view.summary(true);
    assert_eq!(data["machines"][0]["state"], "in_use_elsewhere");
    assert_eq!(data["machines"][0]["data_iso_attached"], false);
    assert_eq!(data["machines"][0]["saved_installer_present"], true);
    assert_eq!(data["machines"][0]["installer_once_available"], false);
    assert_eq!(data["limits"]["installer_once"], false);
    assert_eq!(data["limits"]["data_iso"], false);
    assert_eq!(data["limits"]["linux_offline"], false);
    assert_eq!(data["machines"][0]["network_mode"], "nat");
    assert_eq!(data["machines"][0]["provider"], "linux");
    assert_eq!(data["machines"][0]["provider_available"], true);
    assert_eq!(data["machines"][0]["translation"], "native");
    assert!(data["attention_required"].as_bool().unwrap());
    assert!(view.summary(false).get("machines").is_none());
    let text = data.to_string();
    for omitted in [
        "private",
        "installer.iso",
        "MachineID",
        entry.spec.id.to_string().as_str(),
        entry.bundle.to_str().unwrap(),
    ] {
        assert!(!text.contains(omitted));
    }
    let mut view = view;
    view.limits.as_mut().unwrap().installer_once = true;
    assert!(!view.installer_once_available(&view.rows[0]));
    view.rows[0].busy = false;
    view.rows[0].can_install = false;
    assert_eq!(
        view.summary(true)["machines"][0]["installer_once_available"],
        true
    );
    view.rows[0].state = State::Failed;
    view.rows[0].generation = Some(1);
    assert!(!view.installer_once_available(&view.rows[0]));
    view.rows[0].generation = None;
    assert!(view.installer_once_available(&view.rows[0]));
    view.rows[0].allocated = None;
    assert!(!view.installer_once_available(&view.rows[0]));
}

#[test]
fn native_v1_is_compatible_and_provider_cannot_be_swapped() {
    let (_dir, index, draft, limits) = fixture();
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    let metadata = entry.bundle.join("machine.json");
    let mut value = serde_json::to_value(&entry.spec).unwrap();
    for field in ["provider", "translation"] {
        value.as_object_mut().unwrap().remove(field);
    }
    fs::write(&metadata, serde_json::to_vec(&value).unwrap()).unwrap();
    entry.check_boot(true).unwrap();
    value["provider"] = serde_json::json!("windows-tcg");
    fs::write(&metadata, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(entry.check_boot(false).is_err());
    value["provider"] = serde_json::json!("unrecognized");
    assert!(serde_json::from_value::<library::Spec>(value).is_err());
}

#[test]
fn only_windows_accepts_a_single_bootable_raw_setup_partition() {
    let (_dir, index, mut draft, mut limits) = fixture();
    draft.installer.set_extension("RaW");
    let raw = File::create(&draft.installer).unwrap();
    let size = 320u64 << 20;
    raw.set_len(size).unwrap();
    let mut mbr = [0u8; 512];
    mbr[446] = 0x80;
    mbr[450] = 0x0c;
    mbr[454..458].copy_from_slice(&2048u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&(size as u32 / 512 - 2048).to_le_bytes());
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    raw.write_all_at(&mbr, 0).unwrap();
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    limits.windows_tcg.available = true;
    draft.provider = Provider::WindowsTcg;
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    entry.check_boot(true).unwrap();
    for (offset, value) in [
        (446, 0),
        (450, 0x07),
        (455, 0),
        (458, 1),
        (466, 12),
        (511, 0),
    ] {
        raw.write_all_at(&[value], offset).unwrap();
        assert!(entry.check_boot(true).is_err());
        entry.check_boot(false).unwrap();
        raw.write_all_at(&mbr, 0).unwrap();
    }
    raw.set_len(size - 512).unwrap();
    assert!(entry.check_boot(true).is_err());
}

fn probe_limits() -> serde_json::Value {
    serde_json::json!({
        "arch": library::architecture(),
        "min_cpus": 1, "max_cpus": 4,
        "min_memory_mib": 512, "max_memory_mib": 8192
    })
}

#[test]
fn legacy_and_explicit_vz_keep_guest_specific_requirements() {
    let mut reply = probe_limits();
    let old = Limits::from_probe(reply.clone()).unwrap();
    assert!(old.vz.is_none());
    assert!(serde_json::to_value(&old).unwrap().get("vz").is_none());
    reply["vz"] = serde_json::json!({"available": true});
    for limits in [old, Limits::from_probe(reply.clone()).unwrap()] {
        assert_eq!(limits.first_supported(), Some(0));
        assert!(limits.supports(Provider::Linux, Translation::Native));
        assert!(!limits.supports(Provider::Linux, Translation::Rosetta));
        assert!(!limits.supports(Provider::MacOS, Translation::Native));
    }
    reply["vz"] = serde_json::Value::Null;
    assert!(Limits::from_probe(reply).is_err());
}

#[test]
fn qemu_only_probe_gates_vz_and_selects_the_first_compatible_backend() {
    let mut reply = probe_limits();
    reply["vz"] = serde_json::json!({"available": false, "reason": "/private/helper"});
    for key in ["macos", "rosetta"] {
        reply[key] = serde_json::json!({"available": true});
    }
    reply["surface_viewer"] = true.into();
    reply["bridge_media"] = true.into();
    reply["viewer_choices"] = true.into();
    reply["viewer_clipboard"] = true.into();
    assert!(Limits::from_probe(reply.clone()).is_err());
    reply["windows_tcg"] = serde_json::json!({"available": true});
    let mut limits = Limits::from_probe(reply).unwrap();
    assert!(
        !limits.surface_viewer
            && !limits.bridge_media
            && !limits.viewer_choices
            && !limits.viewer_clipboard
    );
    assert_eq!(limits.first_supported(), Some(4));
    let vz = limits.vz.as_ref().unwrap();
    assert_eq!(
        vz.reason.as_deref(),
        Some("Unsupported virtualization capabilities.")
    );
    let status = serde_json::to_value(&limits).unwrap();
    assert_eq!(status["vz"], serde_json::json!({"available": false}));
    assert!(!status.to_string().contains("/private"));

    limits.arch = "arm64".into();
    limits.macos.available = true;
    limits.rosetta.available = true;
    limits.windows_hvf.available = true;
    assert_eq!(limits.first_supported(), Some(3));
    assert!(!limits.supports(Provider::WindowsTcg, Translation::Rosetta));
    limits.arch = "x86_64".into();
    assert_eq!(limits.first_supported(), Some(4));
    limits.windows_tcg.available = false;
    assert_eq!(limits.first_supported(), None);
}

#[test]
fn x64_emulation_is_explicit_and_cannot_use_linux_translation() {
    let (_dir, index, mut draft, mut limits) = fixture();
    limits.arch = "arm64".into();
    draft.provider = Provider::WindowsTcg;
    assert!(!limits.supports(draft.provider, draft.translation));
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    limits.windows_tcg.available = true;
    draft.translation = Translation::Rosetta;
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    draft.translation = Translation::Native;
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    assert_eq!(entry.spec.arch, "x86_64");
    assert_eq!(
        serde_json::to_value(&entry.spec).unwrap()["provider"],
        "windows-tcg"
    );
    assert!(entry.spec.check_host(&limits).is_ok());
    limits.windows_tcg.available = false;
    assert!(entry.spec.check_host(&limits).is_err());
}

#[test]
fn mac_restore_rejects_wrong_media_and_never_uses_the_pause_or_stop_path() {
    let (_dir, index, mut draft, mut limits) = fixture();
    limits.arch = "arm64".into();
    limits.macos.available = true;
    draft.provider = Provider::MacOS;
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    let ipsw = draft.installer.with_extension("ipsw");
    fs::rename(&draft.installer, &ipsw).unwrap();
    draft.installer = ipsw.clone();
    assert!(library::create(&index, draft.clone(), &limits, prepare).is_err());
    File::options()
        .write(true)
        .open(&ipsw)
        .unwrap()
        .write_all_at(b"PK\x03\x04", 0)
        .unwrap();
    // Fake preparation only: actual model validation belongs to the signed Swift helper.
    let entry = library::create(&index, draft, &limits, prepare).unwrap();
    fs::remove_file(ipsw).unwrap();
    entry.check_boot(false).unwrap();
    assert!(entry.check_boot(true).is_err());
    assert_eq!(
        Op::CancelInstall.wire(State::Installing).unwrap(),
        "cancel-install"
    );
    for op in [Op::Show, Op::Pause, Op::Resume, Op::Force, Op::Shutdown] {
        assert!(op.wire(State::Installing).is_err());
    }
    assert!(Op::CancelInstall.wire(State::Running).is_err());
    limits.arch = "x86_64".into();
    assert!(!limits.supports(Provider::MacOS, Translation::Native));
    assert!(!limits.supports(Provider::Linux, Translation::Rosetta));
}
