macro_rules! markdown_spec_tests {
    ($run:path, $root:literal, $selection:ident) => {
        tests_macros::gen_tests! {
            "tests/specs/markdown/**/*.{md,mdx}", $run, "", $root,
            $selection [
                "tests/specs/markdown/**/*.mdx",
                "tests/specs/markdown/{embeds,frontmatter}/**/*.md",
                "tests/specs/markdown/{fenced_code_block_before_list,multiple_blank_lines}.md",
            ]
        }
    };
}

pub(crate) use markdown_spec_tests;
