use mbase::platform::{lock, spawn_named};
use mbase::{Error, Res};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

const THREADS: usize = 4;
const STACK: usize = 512 * 1024;
/// Work on fewer bytes is done before the threads have begun.
const SMALL: usize = 1024 * 1024;

/// Does the same work with each job in several threads. The results come in the order of the jobs. `size` says how many
/// bytes they are about.
pub(crate) fn share_out<J, R>(jobs: Vec<J>, size: usize, work: fn(J) -> R) -> Res<Vec<R>>
where
    J: Send + 'static,
    R: Send + 'static,
{
    if size < SMALL {
        return Ok(jobs.into_iter().map(work).collect());
    }
    let count = jobs.len();
    let queue = Arc::new(Mutex::new(jobs.into_iter().enumerate()));
    let (sender, receiver) = channel();
    for _ in 0..THREADS {
        let (queue, sender) = (Arc::clone(&queue), sender.clone());
        spawn_named("crew", STACK, move || {
            loop {
                // The lock goes at the end of this statement, before the work.
                let next = lock(&queue).next();
                let Some((place, job)) = next else {
                    return;
                };
                if sender.send((place, work(job))).is_err() {
                    return;
                }
            }
        })?;
    }
    drop(sender);
    let mut results: Vec<(usize, R)> = receiver.iter().collect();
    if results.len() != count {
        return Err(Error::Bug("a thread stopped in its work".to_string()));
    }
    results.sort_by_key(|(place, _)| *place);
    Ok(results.into_iter().map(|(_, result)| result).collect())
}
