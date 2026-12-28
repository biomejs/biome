use anyhow::{Result, bail};
use biome_analyze::AnalyzerOptions;
use biome_configuration::Configuration;
use biome_fs::BiomePath;
use biome_languages::DocumentFileSource;
use biome_service::settings::{ServiceLanguage, Settings};
use camino::Utf8PathBuf;
use std::str::FromStr;

/// Represents a single code block used for evaluating doc tests.
///
/// Code blocks can be either evaluated stand-alone as a self-contained test
/// snippet, contain configuration to be applied to another code block, or be
/// part of an in-memory file system used to run examples for rules with
/// multi-file analysis.
#[derive(Debug, Default)]
pub struct CodeBlock {
    /// The language tag of this code block.
    pub tag: String,

    /// Whether this is an invalid example that should trigger a diagnostic.
    pub expect_diagnostic: bool,

    /// Whether to expect a code diff.
    pub expect_diff: bool,

    /// If a file path is provided using the `file=<path>` attribute, it will be
    /// used as the code block's title in the MDX output. It will also be used
    /// in generating an in-memory file system for multi-file analysis.
    file_path: Option<String>,

    /// Whether to ignore this code block.
    pub ignore: bool,

    /// Whether this is a block of configuration options instead of a
    /// valid/invalid code example, and if yes, how that block of configuration
    /// options should be parsed:
    pub options: OptionsParsingMode,

    /// Whether to use the last code block that was marked with `options` as the
    /// configuration settings for this code block.
    pub use_options: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OptionsParsingMode {
    /// This code block does not contain configuration options.
    #[default]
    NoOptions,

    /// This code block contains the options for a single rule only.
    RuleOptionsOnly,

    /// This code block contains JSON that adheres to the full `biome.json`
    /// schema.
    FullConfiguration,
}

impl CodeBlock {
    pub fn create_settings(&self, config: Option<Configuration>) -> Result<Settings> {
        let mut settings = Settings::default();

        if self.use_options {
            // Load settings from the preceding `json,options` block if requested
            let Some(config) = config else {
                bail!(
                    "Code blocks tagged with 'use_options' must be preceded by a valid 'json,options' code block."
                );
            };

            settings.merge_with_configuration(config, None, vec![])?;
        }

        Ok(settings)
    }

    pub fn create_analyzer_options<L>(
        &self,
        config: Option<Configuration>,
    ) -> Result<AnalyzerOptions>
    where
        L: ServiceLanguage,
    {
        let settings = self.create_settings(config)?;
        let path = BiomePath::new(self.file_path());

        Ok(settings
            .analyzer_options::<L>(
                &settings.matching_override_indices(path.as_path()),
                &self.document_file_source(),
            )
            .with_file_path(path.as_path()))
    }

    pub fn document_file_source(&self) -> DocumentFileSource {
        // Always use the JS-first resolution path (experimental full HTML support disabled)
        DocumentFileSource::from_extension(&self.tag, false)
    }

    pub fn document_file_source_from_path(&self) -> DocumentFileSource {
        self.file_path.as_ref().map_or_else(
            || DocumentFileSource::from_extension(&self.tag, false),
            |file| DocumentFileSource::from_path(&Utf8PathBuf::from(file.as_str()), false),
        )
    }

    /// Returns the block's file path, but only if one was set explicitly using
    /// the `file=<path>` attribute.
    pub fn explicit_file_path(&self) -> Option<&str> {
        self.file_path.as_deref()
    }

    /// Returns the block's file path, with a fallback in case one was not set
    /// explicitly.
    pub fn file_path(&self) -> String {
        self.explicit_file_path()
            .map_or_else(|| format!("code-block.{}", self.tag), ToString::to_string)
    }
}

/// Characters that separate the language tag and attributes of a code block.
const TOKEN_SEPARATORS: [char; 3] = [',', ' ', '\t'];

impl FromStr for CodeBlock {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> Result<Self> {
        let mut code_block = Self::default();
        let mut remaining = input;
        while !remaining.is_empty() {
            // Blocks without a language tag are silently skipped by the analyzer,
            // so a marker is only accepted once the tag is known.
            if !code_block.tag.is_empty()
                && let Some(rest) = strip_line_marker(remaining)
            {
                remaining = rest;
                continue;
            }

            let (token, rest) = remaining
                .split_once(TOKEN_SEPARATORS)
                .unwrap_or((remaining, ""));
            remaining = rest;

            let token = token.trim();
            match token {
                "" => {}
                "expect_diagnostic" => code_block.expect_diagnostic = true,
                "expect_diff" => code_block.expect_diff = true,
                "full_options" => code_block.options = OptionsParsingMode::FullConfiguration,
                "ignore" => code_block.ignore = true,
                "options" => code_block.options = OptionsParsingMode::RuleOptionsOnly,
                "use_options" => code_block.use_options = true,
                _ => {
                    if let Some(path) = token.strip_prefix("file=") {
                        if path.is_empty() {
                            bail!("The 'file' attribute must be followed by a file path");
                        }
                        code_block.file_path = Some(normalize_file_path(path));
                    } else {
                        if DocumentFileSource::from_extension(token, false)
                            == DocumentFileSource::Unknown
                        {
                            bail!("Unrecognised attribute in code block: {token}");
                        }

                        if code_block.document_file_source() != DocumentFileSource::Unknown {
                            bail!(
                                "Only one language tag is accepted per code block. Found '{}' and '{}'",
                                code_block.tag,
                                token
                            );
                        }

                        code_block.tag = token.to_string();
                    }
                }
            }
        }

