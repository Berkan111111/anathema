//! Moving our loader off the removable path on a drive that is already installed ("Put my other system first"), and
//! back again. Only two files of ours on our own boot partition and the firmware's variables are touched.
//!
//! The order of the steps is chosen so that a power cut between any two leaves at least what started before:
//! first the second copy of the loader, then the entry for it, and only when the firmware has kept that entry does the
//! copy at the removable path go. The way back is the same the other way round.

use crate::efi;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const FALLBACK: &str = "EFI/BOOT/BOOTX64.EFI";
const OWN: &str = "EFI/Anathema/BOOTX64.EFI";
/// The boot order as it was before the first move, kept on our boot partition for the way back.
const SAVED: &str = "anathema/boot-order-before.txt";

/// Our boot partition, as a load option names it.
#[derive(Clone, Copy, Debug)]
pub struct Esp {
    pub number: u32,
    pub first_lba: u64,
    pub sectors: u64,
    pub unique: [u8; 16],
}

impl Esp {
    pub fn option(&self, path: &str) -> Vec<u8> {
        efi::load_option(efi::LABEL, self.number, self.first_lba, self.sectors, self.unique, path)
    }
}

/// Our loader says who it is: its log prefix, and the UTF-16 path of the kernel it loads.
pub fn is_our_loader(bytes: &[u8]) -> bool {
    let has = |n: &[u8]| bytes.windows(n.len()).any(|w| w == n);
    let kernel: Vec<u8> = "\\anathema\\xkernel".encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.starts_with(b"MZ") && has(b"anathema-xboot: ") && has(&kernel)
}

fn ours_at(root: &Path, path: &str) -> bool {
    fs::read(root.join(path)).is_ok_and(|b| is_our_loader(&b))
}

/// Where our loader is now: (at the removable path, at its own path).
pub fn places(root: &Path) -> (bool, bool) {
    (ours_at(root, FALLBACK), ours_at(root, OWN))
}

/// A copy that is whole or not there: written beside, flushed, read back, then given its name.
fn copy(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let (from, to) = (root.join(from), root.join(to));
    let bytes = fs::read(&from).map_err(|e| format!("reading the loader: {e}"))?;
    let dir = to.parent().expect("a file in a folder");
    fs::create_dir_all(dir).map_err(|e| format!("making a folder: {e}"))?;
    let beside: PathBuf = dir.join("LOADER.NEW");
    let write = || -> std::io::Result<()> {
        let mut f = fs::File::create(&beside)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        if fs::read(&beside)? != bytes {
            return Err(std::io::Error::other("it did not read back as written"));
        }
        fs::rename(&beside, &to)?;
        fs::File::open(dir)?.sync_all()
    };
    write().map_err(|e| format!("copying the loader: {e}"))
}

fn order(vars: &Path) -> Option<Vec<u16>> {
    fs::read(vars.join(efi::order_file())).ok().map(|f| efi::parse_order(&f))
}

/// Writes a boot order and reads it back.
fn set_order(vars: &Path, wanted: &[u16]) -> Result<(), String> {
    let mut file = efi::ATTRIBUTES.to_le_bytes().to_vec();
    file.extend(wanted.iter().flat_map(|n| n.to_le_bytes()));
    efi::write_var(vars, &efi::order_file(), &file).map_err(|e| format!("writing the boot order: {e}"))?;
    (order(vars).as_deref() == Some(wanted)).then_some(()).ok_or_else(|| "the firmware did not keep the boot order".to_string())
}

