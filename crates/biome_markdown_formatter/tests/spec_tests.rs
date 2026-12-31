#[path = "support/fixtures.rs"]
mod fixtures;
mod quick_test;
mod spec_test;

mod formatter {
    mod markdown_module {
        crate::fixtures::markdown_spec_tests!(crate::spec_test::run, ".", except);
    }
}
