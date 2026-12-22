//! Image to drive, then drive back to image. The image is hashed before the first byte is written (the caller names
//! the digest it must have), hashed again while it is written, and then read back from the drive and hashed a third
//! time. Only if all three agree is the drive reported as written.

use crate::disks::Disk;
use crate::event::{Event, Failure, Sink};
use crate::identity::Identity;
use crate::macos;
use crate::platform;
use crate::safety::Refusal;
use anathema_mediapack::gpt;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Bytes per write. A multiple of every sector size in use, which raw devices on Windows and macOS require.
pub const CHUNK: usize = 4 << 20;
/// Block devices take whole sectors; the last chunk of an image is padded to this.
pub const SECTOR: usize = 4096;

/// Where the image goes. Real drives and files implement it; tests add ones that damage what they are given.
pub trait Dest {
    fn is_device(&self) -> bool;
    fn name(&self) -> String;
    /// positioned at the start, big enough for `len` bytes
    fn open(&self, len: u64) -> io::Result<Box<dyn Target>>;
    /// `open` for a write with the copy of macOS, whose partition table goes to the very end: a file is made `len` bytes
    /// long and empty; a drive has the size it has.
    fn open_sized(&self, len: u64) -> io::Result<Box<dyn Target>> {
        self.open(len)
    }
}

/// An open drive. The check which drive it is, the write, the read back and the copy of macOS with its partition table
/// all go through this one handle: opening by name again could reach another drive.
pub trait Target: Read + Write + Seek {
    fn identity(&self) -> Result<Identity, String>;
    /// size and logical sector size, in bytes, as this handle says it
    fn geometry(&self) -> io::Result<(u64, u64)>;
    /// Removes what keeps the drive from being overwritten. Destroys data, so only after `identity` was compared.
    fn clear(&mut self) -> io::Result<()> {
        Ok(())
    }
    /// forces what was written to the media
    fn sync(&mut self) -> io::Result<()>;
    /// back to the start, so that what is read next comes from the media and not from memory
    fn to_start(&mut self) -> io::Result<()>;
    /// once the image was written and read back, and after that whatever goes behind it
    fn finish(&mut self) {}
}

/// A drive of this computer.
pub struct Device {
    pub disk: Disk,
}

impl Dest for Device {
    fn is_device(&self) -> bool {
        true
    }
    fn name(&self) -> String {
        self.disk.display_name()
    }
    fn open(&self, _len: u64) -> io::Result<Box<dyn Target>> {
        #[cfg(target_os = "macos")]
        let path = crate::identity::path_of(&self.disk.attachment).map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?;
        #[cfg(not(target_os = "macos"))]
        let path = &self.disk.path;
        Ok(Box::new(OpenDevice {
            f: platform::open_for_write(Path::new(&path), true)?,
            #[cfg(windows)]
            volumes: self.disk.volumes.clone(),
            #[cfg(windows)]
            held: Vec::new(),
        }))
    }
}

struct OpenDevice {
    f: File,
    #[cfg(windows)]
    volumes: Vec<String>,
    /// locked volumes, let go when the drive is closed
    #[cfg(windows)]
    held: Vec<File>,
}

impl Read for OpenDevice {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.f.read(b)
    }
}

impl Seek for OpenDevice {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.f.seek(to)
    }
}

impl Write for OpenDevice {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.f.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.f.flush()
    }
}

impl Target for OpenDevice {
    fn identity(&self) -> Result<Identity, String> {
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        return crate::identity::of_handle(&self.f);
        #[allow(unreachable_code)]
        Err("this system does not say which drive it is".into())
    }
    fn geometry(&self) -> io::Result<(u64, u64)> {
        platform::geometry(&self.f)
    }
    #[cfg(windows)]
    fn clear(&mut self) -> io::Result<()> {
        self.held = platform::clear(&self.f, &self.volumes)?;
        Ok(())
    }
    fn sync(&mut self) -> io::Result<()> {
        platform::flush_to_media(&self.f)
    }
    fn to_start(&mut self) -> io::Result<()> {
        platform::drop_cache(&self.f, true);
        self.f.seek(SeekFrom::Start(0)).map(|_| ())
    }
    fn finish(&mut self) {
        platform::reread_table(&self.f);
    }
}

/// A plain file: making a copy of the image, and tests. It is not a drive, so `flow::write_disk` refuses it.
pub struct FileDest {
    pub path: PathBuf,
}

