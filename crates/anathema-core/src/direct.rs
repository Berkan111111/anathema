//! The macOS volume straight from the entry lists: the root `root::assemble` would lay out on the host, edited by
//! the same root-apply script, but held in memory (`anathema_rootapply::MemFs`) with every file's content left where
//! it already is (an extracted file or blob, a slice of a fat file, a payload file, or bytes the script wrote). The
//! APFS writer reads those directly. Nothing is written by Apple's names on the host, so no host symlinks, modes,
//! case rules or path limits are involved, and the tree, which is most of the disk use, is never written.
//!
//! The result is meant to be the image the host tree gives, entry for entry: same names, kinds, link targets,
//! owners, modes, flags, contents, hard links and inode order. Times differ only where the host path stamps the
//! build time (folders, links and files made during the build), and there one build time is used.

use crate::root::{head_of, layers, slice_of, Slice, MOUNT_POINTS};
use anathema_media::apfs_tree_write::{Data as AData, Ent, Ino, Kind, Tree as ATree};
use anathema_rootapply::tree::join;
use anathema_rootapply::{Data, Fixed, MemFs, Meta, Node, Tree};
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Stats {
    pub recompiled: u64,
    pub dropped: u64,
    pub thinned: u64,
    pub copied: u64,
    /// folders no entry names but an entry needs (the host path makes them with its default mode)
    pub implied: u64,
}

/// The parents of `key` as folders, made where missing.
fn parents(m: &mut MemFs, key: &str, st: &mut Stats) -> Result<()> {
    let mut cur = String::from("/");
    let comps: Vec<&str> = key.split('/').filter(|c| !c.is_empty()).collect();
    for c in &comps[..comps.len().saturating_sub(1)] {
        let next = join(&cur, c);
        match m.node(&next) {
            Some(Node::Dir(_)) => {}
            // the host would follow a symlink here (create_dir_all); no installer seen so far has one
            Some(_) => bail!("{key}: {next} is not a folder in the entry lists"),
            None => {
                m.add(&next, Node::Dir(Default::default()))?;
                st.implied += 1;
            }
        }
        cur = next;
    }
    Ok(())
}

/// What `root::assemble` lays out, as a memory tree, plus the ownership it records (its base manifest).
pub fn assemble(inputs: &Path, aot_dir: &Path) -> Result<(MemFs, HashMap<String, Meta>, Stats)> {
    let mut all = layers(inputs)?;
    let rebuilt: HashSet<String> = std::fs::read_to_string(aot_dir.join("list.tsv"))
        .with_context(|| format!("reading {}", aot_dir.join("list.tsv").display()))?
        .lines()
        .filter_map(|l| l.split('\t').next())
        .map(str::to_string)
        .collect();
    for d in MOUNT_POINTS {
        if !all.get(d).is_some_and(|e| e.kind == 'd') {
            all.insert(d.into(), crate::root::Entry { kind: 'd', mode: 0o755, uid: 0, gid: 0, src: PathBuf::new(), target: String::new(), mtime: None });
        }
    }
    all.retain(|p, _| !p.starts_with("System/Library/dyld/dyld_shared_cache_x86_64"));
    let mut m = MemFs::new();
    let mut base = HashMap::new();
    let mut st = Stats::default();
    // one inode per extracted file: the host path hard links every name of it to the same file
    let mut by_src: HashMap<PathBuf, usize> = HashMap::new();
    let total = all.len() as u64;
    let mut prog = crate::ev::Progress::new("files");
    for (i, (rel, e)) in all.iter().enumerate() {
        prog.at(i as u64 + 1, total);
        let key = format!("/{rel}");
        parents(&mut m, &key, &mut st)?;
        match e.kind {
            'd' => match m.node(&key) {
                Some(Node::Dir(_)) => {}
                Some(_) => bail!("{key}: a folder and something else"),
                None => m.add(&key, Node::Dir(Default::default()))?,
            },
            'l' => m.add(&key, Node::Link(e.target.clone())).with_context(|| format!("linking {key}"))?,
            'f' => {
                let ino = match slice_of(&head_of(&e.src)?) {
                    Slice::ArmOnly => {
                        if rebuilt.contains(rel) {
                            st.recompiled += 1;
                        } else {
                            st.dropped += 1;
                        }
                        continue;
                    }
                    Slice::X86(off, len) => {
                        st.thinned += 1;
                        let have = std::fs::metadata(&e.src).with_context(|| format!("reading {}", e.src.display()))?.len();
                        if off.checked_add(len).is_none_or(|end| end > have) {
                            bail!("{rel}: bad fat header");
                        }
                        // a new file on the host path: the build's time
                        m.add_inode(Data::Slice(e.src.clone(), off, len), None)
                    }
                    Slice::No | Slice::AsIs => {
                        st.copied += 1;
                        match by_src.get(&e.src) {
                            Some(&i) => i,
                            None => {
                                let i = m.add_inode(Data::Path(e.src.clone()), e.mtime);
                                by_src.insert(e.src.clone(), i);
                                i
                            }
                        }
                    }
                };
                m.add(&key, Node::File(ino)).with_context(|| format!("adding {key}"))?;
            }
            _ => continue,
        }
        base.insert(key, Meta { uid: e.uid, gid: e.gid, mode: e.mode & 0o7777, flags: 0 });
    }
    crate::ev::log(format!("root: {} recompiled, {} dropped, {} thinned, {} copied, {} implied folders", st.recompiled, st.dropped, st.thinned, st.copied, st.implied));
    Ok((m, base, st))
}

