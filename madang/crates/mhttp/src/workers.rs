use crate::request::Request;
use crate::response::Response;
use crate::server::Handler;
use mbase::Res;
use mbase::platform::{lock, spawn_named};
use std::net::IpAddr;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The application may walk nested screens and documents.
const STACK_BYTES: usize = 4 * 1024 * 1024;

pub struct Job {
    pub conn: u64,
    pub request: Request,
}

pub struct Done {
    pub conn: u64,
    pub peer: IpAddr,
    pub response: Response,
}

struct Pool {
    handler: Handler,
    jobs: Mutex<Receiver<Job>>,
}

/// Threads that run the application. They end once `jobs` has no sender.
pub fn start(
    count: usize,
    handler: Handler,
    jobs: Receiver<Job>,
    done: &Sender<Done>,
) -> Res<Vec<JoinHandle<()>>> {
    let pool = Arc::new(Pool {
        handler,
        jobs: Mutex::new(jobs),
    });
    let mut threads = Vec::new();
    for number in 0..count.max(1) {
        let pool = Arc::clone(&pool);
        let done = done.clone();
        threads.push(spawn_named(
            &format!("worker-{number}"),
            STACK_BYTES,
            move || {
                work(&pool, &done);
            },
        )?);
    }
    Ok(threads)
}

fn work(pool: &Pool, done: &Sender<Done>) {
    loop {
        // The lock goes at the end of this statement, before the application runs.
        let next = lock(&pool.jobs).recv();
        let Ok(job) = next else {
            return;
        };
        let peer = job.request.peer;
        let response = (pool.handler)(job.request);
        let answer = Done {
            conn: job.conn,
            peer,
            response,
        };
        if done.send(answer).is_err() {
            return;
        }
    }
}
