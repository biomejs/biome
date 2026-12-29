macro_rules! json_spec_tests {
    ($run:path, $root:literal, $selection:ident) => {
        tests_macros::gen_tests! {
            "tests/specs/**/*.{json,jsonc}", $run, "module", $root,
            $selection ["tests/specs/suspicious/noBiomeFirstException/**/*.{json,jsonc}"]
        }
    };
}

pub(crate) use json_spec_tests;
