use biome_unicode_table::is_js_ident;

/// Lists the words that Svelte rejects where it reads an identifier, in sorted
/// order for binary search. Copied from the compiler of Svelte 5.59.1.
const SVELTE_RESERVED_WORDS: [&str; 48] = [
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Returns whether `name` can be written as an attribute shorthand, as in
/// `{name}` for `name={name}`: Svelte reads the shorthand as an identifier that
/// isn't a reserved word.
pub fn is_svelte_shorthand_name(name: &str) -> bool {
    is_js_ident(name) && SVELTE_RESERVED_WORDS.binary_search(&name).is_err()
}

#[cfg(test)]
mod tests {
    use super::{SVELTE_RESERVED_WORDS, is_svelte_shorthand_name};

    #[test]
    fn reserved_words_are_sorted() {
        assert!(SVELTE_RESERVED_WORDS.is_sorted());
    }

    #[test]
    fn shorthand_names() {
        for name in ["value", "$store", "_0", "async", "of", "undefined"] {
            assert!(is_svelte_shorthand_name(name), "{name}");
        }
        for name in ["0", "true", "this", "arguments", "await", "aria-label", ""] {
            assert!(!is_svelte_shorthand_name(name), "{name}");
        }
    }
}
