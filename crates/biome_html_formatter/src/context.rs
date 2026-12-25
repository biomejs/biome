use std::{fmt, ops::Deref, rc::Rc, str::FromStr};

use biome_deserialize_macros::{Deserializable, Merge};
use biome_formatter::rowan::RowanSource;
use biome_formatter::{
    AttributePosition, BracketSameLine, CstFormatContext, FormatContext, FormatOptions,
    IndentStyle, IndentWidth, LineEnding, LineWidth, TrailingNewline, TransformSourceMap,
    printer::PrinterOptions,
};
use biome_html_syntax::HtmlLanguage;
use biome_languages::HtmlFileSource;
use biome_rowan::TextRange;

use crate::comments::{FormatHtmlComment, HtmlCommentStyle, HtmlComments};

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlFormatOptions {
    /// The file source.
    file_source: HtmlFileSource,

    /// The indent style.
    indent_style: IndentStyle,

    /// The indent width.
    indent_width: IndentWidth,

    /// The type of line ending.
    line_ending: LineEnding,

    /// What's the max width of a line. Defaults to 80.
    line_width: LineWidth,

    /// Attribute position style. By default auto.
    attribute_position: AttributePosition,

    /// Controls whether the closing bracket of a multiline HTML opening tag is placed at the end
    /// of the last attribute line instead of on its own line. This also applies to self-closing HTML
    /// elements.
    ///
    /// See: <https://prettier.io/docs/en/options.html#bracket-line>
    bracket_same_line: BracketSameLine,

    /// Whether to consider whitespace as significant. Default is `css`.
    ///
    /// Whitespace inside HTML elements can sometimes affect the rendering of the page.
    /// See:
    /// - <https://prettier.io/docs/en/options.html#html-whitespace-sensitivity>
    /// - <https://prettier.io/blog/2018/11/07/1.15.0#whitespace-sensitive-formatting>
    whitespace_sensitivity: WhitespaceSensitivity,

    /// Whether to indent the content of `<script>` and `<style>` tags. Default is `false`.
    indent_script_and_style: IndentScriptAndStyle,

    /// Controls whether void elements should be self-closed.
    self_close_void_elements: SelfCloseVoidElements,

    /// Whether to add a trailing newline at the end of the file. Defaults to true.
    trailing_newline: TrailingNewline,
}

impl Default for HtmlFormatOptions {
    fn default() -> Self {
        Self {
            file_source: HtmlFileSource::html(),
            indent_style: IndentStyle::default(),
            indent_width: IndentWidth::default(),
            line_ending: LineEnding::default(),
            line_width: LineWidth::default(),
            attribute_position: AttributePosition::default(),
            bracket_same_line: BracketSameLine::default(),
            whitespace_sensitivity: WhitespaceSensitivity::default(),
            indent_script_and_style: IndentScriptAndStyle::default(),
            self_close_void_elements: SelfCloseVoidElements::default(),
            trailing_newline: TrailingNewline::default(),
        }
    }
}

impl HtmlFormatOptions {
    pub fn new(file_source: HtmlFileSource) -> Self {
        Self {
            file_source,
            ..Default::default()
        }
    }

    pub fn file_source(&self) -> &HtmlFileSource {
        &self.file_source
    }

    pub fn with_indent_style(mut self, indent_style: IndentStyle) -> Self {
        self.indent_style = indent_style;
        self
    }

    pub fn with_indent_width(mut self, indent_width: IndentWidth) -> Self {
        self.indent_width = indent_width;
        self
    }

    pub fn with_line_ending(mut self, line_ending: LineEnding) -> Self {
        self.line_ending = line_ending;
        self
    }

    pub fn with_line_width(mut self, line_width: LineWidth) -> Self {
        self.line_width = line_width;
        self
    }

    pub fn with_attribute_position(mut self, attribute_position: AttributePosition) -> Self {
        self.attribute_position = attribute_position;
        self
    }

    pub fn with_bracket_same_line(mut self, bracket_same_line: BracketSameLine) -> Self {
        self.bracket_same_line = bracket_same_line;
        self
    }

