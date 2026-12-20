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
fn fence_spacing_is_independent_of_line_endings() {
    use biome_markdown_formatter::format_node;
    use biome_markdown_parser::{MarkdownParserOptions, parse_markdown};

    fn check(input: &str, expected: &str) {
        for ending in ["\n", "\r\n", "\r"] {
            let text = input.replace('\n', ending);
            for source in [text.as_str(), expected] {
                let parsed = parse_markdown(source, MarkdownParserOptions::default());
                let printed = format_node(Default::default(), &parsed.syntax(), vec![])
                    .unwrap()
                    .print()
                    .unwrap();
                assert_eq!(printed.as_code(), expected, "input {source:?}");
            }
        }
    }

    check(
        "before\n```bash\necho hey\n```\nafter\n",
        "before\n\n```bash\necho hey\n```\n\nafter\n",
    );
    for tight in [
        "- a\n  ```\n  x\n  ```\n- b\n",
        "- outer\n  - s1\n\n  - s2\n  ```\n  z\n  ```\n- next\n",
        "- a\n  ```\n  x\n\n  y\n  ```\n- b\n",
        "1. a\n   ```\n   x\n\n   y\n   ```\n2. b\n",
        "- a\n  ```\n  x\n\n  y\n  ```\n  ---\n",
        "- a\n  ```\n  x\n\n  y\n  ```\n  ---\n  tail\n",
        "- a\n  ```\n  x\n\n  y\n  ```\n  ---\n- b\n",
    ] {
        check(tight, tight);
    }
    check(
        "- ***\n  a\n  ~~~\n  x\n\n  y\n  ~~~\n- b\n",
        "- ***\n\n  a\n\n  ```\n  x\n\n  y\n  ```\n- b\n",
    );
    check(
        "- # h\n  a\n  ```\n  x\n\n  y\n  ```\n- b\n",
        "- # h\n\n  a\n\n  ```\n  x\n\n  y\n  ```\n- b\n",
    );
    check(
        "- a\n  ```\n  x\n\n  y\n  ```\n  ---\n  ---\n  tail\n",
        "- a\n\n  ```\n  x\n\n  y\n  ```\n\n  ---\n\n  ---\n\n  tail\n",
    );
    check(
        "- a\n  ```\n  x\n  ```\n\n- b\n",
        "- a\n\n  ```\n  x\n  ```\n\n- b\n",
    );
    check(
        "- a\n  ```\n  x\n\n  y\n  ```\n\n- b\n",
        "- a\n\n  ```\n  x\n\n  y\n  ```\n\n- b\n",
    );
}
