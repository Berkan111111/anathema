//! The extracted parts as their TSVs describe them: names, kinds, owners, modes, link targets and times, with each
//! file's content in a host file (its own name in a tree store, a numbered blob in a blob store). Whatever needs a
//! path inside macOS asks here, never the host file system, so nothing depends on the host keeping Apple's names,
//! symlinks or modes.

use anyhow::{ensure, Context, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 'd', 'f', 'h' (another name of the file at `target`), 'l', '?'
    pub kind: char,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub flags: u32,
    pub size: u64,
    pub target: String,
    /// nanoseconds since 1970; None in TSVs written before the column existed
    pub mtime: Option<u64>,
    /// the content's file under the part's folder, in a blob store
    pub blob: Option<String>,
    /// extended attributes with their values (TSVs from 5883a5b on; empty before)
    pub xattrs: Vec<(String, Vec<u8>)>,
}

/// `name=base64,name=base64` (names with `=` or `,` do not occur in the installers seen).
fn xattr_values(s: &str) -> Vec<(String, Vec<u8>)> {
    use base64::Engine;
    s.split(',')
        .filter(|x| !x.is_empty())
        .filter_map(|x| {
            let (n, v) = x.split_once('=')?;
            Some((n.to_string(), base64::engine::general_purpose::STANDARD.decode(v).ok()?))
        })
        .collect()
}

pub fn unesc(s: &str) -> String {
    s.replace("\\n", "\n").replace("\\t", "\t")
}

/// One extracted part (`system`, `cryptex-rosetta`): its rows by root-relative path (no leading slash), in TSV order.
pub struct Part {
    #[allow(dead_code)]
    pub name: String,
    pub dir: PathBuf,
    pub rows: HashMap<String, Row>,
    pub order: Vec<String>,
}

impl Part {
    pub fn load(inputs: &Path, name: &str) -> Result<Part> {
        let tsv = inputs.join(format!("{name}.tsv"));
        let text = std::fs::read_to_string(&tsv).with_context(|| format!("reading {}", tsv.display()))?;
        Self::parse(&text, inputs.join(name), name).with_context(|| tsv.display().to_string())
    }

