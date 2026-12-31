/// Configuration related to the
/// [Unicorn Eslint plugin](https://github.com/sindresorhus/eslint-plugin-unicorn).
///
/// ALso, the module includes implementation to convert rule options to Biome's rule options.
use biome_deserialize_macros::Deserializable;
use biome_rule_options::use_consistent_json_file_read;
use biome_rule_options::use_filenaming_convention;
use biome_rule_options::use_numeric_separators;
use smallvec::SmallVec;
use std::num::NonZeroU8;

#[derive(Clone, Debug, Default, Deserializable)]
pub(crate) struct FilenameCaseOptions {
    case: FilenameCase,
    cases: FilenameCases,
    ignore: Vec<String>,
    multiple_file_extensions: bool,
}
impl From<FilenameCaseOptions> for use_filenaming_convention::UseFilenamingConventionOptions {
    fn from(val: FilenameCaseOptions) -> Self {
        let filename_cases: Option<use_filenaming_convention::FilenameCases> = val.cases.into();
        Self {
            strict_case: None,
            require_ascii: None,
            matching: None,
            filename_cases: Some(filename_cases.unwrap_or_else(|| {
                use_filenaming_convention::FilenameCases::from_iter([val.case.into()])
            })),
        }
    }
}
#[derive(Clone, Debug, Default, Deserializable)]
pub(crate) enum FilenameCase {
    #[default]
    #[deserializable(rename = "kebabCase")]
    Kebab,
    #[deserializable(rename = "camelCase")]
    Camel,
    #[deserializable(rename = "snakeCase")]
    Snake,
    #[deserializable(rename = "pascalCase")]
    Pascal,
}
impl From<FilenameCase> for use_filenaming_convention::FilenameCase {
    fn from(val: FilenameCase) -> Self {
        match val {
            FilenameCase::Kebab => Self::Kebab,
            FilenameCase::Camel => Self::Camel,
            FilenameCase::Snake => Self::Snake,
            FilenameCase::Pascal => Self::Pascal,
        }
    }
}
#[derive(Clone, Debug, Default, Deserializable)]
pub(crate) struct FilenameCases {
    kebab_case: bool,
    camel_case: bool,
    snake_case: bool,
    pascal_case: bool,
}
impl From<FilenameCases> for Option<use_filenaming_convention::FilenameCases> {
    fn from(val: FilenameCases) -> Self {
        let mut cases: SmallVec<[use_filenaming_convention::FilenameCase; 4]> = SmallVec::new();
        if val.kebab_case {
            cases.push(use_filenaming_convention::FilenameCase::Kebab);
        }
        if val.camel_case {
            cases.push(use_filenaming_convention::FilenameCase::Camel);
        }
        if val.snake_case {
            cases.push(use_filenaming_convention::FilenameCase::Snake);
        }
        if val.pascal_case {
            cases.push(use_filenaming_convention::FilenameCase::Pascal);
        }
        if cases.is_empty() {
            None
        } else {
            Some(use_filenaming_convention::FilenameCases::from_iter(cases))
        }
    }
}

/// ESLint options for `unicorn/numeric-separators-style`.
///
/// Note: ESLint uses `number` for decimal literals, while Biome uses `decimal`.
/// The `onlyIfContainsSeparator` option is not supported and is ignored.
#[derive(Clone, Debug, Default, Deserializable)]
pub(crate) struct NumericSeparatorsStyleOptions {
    number: EslintNumericSeparatorTypeOptions,
    binary: EslintNumericSeparatorTypeOptions,
    octal: EslintNumericSeparatorTypeOptions,
    hexadecimal: EslintNumericSeparatorTypeOptions,
}

#[derive(Clone, Debug, Default, Deserializable)]
pub(crate) struct EslintNumericSeparatorTypeOptions {
    minimum_digits: Option<u8>,
    group_length: Option<NonZeroU8>,
}

impl From<EslintNumericSeparatorTypeOptions>
    for use_numeric_separators::NumericLiteralSeparatorOptions
{
    fn from(val: EslintNumericSeparatorTypeOptions) -> Self {
        Self {
            minimum_digits: val.minimum_digits,
            group_length: val.group_length,
        }
    }
}

impl From<NumericSeparatorsStyleOptions> for use_numeric_separators::UseNumericSeparatorsOptions {
    fn from(val: NumericSeparatorsStyleOptions) -> Self {
        Self {
            binary: some_if_set(val.binary),
            octal: some_if_set(val.octal),
            decimal: some_if_set(val.number),
            hexadecimal: some_if_set(val.hexadecimal),
        }
    }
}

fn some_if_set(
    opts: EslintNumericSeparatorTypeOptions,
) -> Option<use_numeric_separators::NumericLiteralSeparatorOptions> {
    if opts.minimum_digits.is_some() || opts.group_length.is_some() {
        Some(opts.into())
    } else {
        None
    }
}

/// ESLint option for `unicorn/consistent-json-file-read`, written as a string after the severity:
/// `["error", "buffer"]`.
#[derive(Clone, Copy, Debug, Deserializable)]
pub(crate) enum ConsistentJsonFileReadOption {
    #[deserializable(rename = "string")]
    String,
    #[deserializable(rename = "buffer")]
    Buffer,
}
impl From<ConsistentJsonFileReadOption>
    for use_consistent_json_file_read::UseConsistentJsonFileReadOptions
{
    fn from(val: ConsistentJsonFileReadOption) -> Self {
        Self {
            read_as: Some(match val {
                ConsistentJsonFileReadOption::String => {
                    use_consistent_json_file_read::JsonFileReadAs::String
                }
                ConsistentJsonFileReadOption::Buffer => {
                    use_consistent_json_file_read::JsonFileReadAs::Buffer
                }
            }),
        }
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub(crate) struct PreferUint8ArrayBase64Options {
    check_buffer_decoding: Option<bool>,
}

impl PreferUint8ArrayBase64Options {
    pub(crate) fn into_biome_options(
        self,
    ) -> Option<biome_rule_options::use_uint8_array_base64::UseUint8ArrayBase64Options> {
        Some(
            biome_rule_options::use_uint8_array_base64::UseUint8ArrayBase64Options {
                check_buffer_decoding: Some(self.check_buffer_decoding?),
            },
        )
    }
}
