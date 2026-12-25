const BLOCK: usize = 64;
const ZEROS: [u8; BLOCK] = [0; BLOCK];

const START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// The round constants, one row for each time the schedule is extended.
const ROUNDS: [[u32; 16]; 4] = [
    [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174,
    ],
    [
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc,
        0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967,
    ],
    [
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e,
        0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624,
        0xf40e3585, 0x106aa070,
    ],
    [
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb,
        0xbef9a3f7, 0xc67178f2,
    ],
];

/// SHA-256 (FIPS 180-4) of data that arrives in pieces.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    block: [u8; BLOCK],
    filled: usize,
    total: u64,
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(data);
    hash.finish()
}

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 {
            state: START,
            block: [0; BLOCK],
            filled: 0,
            total: 0,
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.total = self
            .total
            .wrapping_add(u64::try_from(data.len()).unwrap_or(u64::MAX));
        let mut rest = data;
        while !rest.is_empty() {
            let free = self.block.iter_mut().skip(self.filled);
            let mut copied: usize = 0;
            for (slot, byte) in free.zip(rest.iter()) {
                *slot = *byte;
                copied = copied.saturating_add(1);
            }
            rest = rest.get(copied..).unwrap_or(&[]);
            self.filled = self.filled.saturating_add(copied);
            if self.filled == BLOCK {
                self.state = compress(self.state, &self.block);
                self.filled = 0;
            }
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        // Zeros until 8 bytes are left in a block.
        let gap = 120usize.saturating_sub(self.filled) % BLOCK;
        self.update(ZEROS.get(..gap).unwrap_or(&ZEROS));
        self.update(&bits.to_be_bytes());
        let mut digest = [0; 32];
        for (slot, byte) in digest
            .iter_mut()
            .zip(self.state.iter().flat_map(|word| word.to_be_bytes()))
        {
            *slot = byte;
        }
        digest
    }
}

impl Default for Sha256 {
    fn default() -> Sha256 {
        Sha256::new()
    }
}

fn compress(state: [u32; 8], block: &[u8; BLOCK]) -> [u32; 8] {
    let mut words = [0u32; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks().0.iter()) {
        *word = u32::from_be_bytes(*bytes);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for (row, constants) in ROUNDS.iter().enumerate() {
        if row > 0 {
            words = extend(words);
        }
        for (constant, word) in constants.iter().zip(words.iter()) {
            let mix = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let first = h
                .wrapping_add(mix)
                .wrapping_add(choice)
                .wrapping_add(*constant)
                .wrapping_add(*word);
            let mix = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let second = mix.wrapping_add(majority);
            (h, g, f, e) = (g, f, e, d.wrapping_add(first));
            (d, c, b, a) = (c, b, a, first.wrapping_add(second));
        }
    }
    let mut next = state;
    for (sum, value) in next.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *sum = sum.wrapping_add(value);
    }
    next
}

/// The next 16 words of the message schedule. Each line needs the ones above it.
fn extend(words: [u32; 16]) -> [u32; 16] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = words;
    let a = scheduled(a, b, j, o);
    let b = scheduled(b, c, k, p);
    let c = scheduled(c, d, l, a);
    let d = scheduled(d, e, m, b);
    let e = scheduled(e, f, n, c);
    let f = scheduled(f, g, o, d);
    let g = scheduled(g, h, p, e);
    let h = scheduled(h, i, a, f);
    let i = scheduled(i, j, b, g);
    let j = scheduled(j, k, c, h);
    let k = scheduled(k, l, d, i);
    let l = scheduled(l, m, e, j);
    let m = scheduled(m, n, f, k);
    let n = scheduled(n, o, g, l);
    let o = scheduled(o, p, h, m);
    let p = scheduled(p, a, i, n);
    [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

fn scheduled(back16: u32, back15: u32, back7: u32, back2: u32) -> u32 {
    let low = back15.rotate_right(7) ^ back15.rotate_right(18) ^ (back15 >> 3);
    let high = back2.rotate_right(17) ^ back2.rotate_right(19) ^ (back2 >> 10);
    back16
        .wrapping_add(low)
        .wrapping_add(back7)
        .wrapping_add(high)
}
