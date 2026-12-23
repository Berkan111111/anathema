//! The rules of the start menu, apart from the firmware so they can be tested on the host.
#![cfg_attr(not(test), no_std)]

extern crate alloc;

use alloc::string::String;

/// The installer finds this in the built program to know the file is ours.
pub const MARKER: &str = "anathema-start-menu 1";
pub const SECONDS: u32 = 5;
/// Two returns within this many seconds: the firmware does not do what BootNext asks.
pub const WINDOW: u64 = 90;

/// Whether a program is Anathema's kernel loader, told the way the updater tells it. The menu itself must never match:
/// an updater would take it for the loader and write over it.
pub fn is_loader(data: &[u8]) -> bool {
    let has = |n: &[u8]| data.windows(n.len()).any(|w| w == n);
    // put together while running, from halves the compiler cannot join, so that neither string is in this program
    use core::hint::black_box;
    // (stored back to front: stored forwards, the two halves ended up side by side)
    let prefix: alloc::vec::Vec<u8> = black_box(b" :toobx-amehtana").iter().rev().copied().collect();
    let kernel: alloc::vec::Vec<u8> = [black_box("\\anathema\\"), black_box("xkernel")].concat().encode_utf16().flat_map(u16::to_le_bytes).collect();
    data.starts_with(b"MZ") && has(&prefix) && has(&kernel)
}

/// `\anathema\start.cfg`, written by the installer: one `key=value` a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub macos_first: bool,
    /// what to call the other system
    pub name: String,
    /// its boot partition's unique id as the partition table stores it
    pub partition: [u8; 16],
    /// its loader, with backslashes
    pub path: String,
}

pub fn parse(text: &str) -> Option<Settings> {
    let mut s = Settings::default();
    let (mut default, mut part) = (false, false);
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else { continue };
        match key {
            "default" => {
                s.macos_first = match value {
                    "macos" => true,
                    "other" => false,
                    _ => return None,
                };
                default = true;
            }
            "name" => s.name = value.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).take(48).collect(),
            "part" => {
                if value.len() != 32 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                for (i, b) in s.partition.iter_mut().enumerate() {
                    *b = u8::from_str_radix(&value[2 * i..2 * i + 2], 16).ok()?;
                }
                part = true;
            }
            "path" => s.path = value.into(),
            _ => {}
        }
    }
    (default && part && !s.name.is_empty() && s.path.starts_with('\\')).then_some(s)
}

/// What the installer writes.
pub fn write(s: &Settings) -> String {
    let part: String = s.partition.iter().map(|b| alloc::format!("{b:02x}")).collect();
    alloc::format!("default={}\nname={}\npart={part}\npath={}\n", if s.macos_first { "macos" } else { "other" }, s.name, s.path)
}

/// Whether a path names OpenCore's own program.
pub fn is_opencore(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with("opencore.efi") || p.contains("\\efi\\oc\\")
}

/// A clock that can be trusted to say what happened a minute ago. None: the firmware gave no time, or a date before
/// this program was written, which is what a PC with an empty clock battery comes up with (often the same at every
/// start).
pub fn usable_clock(year: u16, month: u8, seconds: u64) -> Option<u64> {
    ((year, month) >= (2026, 12)).then_some(seconds)
}

/// The loop guard. `last` is what was remembered at the last restart into the other system: how many times in a row,
/// and when. Returns what to remember before restarting once more, or None: we keep coming back, stop trying. Without a
/// clock nothing is counted, and a time that has not moved is no sign of a restart: a wrong "it keeps coming back"
/// would keep the PC from starting by itself for good.
pub fn may_restart(last: Option<(u8, u64)>, now: Option<u64>) -> Option<(u8, u64)> {
    let Some(now) = now else { return Some((0, 0)) };
    match last {
        Some((count, at)) if count > 0 && now > at && now - at < WINDOW => (count < 2).then_some((count + 1, now)),
        _ => Some((1, now)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_as_written_and_anything_else_is_nothing() {
        let s = Settings { macos_first: false, name: "Windows on Samsung SSD 870".into(), partition: [0xab; 16], path: "\\EFI\\Microsoft\\Boot\\bootmgfw.efi".into() };
        assert_eq!(parse(&write(&s)), Some(s));
        for bad in ["", "default=other", "default=both\nname=a\npart=00000000000000000000000000000000\npath=\\a", "default=other\nname=a\npart=zz\npath=\\a"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn opencore_is_told_by_its_path() {
        assert!(is_opencore("\\EFI\\OC\\OpenCore.efi") && is_opencore("\\EFI\\oc\\Bootstrap.efi"));
        assert!(!is_opencore("\\EFI\\Microsoft\\Boot\\bootmgfw.efi") && !is_opencore(""));
    }

    #[test]
    fn a_firmware_that_ignores_the_request_is_noticed_on_the_second_return() {
        let first = may_restart(None, Some(1000)).unwrap();
        let second = may_restart(Some(first), Some(1030)).unwrap();
        assert_eq!(may_restart(Some(second), Some(1060)), None);
        assert_eq!(may_restart(Some(second), Some(2000)), Some((1, 2000)), "a later start is a new attempt");
        assert_eq!(may_restart(Some((2, 5000)), Some(1000)), Some((1, 1000)), "a clock that went back");
    }

    #[test]
    fn without_a_clock_nothing_is_ever_counted() {
        // GetTime fails: the menu never decides that it is looping
        let mut last = None;
        for _ in 0..10 {
            last = Some(may_restart(last, None).expect("never refused"));
        }
        assert_eq!(usable_clock(2000, 1, 5), None);
        assert_eq!(usable_clock(2025, 6, 5), None);
        assert_eq!(usable_clock(2027, 1, 5), Some(5));
    }

    #[test]
    fn a_clock_that_starts_at_the_same_time_every_day_never_locks_the_menu() {
        // an empty battery: an old date, so not usable at all
        assert_eq!(may_restart(Some((2, 100)), usable_clock(2019, 1, 100)), Some((0, 0)));
        // and even a date that passes: the same second again is no sign of a restart
        let mut last = None;
        for _ in 0..10 {
            last = Some(may_restart(last, Some(7777)).expect("never refused"));
        }
    }

    #[test]
    fn three_normal_starts_in_a_row_are_no_loop() {
        let mut last = None;
        for start in [1_000, 5_000, 90_000] {
            last = Some(may_restart(last, Some(start)).expect("a normal start"));
            assert_eq!(last, Some((1, start)));
        }
    }
}
