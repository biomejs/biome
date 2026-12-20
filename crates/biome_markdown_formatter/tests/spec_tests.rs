mod quick_test;
mod spec_test;

mod formatter {
    mod markdown_module {
        tests_macros::gen_tests! {
            "tests/specs/markdown/**/*.{md,mdx}",
            crate::spec_test::run,
            ""
        }
    }
}

#[test]
fn list_fence_spacing_is_independent_of_line_endings() {
    use biome_markdown_formatter::format_node;
    use biome_markdown_parser::{MarkdownParserOptions, parse_markdown};

    for input in [
        "- a\n  ```\n  x\n  ```\n- b\n",
        "- a\n  ```\n  x\n  ```\n\n- b\n",
    ] {
        let format = |text: &str| {
            let parsed = parse_markdown(text, MarkdownParserOptions::default());
            format_node(Default::default(), &parsed.syntax(), vec![])
                .unwrap()
                .print()
                .unwrap()
                .as_code()
                .to_owned()
        };
        let expected = format(input);
        for ending in ["\r\n", "\r"] {
            assert_eq!(format(&input.replace('\n', ending)), expected);
        }
    }
}
