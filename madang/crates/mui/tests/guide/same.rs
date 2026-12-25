//! The guide shows the files of this test, and the models are those of the kernel guide.

const GUIDE: &str = include_str!("../../GUIDE.md");

#[test]
fn the_guide_shows_this_code() {
    let files = [
        ("rental_screens.rs", include_str!("rental_screens.rs")),
        ("repair_screens.rs", include_str!("repair_screens.rs")),
        ("story.rs", include_str!("story.rs")),
    ];
    for (name, text) in files {
        assert!(GUIDE.contains(text.trim()), "GUIDE.md differs from {name}");
    }
}

#[test]
fn the_models_are_those_of_the_kernel_guide() {
    let rental = include_str!("../../../mkernel/tests/guide/rental.rs");
    assert_eq!(include_str!("rental.rs"), rental);
    let repair = include_str!("../../../mkernel/tests/guide/repair.rs");
    assert_eq!(include_str!("repair.rs"), repair);
}
