//! Temporary: what Windows answers to a write on a disk that is offline, read-only, detached or ejected.
#![cfg(windows)]

use anathema_flash::{identity, platform};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::System::Ioctl as io;

fn ps(script: &str) -> String {
    let o = Command::new(platform::system_exe("WindowsPowerShell\\v1.0\\powershell.exe")).args(["-NoProfile", "-NonInteractive", "-Command", &format!("$ProgressPreference='SilentlyContinue'; {script}")]).output().unwrap();
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).trim().to_string()
}

fn diskpart(dir: &Path, script: &str) {
    let file = dir.join("dp.txt");
    std::fs::write(&file, script).unwrap();
    let o = Command::new(platform::system_exe("diskpart.exe")).arg("/s").arg(&file).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
}

fn say(t: String) {
    let _ = writeln!(std::io::stderr(), "[probe] {t}");
}

fn code<T>(r: std::io::Result<T>) -> String {
    r.map(|_| "ok".to_string()).unwrap_or_else(|e| format!("error {:?}: {e}", e.raw_os_error()))
}

fn try_io(what: &str, f: &mut std::fs::File) {
    let buf = vec![0x5Au8; 1 << 20];
    let w = f.seek(SeekFrom::Start(0)).and_then(|_| f.write_all(&buf));
    let mut back = vec![0u8; 4096];
    let r = f.seek(SeekFrom::Start(0)).and_then(|_| f.read_exact(&mut back));
    let check = identity::ioctl(f, io::IOCTL_STORAGE_CHECK_VERIFY, &[], 0);
    let who = identity::of_handle(f);
    say(format!("{what}: write {} | read {} | check_verify {} | identity {}", code(w), code(r), code(check), who.map(|i| format!("size {} attachment {}", i.size, i.attachment)).unwrap_or_else(|e| e)));
}