        Ok(code_block)
    }
}

/// Strips a leading [line marker], such as `{2}` or `{1, 4-6}`, and returns the
/// rest of the input.
///
/// Line markers only affect how the website highlights a code block. Returns
/// `None` unless the input starts with a complete, unlabelled marker.
///
/// [line marker]: https://starlight.astro.build/guides/authoring-content/#text-markers
fn strip_line_marker(input: &str) -> Option<&str> {
    let (lines, rest) = input.strip_prefix('{')?.split_once('}')?;
    let is_line_marker = lines
        .split(',')
        .all(|range| range.trim().splitn(2, '-').all(is_line_number));

    (is_line_marker && (rest.is_empty() || rest.starts_with(TOKEN_SEPARATORS))).then_some(rest)
}

fn is_line_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Normalizes a file path to an absolute path for easier module graph path
/// resolution.
pub(crate) fn normalize_file_path(path: &str) -> String {
    let path = path
        .trim_start_matches('/')
        .trim_start_matches("./")
        .trim_start_matches("../");
    format!("/{path}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_file_paths_to_virtual_absolute_paths() {
        for path in ["file.js", "./file.js", "../file.js", "/file.js"] {
            let code_block = CodeBlock::from_str(&format!("js file={path}")).unwrap();
            assert_eq!(code_block.explicit_file_path(), Some("/file.js"));
        }
    }

    #[test]
    fn parses_language_tag_and_attributes() {
        let code_block = CodeBlock::from_str(" ts,\texpect_diagnostic  ignore ").unwrap();
        assert_eq!(code_block.tag, "ts");
        assert!(code_block.expect_diagnostic);
        assert!(code_block.ignore);
        assert!(!code_block.expect_diff);
        assert!(!code_block.use_options);
        assert_eq!(code_block.options, OptionsParsingMode::NoOptions);
        assert_eq!(code_block.explicit_file_path(), None);

        let code_block = CodeBlock::from_str("js,expect_diff,use_options").unwrap();
        assert!(code_block.expect_diff);
        assert!(code_block.use_options);

        for (input, options) in [
            ("json,options", OptionsParsingMode::RuleOptionsOnly),
            ("json,full_options", OptionsParsingMode::FullConfiguration),
        ] {
            assert_eq!(CodeBlock::from_str(input).unwrap().options, options);
        }
    }

    #[test]
    fn ignores_line_markers() {
        for (input, input_without_markers) in [
            ("ts {2-3}", "ts"),
            ("tsx {10}", "tsx"),
            ("ts {1,3-5}", "ts"),
            ("js {1, 4, 7-8}", "js"),
            ("js\t{ 1,\t4 }\t", "js"),
            ("js {1} {3-4}", "js"),
            ("ts,{2-3},expect_diff", "ts,expect_diff"),
            ("ts,expect_diagnostic {2-3}", "ts,expect_diagnostic"),
            ("ts {2-3} expect_diagnostic", "ts,expect_diagnostic"),
            ("js,ignore {1}", "js,ignore"),
            ("json,options {2}", "json,options"),
            ("ts,use_options {2,4-6}", "ts,use_options"),
            ("ts,file=src/a.ts {2-3}", "ts,file=src/a.ts"),
        ] {
            let code_block = CodeBlock::from_str(input)
                .unwrap_or_else(|error| panic!("failed to parse `{input}`: {error}"));
            let expected = CodeBlock::from_str(input_without_markers).unwrap();
            assert_eq!(
                format!("{code_block:?}"),
                format!("{expected:?}"),
                "`{input}` should be equivalent to `{input_without_markers}`"
            );
        }
    }

    #[test]
    fn preserves_braces_in_file_paths() {
        let code_block = CodeBlock::from_str("ts,file=src/{1}.ts").unwrap();
        assert_eq!(code_block.explicit_file_path(), Some("/src/{1}.ts"));
    }

    #[test]
    fn rejects_invalid_metadata() {
        for (input, unrecognised) in [
            ("ts unknown_attribute", "unknown_attribute"),
            ("ts {abc}", "{abc}"),
            ("ts {é}", "{é}"),
            ("ts {}", "{}"),
            ("ts {2-", "{2-"),
            ("ts {2-3", "{2-3"),
            ("ts {2-}", "{2-}"),
            ("ts {1,}", "{1"),
            ("ts {1 - 3}", "{1"),
            ("ts {1-2-3}", "{1-2-3}"),
            ("ts {2-3}x", "{2-3}x"),
            ("ts ins={2-3}", "ins={2-3}"),
            ("{2-3}", "{2-3}"),
            ("{2-3} ts", "{2-3}"),
        ] {
            assert_eq!(
                CodeBlock::from_str(input).unwrap_err().to_string(),
                format!("Unrecognised attribute in code block: {unrecognised}")
            );
        }

        assert_eq!(
            CodeBlock::from_str("ts js").unwrap_err().to_string(),
            "Only one language tag is accepted per code block. Found 'ts' and 'js'"
        );
        assert_eq!(
            CodeBlock::from_str("ts file=").unwrap_err().to_string(),
            "The 'file' attribute must be followed by a file path"
        );
    }
}
