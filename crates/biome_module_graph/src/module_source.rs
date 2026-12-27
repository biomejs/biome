use biome_css_parser::CssParserOptions;
use biome_html_parser::HtmlParserOptions;
use biome_js_parser::JsParserOptions;
use biome_languages::DocumentFileSource;
use std::sync::Arc;

/// Everything that the information of a module is derived from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleSource {
    pub text: Arc<str>,
    pub file_source: DocumentFileSource,
    pub parser_options: ModuleParserOptions,
    pub infer_types: bool,
}

/// The options that a module, and the languages embedded in it, are parsed
/// with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModuleParserOptions {
    Js(JsParserOptions),
    Css(CssParserOptions),
    Html {
        html: HtmlParserOptions,
        css: CssParserOptions,
        js: JsParserOptions,
    },
}
