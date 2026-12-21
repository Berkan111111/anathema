//! `fetch --media`: the optional copy of macOS on the installer's USB drive (see `anathema_mediapack`). It holds the
//! blocks of the download stores that an installation reads; they are copied into the cache, each checked, and what
//! cannot be read or is wrong comes from the network as usual.

use crate::{ev, fail, fetch, Args};
use anathema_media::blockstore::{self, Store};
use anathema_media::kdk::{extract::MARKER, pin::KDK_27};
use anathema_media::{http, readat::ReadAt};
use anathema_mediapack::{gpt, At, Block, Manifest, Pack};
use anyhow::{ensure, Context, Result};
use serde_json::json;
use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The names of the manifest's files. The chunk list of the package is one of them: the package's store cannot be
/// laid out without it.
pub(crate) const LIST_NAME: &str = "InstallAssistant.pkg.integrityDataV1";
#[allow(non_snake_case)]
pub(crate) fn KDK_NAME() -> &'static str {
    KDK_27.url.rsplit('/').next().unwrap_or("")
}

/// Where a pack starts in a file or on a drive.
struct Place(File, u64);

impl At for Place {
    fn read_at(&self, off: u64, buf: &mut [u8]) -> io::Result<()> {
        At::read_at(&self.0, self.1 + off, buf)
    }
}

pub(crate) struct Media {
    pack: Pack<Place>,
    /// the same bytes, to read without checking: reading and hashing then run side by side
    raw: Place,
    from_network: AtomicU64,
}

impl Media {
    /// The pack at `path` for the manifest this program was built with.
    pub fn embedded(path: &Path) -> io::Result<Media> {
        let m = Manifest::embedded().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "this program was built without a list of what such a copy holds"))?;
        if m.build != fetch::BUILD {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("this program's list is for build {}, not {}", m.build, fetch::BUILD)));
        }
        Self::open(path, m)
    }

    /// `path`: a pack at the start (a file or the pack's partition), or a whole drive with the pack's partition.
    pub fn open(path: &Path, manifest: Manifest) -> io::Result<Media> {
        let file = File::open(path)?;
        let at = |start: u64| -> io::Result<Media> {
            let pack = Pack::open(Place(file.try_clone()?, start), manifest.clone())?;
            Ok(Media { pack, raw: Place(file.try_clone()?, start), from_network: AtomicU64::new(0) })
        };
        at(0).or_else(|e| {
            let mut front = vec![0u8; gpt::FRONT];
            match At::read_at(&file, 0, &mut front).ok().and_then(|()| gpt::find_pack(&front)) {
                Some((start, len)) if len >= manifest.pack_len => at(start),
                _ => Err(e),
            }
        })
    }

    fn manifest(&self) -> &Manifest {
        self.pack.manifest()
    }

    /// The block from the drive, or from the network when the drive's is no good.
    fn block(&self, b: &Block) -> Result<Vec<u8>> {
        let bad = match self.pack.read(b) {
            Ok(d) => return Ok(d),
            Err(e) => e,
        };
        ev::warn(format!("the copy on the USB drive: {bad}; getting that part from the network"));
        let url = &self.manifest().files[b.file].url;
        let fetched = http::client().and_then(|c| {
            http::probe(&c, url)?;
            http::fetch_range(&c, url, b.offset, b.offset + b.len as u64 - 1, None)
        });
        match fetched {
            Ok(d) if b.is_right(&d) => {
                self.from_network.fetch_add(b.len as u64, Ordering::Relaxed);
                Ok(d)
            }
            Ok(_) => no_copy(&format!("{bad}, and the server sent something else")),
            Err(e) => no_copy(&format!("{bad}, and it could not be downloaded ({e:#})")),
        }
    }
}

/// Neither the drive nor the network has it.
fn no_copy<T>(why: &str) -> Result<T> {
    fail(
        "media",
        format!("Part of the copy of macOS on the USB drive cannot be used and there is no network to get it from: {why}"),
        "connect this PC to the internet (an Ethernet cable or a phone's USB tethering) and try again, or write the USB drive again",
    )
}