/// Moves our loader off the removable path, if it is still there, and puts the two systems in the chosen order.
/// Returns what the firmware holds afterwards and what was done, one line each.
pub fn choose(root: &Path, vars: &Path, esp: Esp, other: &efi::Loader, macos_first: bool) -> Result<(efi::Arranged, Vec<String>), String> {
    let (at_fallback, at_own) = places(root);
    if !at_fallback && !at_own {
        return Err("our loader is not on this boot partition. Nothing was changed".into());
    }
    let mut said: Vec<String> = efi::snapshot(vars).into_iter().map(|l| format!("before: {l}")).collect();
    let saved = root.join(SAVED);
    if let Some(o) = order(vars).filter(|_| !saved.exists()) {
        let text: Vec<String> = o.iter().map(|n| format!("{n:04X}")).collect();
        fs::write(&saved, text.join(" ")).map_err(|e| format!("saving the old boot order: {e}. Nothing was changed"))?;
    }
    if at_fallback {
        copy(root, FALLBACK, OWN)?;
        said.push(format!("the loader was copied to {OWN}"));
    }
    // a PC that does not take the entries keeps the loader where it was too
    let done = efi::arrange(vars, &esp.option(efi::OWN_PATH), esp.unique, other, macos_first)?;
    said.push(format!("boot entries: macOS Boot{:04X}, {} Boot{:04X}; {}", done.ours, other.label, done.other, if done.kept { "the order is as chosen" } else { "the PC did not keep the chosen order, the old one is back" }));
    if at_fallback {
        fs::rename(root.join(FALLBACK), root.join("anathema/removed-fallback.efi")).map_err(|e| format!("taking the loader from the removable path: {e}"))?;
        said.push(format!("{FALLBACK} is gone from this boot partition, so the PC no longer picks it up by itself"));
    }
    said.extend(efi::remove_firmware_fallback(vars, esp.unique));
    Ok((done, said))
}