impl Dest for FileDest {
    fn is_device(&self) -> bool {
        false
    }
    fn name(&self) -> String {
        self.path.display().to_string()
    }
    fn open(&self, len: u64) -> io::Result<Box<dyn Target>> {
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&self.path)?;
        if f.metadata()?.len() < len {
            f.set_len(len)?;
        }
        Ok(Box::new(f))
    }
    fn open_sized(&self, len: u64) -> io::Result<Box<dyn Target>> {
        // a plain file only: this empties it first
        if std::fs::metadata(&self.path).is_ok_and(|m| !m.is_file()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "it is not a plain file"));
        }
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&self.path)?;
        f.set_len(len)?;
        Ok(Box::new(f))
    }
}

impl Target for File {
    fn identity(&self) -> Result<Identity, String> {
        Err("it is a file, not a drive".into())
    }
    fn geometry(&self) -> io::Result<(u64, u64)> {
        platform::geometry(self)
    }
    fn sync(&mut self) -> io::Result<()> {
        platform::flush_to_media(self)
    }
    fn to_start(&mut self) -> io::Result<()> {
        platform::drop_cache(self, false);
        self.seek(SeekFrom::Start(0)).map(|_| ())
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) struct Throttle(Instant);

impl Throttle {
    pub(crate) fn new() -> Throttle {
        Throttle(Instant::now() - Duration::from_secs(1))
    }
    pub(crate) fn due(&mut self) -> bool {
        if self.0.elapsed() >= Duration::from_millis(200) {
            self.0 = Instant::now();
            true
        } else {
            false
        }
    }
}

fn io_failure(what: &str, e: io::Error) -> Failure {
    let hint = match e.kind() {
        io::ErrorKind::PermissionDenied => "Run it as administrator (or with sudo). Close anything that is using the drive.".to_string(),
        _ if e.raw_os_error() == Some(16) => "Something still has the drive open. Close it, or unplug the drive and plug it in again.".to_string(),
        _ => "Unplug the drive, plug it in again and try once more. If it keeps failing, try another drive or port.".to_string(),
    };
    Failure::new("io", format!("{what}: {e}"), hint)
}

/// Reads `want` bytes of `r` and returns their SHA-256.
fn hash_prefix(r: &mut dyn Read, want: u64, mut on_bytes: impl FnMut(u64)) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut left = want;
    let mut buf = vec![0u8; CHUNK];
    while left > 0 {
        let n = r.read(&mut buf[..(left as usize).min(CHUNK)])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the drive ended before the image did"));
        }
        h.update(&buf[..n]);
        left -= n as u64;
        on_bytes(n as u64);
    }
    Ok(hex(&h.finalize()))
}

/// A reader that hashes and counts what passes through it.
struct Tee<R> {
    inner: R,
    h: Sha256,
    n: u64,
}

impl<R: Read> Read for Tee<R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let k = self.inner.read(b)?;
        self.h.update(&b[..k]);
        self.n += k as u64;
        Ok(k)
    }
}

pub fn is_zstd(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "zst")
}

/// The image as it goes on the drive: the file itself, or its zstd stream unpacked.
pub fn open_image(path: &Path) -> io::Result<Box<dyn Read>> {
    let f = File::open(path)?;
    if is_zstd(path) {
        let d = ruzstd::StreamingDecoder::new(io::BufReader::with_capacity(1 << 20, f)).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("the image is not valid zstd: {e}")))?;
        Ok(Box::new(d))
    } else {
        Ok(Box::new(f))
    }
}

/// What a pass over the image file found.
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    /// SHA-256 of the file (what the signed sums list)
    pub file_sha: String,
    /// length and SHA-256 of what goes on the drive (the same, for a raw image)
    pub raw_len: u64,
    pub raw_sha: String,
}