    pub fn with_whitespace_sensitivity(
        mut self,
        whitespace_sensitivity: WhitespaceSensitivity,
    ) -> Self {
        self.whitespace_sensitivity = whitespace_sensitivity;
        self
    }

    pub fn with_indent_script_and_style(
        mut self,
        indent_script_and_style: IndentScriptAndStyle,
    ) -> Self {
        self.indent_script_and_style = indent_script_and_style;
        self
    }

    pub fn with_self_close_void_elements(
        mut self,
        self_close_void_elements: SelfCloseVoidElements,
    ) -> Self {
        self.self_close_void_elements = self_close_void_elements;
        self
    }

    pub fn with_trailing_newline(mut self, trailing_newline: TrailingNewline) -> Self {
        self.trailing_newline = trailing_newline;
        self
    }

    pub fn indent_style(&self) -> IndentStyle {
        self.indent_style
    }

    pub fn indent_width(&self) -> IndentWidth {
        self.indent_width
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn line_width(&self) -> LineWidth {
        self.line_width
    }

    pub fn attribute_position(&self) -> AttributePosition {
        self.attribute_position
    }

    pub fn bracket_same_line(&self) -> BracketSameLine {
        self.bracket_same_line
    }

    pub fn whitespace_sensitivity(&self) -> WhitespaceSensitivity {
        self.whitespace_sensitivity
    }

    pub fn indent_script_and_style(&self) -> IndentScriptAndStyle {
        self.indent_script_and_style
    }

    pub fn self_close_void_elements(&self) -> SelfCloseVoidElements {
        self.self_close_void_elements
    }

    pub fn set_indent_style(&mut self, indent_style: IndentStyle) {
        self.indent_style = indent_style;
    }

    pub fn set_indent_width(&mut self, indent_width: IndentWidth) {
        self.indent_width = indent_width;
    }

    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.line_ending = line_ending;
    }

    pub fn set_line_width(&mut self, line_width: LineWidth) {
        self.line_width = line_width;
    }

    pub fn set_attribute_position(&mut self, attribute_position: AttributePosition) {
        self.attribute_position = attribute_position;
    }

    pub fn set_bracket_same_line(&mut self, bracket_same_line: BracketSameLine) {
        self.bracket_same_line = bracket_same_line;
    }

    pub fn set_whitespace_sensitivity(&mut self, whitespace_sensitivity: WhitespaceSensitivity) {
        self.whitespace_sensitivity = whitespace_sensitivity;
    }

    pub fn set_indent_script_and_style(&mut self, indent_script_and_style: IndentScriptAndStyle) {
        self.indent_script_and_style = indent_script_and_style;
    }

    pub fn set_self_close_void_elements(
        &mut self,
        self_close_void_elements: SelfCloseVoidElements,
    ) {
        self.self_close_void_elements = self_close_void_elements;
    }

    pub fn set_trailing_newline(&mut self, trailing_newline: TrailingNewline) {
        self.trailing_newline = trailing_newline;
    }

    pub fn trailing_newline(&self) -> TrailingNewline {
        self.trailing_newline
    }
}

impl fmt::Display for HtmlFormatOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "Indent style: {}", self.indent_style)?;
        writeln!(f, "Indent width: {}", self.indent_width.value())?;
        writeln!(f, "Line ending: {}", self.line_ending)?;
        writeln!(f, "Line width: {}", self.line_width.value())?;
        writeln!(f, "Attribute Position: {}", self.attribute_position)?;
        writeln!(f, "Bracket same line: {}", self.bracket_same_line)?;
        writeln!(f, "Whitespace sensitivity: {}", self.whitespace_sensitivity)?;
        writeln!(
            f,
            "Indent script and style: {}",
            self.indent_script_and_style.value()
        )?;
        writeln!(
            f,
            "Self close void elements: {}",
            self.self_close_void_elements
        )?;
        writeln!(f, "Trailing newline: {}", self.trailing_newline.value())
    }
}

impl FormatOptions for HtmlFormatOptions {
    fn indent_style(&self) -> IndentStyle {
        self.indent_style
    }

