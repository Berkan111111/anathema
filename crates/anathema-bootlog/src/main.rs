#[cfg(any(target_os = "macos", test))]
mod collect;
#[cfg(any(target_os = "macos", test))]
mod device;

use std::fs::File;
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (
        args.next().as_deref().and_then(|s| s.to_str()),
        args.next(),
        args.next(),
    ) {
        #[cfg(target_os = "macos")]
        (Some("record"), None, None) => {
            let mut file = device::open()?;
            anathema_bootlog::latest(&mut file)?;
            collect::run(&mut file)
        }
        (Some("recover"), Some(path), None) => {
            let mut file = File::open(path)?;
            if file.metadata()?.is_file()
                && file.metadata()?.len() != anathema_bootlog::PARTITION_SIZE
            {
                return Err(io::Error::other("expected a 64 MiB partition image"));
            }
            let snapshot = anathema_bootlog::latest(&mut file)?
                .ok_or_else(|| io::Error::other("no complete bootlog snapshot"))?;
            eprintln!(
                "Recovered save {} ({} bytes)",
                snapshot.sequence,
                snapshot.data.len()
            );
            io::stdout().lock().write_all(&snapshot.data)
        }
        _ => Err(io::Error::other(
            "usage: anathema-bootlog recover PARTITION",
        )),
    }
}
