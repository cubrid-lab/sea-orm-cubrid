//! The README must not state numbers that no job measures.

#[test]
fn readme_has_no_static_coverage_claim() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("README.md");
    assert!(
        !readme.contains("img.shields.io/badge/coverage"),
        "a hand-written coverage badge goes stale; see the CI job summary instead"
    );
}
