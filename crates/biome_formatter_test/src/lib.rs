#![deny(clippy::use_self)]

pub mod check_reformat;
pub mod diff_report;
pub mod snapshot_builder;
pub mod spec;
pub mod test_prettier_snapshot;
pub mod utils;

use biome_formatter::{FormatLanguage, format_node};
use biome_parser::AnyParse;

/// Prints the formatter IR and output for an ad hoc snippet and checks idempotency.
pub fn quick_test<L: FormatLanguage + Clone>(
    source: &str,
    language: L,
    parse: impl Fn(&str) -> AnyParse,
) where
    L::SyntaxLanguage: 'static,
{
    let parsed = parse(source);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics());

    let syntax = parsed.syntax();
    let formatted = format_node(&syntax, language.clone(), false).unwrap();
    println!("{}", formatted.document());

    let printed = formatted.print().unwrap();
    eprintln!("{}", printed.as_code());

    check_reformat::check_reformat(&syntax, printed.as_code(), "quick_test", parse, |syntax| {
        format_node(syntax, language.clone(), false)
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
