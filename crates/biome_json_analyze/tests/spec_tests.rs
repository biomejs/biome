use biome_test_utils::{CheckActionType, register_leak_checker};

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/runner.rs"]
mod runner;

fixtures::json_spec_tests!(crate::run_test, ".", except);
tests_macros::gen_tests! {"tests/suppression/**/*.{json,jsonc}", crate::run_suppression_test, "module"}

fn run_test(input: &str, _: &str, _: &str, _: &str) {
    register_leak_checker();
    runner::run_test(input, CheckActionType::Lint, |_| None);
}

fn run_suppression_test(input: &str, _: &str, _: &str, _: &str) {
    register_leak_checker();
    runner::run_test(input, CheckActionType::Suppression, |_| None);
}