#[test]
fn probe() {
    let tmp = tempfile::tempdir_in(std::env::var_os("RUNNER_TEMP").unwrap()).unwrap();
    let dir = PathBuf::from(tmp.path().canonicalize().unwrap().display().to_string().trim_start_matches("\\\\?\\"));
    let path = dir.join("p.vhd");
    let select = format!("select vdisk file=\"{}\"\n", path.display());
    diskpart(&dir, &format!("create vdisk file=\"{}\" maximum=2048 type=fixed\n", path.display()));
    let attach = || {
        diskpart(&dir, &format!("{select}attach vdisk\n"));
        std::thread::sleep(std::time::Duration::from_secs(3));
        let n = ps(&format!("(Get-Disk | Where-Object Location -eq '{}').Number", path.display()));
        say(format!("attached as disk {n}: {}", ps(&format!("Get-Disk -Number {n} | ForEach-Object {{ \"$($_.OperationalStatus) offline=$($_.IsOffline) reason=$($_.OfflineReason) ro=$($_.IsReadOnly)\" }}"))));
        n
    };
    let open = |n: &str| platform::open_for_write(Path::new(&format!("\\\\.\\PhysicalDrive{n}")), true);
    let mut n = attach();
    say(format!("online: {}", ps(&format!("Set-Disk -Number {n} -IsOffline $false; Initialize-Disk -Number {n} -PartitionStyle GPT; $null = New-Partition -DiskNumber {n} -Size 600MB -AssignDriveLetter | Format-Volume -FileSystem FAT32 -Confirm:$false"))));
    let mut f = open(&n).unwrap();
    say(format!("clear: {}", code(platform::clear(&f, &[]))));
    try_io("1 right after clear", &mut f);
    for _ in 0..30 {
        let c = platform::clear(&f, &[]);
        let w = f.seek(SeekFrom::Start(0)).and_then(|_| f.write_all(&vec![0u8; 4096]));
        if c.is_err() || w.is_err() {
            say(format!("1b clear {} write {}", code(c), code(w)));
        }
    }
    say("1b done: 30 clears each followed at once by a write".into());
    drop(f);

    say(format!("set offline: {}", ps(&format!("Set-Disk -Number {n} -IsOffline $true; (Get-Disk -Number {n}).OperationalStatus"))));
    match open(&n) {
        Ok(mut f) => {
            try_io("2 offline, opened while offline", &mut f);
            say(format!("2 clear on offline: {}", code(platform::clear(&f, &[]))));
            try_io("2b offline after clear", &mut f);
        }
        Err(e) => say(format!("2 offline: open failed {e:?}")),
    }
    ps(&format!("Set-Disk -Number {n} -IsOffline $false"));

    let mut f = open(&n).unwrap();
    say(format!("set offline with a handle open: {}", ps(&format!("Set-Disk -Number {n} -IsOffline $true; (Get-Disk -Number {n}).OperationalStatus"))));
    try_io("3 offline after the open", &mut f);
    ps(&format!("Set-Disk -Number {n} -IsOffline $false"));
    try_io("3b online again, same handle", &mut f);
    drop(f);

    say(format!("set read-only: {}", ps(&format!("Set-Disk -Number {n} -IsReadOnly $true"))));
    let mut f = open(&n);
    match &mut f {
        Ok(f) => try_io("4 read-only", f),
        Err(e) => say(format!("4 read-only: open failed {e:?}")),
    }
    drop(f);
    ps(&format!("Set-Disk -Number {n} -IsReadOnly $false"));

    let mut f = open(&n).unwrap();
    diskpart(&dir, &format!("{select}detach vdisk\n"));
    try_io("5 detached under the handle", &mut f);
    n = attach();
    try_io("5b attached again, old handle", &mut f);
    drop(f);

    let mut f = open(&n).unwrap();
    for (name, c) in [("IOCTL_STORAGE_EJECT_MEDIA", io::IOCTL_STORAGE_EJECT_MEDIA), ("IOCTL_STORAGE_MEDIA_REMOVAL", io::IOCTL_STORAGE_MEDIA_REMOVAL)] {
        say(format!("6 {name}: {}", code(identity::ioctl(&f, c, &[1], 0))));
        try_io("6 after it", &mut f);
    }
    drop(f);
    diskpart(&dir, &format!("{select}detach vdisk\n"));

    // as with two sticks written by 0.1.0: the same disk id twice, so Windows keeps the second one offline
    let mut n = attach();
    say(format!("7 make a table: {}", ps(&format!("Set-Disk -Number {n} -IsOffline $false; Initialize-Disk -Number {n} -PartitionStyle GPT -ErrorAction SilentlyContinue; $null = New-Partition -DiskNumber {n} -Size 600MB; (Get-Disk -Number {n}).Guid"))));
    diskpart(&dir, &format!("{select}detach vdisk\n"));
    let twin = dir.join("twin.vhd");
    std::fs::copy(&path, &twin).unwrap();
    n = attach();
    let other = format!("select vdisk file=\"{}\"\n", twin.display());
    diskpart(&dir, &format!("{other}attach vdisk\n"));
    std::thread::sleep(std::time::Duration::from_secs(3));
    let m = ps(&format!("(Get-Disk | Where-Object Location -eq '{}').Number", twin.display()));
    say(format!("7 disks {n} and twin {m}: {}", ps(&format!("Get-Disk -Number {n},{m} | ForEach-Object {{ \"$($_.Number) offline=$($_.IsOffline) reason=$($_.OfflineReason) guid=$($_.Guid)\" }}"))));
    let mut f = open(&m).unwrap();
    try_io("7 the twin as it is", &mut f);
    say(format!("7 clear: {}", code(platform::clear(&f, &[]))));
    try_io("7b twin after clear", &mut f);
    say(format!("7c after it: {}", ps(&format!("Get-Disk -Number {m} | ForEach-Object {{ \"offline=$($_.IsOffline) reason=$($_.OfflineReason)\" }}"))));
    drop(f);
    diskpart(&dir, &format!("{other}detach vdisk\n"));
    diskpart(&dir, &format!("{select}detach vdisk\n"));
}
