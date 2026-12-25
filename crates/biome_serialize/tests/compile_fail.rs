#[test]
fn rejects_unsupported_representations() {
    trybuild::TestCases::new().compile_fail("tests/ui/*.rs");
}
