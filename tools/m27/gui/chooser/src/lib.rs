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

// ---- the loop guard ------------------------------------------------------------------------------------------------
// A firmware that does not do what BootNext asks starts this menu again. It has to be noticed, and a PC on which the
// other system simply ran must never be taken for one that loops.

/// What was remembered just before restarting into the other system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attempt {
    /// restarts in a row that are known to have come straight back
    pub returns: u8,
    /// restarts in a row after which nothing could tell
    pub unsure: u8,
    /// the entry asked for
    pub entry: u16,
    /// the boot counter (high 32 bits of GetNextMonotonicCount) and the clock at that moment, where there are any
    pub boot: Option<u32>,
    pub at: Option<u64>,
}

/// What this start can see.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub boot_next: Option<u16>,
    pub boot: Option<u32>,
    pub now: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Came {
    /// straight back: the other system did not run
    Back,
    /// something ran in between
    Later,
    Unknown,
}

/// Whether the other system ran since `a`, asked in the order of what can be trusted: BootNext still set (the firmware
/// passed it over), the boot counter (up by one at each reset), the clock, and else nobody knows.
pub fn came(a: &Attempt, s: &Seen) -> Came {
    if s.boot_next == Some(a.entry) {
        return Came::Back;
    }
    if let (Some(then), Some(now)) = (a.boot, s.boot) {
        match now.checked_sub(then) {
            Some(1) => return Came::Back,
            Some(n) if n > 1 => return Came::Later,
            // the same or lower: this counter does not count
            _ => {}
        }
    }
    match (a.at, s.now) {
        (Some(then), Some(now)) if now > then => {
            if now - then < WINDOW {
                Came::Back
            } else {
                Came::Later
            }
        }
        _ => Came::Unknown,
    }
}

/// The counts after this start: (straight back, could not tell).
pub fn counted(last: Option<Attempt>, s: &Seen) -> (u8, u8) {
    match last {
        None => (0, 0),
        Some(a) => match came(&a, s) {
            Came::Back => (a.returns.saturating_add(1), a.unsure),
            Came::Unknown => (a.returns, a.unsure.saturating_add(1)),
            Came::Later => (0, 0),
        },
    }
}

/// Whether to stop restarting by itself: twice known to have come straight back, or three times in a row where it
/// could not be told.
pub fn looping((returns, unsure): (u8, u8)) -> bool {
    returns >= 2 || returns.saturating_add(unsure) >= 3
}

