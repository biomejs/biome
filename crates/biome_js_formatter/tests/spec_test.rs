use biome_formatter_test::spec::SpecTestFile;
use biome_js_formatter::{JsFormatLanguage, context::JsFormatOptions};
use biome_js_parser::{JsParserOptions, parse};
use biome_languages::{
    JsFileSource, javascript::JsEmbeddingKind, javascript::LanguageVariant,
    javascript::MdxEmbeddingKind, javascript::ModuleKind,
};
use camino::Utf8Path;

pub fn run(spec_input_file: &str, _expected_file: &str, _test_directory: &str, file_type: &str) {
    let root_path = Utf8Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/specs/"));
    let Some(test_file) = SpecTestFile::try_from_file(spec_input_file, root_path) else {
        return;
    };

    let mut source_type: JsFileSource = if file_type == "astro_expr" {
        // Fixture text is the brace-less body of an Astro `{...}` expression.
        JsFileSource::tsx().with_embedding_kind(JsEmbeddingKind::Astro {
            frontmatter: false,
            is_class_attribute: false,
        })
    } else if file_type == "mdx_tag" {
        // Fixture text is a single JSX tag of an MDX document.
        JsFileSource::jsx().with_embedding_kind(JsEmbeddingKind::Mdx {
            kind: MdxEmbeddingKind::Tag,
        })
    } else {
        test_file.input_file().as_path().try_into().unwrap()
    };
    if file_type == "script" {
        source_type = source_type.with_module_kind(ModuleKind::Script);
    }
    if !source_type.is_typescript() {
        source_type.set_variant(LanguageVariant::Jsx);
    }

    test_file.test_formatter_with_config(|configuration| {
        let global = configuration.formatter.unwrap_or_default();
        let config = configuration.javascript.unwrap_or_default();
        let local = config.formatter.unwrap_or_default();
        let format = JsFormatOptions::new(source_type)
            .with_indent_style(
                local
                    .indent_style
                    .or(global.indent_style)
                    .unwrap_or_default(),
            )
            .with_indent_width(
                local
                    .indent_width
                    .or(global.indent_width)
                    .unwrap_or_default(),
            )
            .with_line_ending(local.line_ending.or(global.line_ending).unwrap_or_default())
            .with_line_width(local.line_width.or(global.line_width).unwrap_or_default())
            .with_bracket_spacing(
                local
                    .bracket_spacing
                    .or(global.bracket_spacing)
                    .unwrap_or_default(),
            )
            .with_delimiter_spacing(
                local
                    .delimiter_spacing
                    .or(global.delimiter_spacing)
                    .unwrap_or_default(),
            )
            .with_bracket_same_line(
                local
                    .bracket_same_line
                    .or(global.bracket_same_line)
                    .unwrap_or_default(),
            )
            .with_attribute_position(
                local
                    .attribute_position
                    .or(global.attribute_position)
                    .unwrap_or_default(),
            )
            .with_expand(local.expand.or(global.expand).unwrap_or_default())
            .with_trailing_newline(
                local
                    .trailing_newline
                    .or(global.trailing_newline)
                    .unwrap_or_default(),
            )
            .with_quote_style(local.quote_style.unwrap_or_default())
            .with_jsx_quote_style(local.jsx_quote_style.unwrap_or_default())
            .with_quote_properties(local.quote_properties.unwrap_or_default())
            .with_trailing_commas(local.trailing_commas.unwrap_or_default())
            .with_semicolons(local.semicolons.unwrap_or_default())
            .with_arrow_parentheses(local.arrow_parentheses.unwrap_or_default())
            .with_operator_linebreak(local.operator_linebreak.unwrap_or_default());

        let parser = JsParserOptions {
            parse_class_parameter_decorators: config
                .parser
                .and_then(|parser| parser.unsafe_parameter_decorators_enabled)
                .unwrap_or_default()
                .into(),
        };

        (JsFormatLanguage::new(format), move |source: &str| {
            parse(source, source_type, parser).into()
        })
    });
}
