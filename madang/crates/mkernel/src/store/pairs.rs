use std::slice::Iter;

/// So many pairs share a piece. Moving half of them takes no longer than finding the place.
const MOST: usize = 512;

/// A number and the id of a record, as one number. They are in order by the first, and by the id among equal ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Pair(u64);

impl Pair {
    pub fn new(number: u32, id: u32) -> Pair {
        Pair(u64::from(number).wrapping_shl(32) | u64::from(id))
    }

    pub fn number(&self) -> u32 {
        u32::try_from(self.0.wrapping_shr(32)).unwrap_or(u32::MAX)
    }

    pub fn id(&self) -> i64 {
        i64::try_from(self.0 & 0xffff_ffff).unwrap_or(0)
    }
}

/// A set of pairs in their order, eight bytes for each.
#[derive(Debug, Default)]
pub(super) struct Pairs {
    pieces: Vec<Piece>,
}

/// Has all pairs from `start` to the start of the next piece. The first piece starts below all.
#[derive(Debug)]
struct Piece {
    start: Pair,
    pairs: Vec<Pair>,
}

impl Pairs {
    pub fn of(mut pairs: Vec<Pair>) -> Pairs {
        pairs.sort_unstable();
        pairs.dedup();
        let mut pieces: Vec<Piece> = Vec::new();
        for piece in pairs.chunks(MOST) {
            pieces.push(Piece {
                start: piece.first().copied().unwrap_or(Pair(0)),
                pairs: piece.to_vec(),
            });
        }
        if let Some(first) = pieces.first_mut() {
            first.start = Pair(0);
        }
        Pairs { pieces }
    }

    fn place_of(&self, pair: Pair) -> usize {
        let behind = self.pieces.partition_point(|piece| piece.start <= pair);
        behind.saturating_sub(1)
    }

    pub fn insert(&mut self, pair: Pair) {
        let place = self.place_of(pair);
        let Some(piece) = self.pieces.get_mut(place) else {
            self.pieces.push(Piece {
                start: Pair(0),
                pairs: vec![pair],
            });
            return;
        };
        let Err(at) = piece.pairs.binary_search(&pair) else {
            return;
        };
        if piece.pairs.len() < MOST {
            piece.pairs.insert(at, pair);
            return;
        }
        // Most new pairs come behind all others of their number, and then the full piece stays full.
        let half = if at == MOST { MOST } else { MOST / 2 };
        let mut pairs = piece.pairs.split_off(half);
        if at < half {
            piece.pairs.insert(at, pair);
        } else {
            pairs.insert(at.saturating_sub(half), pair);
        }
        let start = pairs.first().copied().unwrap_or(pair);
        self.pieces
            .insert(place.saturating_add(1), Piece { start, pairs });
    }

    pub fn remove(&mut self, pair: Pair) {
        let place = self.place_of(pair);
        let Some(piece) = self.pieces.get_mut(place) else {
            return;
        };
        if let Ok(at) = piece.pairs.binary_search(&pair) {
            piece.pairs.remove(at);
        }
        if piece.pairs.is_empty() {
            self.pieces.remove(place);
            if let Some(first) = self.pieces.first_mut() {
                first.start = Pair(0);
            }
        }
    }

    /// All pairs with this number or a greater one.
    pub fn since(&self, number: u32) -> Walk<'_> {
        let pair = Pair::new(number, 0);
        let (_, pieces) = self
            .pieces
            .split_at_checked(self.place_of(pair))
            .unwrap_or_default();
        let mut pieces = pieces.iter();
        let first = pieces.next().map_or(&[][..], |piece| {
            let at = piece.pairs.partition_point(|other| *other < pair);
            piece.pairs.get(at..).unwrap_or_default()
        });
        Walk {
            pieces,
            pairs: first.iter(),
        }
    }

    pub fn is_like(&self, other: &Pairs) -> bool {
        self.since(0).eq(other.since(0))
    }
}

pub(super) struct Walk<'p> {
    pieces: Iter<'p, Piece>,
    pairs: Iter<'p, Pair>,
}

impl Iterator for Walk<'_> {
    type Item = Pair;

    fn next(&mut self) -> Option<Pair> {
        loop {
            if let Some(pair) = self.pairs.next() {
                return Some(*pair);
            }
            self.pairs = self.pieces.next()?.pairs.iter();
        }
    }
}