    pub fn parse(text: &str, dir: PathBuf, name: &str) -> Result<Part> {
        let mut rows = HashMap::new();
        let mut order = Vec::new();
        for line in text.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            ensure!(c.len() >= 9, "short row");
            let path = unesc(c[0]).trim_start_matches('/').to_string();
            let row = Row {
                kind: c[1].chars().next().context("empty type")?,
                mode: u32::from_str_radix(c[2], 8)?,
                uid: c[3].parse()?,
                gid: c[4].parse()?,
                flags: u32::from_str_radix(c[5], 16).unwrap_or(0),
                size: c[6].parse().unwrap_or(0),
                target: unesc(c[8]),
                mtime: c.get(10).and_then(|t| t.parse().ok()),
                blob: c.get(11).filter(|b| !b.is_empty()).map(|b| b.to_string()),
                xattrs: c.get(12).map(|x| xattr_values(&unesc(x))).unwrap_or_default(),
            };
            if rows.insert(path.clone(), row).is_none() {
                order.push(path);
            }
        }
        Ok(Part { name: name.to_string(), dir, rows, order })
    }

    #[allow(dead_code)]
    pub fn get(&self, rel: &str) -> Option<&Row> {
        self.rows.get(rel.trim_start_matches('/'))
    }

    /// The host file with the content of file row `rel` ('f' or 'h'), as `root.rs` has always named it: a hard
    /// link's content is its first name's, so all names of one inode give the same path.
    pub fn content(&self, rel: &str, row: &Row) -> PathBuf {
        if let Some(b) = &row.blob {
            return self.dir.join(b);
        }
        match row.kind {
            'h' => self.dir.join(row.target.trim_start_matches('/')),
            _ => self.dir.join(rel),
        }
    }

    /// The time a file's content carries: the TSV's, else (older TSVs) the extracted host file's.
    pub fn mtime(&self, rel: &str, row: &Row) -> Option<u64> {
        if row.mtime.is_some() {
            return row.mtime;
        }
        let m = std::fs::metadata(self.content(rel, row)).ok()?.modified().ok()?;
        Some(m.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0))
    }

    fn link(&self, rel: &str) -> Option<String> {
        self.rows.get(rel).filter(|r| r.kind == 'l').map(|r| r.target.clone())
    }

    /// `rel` with symlinks resolved inside the part (absolute targets stay in it, `..` stops at its root, at most 40
    /// links); the tail past the first missing component is kept as is.
    pub fn real(&self, rel: &str) -> String {
        let mut todo: Vec<String> = rel.split('/').filter(|c| !c.is_empty()).map(String::from).collect();
        todo.reverse();
        let (mut done, mut hops): (Vec<String>, u32) = (Vec::new(), 0);
        while let Some(c) = todo.pop() {
            if c == "." {
                continue;
            }
            if c == ".." {
                done.pop();
                continue;
            }
            done.push(c);
            let key = done.join("/");
            let link = if hops < 40 { self.link(&key) } else { None };
            if let Some(t) = link {
                hops += 1;
                done.pop();
                if t.starts_with('/') {
                    done.clear();
                }
                for x in t.split('/').filter(|x| !x.is_empty()).rev() {
                    todo.push(x.to_string());
                }
            }
        }
        done.join("/")
    }

    /// The regular files directly in folder `dir` (symlinks followed): (name, content).
    pub fn files_in(&self, dir: &str) -> Vec<(String, PathBuf)> {
        let real = self.real(dir);
        let prefix = if real.is_empty() { String::new() } else { format!("{real}/") };
        let mut out: Vec<(String, PathBuf)> = self
            .order
            .iter()
            .filter_map(|k| k.strip_prefix(&prefix).filter(|n| !n.is_empty() && !n.contains('/')).map(|n| (n.to_string(), k)))
            .filter_map(|(n, k)| self.file(k).map(|f| (n, f)))
            .collect();
        out.sort();
        out
    }

    /// The content of the regular file at `rel` after resolving symlinks, if there is one.
    pub fn file(&self, rel: &str) -> Option<PathBuf> {
        let real = self.real(rel);
        let row = self.rows.get(&real)?;
        matches!(row.kind, 'f' | 'h').then(|| self.content(&real, row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "path\ttype\tmode\tuid\tgid\tflags\tsize\tsha256\ttarget\txattrs\tmtime\tblob\n\
/usr\td\t755\t0\t0\t0\t0\t\t\t\t5\t\n\
/usr/lib\td\t755\t0\t0\t0\t0\t\t\t\t5\t\n\
/usr/lib/libz.1.dylib\tf\t755\t0\t0\t20\t3\tab\t\tcom.apple.decmpfs\t7\tb/000/000000\n\
/usr/lib/libz.dylib\tl\t755\t0\t0\t0\t0\t\tlibz.1.dylib\t\t5\t\n\
/usr/lib/abs\tl\t755\t0\t0\t0\t0\t\t/usr/lib/libz.dylib\t\t5\t\n\
/usr/lib/up\tl\t755\t0\t0\t0\t0\t\t../../../../usr\t\t5\t\n\
/usr/lib/loop\tl\t755\t0\t0\t0\t0\t\tloop\t\t5\t\n\
/usr/lib/libz.hard\th\t755\t0\t0\t0\t3\t\t/usr/lib/libz.1.dylib\t\t7\tb/000/000000\n\
/usr/lib/a\\tb\tf\t644\t0\t0\t0\t1\tcd\t\t\t9\tb/000/000001\n";

    #[test]
    fn rows_links_and_content() {
        let p = Part::parse(TSV, PathBuf::from("/in/system"), "system").unwrap();
        assert_eq!(p.order.len(), 9);
        let r = p.get("/usr/lib/libz.1.dylib").unwrap();
        assert_eq!((r.kind, r.mode, r.flags, r.size, r.mtime), ('f', 0o755, 0x20, 3, Some(7)));
        assert_eq!(p.content("usr/lib/libz.1.dylib", r), PathBuf::from("/in/system/b/000/000000"));
        assert!(p.get("usr/lib/a\tb").is_some(), "escaped tab");
        assert_eq!(p.real("usr/lib/libz.dylib"), "usr/lib/libz.1.dylib");
        assert_eq!(p.real("usr/lib/abs"), "usr/lib/libz.1.dylib");
        assert_eq!(p.real("usr/lib/up/lib/abs"), "usr/lib/libz.1.dylib");
        assert_eq!(p.real("usr/lib/missing/x"), "usr/lib/missing/x");
        assert_eq!(p.real("usr/lib/loop"), "usr/lib/loop");
        assert_eq!(p.file("/usr/lib/abs"), Some(PathBuf::from("/in/system/b/000/000000")));
        assert_eq!(p.file("usr/lib/libz.hard"), Some(PathBuf::from("/in/system/b/000/000000")));
        assert_eq!(p.file("usr/lib"), None);
        let names: Vec<String> = p.files_in("usr/lib/up/lib").into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["a\tb", "abs", "libz.1.dylib", "libz.dylib", "libz.hard"]);
        // an old TSV (ten columns, tree store) names the content by its path, a hard link by its first name's
        let old = "h\n/x\tf\t644\t0\t0\t0\t1\t\t\t\n/y\th\t644\t0\t0\t0\t1\t\t/x\t\n";
        let o = Part::parse(old, PathBuf::from("/in/system"), "system").unwrap();
        assert_eq!(o.get("x").unwrap().mtime, None);
        assert_eq!(o.file("y"), Some(PathBuf::from("/in/system/x")));
    }

    /// Symlinks resolved in the entry list the way importcheck resolves them on the host tree, on random trees of
    /// folders and links (relative, absolute, `..` past the root, loops).
    #[cfg(unix)]
    #[test]
    fn real_matches_the_host() {
        let base = std::env::temp_dir().join(format!("anathema-inputs-real-{}", std::process::id()));
        let names = ["a", "b", "c"];
        let targets = ["a", "b/c", "..", "../..", "/a", "/b/a", ".", "c/../a", "x", "loop"];
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..300 {
            let root = base.join(format!("r{round}"));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let mut tsv = String::from("path\ttype\tmode\tuid\tgid\tflags\tsize\tsha256\ttarget\txattrs\n");
            let mut dirs = vec![String::new()];
            for _ in 0..12 {
                let parent = dirs[(rnd() % dirs.len() as u64) as usize].clone();
                let name = names[(rnd() % 3) as usize];
                let rel = if parent.is_empty() { name.to_string() } else { format!("{parent}/{name}") };
                if root.join(&rel).symlink_metadata().is_ok() {
                    continue;
                }
                if rnd() % 2 == 0 {
                    std::fs::create_dir(root.join(&rel)).unwrap();
                    tsv += &format!("/{rel}\td\t755\t0\t0\t0\t0\t\t\t\n");
                    dirs.push(rel);
                } else {
                    let t = targets[(rnd() % targets.len() as u64) as usize];
                    std::os::unix::fs::symlink(t, root.join(&rel)).unwrap();
                    tsv += &format!("/{rel}\tl\t755\t0\t0\t0\t0\t\t{t}\t\n");
                }
            }
            let p = Part::parse(&tsv, root.clone(), "system").unwrap();
            for _ in 0..30 {
                let q: Vec<&str> = (0..1 + rnd() % 4).map(|_| *["a", "b", "c", "..", "x"].get((rnd() % 5) as usize).unwrap()).collect();
                let q = q.join("/");
                assert_eq!(p.real(&q), crate::importcheck::Shipped::real(&root, &q), "round {round}: {q}\n{tsv}");
            }
            let _ = std::fs::remove_dir_all(&root);
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Whatever bytes a TSV holds, parsing gives rows or an error, never a panic.
    #[test]
    fn parse_never_panics() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let alphabet = b"/\tna\\h fdl0123456789\n:.";
        for _ in 0..3000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let len = (seed % 200) as usize;
            let mut s = String::from("header\n");
            let mut x = seed;
            for _ in 0..len {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                s.push(alphabet[(x >> 33) as usize % alphabet.len()] as char);
            }
            if let Ok(p) = Part::parse(&s, PathBuf::from("/x"), "system") {
                for k in &p.order {
                    let _ = p.real(k);
                    let _ = p.file(k);
                }
            }
        }
    }
}
