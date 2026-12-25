/// Milliseconds that only go forward, made from a wall clock that someone may set. A step back counts as nothing and
/// a jump as at most `MAX_STEP`, so whoever measures with it has to call `advance` more often than that.
#[derive(Debug)]
pub struct Steady {
    wall: i64,
    total: u64,
}

pub const MAX_STEP: i64 = 1000;

impl Steady {
    pub fn new(wall: i64) -> Steady {
        Steady { wall, total: 0 }
    }

    pub fn advance(&mut self, wall: i64) -> u64 {
        let step = wall.saturating_sub(self.wall).clamp(0, MAX_STEP);
        self.wall = wall;
        self.total = self.total.saturating_add(u64::try_from(step).unwrap_or(0));
        self.total
    }
}