/// One file of the manifest, read from the pack's blocks. A read outside them is an error.
struct PackFile {
    media: Arc<Media>,
    file: usize,
    last: Mutex<Option<(u64, Vec<u8>)>>,
    /// the error of a failed block, kept: it has the code and hint, which an io::Error loses
    failed: Arc<Mutex<Option<anyhow::Error>>>,
}

impl ReadAt for PackFile {
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if offset >= self.len() || buf.is_empty() {
            return Ok(0);
        }
        let m = self.media.manifest();
        let b = m.blocks_of(self.file).find(|b| b.offset <= offset && offset < b.offset + b.len as u64).ok_or_else(|| io::Error::other(format!("the copy on the drive does not hold byte {offset} of {}", m.files[self.file].name)))?;
        let mut last = self.last.lock().unwrap();
        if last.as_ref().is_none_or(|(at, _)| *at != b.offset) {
            match self.media.block(b) {
                Ok(d) => *last = Some((b.offset, d)),
                Err(e) => {
                    let text = e.to_string();
                    *self.failed.lock().unwrap() = Some(e);
                    return Err(io::Error::other(text));
                }
            }
        }
        let d = &last.as_ref().expect("just filled").1[(offset - b.offset) as usize..];
        let n = buf.len().min(d.len());
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
    fn len(&self) -> u64 {
        self.media.manifest().files[self.file].size
    }
}

/// A download store to fill, and the manifest's file whose blocks go into it.
struct Fill {
    dir: std::path::PathBuf,
    file: usize,
    chunks: Option<Vec<(u32, [u8; 32])>>,
    store: Store,
}

impl Fill {
    fn open(media: &Media, file: usize, dir: std::path::PathBuf, chunks: Option<Vec<(u32, [u8; 32])>>) -> Result<Fill> {
        let s = &media.manifest().files[file];
        ensure!(blockstore::layout_id(chunks.as_deref()) == s.layout, "the manifest's blocks of {} are not laid out as this program's store", s.name);
        let store = Store::open_offline(&dir, &s.url, s.size, chunks.clone())?;
        Ok(Fill { dir, file, chunks, store })
    }

    fn missing(&self, b: &Block) -> bool {
        !self.store.has(&[(b.offset, b.offset + b.len as u64)])
    }
}

/// Copies every missing block of the stores from the drive: one thread reads, this one checks and writes. Blocks that
/// cannot be read or are wrong are left out. Returns the bytes taken.
fn copy(media: &Media, fills: &[Fill], done: &mut u64, total: u64, prog: &mut ev::Progress) -> Result<u64> {
    let manifest = media.manifest();
    let wanted: Vec<(&Fill, &Block)> = fills.iter().flat_map(|f| manifest.blocks_of(f.file).filter(|b| f.missing(b)).map(move |b| (f, b))).collect();
    let mut taken = 0;
    std::thread::scope(|s| -> Result<()> {
        let (tx, rx) = std::sync::mpsc::sync_channel(2);
        s.spawn(move || {
            for (f, b) in wanted {
                let mut data = vec![0u8; b.len as usize];
                let r = media.raw.read_at(b.at, &mut data).map(|()| data);
                if tx.send((f, b, r)).is_err() {
                    return;
                }
            }
        });
        for (f, b, r) in rx {
            match r {
                Ok(d) if b.is_right(&d) => {
                    f.store.put(b.offset, &d).with_context(|| format!("writing {}", f.dir.display()))?;
                    taken += b.len as u64;
                    *done += b.len as u64;
                    prog.at(*done, total);
                }
                Ok(_) => ev::warn(format!("the block at {} of {} on the USB drive is damaged", b.offset, manifest.files[b.file].name)),
                Err(e) => ev::warn(format!("the block at {} of {} on the USB drive cannot be read: {e}", b.offset, manifest.files[b.file].name)),
            }
        }
        Ok(())
    })?;
    Ok(taken)
}