    fn indent_width(&self) -> IndentWidth {
        self.indent_width
    }

    fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    fn line_width(&self) -> LineWidth {
        self.line_width
    }

    fn trailing_newline(&self) -> TrailingNewline {
        self.trailing_newline
    }

    fn as_print_options(&self) -> biome_formatter::prelude::PrinterOptions {
        PrinterOptions::from(self)
    }
}

/// Controls how the formatter treats whitespace around text and child elements in HTML, Vue,
/// Svelte, and Astro markup.
///
/// The following two cases won't produce the same output:
///
/// |                |      html      |    output    |
/// | -------------- | :------------: | :----------: |
/// | with spaces    | `1<b> 2 </b>3` | 1<b> 2 </b>3 |
/// | without spaces |  `1<b>2</b>3`  |  1<b>2</b>3  |
///
/// This happens because whitespace is significant in inline elements.
///
/// As a consequence of this, the formatter must format blocks that look like this (assume a small line width, <20):
/// ```html
/// <span>really long content</span>
/// ```
/// as this, where the content hugs the tags:
/// ```html
/// <span
///    >really long content</span
/// >
/// ```
///
/// Note that this is only necessary for inline elements. Block elements do not have this restriction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserializable, Merge)]
#[cfg_attr(
    feature = "serde",
    derive(biome_serialize::Serializable, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "serde", serializable(serde))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum WhitespaceSensitivity {
    /// Treats whitespace as significant for elements that browsers display inline by default.
    #[default]
    Css,
    /// Treats leading and trailing whitespace as significant for every element. Existing whitespace
    /// is preserved as at least one character and absent whitespace is not added.
    ///
    /// Example of text hugging the tags:
    /// ```html
    /// <b
    ///     >content</b
    /// >
    /// ```
    Strict,
    /// Treats whitespace as insignificant, allowing the formatter to add or remove it. Use this only
    /// when whitespace cannot affect rendered output.
    Ignore,
}

impl fmt::Display for WhitespaceSensitivity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Css => std::write!(f, "css"),
            Self::Strict => std::write!(f, "strict"),
            Self::Ignore => std::write!(f, "ignore"),
        }
    }
}

impl FromStr for WhitespaceSensitivity {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "css" => Ok(Self::Css),
            "strict" => Ok(Self::Strict),
            "ignore" => Ok(Self::Ignore),
            _ => Err(
                "Value not supported for WhitespaceSensitivity. Supported values are 'css', 'strict' and 'ignore'.",
            ),
        }
    }
}

impl WhitespaceSensitivity {
    pub const fn is_css(&self) -> bool {
        matches!(self, Self::Css)
    }

    pub const fn is_strict(&self) -> bool {
        matches!(self, Self::Strict)
    }
}

/// Controls whether the content of `<script>` and `<style>` tags is indented by one level in HTML,
/// Vue, Svelte, and Astro files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserializable, Merge)]
#[cfg_attr(
    feature = "serde",
    derive(biome_serialize::Serializable, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "serde", serializable(serde))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct IndentScriptAndStyle(bool);

impl IndentScriptAndStyle {
    pub fn new(value: bool) -> Self {
        Self(value)
    }

    pub fn value(&self) -> bool {
        self.0
    }
}

impl From<bool> for IndentScriptAndStyle {
    fn from(value: bool) -> Self {
        Self(value)
    }
}

impl FromStr for IndentScriptAndStyle {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match bool::from_str(s) {
            Ok(value) => Ok(Self(value)),
            Err(_) => Err(
                "Value not supported for IndentScriptAndStyle. Supported values are 'true' and 'false'.",
            ),
        }
    }
}

impl Deref for IndentScriptAndStyle {
    type Target = bool;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, Clone)]
pub struct HtmlFormatContext {
    options: HtmlFormatOptions,

    /// The comments of the nodes and tokens in the document.
    comments: Rc<HtmlComments>,

    source_map: Option<TransformSourceMap>,

    /// Content ranges of the embedded snippets whose formatting is delegated to
    /// the formatter of their language, sorted by position.
    embedded_node_ranges: Vec<TextRange>,

