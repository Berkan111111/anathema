use super::Mem;
use anathema_xboot::update::Esp;
use std::io::{Read, Write};

/// The loader's view of the test image.
pub struct Image(pub Mem);

impl Image {
    fn fs(&self) -> fatfs::FileSystem<Mem> {
        fatfs::FileSystem::new(self.0.clone(), fatfs::FsOptions::new()).unwrap()
    }
}

impl Esp for Image {
    fn read(&mut self, p: &str) -> Option<Vec<u8>> {
        let fs = self.fs();
        let mut f = fs.root_dir().open_file(p).ok()?;
        let mut out = Vec::new();
        f.read_to_end(&mut out).ok()?;
        Some(out)
    }
    fn exists(&mut self, p: &str) -> Option<bool> {
        Some(self.fs().root_dir().open_file(p).is_ok())
    }
    fn write(&mut self, p: &str, data: &[u8]) -> bool {
        let fs = self.fs();
        let Ok(mut f) = fs.root_dir().create_file(p) else { return false };
        f.truncate().is_ok() && f.write_all(data).is_ok()
    }
    fn remove(&mut self, p: &str) -> bool {
        self.fs().root_dir().remove(p).is_ok()
    }
    fn rename(&mut self, from: &str, to: &str) -> bool {
        let fs = self.fs();
        let root = fs.root_dir();
        root.rename(from, &root, to).is_ok()
    }
}
