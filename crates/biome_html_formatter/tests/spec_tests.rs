#[path = "support/fixtures.rs"]
mod fixtures;
mod quick_test;
mod spec_test;

mod formatter {
    mod html {
        crate::fixtures::html_spec_tests!(crate::spec_test::run, ".", except);
    }
}