/// The way back: the loader at the removable path again, our entry pointing there, the old boot order.
pub fn move_back(root: &Path, vars: &Path, esp: Esp) -> Result<Vec<String>, String> {
    let (at_fallback, at_own) = places(root);
    if !at_fallback && !at_own {
        return Err("our loader is not on this boot partition. Nothing was changed".into());
    }
    if !at_fallback && root.join(FALLBACK).exists() {
        return Err(format!("there is another system's file at {FALLBACK}. Nothing was changed"));
    }
    let mut said: Vec<String> = efi::snapshot(vars).into_iter().map(|l| format!("before: {l}")).collect();
    if !at_fallback {
        copy(root, OWN, FALLBACK)?;
        said.push(format!("the loader was copied to {FALLBACK}: the PC can start this drive by itself again, and may do so first"));
    }
    for n in efi::ours_numbers(vars, esp.unique) {
        efi::write_var(vars, &efi::entry_file(n), &efi::variable(&esp.option(efi::LOADER_PATH))).map_err(|e| format!("writing the boot entry: {e}"))?;
    }
    if let (Ok(text), Some(now)) = (fs::read_to_string(root.join(SAVED)), order(vars)) {
        // the old order, with whatever has come since behind it
        let mut wanted: Vec<u16> = text.split_whitespace().filter_map(|n| u16::from_str_radix(n, 16).ok()).filter(|n| now.contains(n)).collect();
        wanted.extend(now.iter().filter(|n| !wanted.contains(n)).copied().collect::<Vec<_>>());
        match set_order(vars, &wanted) {
            Ok(()) => said.push("the boot order is as it was before".into()),
            Err(e) => said.push(e),
        }
        let _ = fs::remove_file(root.join(SAVED));
    }
    if at_own {
        fs::remove_file(root.join(OWN)).map_err(|e| format!("removing the second copy: {e}"))?;
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ESP: Esp = Esp { number: 1, first_lba: 2048, sectors: 409_600, unique: [7; 16] };

    fn loader() -> Vec<u8> {
        let mut b = b"MZ....anathema-xboot: ....".to_vec();
        b.extend("\\anathema\\xkernel".encode_utf16().flat_map(u16::to_le_bytes));
        b
    }
    fn folder(name: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("anathema-move-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (root, vars) = (d.join("esp"), d.join("vars"));
        for f in [root.join("EFI/BOOT"), root.join("anathema"), vars.clone()] {
            fs::create_dir_all(f).unwrap();
        }
        fs::write(root.join(FALLBACK), loader()).unwrap();
        (root, vars)
    }
    fn put(vars: &Path, name: String, value: &[u8]) {
        fs::write(vars.join(name), efi::variable(value)).unwrap();
    }
    fn windows() -> Vec<u8> {
        efi::load_option("Windows Boot Manager", 1, 2048, 204_800, [1; 16], "\\EFI\\Microsoft\\Boot\\bootmgfw.efi")
    }
    /// a beta1 installation beside Windows: our loader at the removable path, our entry for it, a next start waiting
    fn beta1(name: &str) -> (PathBuf, PathBuf) {
        let (root, vars) = folder(name);
        put(&vars, efi::entry_file(0), &windows());
        put(&vars, efi::entry_file(1), &ESP.option(efi::LOADER_PATH));
        put(&vars, efi::order_file(), &[1, 0, 0, 0]);
        put(&vars, efi::next_file(), &1u16.to_le_bytes());
        (root, vars)
    }

    fn win() -> efi::Loader {
        efi::Loader { label: "Windows Boot Manager".into(), partition: 1, first_lba: 2048, sectors: 204_800, unique: [1; 16], path: "\\EFI\\Microsoft\\Boot\\bootmgfw.efi".into() }
    }

    #[test]
    fn either_system_can_be_first_and_the_way_back_restores_it() {
        let (root, vars) = beta1("there");
        choose(&root, &vars, ESP, &win(), false).unwrap();
        assert_eq!(places(&root), (false, true));
        assert_eq!(order(&vars), Some(vec![0, 1]));
        assert!(!vars.join(efi::next_file()).exists());
        assert_eq!(fs::read(vars.join(efi::entry_file(0))).unwrap(), efi::variable(&windows()));
        choose(&root, &vars, ESP, &win(), true).unwrap();
        assert_eq!((places(&root), order(&vars)), ((false, true), Some(vec![1, 0])));
        move_back(&root, &vars, ESP).unwrap();
        assert_eq!(places(&root), (true, false));
        assert_eq!(order(&vars), Some(vec![1, 0]));
        assert_eq!(fs::read(vars.join(efi::entry_file(1))).unwrap(), efi::variable(&ESP.option(efi::LOADER_PATH)));
    }

    #[test]
    fn nothing_of_somebody_elses_is_moved_or_replaced() {
        let (root, vars) = beta1("notours");
        fs::write(root.join(FALLBACK), b"MZ another system").unwrap();
        assert!(choose(&root, &vars, ESP, &win(), false).is_err());
        assert_eq!(fs::read(root.join(FALLBACK)).unwrap(), b"MZ another system");
        fs::create_dir_all(root.join("EFI/Anathema")).unwrap();
        fs::write(root.join(OWN), loader()).unwrap();
        assert!(move_back(&root, &vars, ESP).is_err());
        assert_eq!(fs::read(root.join(FALLBACK)).unwrap(), b"MZ another system");
    }

    #[test]
    fn a_pc_that_refuses_the_entry_keeps_the_loader_where_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let (root, vars) = beta1("refuses");
        for f in [efi::entry_file(1), efi::order_file()] {
            fs::set_permissions(vars.join(f), fs::Permissions::from_mode(0o444)).unwrap();
        }
        if unsafe { libc::geteuid() } != 0 {
            assert!(choose(&root, &vars, ESP, &win(), false).is_err());
            assert!(places(&root).0, "still where a firmware finds it");
        }
    }

    /// A power cut: whatever step it stops after, the loader is somewhere that something points at.
    #[test]
    fn every_stop_on_the_way_leaves_a_system_that_starts() {
        let can_start = |root: &Path, vars: &Path| {
            let (fallback, own) = places(root);
            let entry = fs::read(vars.join(efi::entry_file(1))).unwrap();
            fallback || (own && entry == efi::variable(&ESP.option(efi::OWN_PATH)) && order(vars).unwrap().contains(&1))
        };
        // the states between the steps of choose, in order
        let (root, vars) = beta1("cut");
        assert!(can_start(&root, &vars));
        copy(&root, FALLBACK, OWN).unwrap();
        assert!(can_start(&root, &vars));
        efi::arrange(&vars, &ESP.option(efi::OWN_PATH), ESP.unique, &win(), false).unwrap();
        assert!(can_start(&root, &vars));
        fs::rename(root.join(FALLBACK), root.join("anathema/removed-fallback.efi")).unwrap();
        assert!(can_start(&root, &vars));
        // and of the way back: the fallback copy comes first
        copy(&root, OWN, FALLBACK).unwrap();
        assert!(can_start(&root, &vars));
        fs::write(vars.join(efi::entry_file(1)), efi::variable(&ESP.option(efi::LOADER_PATH))).unwrap();
        assert!(can_start(&root, &vars));
    }
}
