use super::pairs::{Pair, Pairs};
use super::seen::Seen;
use crate::def::kind::Kind;

/// Finds the records of a value. Each value counts as a number, and different values may have the same one, so that a
/// few records are found that only look alike.
pub(super) struct Index {
    by: By,
    pub pairs: Pairs,
}

enum By {
    /// The ids that a relation leads to.
    Target,
    /// The place of an option, from 1 on.
    Option(Vec<String>),
    /// Greater values never have smaller numbers.
    Order,
    /// Texts have no order here.
    Text,
}

/// Only `Null` has this number.
pub(super) const NOTHING: u32 = 0;

impl Index {
    pub fn new(kind: &Kind) -> Index {
        let by = match kind {
            Kind::Choice(options) => {
                By::Option(options.iter().map(|(key, _)| key.clone()).collect())
            }
            kind if kind.is_relation() => By::Target,
            kind if kind.is_text() => By::Text,
            _ => By::Order,
        };
        Index {
            by,
            pairs: Pairs::default(),
        }
    }

    pub fn has_order(&self) -> bool {
        matches!(self.by, By::Order)
    }

    /// `None` for what this index knows nothing about.
    pub fn number(&self, value: Seen) -> Option<u32> {
        Some(match (&self.by, value) {
            // An id that doesn't fit is none of a record.
            (By::Target, Seen::Ref(id)) => u32::try_from(id).unwrap_or(u32::MAX),
            (By::Target, _) => return None,
            (_, Seen::Null) => NOTHING,
            (By::Option(options), Seen::Text(key)) => {
                let place = options.iter().position(|known| known.as_bytes() == key);
                let place = place.and_then(|place| u32::try_from(place).ok());
                place.map_or(u32::MAX, |place| place.saturating_add(1))
            }
            (_, Seen::Bool(value)) => in_order(i128::from(value)),
            (_, Seen::Int(value)) => in_order(i128::from(value)),
            (_, Seen::Dec(value)) => in_order(value.raw()),
            (_, Seen::Date(value)) => in_order(i128::from(value.days())),
            (_, Seen::DateTime(value)) => in_order(i128::from(value.secs())),
            (_, Seen::Text(text)) => hash(std::iter::once(text)).max(1),
            (_, Seen::Ref(_) | Seen::Refs(_)) => return None,
        })
    }

    /// Under which a record with this value is found.
    pub fn pairs_of(&self, id: u32, value: Seen, found: &mut Vec<Pair>) {
        if let Seen::Refs(ids) = value {
            for target in ids.to_vec() {
                let number = self.number(Seen::Ref(target));
                found.extend(number.map(|number| Pair::new(number, id)));
            }
        } else {
            let number = self.number(value);
            found.extend(number.map(|number| Pair::new(number, id)));
        }
    }

    pub fn add(&mut self, id: u32, value: Seen) {
        let mut pairs = Vec::new();
        self.pairs_of(id, value, &mut pairs);
        for pair in pairs {
            self.pairs.insert(pair);
        }
    }

    pub fn cut(&mut self, id: u32, value: Seen) {
        let mut pairs = Vec::new();
        self.pairs_of(id, value, &mut pairs);
        for pair in pairs {
            self.pairs.remove(pair);
        }
    }
}

/// How many of the highest bits of a number count.
const PRECISION: u32 = 24;

/// Small numbers as they are, and large ones by how many bits they have and by the highest of these. There are at most
/// 128 of them, so this takes 31 bits.
fn in_order(value: i128) -> u32 {
    let size = value.unsigned_abs();
    let bits = u128::BITS.saturating_sub(size.leading_zeros());
    let cut = bits.saturating_sub(PRECISION);
    let highest = u32::try_from(size.wrapping_shr(cut)).unwrap_or(0);
    let number = cut.wrapping_shl(PRECISION) | highest;
    let middle = 1_u32.wrapping_shl(31);
    if value < 0 {
        middle.saturating_sub(number)
    } else {
        middle.saturating_add(number)
    }
}

/// FNV-1a. It need not resist anybody: what has the same number is compared, which only takes longer.
pub(super) fn hash<'b, I: Iterator<Item = &'b [u8]>>(parts: I) -> u32 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for byte in part {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    u32::try_from((hash ^ hash.wrapping_shr(32)) & 0xffff_ffff).unwrap_or(0)
}
