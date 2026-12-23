//! What a person reads when the loader does not start macOS: what happened, and what to do now. The technical reason
//! is shown only on asking, and goes to \anathema\boot.log with the same advice.

use core::fmt;

pub struct Stop {
    pub happened: &'static str,
    pub todo: &'static [&'static str],
}

const RESTART: &str = "Restart the PC and try again.";
// installing erases a drive: nobody is sent there without being told
const AGAIN: &str = "If that does not help, install again from the Anathema installer\nUSB stick. Installing erases the drive you choose, so save your\nfiles first.";
const REPORT: &str = "If it happens again, report it to the Anathema project and attach\nthe file boot.log from the anathema folder on the start-up partition.";

/// The boot partition cannot be opened, or a file on it cannot be read.
pub const UNREADABLE: Stop = Stop { happened: "The files macOS starts from could not be read.", todo: &[RESTART, "If macOS is on a USB drive, try another USB port.", AGAIN] };
pub const DAMAGED: Stop = Stop { happened: "A file macOS needs to start is damaged.", todo: &[RESTART, AGAIN] };
pub const PROCESSOR: Stop = Stop {
    happened: "This copy of macOS was set up for a different processor.",
    todo: &["If this drive came from another PC, start it in that PC.", "Or install again on this PC from the Anathema installer USB stick.\nInstalling erases the drive you choose, so save your files first."],
};
pub const TEST_FILES: Stop = Stop { happened: "A test version of the start-up files is damaged, so it was not used.", todo: &["Restart the PC. It goes back to the normal files by itself."] };
pub const START_FILES: Stop = Stop {
    happened: "The files macOS starts from are damaged.",
    todo: &[RESTART, "After a system update, restart a few more times. The PC then goes\nback to the version from before the update.", AGAIN],
};
pub const MISMATCH: Stop = Stop {
    happened: "The start-up files on this PC do not belong together.",
    todo: &["If you replaced a file by hand, put the old one back.", "Or install again from the Anathema installer USB stick.\nInstalling erases the drive you choose, so save your files first."],
};
pub const NO_ROOM: Stop = Stop {
    happened: "There was no room in this PC's memory to start macOS.",
    todo: &[RESTART, "If you just added a device or changed a firmware setting,\nundo that and try again.", REPORT],
};
pub const CRASHED: Stop = Stop { happened: "Anathema's start-up program ran into a problem.", todo: &[RESTART, REPORT] };

pub const ALL: [&Stop; 8] = [&UNREADABLE, &DAMAGED, &PROCESSOR, &TEST_FILES, &START_FILES, &MISMATCH, &NO_ROOM, &CRASHED];

/// The page. It takes no memory to write, so the panic handler can show it too.
impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\n  macOS was not started.\n\n  {}\n\n  What to do:\n", self.happened)?;
        for (i, step) in self.todo.iter().enumerate() {
            for (n, line) in step.split('\n').enumerate() {
                match n {
                    0 => writeln!(f, "  {}. {line}", i + 1)?,
                    _ => writeln!(f, "     {line}")?,
                }
            }
        }
        Ok(())
    }
}

/// The lines for boot.log.
pub struct Log<'a>(pub &'a Stop, pub &'a str);

impl fmt::Display for Log<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "anathema-xboot: macOS was not started: {}\n  shown: {}", self.1, self.0.happened)?;
        for step in self.0.todo {
            f.write_str(" ")?;
            for (n, line) in step.split('\n').enumerate() {
                write!(f, "{}{line}", if n == 0 { "" } else { " " })?;
            }
        }
        f.write_str("\n")
    }
}
