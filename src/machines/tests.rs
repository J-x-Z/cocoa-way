use super::*;
use std::fs::{self, File};
use std::os::unix::fs::{FileExt, MetadataExt, symlink};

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
    let initial = worker::read_event(&mut source, Boot::Disk, "arm64")
        .unwrap()
        .unwrap();
    assert!(initial.console);
    assert!(!initial.shutdown_requested);
    assert_eq!(
        worker::read_event(&mut source, Boot::Disk, "arm64")
            .unwrap()
            .unwrap()
            .state,
        State::Paused
    );
    assert!(
        worker::read_event(&mut source, Boot::Disk, "arm64")
            .unwrap()
            .is_none()
    );
    for bytes in [
        b"{\"state\":\"bogus\"}\n".to_vec(),
        b"{}".to_vec(),
        vec![b' '; 16 * 1024],
    ] {
        assert!(worker::read_event(&mut bytes.as_slice(), Boot::Disk, "arm64").is_err());
    }
    assert!(Op::Pause.wire(State::Paused).is_err());
    assert!(Op::Resume.wire(State::Running).is_err());
    assert!(Op::Shutdown.wire(State::Stopped).is_err());
    assert_eq!(Op::Force.wire(State::Stopping).unwrap(), "force");
    assert_eq!(Op::Hide.wire(State::Running).unwrap(), "hide");
}

#[test]
fn guest_tools_and_viewer_are_separate_one_shot_linux_disk_boots() {
    let (_root, index, draft, limits) = fixture();
    let mut entry = library::create(&index, draft, &limits, prepare).unwrap();
    // Only inspect Command arguments. The stand-in file must never be executed.
    let helper = Helper(index.clone());
    let before = fs::read(&index).unwrap();
    entry.spec.arch = "arm64".into();
    for translation in [Translation::Native, Translation::Rosetta] {
        entry.spec.translation = translation;
        for boot in [Boot::GuestTools, Boot::Viewer, Boot::Disk, Boot::Installer] {
            let cmd = helper.run_command(&entry, boot, &limits).unwrap();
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
                Boot::Viewer => expected.extend(
                    ["--surface-viewer", "--on-demand", "--manual-start"].map(String::from),
                ),
                Boot::Installer => expected.push("--installer".into()),
                Boot::Disk => {}
            }
            assert!(cmd.get_args().eq(expected.iter().map(std::ffi::OsStr::new)));
            let kit = Limits {
                bridge_media: true,
                ..limits.clone()
            };
            let with_disk = helper.run_command(&entry, boot, &kit).unwrap();
            if boot == Boot::Viewer {
                expected.insert(expected.len() - 1, "--bridge-media".into());
            }
            assert!(
                with_disk
                    .get_args()
                    .eq(expected.iter().map(std::ffi::OsStr::new))
            );
        }
    }
    entry.spec.translation = Translation::Native;
    for provider in [Provider::MacOS, Provider::WindowsHvf, Provider::WindowsTcg] {
        entry.spec.provider = provider;
        assert!(
            helper
                .run_command(&entry, Boot::GuestTools, &limits)
                .is_err()
        );
        assert!(helper.run_command(&entry, Boot::Viewer, &limits).is_err());
    }
    entry.spec.provider = Provider::Linux;
    entry.spec.arch = "x86_64".into();
    assert!(helper.run_command(&entry, Boot::Viewer, &limits).is_err());
    assert!(
        helper
            .run_command(&entry, Boot::GuestTools, &limits)
            .is_ok()
    );
    assert_eq!(fs::read(index).unwrap(), before);
}