/// The APFS tree for an applied memory root, in the order `apfs_tree::load` walks a host tree (so inode numbers
/// match), with the ownership the manifest would carry. Also returns the byte count `build` sizes the container
/// from (what `dir_bytes` adds up on the host: every file and symlink rounded up to 4 KiB, per name).
pub fn image_tree(t: &Tree, build_time: u64) -> Result<(ATree, u64)> {
    let m = t.mem().context("not a memory tree")?;
    let mut tree = ATree::default();
    let mut bytes = 0u64;
    let stamp = |ino: &mut Ino, ns: u64| {
        (ino.mtime, ino.ctime, ino.btime, ino.atime) = (ns, ns, ns, ns);
    };
    let own = |ino: &mut Ino, meta: Option<Meta>| {
        if let Some(x) = meta {
            ino.uid = x.uid;
            ino.gid = x.gid;
            ino.perm = (x.mode & 0o7777) as u16;
            ino.flags = x.flags;
        }
    };
    let mut root = Ino::new(Kind::Dir);
    stamp(&mut root, build_time);
    match t.recorded("/") {
        Some(x) => own(&mut root, Some(x)),
        None => {
            root.uid = 0;
            root.gid = 0;
            root.perm = 0o755;
        }
    }
    tree.inodes.push(root);
    let mut by_inode: HashMap<usize, usize> = HashMap::new();
    let mut stack: Vec<(String, usize)> = vec![("/".to_string(), 0)];
    while let Some((dir, parent)) = stack.pop() {
        let Some(Node::Dir(names)) = m.node(&dir) else { bail!("{dir} is not a folder") };
        for name in names {
            let key = join(&dir, name);
            let node = m.node(&key).with_context(|| format!("{key} is listed but missing"))?;
            let meta = t.recorded(&key);
            let mut ino = match node {
                Node::Dir(_) => {
                    let mut i = Ino::new(Kind::Dir);
                    i.perm = 0o755;
                    stamp(&mut i, build_time);
                    i
                }
                Node::Link(target) => {
                    bytes += (target.len() as u64).div_ceil(4096) * 4096;
                    let mut i = Ino::new(Kind::Symlink(target.clone()));
                    // what lstat says of a symlink on the build host
                    i.perm = 0o777;
                    stamp(&mut i, build_time);
                    i
                }
                Node::File(n) => {
                    let inode = m.inode(*n);
                    let size = inode.data.len().with_context(|| format!("size of {key}"))?;
                    bytes += size.div_ceil(4096) * 4096;
                    if let Some(&idx) = by_inode.get(n) {
                        tree.ents.push(Ent { parent, name: name.clone(), ino: idx });
                        continue;
                    }
                    let mut i = Ino::new(Kind::File);
                    i.perm = 0o644;
                    i.size = size;
                    i.data = match &inode.data {
                        Data::Path(p) => AData::Path(p.clone()),
                        Data::Slice(p, off, _) => AData::Slice(p.clone(), *off),
                        Data::Bytes(b) => AData::Bytes(b.to_vec()),
                    };
                    stamp(&mut i, inode.mtime.unwrap_or(build_time));
                    i
                }
            };
            own(&mut ino, meta);
            let idx = tree.inodes.len();
            tree.inodes.push(ino);
            tree.ents.push(Ent { parent, name: name.clone(), ino: idx });
            match node {
                Node::File(n) => {
                    by_inode.insert(*n, idx);
                }
                Node::Dir(_) => stack.push((key, idx)),
                Node::Link(_) => {}
            }
        }
    }
    Ok((tree, bytes))
}

/// Assembles the root from the entry lists, applies the root-apply script to it in memory and returns the APFS tree
/// and the byte count for the container size. `pay` must stay until the image is written: the tree refers to it.
pub fn build(inputs: &Path, aot_dir: &Path, pay: &Path, fixed: &Fixed, build_time: u64) -> Result<(ATree, u64)> {
    let (mem, base, _) = assemble(inputs, aot_dir)?;
    let t = anathema_rootapply::apply(Tree::in_memory(mem, base), pay, None, true, fixed)?;
    image_tree(&t, build_time)
}

/// Every name of a tree with what the image keeps of it, for comparisons: (path, description). Hard links show as
/// the first name of their inode, contents as (size, source); times are left out (see `times`).
pub fn describe(t: &ATree) -> BTreeMap<String, (String, usize)> {
    let mut path_of: Vec<String> = vec![String::new(); t.inodes.len()];
    let mut out = BTreeMap::new();
    let mut first: HashMap<usize, String> = HashMap::new();
    let mut dir_path: HashMap<usize, String> = HashMap::new();
    dir_path.insert(0, String::new());
    for e in &t.ents {
        let parent = dir_path.get(&e.parent).cloned().unwrap_or_default();
        let p = format!("{parent}/{}", e.name);
        if matches!(t.inodes[e.ino].kind, Kind::Dir) {
            dir_path.insert(e.ino, p.clone());
        }
        let f = first.entry(e.ino).or_insert_with(|| p.clone()).clone();
        path_of[e.ino] = f.clone();
        let i = &t.inodes[e.ino];
        let kind = match &i.kind {
            Kind::Dir => "d".to_string(),
            Kind::File => format!("f {}", i.size),
            Kind::Symlink(s) => format!("l {s}"),
            k => format!("{k:?}"),
        };
        let link = if f != p { format!(" = {f}") } else { String::new() };
        out.insert(p, (format!("{kind} {}:{} {:o} {:x} x{}{link}", i.uid, i.gid, i.perm, i.flags, i.xattrs.len()), e.ino));
    }
    out
}
