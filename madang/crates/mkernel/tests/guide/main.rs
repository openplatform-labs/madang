//! The example in `GUIDE.md`.

mod rental;
mod repair;
#[cfg(test)]
mod story;

#[test]
fn the_guide_shows_this_code() {
    let guide = include_str!("../../GUIDE.md");
    for code in [
        include_str!("rental.rs"),
        include_str!("repair.rs"),
        include_str!("story.rs"),
    ] {
        assert!(
            guide.contains(code),
            "GUIDE.md differs from: {}",
            code.lines().next().unwrap_or("")
        );
    }
}
