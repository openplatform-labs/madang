use std::cmp::Ordering;
use std::iter;

/// A whole number of any size, in limbs of 32 bits, the lowest first and with no zero limb at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Natural(Vec<u32>);

// The sums below can't wrap: two limbs multiplied plus two more limbs is at most 2^64 - 1.
impl Natural {
    pub(crate) fn from_u128(value: u128) -> Natural {
        let mut limbs = Vec::new();
        let mut rest = value;
        while rest != 0 {
            limbs.push((rest & 0xffff_ffff) as u32);
            rest >>= 32;
        }
        Natural(limbs)
    }

    pub(crate) fn to_u128(&self) -> Option<u128> {
        if self.0.len() > 4 {
            return None;
        }
        let join = |value: u128, limb: &u32| (value << 32) | u128::from(*limb);
        Some(self.0.iter().rev().fold(0, join))
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn add(&self, other: &Natural) -> Natural {
        let mut limbs = Vec::new();
        let mut carry: u64 = 0;
        for index in 0..self.0.len().max(other.0.len()) {
            let sum = self
                .limb(index)
                .wrapping_add(other.limb(index))
                .wrapping_add(carry);
            limbs.push(low(sum));
            carry = sum >> 32;
        }
        limbs.push(low(carry));
        Natural::trimmed(limbs)
    }

    /// The difference from a number that is no larger.
    pub(crate) fn sub(&self, smaller: &Natural) -> Natural {
        let mut limbs = Vec::new();
        let mut borrow: u64 = 0;
        for index in 0..self.0.len() {
            let taken = smaller.limb(index).wrapping_add(borrow);
            let difference = self.limb(index).wrapping_sub(taken);
            limbs.push(low(difference));
            borrow = u64::from(taken > self.limb(index));
        }
        Natural::trimmed(limbs)
    }

    pub(crate) fn mul(&self, other: &Natural) -> Natural {
        let mut limbs = vec![0u32; self.0.len().saturating_add(other.0.len())];
        for (shift, left) in self.0.iter().enumerate() {
            let mut carry: u64 = 0;
            // The zero at the end takes the last carry.
            let right = other.0.iter().copied().chain(iter::once(0));
            for (slot, right) in limbs.iter_mut().skip(shift).zip(right) {
                let sum = u64::from(*left)
                    .wrapping_mul(u64::from(right))
                    .wrapping_add(u64::from(*slot))
                    .wrapping_add(carry);
                *slot = low(sum);
                carry = sum >> 32;
            }
        }
        Natural::trimmed(limbs)
    }

    /// Quotient and rest. `None` for a divisor of zero.
    pub(crate) fn div_rem(&self, divisor: &Natural) -> Option<(Natural, Natural)> {
        if divisor.is_zero() {
            return None;
        }
        if let (Some(left), Some(right)) = (self.to_u128(), divisor.to_u128()) {
            let quotient = Natural::from_u128(left.checked_div(right)?);
            return Some((quotient, Natural::from_u128(left.checked_rem(right)?)));
        }
        let mut quotient = Natural(Vec::new());
        let mut rest = Natural(Vec::new());
        for limb in self.0.iter().rev() {
            for place in (0..32u32).rev() {
                rest.push_bit((*limb >> place) & 1);
                let fits = rest.compare(divisor) != Ordering::Less;
                if fits {
                    rest = rest.sub(divisor);
                }
                quotient.push_bit(u32::from(fits));
            }
        }
        Some((quotient, rest))
    }

    pub(crate) fn common_divisor(&self, other: &Natural) -> Natural {
        let mut larger = self.clone();
        let mut smaller = other.clone();
        loop {
            if let (Some(left), Some(right)) = (larger.to_u128(), smaller.to_u128()) {
                return Natural::from_u128(common_divisor(left, right));
            }
            let Some((_, rest)) = larger.div_rem(&smaller) else {
                return larger;
            };
            larger = smaller;
            smaller = rest;
        }
    }

    pub(crate) fn compare(&self, other: &Natural) -> Ordering {
        let sizes = self.0.len().cmp(&other.0.len());
        let limbs = self.0.iter().rev().zip(other.0.iter().rev());
        limbs.fold(sizes, |order, (left, right)| order.then(left.cmp(right)))
    }

    /// Doubles the number and adds the bit.
    fn push_bit(&mut self, bit: u32) {
        let mut carry = bit;
        for limb in self.0.iter_mut() {
            let top = *limb >> 31;
            *limb = (*limb << 1) | carry;
            carry = top;
        }
        if carry != 0 {
            self.0.push(carry);
        }
    }

    fn limb(&self, index: usize) -> u64 {
        self.0.get(index).copied().map_or(0, u64::from)
    }

    fn trimmed(mut limbs: Vec<u32>) -> Natural {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        Natural(limbs)
    }
}

fn common_divisor(left: u128, right: u128) -> u128 {
    let mut larger = left;
    let mut smaller = right;
    while let Some(rest) = larger.checked_rem(smaller) {
        larger = smaller;
        smaller = rest;
    }
    larger
}

fn low(value: u64) -> u32 {
    (value & 0xffff_ffff) as u32
}
