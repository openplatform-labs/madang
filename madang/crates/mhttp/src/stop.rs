use mbase::Res;
use mbase::platform::spawn_named;
use std::io::{ErrorKind, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Tells the server to finish. Clones are the same flag.
#[derive(Debug, Clone, Default)]
pub struct StopFlag {
    raised: Arc<AtomicBool>,
    /// The one that this is a part of.
    above: Option<Arc<AtomicBool>>,
}

impl StopFlag {
    pub fn new() -> StopFlag {
        StopFlag::default()
    }

    /// One that is also raised whenever this one is, but not the other way round. For a server that starts again.
    pub fn below(&self) -> StopFlag {
        StopFlag {
            raised: Arc::default(),
            above: Some(Arc::clone(&self.raised)),
        }
    }

    pub fn stop(&self) {
        self.raised.store(true, Ordering::SeqCst);
    }

    pub fn is_stopped(&self) -> bool {
        let is_raised = |flag: &Arc<AtomicBool>| flag.load(Ordering::SeqCst);
        is_raised(&self.raised) || self.above.as_ref().is_some_and(is_raised)
    }

    /// Stops when `input` ends, which for stdin is when the parent process is gone. With `/dev/null` that is at once.
    pub fn stop_at_end<R: Read + Send + 'static>(&self, mut input: R) -> Res<()> {
        let flag = self.clone();
        spawn_named("stop-watch", 128 * 1024, move || {
            let mut ignored = [0u8; 256];
            loop {
                match input.read(&mut ignored) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            flag.stop();
        })?;
        Ok(())
    }
}
