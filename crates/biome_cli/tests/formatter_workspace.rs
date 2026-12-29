use std::sync::Arc;

use biome_configuration::{
    Configuration, HtmlConfiguration, formatter::FormatterConfiguration,
    html::HtmlFormatterConfiguration, markdown::MarkdownConfiguration,
    markdown::MarkdownFormatterConfiguration,
};
use biome_formatter::{IndentStyle, IndentWidth, rowan::Printed};
use biome_formatter_test::spec::{SpecSnapshot, SpecTestFile};
use biome_formatter_test::test_prettier_snapshot::{PrettierSnapshot, PrettierTestFile};
use biome_fs::{BiomePath, MemoryFileSystem};
use biome_html_formatter::{
    HtmlFormatLanguage,
    context::{HtmlFormatOptions, SelfCloseVoidElements},
};
use biome_html_parser::{HtmlParserOptions, parse_html};
use biome_languages::{DocumentFileSource, HtmlFileSource};
use biome_service::workspace::{
    FileContent, FormatFileParams, OpenFileParams, OpenProjectParams, OpenProjectResult,
    ProjectConfiguration, ScanKind, ScanProjectParams, server,
};
use camino::Utf8Path;

#[path = "../../biome_html_formatter/tests/support/fixtures.rs"]
mod html_fixtures;
#[path = "../../biome_markdown_formatter/tests/support/fixtures.rs"]
mod markdown_fixtures;

mod html {
    crate::html_fixtures::html_spec_tests!(crate::html_spec, "../biome_html_formatter", only);
}

mod markdown {
    crate::markdown_fixtures::markdown_spec_tests!(
        crate::markdown_spec,
        "../biome_markdown_formatter",
        only
    );
}

mod prettier_html {
    tests_macros::gen_tests! {
        "tests/specs/prettier/**/*.{html,vue}", crate::html_prettier, "", "../biome_html_formatter"
    }
}

fn html_spec(input: &str, _: &str, directory: &str, _: &str) {
    let root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("biome_html_formatter/tests/specs/html");
    let file = SpecTestFile::try_from_file(input, &root).unwrap();

    let source_type: HtmlFileSource = file.input_file().as_path().try_into().unwrap();
    let configuration = Configuration {
        html: Some(HtmlConfiguration {
            experimental_full_support_enabled: Some(true.into()),
            formatter: Some(HtmlFormatterConfiguration {
                enabled: Some(true.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    SpecSnapshot::new(file, directory, configuration)
        .with_document_file_source(DocumentFileSource::from(source_type))
        .test();
}

fn markdown_spec(input: &str, _: &str, directory: &str, _: &str) {
    let root = Utf8Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("biome_markdown_formatter/tests/specs");
    let file = SpecTestFile::try_from_file(input, &root).unwrap();

    let configuration = Configuration {
        markdown: Some(MarkdownConfiguration {
            formatter: Some(MarkdownFormatterConfiguration {
                enabled: Some(true.into()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    SpecSnapshot::new(file, directory, configuration).test();
}

fn html_prettier(input: &'static str, _: &str, _: &str, _: &str) {
    let root = Utf8Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../biome_html_formatter/tests/specs/prettier"
    ));
    let file = PrettierTestFile::new(input, root);
    let source_type: HtmlFileSource = file.input_file().try_into().unwrap();
    let options = HtmlFormatOptions::new(source_type)
        .with_indent_style(IndentStyle::Space)
        .with_indent_width(IndentWidth::default())
        .with_self_close_void_elements(SelfCloseVoidElements::Always)
        .with_indent_script_and_style(source_type.is_html().into());

    PrettierSnapshot::new(file, HtmlFormatLanguage::new(options.clone()))
        .with_document_formatter(|source| {
            format_html_document(input, source, source_type, &options)
                .map_err(|error| error.to_string())
        })
        .test(|source| parse_html(source, HtmlParserOptions::from(&source_type)).into());
}

fn format_html_document(
    input: &str,
    source: &str,
    source_type: HtmlFileSource,
    options: &HtmlFormatOptions,
) -> Result<Printed, biome_service::WorkspaceError> {
    let workspace = server(Arc::new(MemoryFileSystem::default()), None);
    let OpenProjectResult { project_key } = workspace.open_project(OpenProjectParams {
        path: BiomePath::new(""),
        open_uninitialized: true,
    })?;

    let configuration = Configuration {
        formatter: Some(FormatterConfiguration {
            format_with_errors: Some(true.into()),
            indent_style: Some(options.indent_style()),
            indent_width: Some(options.indent_width()),
            line_ending: Some(options.line_ending()),
            line_width: Some(options.line_width()),
            trailing_newline: Some(options.trailing_newline()),
            ..Default::default()
        }),
        html: Some(HtmlConfiguration {
            experimental_full_support_enabled: Some(true.into()),
            formatter: Some(HtmlFormatterConfiguration {
                enabled: Some(true.into()),
                attribute_position: Some(options.attribute_position()),
                bracket_same_line: Some(options.bracket_same_line()),
                whitespace_sensitivity: Some(options.whitespace_sensitivity()),
                indent_script_and_style: Some(options.indent_script_and_style()),
                self_close_void_elements: Some(options.self_close_void_elements()),
                trailing_newline: Some(options.trailing_newline()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    workspace.scan_project(ScanProjectParams {
        project_key,
        watch: false,
        force: false,
        scan_kind: ScanKind::NoScanner,
        verbose: false,
        load_configuration_only: false,
        configuration: Some(ProjectConfiguration::Inline(Box::new(configuration))),
        inline_configuration: None,
    })?;

    let path = BiomePath::new(input);
    workspace.open_file(OpenFileParams {
        project_key,
        path: path.clone(),
        content: FileContent::FromClient {
            content: source.to_string(),
            version: 0,
        },
        document_file_source: Some(DocumentFileSource::from(source_type)),
        persist_node_cache: false,
        inline_config: None,
        editor_features: None,
    })?;
    workspace.format_file(FormatFileParams {
        project_key,
        path,
        inline_config: None,
    })
}
