use super::*;
use std::os::unix::fs::symlink;

fn fixture() -> tempfile::TempDir {
    tempfile::tempdir_in(Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp")).unwrap()
}

fn record(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = (name.len() as u16).to_le_bytes().to_vec();
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(name.as_bytes());
    out.extend(bytes);
    out
}

fn export(t: &Transfer, body: &[u8]) {
    let file = &t.exchange.file;
    file.write_all_at(body, HEADER as u64).unwrap();
    file.write_all_at(&header(b"CWO1", t.nonce.as_bytes(), body), 0)
        .unwrap();
}

#[test]
fn local_save_roundtrip_through_guest_profile_and_clean_exit_only() {
    let dir = fixture();
    let base = dir.path();
    let open = || Transfer::prepare(base, base, [1; 32]).unwrap();
    let play = |t: &Transfer, before: &str, after: &str| {
        let fresh = tempfile::tempdir_in(base).unwrap();
        // Exercise the actual guest codec without Wine, a VM or a block device.
        let result = std::process::Command::new("python3")
            .args([
                "-IBS",
                "-c",
                r#"
import os, shutil, sys
sys.path.insert(0, 'native/guest/proton')
import guest_sources
ns = {'__name__': 'guest_save_test', '__file__': 'payload.py'}
exec(guest_sources.scripts(False)['payload.py'], ns)
ns['SUM'] = shutil.which('sha256sum')
path, profile, before, after = sys.argv[1:]
root = os.open(profile, os.O_RDONLY | os.O_DIRECTORY)
target = profile + '/Saved Games/Example/slot.sav'
with open(path, 'r+b', buffering=0) as disk:
    ns['save_exchange'](root, disk.fileno(), 'restore')
    if before:
        with open(target, 'r') as f:
            assert f.read() == before
    else:
        assert not os.path.exists(target)
        os.mkdir(os.path.dirname(target))
    os.makedirs(profile + '/AppData/Local/Temp')
    with open(profile + '/AppData/Local/Temp/ignored.sav', 'w') as f:
        f.write('not a save')
    with open(target, 'w') as f:
        f.write(after)
    ns['save_exchange'](root, disk.fileno(), 'capture')
os.close(root)
"#,
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .arg(base.join("state").join(&t.exchange.name))
            .arg(fresh.path())
            .arg(before)
            .arg(after)
            .status()
            .unwrap();
        assert!(result.success());
    };
    let first = open();
    assert!(Transfer::prepare(base, base, [1; 32]).is_err());
    play(&first, "", "first");
    first.commit().unwrap();
    drop(first);
    let mut interrupted = open();
    play(&interrupted, "first", "unconfirmed");
    interrupted.revoke();
    assert_eq!(
        interrupted.commit().unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    drop(interrupted);
    let next = open();
    play(&next, "first", "second");
    next.commit().unwrap();
    let name = "Saved Games/Example/slot.sav";
    assert_eq!(
        snapshot(&next.slot, CURRENT, &next.key).unwrap().unwrap(),
        record(name, b"second")
    );
    assert_eq!(
        snapshot(&next.slot, PREVIOUS, &next.key).unwrap().unwrap(),
        record(name, b"first")
    );
    drop(next);
    assert_eq!(std::fs::read_dir(base.join("state")).unwrap().count(), 0);
    let slot = base.join("Local Saves").join("01".repeat(32));
    std::fs::rename(slot.join(CURRENT), slot.join("aside.cws")).unwrap();
    assert!(Transfer::prepare(base, base, [1; 32]).is_err());
    std::fs::rename(slot.join(PREVIOUS), slot.join(CURRENT)).unwrap();
    assert_eq!(
        open().original.as_deref(),
        Some(record(name, b"first").as_slice())
    );
    let other = Transfer::prepare(base, base, [2; 32]).unwrap();
    assert!(other.original.is_none());
}

#[test]
fn local_save_rejects_incomplete_empty_or_untrusted_exports_without_rotation() {
    let dir = fixture();
    let base = dir.path();
    let open = || Transfer::prepare(base, base, [3; 32]).unwrap();
    let first = open();
    let data = record("Documents/My Games/Foo/slot.dat", b"good");
    export(&first, &data);
    first.commit().unwrap();
    drop(first);
    let next = open();
    assert!(next.commit().is_err()); // still CWI1
    export(&next, b"");
    assert_eq!(next.commit().unwrap_err().to_string(), EMPTY);
    export(&next, &data);
    next.exchange.file.write_all_at(&[0; 32], 4).unwrap();
    assert!(next.commit().is_err());
    export(&next, &data);
    next.exchange
        .file
        .write_all_at(&[0xff], HEADER as u64)
        .unwrap();
    assert!(next.commit().is_err());
    for invalid in [
        record("Saved Games/../etc/escape.sav", b"1"),
        record("Saved Games/game.exe", b"1"),
        record("AppData/Local/Temp/foo.sav", b"1"),
        record("AppData/LocalLow/Steam/login.dat", b"1"),
        record("Saved Games/game.sav", b"MZ"),
        [data.clone(), data.clone()].concat(),
        data[..data.len() - 1].to_vec(),
        vec![0; 5],
    ] {
        export(&next, &invalid);
        assert!(next.commit().is_err());
    }
    assert_eq!(
        snapshot(&next.slot, CURRENT, &next.key).unwrap(),
        Some(data)
    );
    assert!(snapshot(&next.slot, PREVIOUS, &next.key).unwrap().is_none());
    drop(next);
    let slot = base.join("Local Saves").join("03".repeat(32));
    std::fs::write(slot.join(PREVIOUS), b"bad backup").unwrap();
    assert!(Transfer::prepare(base, base, [3; 32]).is_err());
}

#[test]
fn local_save_never_follows_replaced_slots_or_corrupt_current() {
    let dir = fixture();
    let base = dir.path();
    let open = || Transfer::prepare(base, base, [4; 32]);
    let dest = base.join("foreign");
    std::fs::create_dir(&dest).unwrap();
    symlink(&dest, base.join("Local Saves")).unwrap();
    assert!(open().is_err());
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);
    std::fs::remove_file(base.join("Local Saves")).unwrap();
    let t = open().unwrap();
    export(&t, &record("AppData/LocalLow/Example/game.sav", b"x"));
    t.commit().unwrap();
    drop(t);
    let path = base.join("Local Saves").join("04".repeat(32)).join(CURRENT);
    std::fs::write(&path, b"broken").unwrap();
    assert!(open().is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"broken");
}