/// Reads the whole file once: hashes it, and when it is zstd also unpacks it to learn the length and hash of the
/// image inside. Nothing is written anywhere.
pub fn scan(image: &Path, mut on_progress: impl FnMut(u64, u64)) -> io::Result<Scan> {
    let file_len = image.metadata()?.len();
    let mut tee = Tee { inner: io::BufReader::with_capacity(1 << 20, File::open(image)?), h: Sha256::new(), n: 0 };
    let (raw_len, raw_sha) = if is_zstd(image) {
        let mut d = ruzstd::StreamingDecoder::new(&mut tee).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("the image is not valid zstd: {e}")))?;
        let (mut h, mut n, mut buf) = (Sha256::new(), 0u64, vec![0u8; CHUNK]);
        let mut t = Throttle::new();
        loop {
            let k = d.read(&mut buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("unpacking the image: {e}")))?;
            if k == 0 {
                break;
            }
            h.update(&buf[..k]);
            n += k as u64;
            if t.due() {
                on_progress(d.get_ref().n, file_len);
            }
        }
        drop(d);
        // whatever follows the frame still belongs to the file
        io::copy(&mut tee, &mut io::sink())?;
        (n, hex(&h.finalize()))
    } else {
        let mut t = Throttle::new();
        let mut buf = vec![0u8; CHUNK];
        loop {
            let k = tee.read(&mut buf)?;
            if k == 0 {
                break;
            }
            if t.due() {
                on_progress(tee.n, file_len);
            }
        }
        (tee.n, String::new())
    };
    let file_sha = hex(&tee.h.finalize());
    let raw_sha = if raw_sha.is_empty() { file_sha.clone() } else { raw_sha };
    on_progress(file_len, file_len);
    Ok(Scan { file_sha, raw_len, raw_sha })
}

/// Is the image file the one that was signed, and what is in it? `want_sha` is its SHA-256, the digest the signed sums
/// list. Takes minutes, so it comes before any drive is looked up.
pub fn check_image(image: &Path, want_sha: &str, out: &mut dyn Sink) -> Result<Scan, Failure> {
    out.emit(Event::Step { id: "verify-image", title: "Checking the image".into() });
    let sc = {
        let out2 = &mut *out;
        scan(image, |done, total| out2.emit(Event::Progress { done, total, unit: "bytes" })).map_err(|e| io_failure("reading the image", e))?
    };
    if sc.file_sha != want_sha.to_ascii_lowercase() {
        return Err(Failure::new("image-hash", "The image does not match its checksum. Nothing was written.", "Download it again."));
    }
    if sc.raw_len == 0 {
        return Err(Failure::new("image", "The image is empty.", "Download it again."));
    }
    Ok(sc)
}

/// Opens `dest` with room for the image. Nothing is written yet.
pub fn open(sc: &Scan, dest: &dyn Dest) -> Result<Box<dyn Target>, Failure> {
    let room = if dest.is_device() { sc.raw_len.div_ceil(SECTOR as u64) * SECTOR as u64 } else { sc.raw_len };
    dest.open(room).map_err(|e| open_failure(dest, e))
}

/// `open` with room for the image and the copy of macOS.
pub fn open_for_copy(sc: &Scan, copy: &macos::PackCopy, dest: &dyn Dest) -> Result<Box<dyn Target>, Failure> {
    dest.open_sized(copy.drive_len(sc.raw_len)).map_err(|e| open_failure(dest, e))
}

fn open_failure(dest: &dyn Dest, e: io::Error) -> Failure {
    match e.kind() {
        // its own path is gone with it
        io::ErrorKind::NotFound if dest.is_device() => crate::flow::refuse(Refusal::Gone),
        _ => io_failure(&format!("opening {}", dest.name()), e),
    }
}

/// Can the open drive `w` take the copy of macOS? Asked of the handle, before anything on the drive is changed: the
/// table at the end of the drive needs its real size. `listed` is the size the drive was picked with. Returns the size.
pub fn room_for_copy(w: &dyn Target, sc: &Scan, copy: &macos::PackCopy, dest: &dyn Dest, listed: Option<u64>) -> Result<u64, Failure> {
    let need = copy.drive_len(sc.raw_len);
    let (size, sector) = w.geometry().map_err(|e| Failure::new("io", format!("Could not tell how large {} is: {e}", dest.name()), "Nothing was written. Write it without the copy of macOS."))?;
    if sector != 512 {
        return Err(crate::flow::refuse(Refusal::Sector(sector)));
    }
    if listed.is_some_and(|l| l != size) {
        return Err(crate::flow::refuse(Refusal::Changed));
    }
    if size < need {
        return Err(crate::flow::refuse(Refusal::TooSmall { need }));
    }
    Ok(size)
}

/// Checks `image` (raw, or `.zst`), writes it to `dest` and verifies it from there.
pub fn write_verified(image: &Path, want_sha: &str, dest: &dyn Dest, out: &mut dyn Sink) -> Result<(), Failure> {
    let sc = check_image(image, want_sha, out)?;
    let w = open(&sc, dest)?;
    write_open(image, &sc, dest, w, out)
}