/// `fetch` with a finished pack. The same events as a download, and no network unless the drive's copy has a fault.
pub(crate) fn run(a: &Args, cache: &Path, media: Arc<Media>) -> Result<i32> {
    let m = media.manifest().clone();
    let file = |name: &str| m.file(name).with_context(|| format!("the manifest has no {name}"));
    let pkg = file(fetch::PKG_NAME)?;
    let size = m.files[pkg].size;
    ev::step("catalog", "Finding macOS 27.3 on the installer's USB drive");
    ev::log(format!("Apple product {}: {size} bytes", m.product));
    let failed = Arc::new(Mutex::new(None));
    let reader = Arc::new(PackFile { media: media.clone(), file: pkg, last: Mutex::default(), failed: failed.clone() });
    match fetch::license_step(a, cache, &m.product, reader) {
        Ok(Some(code)) => return Ok(code),
        Ok(None) => {}
        Err(e) => return Err(failed.lock().unwrap().take().unwrap_or(e)),
    }

    ev::step("download", "Copying macOS 27.3 from the installer's USB drive");
    let mut fills = Vec::new();
    if !fetch::complete(cache, size) {
        let list = file(LIST_NAME)?;
        let mut blocks = m.blocks_of(list);
        let (b, None) = (blocks.next().context("the manifest has no chunk list")?, blocks.next()) else { anyhow::bail!("the manifest's chunk list is more than one block") };
        let chunks = blockstore::chunklist(&media.block(b)?, size)?;
        fills.push(Fill::open(&media, pkg, cache.join(fetch::STORE_NAME), Some(chunks))?);
    }
    // the KDK: unless an earlier build already unpacked it
    let tree = cache.join("kdk").join(KDK_27.build);
    let unpacked = tree.join(MARKER).exists() && std::fs::read_to_string(tree.join(".anathema-pin")).is_ok_and(|s| s.trim() == KDK_27.sha256);
    if !unpacked {
        fills.push(Fill::open(&media, file(KDK_NAME())?, cache.join("kdk").join(format!("{}.store", KDK_27.build)), None)?);
    }

    let blocks = || fills.iter().flat_map(|f| m.blocks_of(f.file).map(move |b| (f, b)));
    let total: u64 = blocks().map(|(_, b)| b.len as u64).sum();
    let need: u64 = blocks().filter(|(f, b)| f.missing(b)).map(|(_, b)| b.len as u64).sum();
    if fetch::free_space(cache).is_some_and(|free| free < need) {
        return fail("space", format!("{} has too little free space", cache.display()), format!("free {} GB", need / 1_000_000_000 + 1));
    }
    let mut done = total - need;
    let mut prog = ev::Progress::new("bytes");
    let from_drive = copy(&media, &fills, &mut done, total, &mut prog)?;

    // what the drive did not give comes from the server
    let mut from_network = media.from_network.load(Ordering::Relaxed);
    for f in fills {
        let ranges: Vec<(u64, u64)> = m.blocks_of(f.file).map(|b| (b.offset, b.offset + b.len as u64)).collect();
        if f.store.has(&ranges) {
            continue;
        }
        let source = &m.files[f.file];
        ev::log(format!("downloading the parts of {} that the USB drive could not give", source.name));
        drop(f.store);
        let online = Store::open(&f.dir, &source.url, f.chunks).and_then(|store| {
            ensure!(store.len() == source.size, "the server's {} is not the one this program knows", source.name);
            let blocks = store.blocks_for(&ranges);
            let had = store.block_bytes(&blocks) - store.missing_bytes(&blocks);
            store.ensure(&ranges, fetch::FETCH_CONNECTIONS, &mut |a, _| prog.at(done + a.saturating_sub(had), total))?;
            done += store.block_bytes(&blocks) - had;
            Ok(store.stats().bytes)
        });
        match online {
            Ok(n) => from_network += n,
            Err(e) => return no_copy(&format!("{e:#}")),
        }
    }
    prog.at(total, total);
    ev::log(format!("{:.2} GB copied from the USB drive, {:.2} GB downloaded", from_drive as f64 / 1e9, from_network as f64 / 1e9));
    // bytes, for scripts and tests that look for them
    ev::log(format!("bytes from the drive {from_drive}, from the network {from_network}"));
    let path = if fetch::complete(cache, size) { cache.join(fetch::PKG_NAME) } else { cache.join(fetch::STORE_NAME) };
    ev::emit(json!({"event": "fetched", "path": path.display().to_string(), "build": fetch::BUILD}));
    Ok(0)
}
