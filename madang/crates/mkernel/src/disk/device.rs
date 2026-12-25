//! Every change to a file goes through here, so that a test can make any one of them fail.

use mbase::platform::lock;
use mbase::{Error, Res};
use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Which change to a file fails, counted from now. For tests of what is left after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fault {
    #[default]
    Never,
    /// Only this one, as on a disk that is full for a moment.
    At(u64),
    /// This one and all that follow, as if the machine had stopped.
    From(u64),
}

/// The clones count together.
#[derive(Clone, Default)]
pub(super) struct Device {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    fault: Fault,
    has_stopped: bool,
}

impl Device {
    pub fn simulate(&self, fault: Fault) {
        lock(&self.state).fault = fault;
    }

    /// If this fails, a part of the bytes may be in the file.
    pub fn write(&self, file: &mut File, bytes: &[u8]) -> Res<()> {
        if let Err(error) = self.step() {
            let mut state = lock(&self.state);
            if !state.has_stopped {
                let (half, _) = bytes.split_at(bytes.len().wrapping_div(2));
                file.write_all(half)?;
            }
            state.has_stopped = state.fault != Fault::Never;
            return Err(error);
        }
        Ok(file.write_all(bytes)?)
    }

    pub fn sync(&self, file: &File) -> Res<()> {
        self.step()?;
        Ok(file.sync_all()?)
    }

    /// Makes the file this long and goes to its end.
    pub fn cut(&self, file: &mut File, len: u64) -> Res<()> {
        self.step()?;
        file.set_len(len)?;
        file.seek(SeekFrom::Start(len))?;
        Ok(())
    }

    pub fn rename(&self, from: &Path, to: &Path) -> Res<()> {
        self.step()?;
        Ok(fs::rename(from, to)?)
    }

    fn step(&self) -> Res<()> {
        let mut state = lock(&self.state);
        let is_due = matches!(state.fault, Fault::At(0) | Fault::From(0));
        state.fault = match state.fault {
            Fault::Never | Fault::At(0) => Fault::Never,
            Fault::At(left) => Fault::At(left.saturating_sub(1)),
            Fault::From(left) => Fault::From(left.saturating_sub(1)),
        };
        if is_due {
            return Err(Error::Storage("a fault that a test asked for".to_string()));
        }
        Ok(())
    }
}
