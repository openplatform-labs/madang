use crate::network::network;
use std::collections::BTreeMap;
use std::net::IpAddr;

/// Requests that run or wait for a worker, in all and of each client.
#[derive(Debug, Default)]
pub struct Running {
    total: usize,
    of_client: BTreeMap<IpAddr, usize>,
}

impl Running {
    pub fn total(&self) -> usize {
        self.total
    }

    pub fn of(&self, peer: IpAddr) -> usize {
        self.of_client.get(&network(peer)).copied().unwrap_or(0)
    }

    pub fn add(&mut self, peer: IpAddr) {
        self.total = self.total.saturating_add(1);
        let own = self.of(peer).saturating_add(1);
        self.of_client.insert(network(peer), own);
    }

    pub fn remove(&mut self, peer: IpAddr) {
        self.total = self.total.saturating_sub(1);
        let own = self.of(peer).saturating_sub(1);
        if own == 0 {
            self.of_client.remove(&network(peer));
        } else {
            self.of_client.insert(network(peer), own);
        }
    }
}

/// A connection whose client is the one to wait for.
#[derive(Debug, Clone, Copy)]
pub struct Waiting {
    pub id: u64,
    pub since: u64,
    pub peer: IpAddr,
}

/// Who has to go when there is no place left: of the client with the most waiting connections, the one that has waited
/// longest. So one that opens very many only pushes out its own.
pub fn who_leaves(waiting: &[Waiting]) -> Option<u64> {
    let mut of_client: BTreeMap<IpAddr, Vec<(u64, u64)>> = BTreeMap::new();
    for one in waiting {
        let own = of_client.entry(network(one.peer)).or_default();
        own.push((one.since, one.id));
    }
    let mut most = 0;
    let mut leaver: Option<(u64, u64)> = None;
    for own in of_client.values() {
        let oldest = own.iter().min().copied();
        if own.len() > most || (own.len() == most && oldest < leaver) {
            most = own.len();
            leaver = oldest;
        }
    }
    leaver.map(|(_, id)| id)
}