/// Writes the checked image through the open handle `w` of `dest` and reads it back through the same one.
pub fn write_open(image: &Path, sc: &Scan, dest: &dyn Dest, mut w: Box<dyn Target>, out: &mut dyn Sink) -> Result<(), Failure> {
    let len = sc.raw_len;
    write_image(image, sc, dest, w.as_mut(), None, out)?;
    out.emit(Event::Progress { done: len, total: len, unit: "bytes" });

    out.emit(Event::Step { id: "readback", title: "Checking what was written".into() });
    read_back(w.as_mut(), sc, dest, out)?;
    w.finish();
    out.emit(Event::Log(format!("{len} bytes written to {} and read back identical", dest.name())));
    Ok(())
}

/// `write_open` followed by the copy of macOS. One handle does everything: the image, its read back, the pack and last
/// the partition table. `size` is what `room_for_copy` said of that handle.
pub fn write_open_with_copy(image: &Path, sc: &Scan, copy: &mut macos::PackCopy, dest: &dyn Dest, mut w: Box<dyn Target>, size: u64, out: &mut dyn Sink) -> Result<(), Failure> {
    let len = sc.raw_len;
    let mut installer = Vec::with_capacity(gpt::FRONT);
    write_image(image, sc, dest, w.as_mut(), Some(&mut installer), out)?;
    out.emit(Event::Progress { done: len, total: len, unit: "bytes" });

    out.emit(Event::Step { id: "readback", title: "Checking what was written".into() });
    read_back(w.as_mut(), sc, dest, out)?;
    out.emit(Event::Log(format!("{len} bytes written to {} and read back identical", dest.name())));

    let added = copy.add_to(w.as_mut(), size, len, &installer, out);
    // also after a failure: the installer is on the drive. What `clear` holds is let go with `w`, after the table.
    w.finish();
    added
}

/// The image through `w`, up to the sync. `front` gets the image's own partition table.
fn write_image(image: &Path, sc: &Scan, dest: &dyn Dest, w: &mut dyn Target, mut front: Option<&mut Vec<u8>>, out: &mut dyn Sink) -> Result<(), Failure> {
    let len = sc.raw_len;
    out.emit(Event::Step { id: "write", title: format!("Writing to {}", dest.name()) });
    let mut src = open_image(image).map_err(|e| io_failure("opening the image", e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    let (mut written, mut t) = (0u64, Throttle::new());
    out.emit(Event::Progress { done: 0, total: len, unit: "bytes" });
    while written < len {
        let n = read_full(&mut src, &mut buf[..(len - written).min(CHUNK as u64) as usize]).map_err(|e| io_failure("reading the image", e))?;
        if n == 0 {
            return Err(Failure::new("image", "The image got shorter while it was being written.", "Download it again."));
        }
        h.update(&buf[..n]);
        if let Some(front) = front.as_deref_mut() {
            let more = gpt::FRONT.saturating_sub(front.len()).min(n);
            front.extend_from_slice(&buf[..more]);
        }
        let mut upto = n;
        if dest.is_device() && n % SECTOR != 0 {
            upto = n.div_ceil(SECTOR) * SECTOR;
            buf[n..upto].fill(0);
        }
        w.write_all(&buf[..upto]).map_err(|e| io_failure(&format!("writing to {}", dest.name()), e))?;
        written += n as u64;
        if t.due() {
            out.emit(Event::Progress { done: written, total: len, unit: "bytes" });
        }
    }
    if hex(&h.finalize()) != sc.raw_sha {
        return Err(Failure::new("image-changed", "The image changed while it was being written.", "Download it again."));
    }
    w.flush().map_err(|e| io_failure("finishing the write", e))?;
    w.sync().map_err(|e| io_failure("flushing the drive", e))?;
    Ok(())
}

/// The image read from the drive again, through the same handle, and compared.
fn read_back(w: &mut dyn Target, sc: &Scan, dest: &dyn Dest, out: &mut dyn Sink) -> Result<(), Failure> {
    let len = sc.raw_len;
    w.to_start().map_err(|e| io_failure(&format!("going back to the start of {}", dest.name()), e))?;
    let (mut done, mut t) = (0u64, Throttle::new());
    let back = hash_prefix(w, len, |n| {
        done += n;
        if t.due() {
            out.emit(Event::Progress { done, total: len, unit: "bytes" });
        }
    })
    .map_err(|e| io_failure(&format!("reading back {}", dest.name()), e))?;
    if back != sc.raw_sha {
        return Err(Failure::new(
            "readback",
            "What is on the drive is not the image. The drive may be failing.",
            "Do not use this drive. Try another one, or another USB port.",
        ));
    }
    out.emit(Event::Progress { done: len, total: len, unit: "bytes" });
    Ok(())
}

fn read_full(r: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let k = r.read(&mut buf[n..])?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}
