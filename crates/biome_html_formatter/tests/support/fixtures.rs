macro_rules! html_spec_tests {
    ($run:path, $root:literal, $selection:ident) => {
        tests_macros::gen_tests! {
            "tests/specs/html/**/*.{html,vue,svg,svelte,astro}", $run, "", $root,
            $selection [
                "tests/specs/html/**/*.{vue,svelte,astro}",
                "tests/specs/html/embedded/**/*.{html,svg}",
                "tests/specs/html/attributes/class-style.html",
                "tests/specs/html/elements/bracket-same-line/{element,self-closing}.html",
            ]
        }
    };
}

pub(crate) use html_spec_tests;
