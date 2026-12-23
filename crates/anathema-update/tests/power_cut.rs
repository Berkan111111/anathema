//! The power goes away after any write an update or an undo makes to the boot partition, also when the drive had not yet
//! kept some of the writes since it was last told to. At each such moment the firmware must find a whole loader, and the
//! next starts must end with files of one version.
mod common;
use anathema_update::updater::{Outcome, Updater};
use anathema_xboot::update::{check, Esp, Outcome as Loader, PENDING};
use common::*;
use common::image::Image;
use std::collections::BTreeMap;

const SET: [&str; 4] = ["EFI/BOOT/BOOTX64.EFI", "anathema/xkernel", "anathema/xkc.bin", "anathema/xargs.txt"];

fn updater<'a>(env: &Env, op: &'a Opener, session: &str) -> Updater<'a> {
    let mut u = Updater::new(env.root(), key().verifying_key(), op);
    u.session = session.into();
    u
}

fn apply(env: &Env, op: &Opener) {
    let files = standard_update();
    let dir = env.staged("up");
    write_update(&dir, &manifest_json("0.2.0", Some("0.1.0"), &files), &files);
    assert_eq!(updater(env, op, "one").apply(dir.to_str().unwrap()), Outcome::Done);
}

fn set(all: &BTreeMap<String, Vec<u8>>) -> Vec<Option<Vec<u8>>> {
    SET.iter().map(|p| all.iter().find(|(k, _)| k.eq_ignore_ascii_case(p)).map(|(_, v)| v.clone())).collect()
}

/// What the drive can hold after a cut at each write of the log: all up to there, or of the writes since it last had to
/// keep everything only the newest. With what the watched files on the volume held then.
fn cuts(start: &Mem, op: &Opener, see: &mut dyn FnMut(&str, &Mem, &[Option<Vec<u8>>])) {
    let log = op.log.lock().unwrap();
    let (kept, mut open) = (start.deep_clone(), Vec::<&Write1>::new());
    let put = |m: &Mem, w: &Write1| m.data.lock().unwrap()[w.at as usize..][..w.data.len()].copy_from_slice(&w.data);
    let mut seen = 0;
    for (n, w) in log.iter().enumerate() {
        let Some(w) = w else {
            open.drain(..).for_each(|w| put(&kept, w));
            continue;
        };
        open.push(w);
        for only in [false, true] {
            let m = kept.deep_clone();
            open.iter().filter(|x| !only || std::ptr::eq(**x, w)).for_each(|x| put(&m, x));
            see(&format!("cut at {n}{}", if only { ", the writes before it lost" } else { "" }), &m, &w.files);
            seen += 1;
        }
    }
    assert!(seen > 60, "{seen}");
}

/// The files of the old version, of the new one, and none that is anything else.
fn whole_files(at: &str, m: &Mem, old: &[Option<Vec<u8>>], new: &[Option<Vec<u8>>]) {
    for (i, f) in set(&snapshot(m)).iter().enumerate() {
        assert!(*f == old[i] || *f == new[i], "{at}: {} is lost or torn", SET[i]);
    }
}

/// A new update, its undo and an update over one that was undone: no cut leaves a file missing or torn, and a system that
/// does not start any more gets the old files back from the loader.
#[test]
fn no_cut_loses_a_file() {
    let (env, start) = (Env::new(), standard_image());
    let op = Opener::new(start.deep_clone());
    apply(&env, &op);
    let (old, new) = (set(&snapshot(&start)), set(&snapshot(&op.mem)));
    assert!(old != new && old.iter().chain(&new).all(|f| f.is_some()));
    cuts(&start, &op, &mut |at, m, _| {
        whole_files(at, m, &old, &new);
        // a cut before the update was noted leaves nothing to undo: the old files are in use
        let mut tries = 0;
        while Image(m.clone()).exists(PENDING) == Some(true) {
            if check(&mut Image(m.clone()), &mut String::new()) == Loader::Nothing {
                break; // the note itself was cut short: no file was touched yet
            }
            tries += 1;
            assert!(tries < 6, "{at}: still not undone");
        }
        assert_eq!(set(&snapshot(m)), old, "{at}: after the loader's undo");
    });

    assert_eq!(updater(&env, &op, "two").confirm(), Outcome::Done);
    let start = op.mem.deep_clone();
    op.log.lock().unwrap().clear();
    assert_eq!(updater(&env, &op, "two").rollback(), Outcome::Done);
    assert_eq!(set(&snapshot(&op.mem)), old);
    cuts(&start, &op, &mut |at, m, _| whole_files(at, m, &old, &new));
}

/// A start after a cut, on a Mac that comes up all the same. It must not go on with files of both versions, and what the
/// record says is installed must be what is on the boot partition.
#[test]
fn a_cut_never_leaves_files_of_two_versions() {
    let (env, start) = (Env::new(), standard_image());
    let (old_install, applied) = (env.install(), env.root().join("Library/Anathema/Updates/applied.json"));
    let mut op = Opener::new(start.deep_clone());
    op.watch = vec![env.install_path(), applied.clone()];
    let restart = |at: &str, m: &Mem, files: &[Option<Vec<u8>>], old: &[Option<Vec<u8>>], new: &[Option<Vec<u8>>]| {
        let e = Env::new();
        let updates = e.root().join("Library/Anathema/Updates");
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::write(e.install_path(), files[0].as_ref().unwrap()).unwrap();
        if let Some(a) = &files[1] {
            std::fs::write(updates.join("applied.json"), a).unwrap();
        }
        let again = Opener::new(m.clone());
        check(&mut Image(m.clone()), &mut String::new());
        let o = updater(&e, &again, "two").confirm();
        assert_ne!(o, Outcome::Failed, "{at}");
        let now = set(&snapshot(m));
        assert!(now == old || now == new, "{at}: files of two versions, and the helper says {}", if updates.join("status.json").exists() { e.status()["message"].to_string() } else { "nothing".into() });
        let says = e.install()["system"].clone();
        assert_eq!(says, if now == new { "0.2.0" } else { old_install["system"].as_str().unwrap() }, "{at}");
        assert!(!snapshot(m).keys().any(|k| k.ends_with("update-pending")), "{at}");
    };
    apply(&env, &op);
    let (old, new) = (set(&snapshot(&start)), set(&snapshot(&op.mem)));
    cuts(&start, &op, &mut |at, m, files| restart(&format!("update, {at}"), m, files, &old, &new));

    assert_eq!(updater(&env, &op, "two").confirm(), Outcome::Done);
    let start = op.mem.deep_clone();
    op.log.lock().unwrap().clear();
    assert_eq!(updater(&env, &op, "two").rollback(), Outcome::Done);
    cuts(&start, &op, &mut |at, m, files| restart(&format!("undo, {at}"), m, files, &old, &new));
}
