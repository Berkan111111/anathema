#![cfg(unix)]
//! `export-logs`: the start log and the install log go to the account that asked, and nobody else.
mod common;
use anathema_update::updater::{Outcome, Updater};
use common::*;
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

struct Rig {
    env: Env,
    esp: Opener,
}

impl Rig {
    fn new(extra: &[(&str, &[u8])]) -> Rig {
        let base = standard_files();
        let mut files: Vec<(&str, &[u8])> = base.iter().map(|(p, d)| (*p, d.as_slice())).collect();
        files.extend_from_slice(extra);
        Rig { env: Env::new(), esp: Opener::new(make_image(36, &files)) }
    }
    fn ask(&self, name: &str) -> Vec<Outcome> {
        let dir = self.env.root().join("Library/Anathema/Updates/requests");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), br#"{"action":"export-logs"}"#).unwrap();
        let mut u = Updater::new(self.env.root(), key().verifying_key(), &self.esp);
        u.owner_ok = &|_| true;
        u.process_queue()
    }
    fn out(&self) -> PathBuf {
        self.env.root().join("Library/Anathema/Updates/logs")
    }
    fn index(&self) -> Value {
        serde_json::from_slice(&fs::read(self.out().join("index.json")).unwrap()).unwrap()
    }
}

#[test]
fn both_logs_are_handed_to_the_asker_alone_and_the_boot_partition_is_not_written() {
    let r = Rig::new(&[
        ("anathema/boot.log", b"anathema-xboot boot log\n"),
        ("anathema-install-log/installer.log", b"installed\n"),
        ("anathema/report.txt", b"not asked for"),
    ]);
    let me = fs::metadata(r.env.root()).unwrap().uid();
    let outcomes = r.ask("1-a.json");
    assert_eq!(outcomes[0], Outcome::Done);
    assert_eq!(r.index(), json!({"request": "1-a.json", "files": ["boot.log", "installer.log"], "read": true}));
    assert_eq!(fs::read(r.out().join("boot.log")).unwrap(), b"anathema-xboot boot log\n");
    assert_eq!(fs::read(r.out().join("installer.log")).unwrap(), b"installed\n");
    assert!(!r.out().join("report.txt").exists());
    let dir = fs::metadata(r.out()).unwrap();
    assert_eq!((dir.permissions().mode() & 0o777, dir.uid()), (0o700, me));
    for name in ["boot.log", "installer.log", "index.json"] {
        assert_eq!(fs::metadata(r.out().join(name)).unwrap().permissions().mode() & 0o777, 0o600, "{name}");
    }
    assert_eq!(r.esp.writes.load(Ordering::SeqCst), 0, "nothing is written to the boot partition");
    assert!(!r.env.root().join("Library/Anathema/Updates/status.json").exists(), "the last update's result stays");
}

#[test]
fn a_missing_log_is_left_out_and_an_old_folder_or_link_is_replaced() {
    let r = Rig::new(&[("anathema/boot.log", b"start\n")]);
    let elsewhere = r.env.dir.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("keep"), b"x").unwrap();
    fs::create_dir_all(r.out().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, r.out()).unwrap();
    r.ask("2-b.json");
    assert_eq!(r.index()["files"], json!(["boot.log"]));
    assert_eq!(fs::read(elsewhere.join("keep")).unwrap(), b"x");
    assert!(!elsewhere.join("boot.log").exists());
    fs::write(r.out().join("installer.log"), b"stale").unwrap();
    r.ask("3-c.json");
    assert_eq!(r.index()["request"], "3-c.json");
    assert!(!r.out().join("installer.log").exists());
}

#[test]
fn only_the_end_of_a_very_long_log_is_kept() {
    let long: Vec<u8> = (0..(3 << 20)).map(|i| (i % 251) as u8).collect();
    let r = Rig::new(&[("anathema/boot.log", &long)]);
    r.ask("4-d.json");
    assert_eq!(fs::read(r.out().join("boot.log")).unwrap(), long[long.len() - (2 << 20)..]);
}