    /// Content ranges of failed embedded snippets that retain their source text.
    verbatim_embedded_node_ranges: Vec<TextRange>,
}

impl HtmlFormatContext {
    pub fn new(options: HtmlFormatOptions, comments: HtmlComments) -> Self {
        Self {
            options,
            comments: Rc::new(comments),
            source_map: None,
            embedded_node_ranges: Vec::new(),
            verbatim_embedded_node_ranges: Vec::new(),
        }
    }

    pub fn with_source_map(mut self, source_map: Option<TransformSourceMap>) -> Self {
        self.source_map = source_map;
        self
    }

    pub fn with_embedded_node_ranges(mut self, mut embedded_node_ranges: Vec<TextRange>) -> Self {
        embedded_node_ranges.sort_unstable_by_key(|range| (range.start(), range.end()));
        self.embedded_node_ranges = embedded_node_ranges;
        self
    }

    pub fn with_verbatim_embedded_node_ranges(
        mut self,
        mut verbatim_embedded_node_ranges: Vec<TextRange>,
    ) -> Self {
        verbatim_embedded_node_ranges.sort_unstable_by_key(|range| (range.start(), range.end()));
        self.verbatim_embedded_node_ranges = verbatim_embedded_node_ranges;
        self
    }

    pub fn has_embedded_node_ranges(&self) -> bool {
        !self.embedded_node_ranges.is_empty() || !self.verbatim_embedded_node_ranges.is_empty()
    }

    pub fn should_delegate_fmt_embedded_nodes(&self) -> bool {
        !self.embedded_node_ranges.is_empty()
    }

    /// Returns `true` when the embedded snippet whose content spans `range` is
    /// formatted by the formatter of its language.
    ///
    /// The caller of the formatter only replaces the content of the embedded
    /// elements with these ranges. Any other embedded element prints the
    /// node's own formatting.
    pub fn is_embedded_node_range(&self, range: TextRange) -> bool {
        self.embedded_node_ranges
            .binary_search_by_key(&(range.start(), range.end()), |range| {
                (range.start(), range.end())
            })
            .is_ok()
    }

    pub fn is_verbatim_embedded_node_range(&self, range: TextRange) -> bool {
        self.verbatim_embedded_node_ranges
            .binary_search_by_key(&(range.start(), range.end()), |range| {
                (range.start(), range.end())
            })
            .is_ok()
    }
}

impl FormatContext for HtmlFormatContext {
    type Options = HtmlFormatOptions;
    type Source = RowanSource;

    fn options(&self) -> &Self::Options {
        &self.options
    }

    fn source_map(&self) -> Option<&TransformSourceMap> {
        self.source_map.as_ref()
    }
}

impl CstFormatContext for HtmlFormatContext {
    type Language = HtmlLanguage;
    type Style = HtmlCommentStyle;
    type CommentRule = FormatHtmlComment;

    fn comments(&self) -> &HtmlComments {
        &self.comments
    }
}

/// Controls whether HTML void elements such as `<img>` and `<input>` include a slash before `>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserializable, Merge)]
#[cfg_attr(
    feature = "serde",
    derive(biome_serialize::Serializable, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
#[cfg_attr(feature = "serde", serializable(serde))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SelfCloseVoidElements {
    /// Removes the slash, for example `<img src="image.png">`.
    #[default]
    Never,
    /// Adds the slash, for example `<img src="image.png" />`.
    Always,
}

impl fmt::Display for SelfCloseVoidElements {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Never => std::write!(f, "never"),
            Self::Always => std::write!(f, "always"),
        }
    }
}

impl SelfCloseVoidElements {
    pub const fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }
    pub const fn is_always(&self) -> bool {
        matches!(self, Self::Always)
    }
}

impl FromStr for SelfCloseVoidElements {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "never" => Ok(Self::Never),
            "always" => Ok(Self::Always),
            _ => Err(
                "Value not supported for self-close-void-elements. Supported values are 'never' and 'always'.",
            ),
        }
    }
}
