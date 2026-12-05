use crate::file_handlers::{SnippetFixer, css, graphql, html, javascript, json};
use biome_languages::DocumentFileSource;

/// Returns the fixer of the snippets written in `language` inside a Markdown
/// file, such as fenced code blocks, or `None` when the language has no fixer
/// that applies the ignore comments of the file.
pub(super) fn snippet_fixer(language: &DocumentFileSource) -> Option<SnippetFixer> {
    match language {
        DocumentFileSource::Js(_) => Some(SnippetFixer::new(
            &biome_js_analyze::METADATA,
            javascript::fix_all_with_inspector,
        )),
        DocumentFileSource::Json(_) => Some(SnippetFixer::new(
            &biome_json_analyze::METADATA,
            json::fix_all_with_inspector,
        )),
        DocumentFileSource::Css(_) => Some(SnippetFixer::new(
            &biome_css_analyze::METADATA,
            css::fix_all_with_inspector,
        )),
        DocumentFileSource::Graphql(_) => Some(SnippetFixer::new(
            &biome_graphql_analyze::METADATA,
            graphql::fix_all_with_inspector,
        )),
        DocumentFileSource::Html(_) => Some(SnippetFixer::new(
            &biome_html_analyze::METADATA,
            html::fix_all_with_inspector,
        )),
        _ => None,
    }
}
