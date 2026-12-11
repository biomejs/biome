use crate::CssCommentStyle;
use crate::utils::case::CssCase;
use biome_formatter::rowan::RowanSource;
use biome_formatter::{
    CstFormatContext, FormatContext, FormatOptions, IndentStyle, LineEnding, LineWidth,
    TrailingNewline, TransformSourceMap,
};
use biome_formatter::{DelimiterSpacing, Expand, IndentWidth, QuoteStyle, rowan::prelude::*};

use crate::comments::{CssComments, FormatCssLeadingComment};
use biome_css_syntax::{CssLanguage, TextRange};
use biome_languages::CssFileSource;
use std::fmt;
use std::rc::Rc;

#[derive(Debug)]
pub struct CssFormatContext {
    options: CssFormatOptions,
    /// The comments of the nodes and tokens in the program.
    comments: Rc<CssComments>,
    source_map: Option<TransformSourceMap>,
    identifier_case: CssCase,
    /// Ranges of the metavariables that are written as embedded elements.
    metavariable_ranges: Box<[TextRange]>,
}

impl CssFormatContext {
    pub fn new(options: CssFormatOptions, comments: CssComments) -> Self {
        Self {
            options,
            comments: Rc::new(comments),
            source_map: None,
            identifier_case: CssCase::Auto,
            metavariable_ranges: Box::default(),
        }
    }

    pub fn with_source_map(mut self, source_map: Option<TransformSourceMap>) -> Self {
        self.source_map = source_map;
        self
    }

    pub fn with_metavariable_ranges(mut self, metavariable_ranges: Box<[TextRange]>) -> Self {
        self.metavariable_ranges = metavariable_ranges;
        self
    }

    /// Returns the ranges of the metavariables inside `range`.
    pub(crate) fn metavariable_ranges_in(
        &self,
        range: TextRange,
    ) -> impl Iterator<Item = TextRange> {
        self.metavariable_ranges
            .iter()
            .copied()
            .filter(move |metavariable| range.contains_range(*metavariable))
    }

    pub(crate) fn identifier_case(&self) -> CssCase {
        self.identifier_case
    }

    pub(crate) fn replace_identifier_case(&mut self, case: CssCase) -> CssCase {
        std::mem::replace(&mut self.identifier_case, case)
    }
}

impl FormatContext for CssFormatContext {
    type Options = CssFormatOptions;
    type Source = RowanSource;

    fn options(&self) -> &Self::Options {
        &self.options
    }

    fn source_map(&self) -> Option<&TransformSourceMap> {
        None
    }
}

impl CstFormatContext for CssFormatContext {
    type Language = CssLanguage;
    type Style = CssCommentStyle;
    type CommentRule = FormatCssLeadingComment;

    fn comments(&self) -> &CssComments {
        &self.comments
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct CssFormatOptions {
    indent_style: IndentStyle,
    indent_width: IndentWidth,
    line_ending: LineEnding,
    line_width: LineWidth,
    quote_style: QuoteStyle,
    delimiter_spacing: DelimiterSpacing,
    expand: Expand,
    /// Whether to add a trailing newline at the end of the file. Defaults to true.
    trailing_newline: TrailingNewline,
    file_source: CssFileSource,
}

impl CssFormatOptions {
    pub fn new(file_source: CssFileSource) -> Self {
        Self {
            file_source,
            indent_style: IndentStyle::default(),
            indent_width: IndentWidth::default(),
            line_ending: LineEnding::default(),
            line_width: LineWidth::default(),
            quote_style: QuoteStyle::default(),
            delimiter_spacing: DelimiterSpacing::default(),
            expand: Expand::default(),
            trailing_newline: TrailingNewline::default(),
        }
    }

    pub fn file_source(&self) -> &CssFileSource {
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

    pub fn with_quote_style(mut self, quote_style: QuoteStyle) -> Self {
        self.quote_style = quote_style;
        self
    }

    pub fn with_delimiter_spacing(mut self, delimiter_spacing: DelimiterSpacing) -> Self {
        self.delimiter_spacing = delimiter_spacing;
        self
    }

    pub fn with_expand(mut self, expand: Expand) -> Self {
        self.expand = expand;
        self
    }

    pub fn with_trailing_newline(mut self, trailing_newline: TrailingNewline) -> Self {
        self.trailing_newline = trailing_newline;
        self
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

    pub fn set_quote_style(&mut self, quote_style: QuoteStyle) {
        self.quote_style = quote_style;
    }

    pub fn set_delimiter_spacing(&mut self, delimiter_spacing: DelimiterSpacing) {
        self.delimiter_spacing = delimiter_spacing;
    }

    pub fn set_expand(&mut self, expand: Expand) {
        self.expand = expand;
    }

    pub fn set_trailing_newline(&mut self, trailing_newline: TrailingNewline) {
        self.trailing_newline = trailing_newline;
    }

    pub fn quote_style(&self) -> QuoteStyle {
        self.quote_style
    }

    pub fn delimiter_spacing(&self) -> DelimiterSpacing {
        self.delimiter_spacing
    }

    pub fn expand(&self) -> Expand {
        self.expand
    }

    pub fn trailing_newline(&self) -> TrailingNewline {
        self.trailing_newline
    }
}

impl FormatOptions for CssFormatOptions {
    fn indent_style(&self) -> IndentStyle {
        self.indent_style
    }

    fn indent_width(&self) -> IndentWidth {
        self.indent_width
    }

    fn line_width(&self) -> LineWidth {
        self.line_width
    }

    fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    fn trailing_newline(&self) -> TrailingNewline {
        self.trailing_newline
    }

    fn as_print_options(&self) -> PrinterOptions {
        PrinterOptions::from(self)
    }
}

impl fmt::Display for CssFormatOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Indent style: {}", self.indent_style)?;
        writeln!(f, "Indent width: {}", self.indent_width.value())?;
        writeln!(f, "Line ending: {}", self.line_ending)?;
        writeln!(f, "Line width: {}", self.line_width.value())?;
        writeln!(f, "Quote style: {}", self.quote_style)?;
        writeln!(f, "Delimiter spacing: {}", self.delimiter_spacing.value())?;
        writeln!(f, "Expand: {}", self.expand)?;
        writeln!(f, "Trailing newline: {}", self.trailing_newline.value())
    }
}
