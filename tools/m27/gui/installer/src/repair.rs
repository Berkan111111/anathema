//! Changing the drivers of a system that is already installed: the files on its boot partition are swapped, and the
//! ones they replace are kept, so a driver that stops macOS from starting can be taken back from the USB drive.

use std::fs;
use std::io::Write;
use std::path::Path;

/// The boot files that carry the drivers, and the name each one's predecessor is kept under.
const FILES: [(&str, &str); 3] = [("xkernel", "xkernel.prev"), ("xkc.bin", "xkc.prev"), ("xargs.txt", "xargs.prev")];

/// The kernel arguments that go with a driver, set for what the new collection holds; everything else stays.
pub fn arguments(old: &str, display: bool, platform: bool) -> String {
    let had_fb = old.split_whitespace().find(|a| a.starts_with("anfb="));
    let mut args: Vec<&str> = old.split_whitespace().filter(|a| !a.starts_with("anfb=") && !a.starts_with("anacpi_events=")).collect();
    if display {
        args.push(had_fb.unwrap_or("anfb=5"));
    }
    if platform {
        args.push("anacpi_events=1");
    }
    args.join(" ")
}

fn write_synced(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut f = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(data).and_then(|_| f.sync_all()).map_err(|e| format!("{}: {e}", path.display()))
}

/// Puts `new/xkernel` and `new/xkc.bin` onto the boot partition mounted at `esp`. Every new file is written beside the
/// old one first, so running out of room changes nothing.
pub fn replace(esp: &Path, new: &Path, display: bool, platform: bool) -> Result<(), String> {
    let dir = esp.join("anathema");
    let args = fs::read_to_string(dir.join("xargs.txt")).map_err(|_| "this boot partition has no finished installation".to_string())?;
    if !dir.join("xkc.bin").is_file() || !dir.join("xkernel").is_file() {
        return Err("this boot partition has no finished installation".into());
    }
    // one step back is kept; the older one makes room
    for (_, prev) in FILES {
        let _ = fs::remove_file(dir.join(prev));
    }
    let staged = |name: &str| dir.join(format!("{name}.new"));
    let written = (|| {
        for name in ["xkernel", "xkc.bin"] {
            let data = fs::read(new.join(name)).map_err(|e| format!("{name}: {e}"))?;
            write_synced(&staged(name), &data)?;
        }
        write_synced(&staged("xargs.txt"), arguments(&args, display, platform).as_bytes())
    })();
    if let Err(e) = written {
        for (name, _) in FILES {
            let _ = fs::remove_file(staged(name));
        }
        return Err(format!("nothing was changed: {e}"));
    }
    for (name, prev) in FILES {
        fs::rename(dir.join(name), dir.join(prev)).and_then(|_| fs::rename(staged(name), dir.join(name))).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

/// Swaps the kept files back in. Doing it twice returns to where it started.
pub fn restore(esp: &Path) -> Result<(), String> {
    let dir = esp.join("anathema");
    if FILES.iter().any(|(_, prev)| !dir.join(prev).is_file()) {
        return Err("there are no earlier drivers to go back to on this drive".into());
    }
    for (name, prev) in FILES {
        let (now, prev, aside) = (dir.join(name), dir.join(prev), dir.join(format!("{name}.swap")));
        // `now` may be missing if power was lost in the middle of an earlier swap
        if now.is_file() {
            fs::rename(&now, &aside).map_err(|e| format!("{name}: {e}"))?;
        }
        fs::rename(&prev, &now).map_err(|e| format!("{name}: {e}"))?;
        if aside.is_file() {
            fs::rename(&aside, &prev).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drivers_are_swapped_and_taken_back() {
        let root = std::env::temp_dir().join(format!("anathema-repair-{}", std::process::id()));
        let (esp, new) = (root.join("esp"), root.join("new"));
        fs::create_dir_all(esp.join("anathema")).unwrap();
        fs::create_dir_all(&new).unwrap();
        let read = |n: &str| fs::read_to_string(esp.join("anathema").join(n)).unwrap();
        assert!(restore(&esp).is_err());
        assert!(replace(&esp, &new, true, true).is_err(), "an empty partition is left alone");
        for (n, t) in [("xkernel", "k1"), ("xkc.bin", "c1"), ("xargs.txt", "-v anfb=1 mine=2")] {
            fs::write(esp.join("anathema").join(n), t).unwrap();
        }
        assert!(replace(&esp, &new, true, true).is_err(), "no new kernel: nothing changes");
        assert_eq!(read("xkc.bin"), "c1");
        fs::write(new.join("xkernel"), "k2").unwrap();
        fs::write(new.join("xkc.bin"), "c2").unwrap();
        replace(&esp, &new, true, true).unwrap();
        assert_eq!((read("xkc.bin"), read("xargs.txt")), ("c2".into(), "-v mine=2 anfb=1 anacpi_events=1".into()));
        restore(&esp).unwrap();
        assert_eq!((read("xkc.bin"), read("xargs.txt")), ("c1".into(), "-v anfb=1 mine=2".into()));
        restore(&esp).unwrap();
        assert_eq!(read("xkc.bin"), "c2");
        let _ = fs::remove_dir_all(&root);
    }
}