impl Attempt {
    pub fn bytes(&self) -> [u8; 19] {
        let mut b = [0u8; 19];
        b[0] = self.returns;
        b[1] = self.unsure;
        b[2..4].copy_from_slice(&self.entry.to_le_bytes());
        b[4] = u8::from(self.boot.is_some()) | (u8::from(self.at.is_some()) << 1);
        b[5..9].copy_from_slice(&self.boot.unwrap_or(0).to_le_bytes());
        b[9..17].copy_from_slice(&self.at.unwrap_or(0).to_le_bytes());
        b[17..19].copy_from_slice(b"a2");
        b
    }
    pub fn read(b: &[u8]) -> Option<Attempt> {
        if b.len() != 19 || &b[17..19] != b"a2" {
            return None;
        }
        Some(Attempt {
            returns: b[0],
            unsure: b[1],
            entry: u16::from_le_bytes([b[2], b[3]]),
            boot: (b[4] & 1 != 0).then(|| u32::from_le_bytes([b[5], b[6], b[7], b[8]])),
            at: (b[4] & 2 != 0).then(|| u64::from_le_bytes(b[9..17].try_into().unwrap_or_default())),
        })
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

    fn attempt(returns: u8, unsure: u8, boot: Option<u32>, at: Option<u64>) -> Attempt {
        Attempt { returns, unsure, entry: 7, boot, at }
    }
    fn seen(boot_next: Option<u16>, boot: Option<u32>, now: Option<u64>) -> Seen {
        Seen { boot_next, boot, now }
    }

    #[test]
    fn boot_next_still_set_is_a_direct_return_whatever_else_says() {
        let a = attempt(0, 0, Some(10), Some(1000));
        assert_eq!(came(&a, &seen(Some(7), Some(50), Some(900_000))), Came::Back);
        assert_eq!(came(&a, &seen(Some(3), Some(12), None)), Came::Later, "somebody else's next start says nothing");
    }

    #[test]
    fn the_boot_counter_tells_without_a_clock() {
        let a = attempt(0, 0, Some(10), None);
        assert_eq!(came(&a, &seen(None, Some(11), None)), Came::Back);
        assert_eq!(came(&a, &seen(None, Some(12), None)), Came::Later);
        for broken in [Some(10), Some(3), None] {
            assert_eq!(came(&a, &seen(None, broken, None)), Came::Unknown, "{broken:?}");
        }
        // it goes before the clock
        let a = attempt(0, 0, Some(10), Some(1000));
        assert_eq!(came(&a, &seen(None, Some(13), Some(1010))), Came::Later);
    }

    #[test]
    fn the_clock_is_asked_only_when_the_counter_does_not_know() {
        let a = attempt(0, 0, None, Some(1000));
        assert_eq!(came(&a, &seen(None, None, Some(1030))), Came::Back);
        assert_eq!(came(&a, &seen(None, None, Some(5000))), Came::Later);
        for broken in [Some(1000), Some(500), None] {
            assert_eq!(came(&a, &seen(None, None, broken)), Came::Unknown, "{broken:?}");
        }
    }

    /// Plays starts against a firmware: what it does with the counter and the clock, and whether the other system ran.
    /// Returns at which start (1 based) the menu stopped restarting.
    fn play(starts: u32, ran: bool, counter: u8, clock: u8, keeps_next: bool) -> Option<u32> {
        let (mut last, mut boot, mut now) = (None, 100u32, 10_000u64);
        for n in 1..=starts {
            let s = Seen {
                boot_next: (keeps_next && last.is_some()).then_some(7),
                boot: match counter { 0 => Some(boot), 1 => Some(100), _ => None },
                now: match clock { 0 => Some(now), 1 => Some(10_000), _ => None },
            };
            let counts = counted(last, &s);
            if looping(counts) {
                return Some(n);
            }
            last = Some(Attempt { returns: counts.0, unsure: counts.1, entry: 7, boot: s.boot, at: s.now });
            // the other system ran: another reset and much later; or straight back
            boot += if ran { 2 } else { 1 };
            now += if ran { 40_000 } else { 20 };
        }
        None
    }

    #[test]
    fn three_normal_starts_in_a_row_never_stop_the_menu() {
        for counter in 0..3 {
            for clock in 0..3 {
                assert_eq!(play(3, true, counter, clock, false), None, "counter {counter} clock {clock}");
                if counter == 0 || clock == 0 {
                    assert_eq!(play(50, true, counter, clock, false), None, "counter {counter} clock {clock}");
                } else {
                    assert_eq!(play(50, true, counter, clock, false), Some(4), "nothing knows: asks at the fourth");
                }
            }
        }
    }

    #[test]
    fn a_firmware_that_ignores_the_request_never_restarts_for_ever() {
        for counter in 0..3 {
            for clock in 0..3 {
                for keeps_next in [false, true] {
                    let stopped = play(50, false, counter, clock, keeps_next).expect("an endless loop");
                    let knows = keeps_next || counter == 0 || clock == 0;
                    assert_eq!(stopped, if knows { 3 } else { 4 }, "counter {counter} clock {clock} keeps {keeps_next}");
                }
            }
        }
    }

    #[test]
    fn the_sources_can_change_between_starts_and_a_normal_start_clears_the_count() {
        let back = counted(Some(attempt(0, 1, Some(10), None)), &seen(None, Some(11), None));
        assert_eq!(back, (1, 1));
        assert!(!looping(back));
        assert!(looping(counted(Some(attempt(back.0, back.1, None, Some(1000))), &seen(None, None, Some(1020)))));
        assert_eq!(counted(Some(attempt(1, 1, Some(10), None)), &seen(None, Some(20), None)), (0, 0));
        let a = attempt(1, 2, Some(9), None);
        assert_eq!(Attempt::read(&a.bytes()), Some(a));
        assert_eq!(Attempt::read(b"old"), None);
    }
}
