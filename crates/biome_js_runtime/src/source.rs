use biome_analyze::{AnalysisFilter, AnalyzerOptions, ControlFlow, Never, RuleFilter};
use biome_diagnostics::{Error, PrintDescription};
use biome_js_parser::JsParserOptions;
use biome_languages::JsFileSource;
use biome_resolver::FsWithResolverProxy;
use boa_engine::{JsNativeError, JsResult};
use camino::Utf8Path;
use std::ops::Range;
use std::slice;
use std::sync::Arc;

/// Reads the ECMAScript source of the module at `path`.
///
/// TypeScript modules are transpiled by erasing their types, so plugins can be written in
/// TypeScript. Only *erasable* syntax is supported: constructs generating runtime code, like
/// `enum` or `namespace`, are reported as an error.
pub(crate) fn read_module_source(
    fs: &Arc<dyn FsWithResolverProxy>,
    path: &Utf8Path,
) -> JsResult<String> {
    let source = fs.read_file_from_path(path).map_err(|err| {
        JsNativeError::error().with_message(format!("Failed to read {path}: {err}"))
    })?;

    let source_type = JsFileSource::try_from(path).unwrap_or_else(|_| JsFileSource::js_module());
    if !source_type.is_typescript() {
        return Ok(source);
    }

    strip_types(&source, source_type).map_err(|errors| {
        let message = errors
            .iter()
            .map(|error| PrintDescription(error).to_string())
            .collect::<Vec<_>>()
            .join("\n");

        JsNativeError::syntax()
            .with_message(format!("{path}: {message}"))
            .into()
    })
}

/// Erases the TypeScript-only syntax of `source` by running the `stripTypes` transformation.
///
/// The output has the same length as the input: erased syntax is replaced with whitespace, so
/// positions are preserved and the module needs no source map.
fn strip_types(source: &str, source_type: JsFileSource) -> Result<String, Vec<Error>> {
    let parsed = biome_js_parser::parse(source, source_type, JsParserOptions::default());
    if parsed.has_errors() {
        return Err(parsed
            .into_diagnostics()
            .into_iter()
            .map(Error::from)
            .collect());
    }

    let rule = RuleFilter::Rule("transformations", "stripTypes");
    let filter = AnalysisFilter {
        enabled_rules: Some(slice::from_ref(&rule)),
        ..AnalysisFilter::default()
    };

    let mut output = source.as_bytes().to_vec();
    let mut errors = Vec::new();

    let (_, analyzer_errors) = biome_js_transform::transform(
        &parsed.tree(),
        filter,
        &AnalyzerOptions::default(),
        source_type,
        |signal| {
            if let Some(diagnostic) = signal.diagnostic() {
                errors.push(Error::from(diagnostic));
            }

            for transformation in signal.transformations() {
                // Apply only changed bytes so overlapping edits to a token's
                // text and trivia cannot undo each other.
                for (range, replacement) in transformation.mutation.token_replacements() {
                    // SAFETY: Each range comes from a token in the parsed source,
                    // so it is in bounds and aligned to UTF-8 character boundaries.
                    // The output buffer has the same byte length as the source.
                    let bytes = &mut output[Range::<usize>::from(range)];
                    for ((byte, original), stripped) in bytes
                        .iter_mut()
                        .zip(source[range].bytes())
                        .zip(replacement.bytes())
                    {
                        if stripped != original {
                            *byte = stripped;
                        }
                    }
                }
            }

            ControlFlow::<Never>::Continue(())
        },
    );

    errors.extend(analyzer_errors);

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(String::from_utf8(output).expect("erasing types must keep the source valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_types_erases_every_type() {
        let source = "type A = number;\nfunction f(a: A): A {\n  return a as A;\n}\n";

        let stripped = strip_types(source, JsFileSource::ts()).expect("types are erasable");

        assert_eq!(
            stripped,
            "                \nfunction f(a   )    {\n  return a     ;\n}\n"
        );
        assert_eq!(stripped.len(), source.len());
    }

    #[test]
    fn strip_types_reports_syntax_generating_runtime_code() {
        let errors = strip_types("enum Foo { Lorem }", JsFileSource::ts())
            .expect_err("`enum` can't be erased");

        assert_eq!(
            errors
                .iter()
                .map(|error| PrintDescription(error).to_string())
                .collect::<Vec<_>>(),
            ["enum declarations cannot be stripped because they generate runtime code."]
        );
    }
}
