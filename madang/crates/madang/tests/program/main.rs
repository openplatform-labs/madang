//! A program has no library that a test could use. So `api.rs`, `config.rs`, `first_start.rs`, `modules.rs` and `serve.rs` here are
//! links to the files in `src`. What only a running process shows is in `../process.mjs`.

mod api;
#[cfg(test)]
mod books;
#[cfg(test)]
mod buying;
#[cfg(test)]
mod calling;
#[cfg(test)]
mod chance;
mod channels;
mod config;
#[cfg(test)]
mod counting;
#[cfg(test)]
mod crawl;
#[cfg(test)]
mod demo;
#[cfg(test)]
mod desks;
#[cfg(test)]
mod figures;
#[cfg(test)]
mod filling;
#[cfg(test)]
mod firm;
mod first_start;
#[cfg(test)]
mod hands;
#[cfg(test)]
mod http;
#[cfg(test)]
mod load;
mod modules;
#[cfg(test)]
mod options;
#[cfg(test)]
mod passwords;
#[cfg(test)]
mod restarts;
#[cfg(test)]
mod seasons;
#[cfg(test)]
mod selling;
mod serve;
#[cfg(test)]
mod start;
#[cfg(test)]
mod storing;
#[cfg(test)]
mod strangers;