fn viewer_event(fields: &str) -> worker::Event {
    let line = format!(r#"{{"state":"running","console":true,{fields}}}"#) + "\n";
    let event = worker::read_event(&mut line.as_bytes(), Boot::Viewer, "arm64")
        .unwrap()
        .unwrap();
    assert_eq!(event.state, State::Running);
    assert!(event.console);
    assert!(event.guest_catalog.is_none());
    event
}

const OFFER: &str =
    r#""viewer_phase":"offered","viewer_round":37,"viewer_offer":"0123456789ABCDEF""#;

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
    assert!(!limits.surface_viewer && !limits.bridge_media);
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
        serial: 0,
        view: View {
            limits: Some(limits),
            ..View::default()
        },
    };
    assert!(
        owner
            .action(Request::Start(viewer_entry(), Boot::Viewer))
            .unwrap_err()
            .to_string()
            .contains("Window reception is unavailable")
    );
    assert_eq!(owner.serial, 0);
    for boot in [Boot::Disk, Boot::Installer, Boot::GuestTools] {
        let line = format!("{{\"state\":\"running\",{OFFER}}}\n");
        let event = worker::read_event(&mut line.as_bytes(), boot, "arm64")
            .unwrap()
            .unwrap();
        assert!(event.viewer.is_none());
        assert!(viewer::Viewer::initial(boot).is_none());
    }
    for state in [
        r#""state":"paused""#,
        r#""state":"stopping""#,
        r#""state":"failed""#,
        r#""state":"running","shutdown_requested":true"#,
    ] {
        let line = format!("{{{state},{OFFER}}}\n");
        let event = worker::read_event(&mut line.as_bytes(), Boot::Viewer, "arm64")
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
    let event = worker::read_event(&mut failed, Boot::Viewer, "arm64")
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
    let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
fn viewer_commands_are_single_use_and_rearm_only_the_next_round() {
    use ViewerAction::*;
    let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
        let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
    let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
    let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
    let mut viewer = viewer::Viewer::initial(Boot::Viewer).unwrap();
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
            installer: false,
            install_percent: None,
            console: true,
            shutdown_requested: false,
            guest_catalog: None,
            viewer: viewer.snapshot(),
            viewer_counters: viewer.counters(),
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
    assert!(row.viewer_request(Skip).is_some());
    assert!(row.viewer_request(Rearm).is_none());
    let request = row.viewer_request(Accept).unwrap();
    assert!(!format!("{request:?} {row:?}").contains("0123456789ABCDEF"));
    let Request::Viewer(id, 41, token, Accept) = request else {
        panic!("wrong session")
    };
    assert_eq!(id, row.entry.spec.id);
    let mut restarted = viewer::Viewer::initial(Boot::Viewer).unwrap();
    restarted.update(viewer_event(OFFER).viewer);
    assert!(
        restarted
            .send(&token, Accept, |_| panic!("old boot"))
            .is_err()
    );
    let data = view.summary(true);
    assert_eq!(data["limits"]["surface_viewer"], true);
    assert_eq!(data["machines"][0]["viewer_phase"], "offered");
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
    let row = &mut view.rows[0];
    row.state = State::Paused;
    assert!(row.viewer_request(Accept).is_none());
    row.state = State::Running;
    row.shutdown_requested = true;
    assert!(row.viewer_phase().is_none());
    row.shutdown_requested = false;
    let sample = r#"[1,1,10,4,6,120,100,110,7,4,2,3,15,40,90]"#;
    let status =
        format!(r#""viewer_phase":"released","viewer_round":37,"viewer_counters":{sample}"#);
    viewer.update(viewer_event(&status).viewer);
    row.viewer = viewer.snapshot();
    row.viewer_counters = viewer.counters();
    assert_eq!(row.viewer_phase(), Some(ViewerPhase::Released));
    assert!(row.viewer_request(Rearm).is_some());
    assert!(row.viewer_request(Skip).is_none());
    let data = view.summary(true);
    let metrics = &data["machines"][0]["viewer_metrics"];
    assert_eq!(metrics["seat_ack_rtt_us"]["samples"], 3);
    assert_eq!(metrics["graphics_rx_bytes"], 110);
    assert!(!data.to_string().contains("viewer_counters"));
    assert!(!view.summary(false).to_string().contains("viewer_metrics"));
    let row = &mut view.rows[0];
    restarted = viewer::Viewer::initial(Boot::Viewer).unwrap();
    restarted.update(
        viewer_event(r#""viewer_phase":"released","viewer_round":18446744073709551615"#).viewer,
    );
    row.viewer = restarted.snapshot();
    assert_eq!(row.viewer_phase(), Some(ViewerPhase::Released));
    assert!(row.viewer_request(Rearm).is_none());
    row.generation = None;
    assert!(row.viewer_phase().is_none());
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
    let event = worker::read_event(&mut line.as_bytes(), boot, arch.unwrap_or("arm64"))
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
        worker::read_event(&mut line.as_slice(), Boot::GuestTools, "arm64")
            .unwrap()
            .unwrap()
            .guest_catalog
            .is_some()
    );
    line.insert(0, b' ');
    assert!(worker::read_event(&mut line.as_slice(), Boot::GuestTools, "arm64").is_err());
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
        serial: 0,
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
    while let Some(event) = worker::read_event(&mut events, Boot::GuestTools, "arm64").unwrap() {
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

// Opt-in only. Use a trusted, host-native unattended ISO that powers off
// after installation. The whole newly-created library is kept for verification.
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
    let shelf = tempfile::Builder::new()
        .prefix("vm-acceptance-")
        .tempdir_in(&root)
        .unwrap()
        .keep();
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
        translation: match std::env::var("CW_QA_TRANSLATION").as_deref() {
            Ok("rosetta") => Translation::Rosetta,
            Err(std::env::VarError::NotPresent) | Ok("native") => Translation::Native,
            _ => panic!("expected native or rosetta"),
        },
        name: "Cocoa-Way Linux QA".into(),
        cpus: 2,
        memory_mib: 4096,
        disk_gib: 8,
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
    eprintln!(
        "Disk: {}",
        done.rows[0].entry.bundle.join("Disk.raw").display()
    );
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
        let event = worker::read_event(&mut source, Boot::Disk, "arm64")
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
            installer: false,
            install_percent: None,
            console: event.console,
            shutdown_requested: event.shutdown_requested,
            guest_catalog: None,
            viewer: None,
            viewer_counters: None,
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
            installer: false,
            install_percent: None,
            console: false,
            shutdown_requested: false,
            guest_catalog: None,
            viewer: None,
            viewer_counters: None,
            generation: None,
        }],
        limits: Some(limits),
        folder: Some(entry.bundle.clone()),
        error: Some("private error".to_string()),
        working: false,
    };
    let data = view.summary(true);
    assert_eq!(data["machines"][0]["state"], "in_use_elsewhere");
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
