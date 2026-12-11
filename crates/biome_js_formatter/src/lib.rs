//! Biome's official JavaScript formatter.
//!
//! ## Implement the formatter
//!
//! Our formatter is node based. Meaning that each AST node knows how to format itself. In order to implement
//! the formatting, a node has to implement the trait `FormatNode`.
//!
//! `biome` has an automatic code generation that creates automatically the files out of the grammar.
//! By default, all implementations will format verbatim,
//! meaning that the formatter will print tokens and trivia as they are (`format_verbatim`).
//!
//! Our formatter has its own [internal IR](https://en.wikipedia.org/wiki/Intermediate_representation), it creates its own abstraction from an AST.
//!
//! The developer won't be creating directly this IR, but they will use a series of utilities that will help
//! to create this IR. The whole IR is represented by the `enum` `FormatElement`.
//!
//! ### Best Practices
//!
//! 1. Use the `*Fields` struct to extract all the tokens/nodes
//!     ```rust,ignore
//!     #[derive(Debug, Clone, Default)]
//!     pub struct FormatJsExportDefaultExpressionClause;
//!
//!     impl FormatNodeRule<JsExportDefaultExpressionClause> for FormatJsExportDefaultExpressionClauses {
//!         fn fmt_fields(&self, node: &JsExportDefaultExpressionClause, f: &mut JsFormatter) -> FormatResult<()> {
//!             let JsExportDefaultExpressionClauseFields {
//!                 default_token,
//!                 expression,
//!                 semicolon_token,
//!             }  = node.as_fields();
//!        }
//!     }
//!     ```
//! 2. When using `.as_fields()` with the destructuring, don't use the `..` feature. Prefer extracting all fields and ignore them
//!    using the `_`
//!    ```rust,ignore
//!    #[derive(Debug, Clone, Default)]
//!    pub struct FormatJsExportDefaultExpressionClause;
//!
//!    impl FormatNodeRule<JsExportDefaultExpressionClause> for FormatJsExportDefaultExpressionClauses {
//!        fn fmt_fields(&self, node: &JsExportDefaultExpressionClause, f: &mut JsFormatter) -> FormatResult<()> {
//!             let JsExportDefaultExpressionClauseFields {
//!                 default_token,
//!                 expression: _,
//!                 semicolon_token
//!             } = node.as_fields();
//!         }
//!    }
//!    ```
//!    The reason why we want to promote this pattern is because we want to make explicit when a token/node is excluded;
//! 3. Use the APIs provided by `builders.rs`, `formatter` and `format_extensions.rs`.
//!    1. `builders.rs` exposes a series of utilities to craft the formatter IR; please refer to their internal
//!       documentation to understand what the utilities are for;
//!    2. `formatter` exposes a set of functions to help to format some recurring patterns; please refer to their internal
//!       documentation to understand how to use them and when;
//!    3. `format_extensions.rs`: with these traits, we give the ability to nodes and tokens to implements certain methods
//!       that are exposed based on its type. If you have a good IDE support, this feature will help you. For example:
//!
//!    ```rust,ignore
//!    #[derive(Debug, Clone, Default)]
//!    pub struct FormatJsExportDefaultExpressionClause;
//!
//!    impl FormatNodeRule<JsExportDefaultExpressionClause> for FormatJsExportDefaultExpressionClauses{
//!         fn fmt_fields(&self, node: &JsExportDefaultExpressionClause, f: &mut JsFormatter) -> FormatResult<()> {
//!             let JsExportDefaultExpressionClauseFields {
//!                 default_token,
//!                 expression, // it's a mandatory node
//!                 semicolon_token, // this is not a mandatory node
//!             } = node.as_fields();
//!             let element = expression.format();
//!
//!             if let Some(expression) = &expression? {
//!                 write!(f, [expression.format(), space()])?;
//!             }
//!
//!             if let Some(semicolon) = &semicolon_token {
//!                 write!(f, [semicolon.format()])?;
//!             } else {
//!                 write!(f, [space()])?;
//!             }
//!         }
//!    }
//!    ```
//!
//! 4. Use the [playground](https://biomejs.dev/playground/) to inspect the code that you want to format.
//!    It helps you to understand which nodes need to be implemented/modified
//!    in order to implement formatting. Alternatively, you can locally run the playground by following
//!    the [playground instructions](https://github.com/biomejs/biome/blob/main/website/README.md).
//! 5. Use the `quick_test.rs` file in `tests/` directory.
//!    Function to test you snippet straight from your IDE, without running the whole test suite. The test is ignored on purpose, so you won't need to worry about the CI breaking.
//!
//! ## Testing
//!
//! We use [insta.rs](https://insta.rs/docs) for our snapshot tests, please make sure you read its documentation to learn the basics of snapshot testing.
//! You should install the companion [`cargo-insta`](https://insta.rs/docs/cli/) command to assist with snapshot reviewing.
//!
//! Directories are divided by language, so when creating a new test file, make sure to have the correct file
//! under the correct folder:
//! - `JavaScript` => `js/` directory
//! - `TypeScript` => `ts/` directory
//! - `JSX` => `jsx/` directory
//! - `TSX` => `ts/` directory
//!
//! To create a new snapshot test for JavaScript, create a new file to `crates/biome_js_formatter/tests/specs/js/`, e.g. `arrow_with_spaces.js`
//!
//! ```javascript
//! const foo     = ()    => {
//!     return bar
//! }
//! ```
//!
//! Files processed as modules must go inside the `module/` directory, files processed as script must go inside the
//! `script/` directory.
//!
//! Run the following command to generate the new snapshot (the snapshot tests are generated by a procedure macro so we need to recompile the tests):
//!
//! ```bash
//! touch crates/biome_js_formatter/tests/spec_tests.rs && cargo test -p biome_js_formatter formatter
//! ```
//!
//! For better test driven development flow, start the formatter tests with [`cargo-watch`](https://crates.io/crates/cargo-watch):
//!
//! ```bash
//! cargo watch -i '*.new' -x 'test -p biome_js_formatter formatter'
//! ```
//!
//! After test execution, you will get a new `arrow.js.snap.new` file.
//!
//! To actually update the snapshot, run `cargo insta review` to interactively review and accept the pending snapshot. `arrow.js.snap.new` will be replaced with `arrow.js.snap`
//!
//! Sometimes, you need to verify the formatting for different cases/options. In order to do that, create a folder with
//! the cases you need to verify. If we needed to follow the previous example:
//!
//! 1. create a folder called `arrow_with_spaces/` and move the JS file there;
//! 2. then create a file called `options.json`
//! 3. The content would be something like:
//!     ```json
//!     {
//!         "cases": [
//!             {
//!                 "line_width": 120,
//!                 "indent_style": {"Space": 4}
//!             }
//!         ]
//!     }
//!     ````
//! 4. the `cases` keyword is mandatory;
//! 5. then each object of the array will contain the matrix of options you'd want to test.
//!    In this case the test suite will run a **second test case** with `line_width` to 120 and `ident_style` with  4 spaces
//! 6. when the test suite is run, you will have two outputs in your snapshot: the default one and the custom one
//!
//! ### Debugging Test Failures
//!
//! There are four cases when a test is not correct:
//! - you try to print/format the same token multiple times; the formatter will check at runtime when a test is run;
//! - some tokens haven't been printed; usually you will have this information inside the snapshot, under a section
//!   called `"Unimplemented tokens/nodes"`; a test, in order to be valid, can't have that section;
//!
//! If removing a token is the actual behaviour (removing some parenthesis or a semicolon), then the correct way
//! to do it by using the formatter API [biome_formatter::trivia::FormatToken::format_removed];
//! - the emitted code is not a valid program anymore, the test suite will parse again the emitted code and it will
//!   fail if there are syntax errors;
//! - the emitted code, when formatted again, differs from the original; this usually happens when removing/adding new
//!   elements, and the grouping is not correctly set;

#![deny(clippy::use_self)]

mod astro;
mod cst;
mod js;
mod jsx;
mod prelude;
mod ts;
pub mod utils;

#[rustfmt::skip]
mod generated;
pub mod comments;
pub mod context;
mod parentheses;
pub(crate) mod separated;
mod syntax_rewriter;
pub(crate) mod trivia;
mod verbatim;

use biome_formatter::format_element::tag::Label;
use biome_formatter::rowan::Printed;
use biome_formatter::rowan::prelude::*;
use biome_formatter::trivia::{FormatToken, format_skipped_token_trivia};
use biome_formatter::{Buffer, FormatOwnedWithRule, FormatRefWithRule, Formatted};
use biome_formatter::{
    CstFormatContext, Format, FormatContext, FormatLanguage, TransformSourceMap,
    comments::Comments, write,
};
use biome_js_syntax::{
    AnyJsDeclaration, AnyJsStatement, JsLanguage, JsSyntaxKind, JsSyntaxNode,
    JsSyntaxNodeWithOffset, JsSyntaxToken,
};
use biome_rowan::TextRange;
use biome_rowan::{AstNode, SyntaxNode};

use crate::comments::JsCommentStyle;
use crate::context::{JsFormatContext, JsFormatOptions};
use crate::cst::FormatJsSyntaxNode;
use crate::js::expressions::unary_expression::FormatJsUnaryExpression;
use crate::syntax_rewriter::transform;
use crate::trivia::*;
use crate::utils::AnyJsAssignmentLike;
use crate::verbatim::{
    SuppressedParentheses, format_bogus_node, format_or_verbatim, format_suppressed_node,
};

/// Used to get an object that knows how to format this object.
pub(crate) trait AsFormat<Context> {
    type Format<'a>: biome_formatter::Format<Context>
    where
        Self: 'a;

    /// Returns an object that is able to format this object.
    fn format(&self) -> Self::Format<'_>;
}

/// Implement [AsFormat] for references to types that implement [AsFormat].
impl<T, C> AsFormat<C> for &T
where
    T: AsFormat<C>,
{
    type Format<'a>
        = T::Format<'a>
    where
        Self: 'a;

    fn format(&self) -> Self::Format<'_> {
        AsFormat::format(&**self)
    }
}

/// Implement [AsFormat] for [SyntaxResult] where `T` implements [AsFormat].
///
/// Useful to format mandatory AST fields without having to unwrap the value first.
impl<T, C> AsFormat<C> for biome_rowan::SyntaxResult<T>
where
    T: AsFormat<C>,
{
    type Format<'a>
        = biome_rowan::SyntaxResult<T::Format<'a>>
    where
        Self: 'a;

    fn format(&self) -> Self::Format<'_> {
        match self {
            Ok(value) => Ok(value.format()),
            Err(err) => Err(*err),
        }
    }
}

/// Implement [AsFormat] for [Option] when `T` implements [AsFormat]
///
/// Allows calling format on optional AST fields without having to unwrap the field first.
impl<T, C> AsFormat<C> for Option<T>
where
    T: AsFormat<C>,
{
    type Format<'a>
        = Option<T::Format<'a>>
    where
        Self: 'a;

    fn format(&self) -> Self::Format<'_> {
        self.as_ref().map(|value| value.format())
    }
}

/// Used to convert this object into an object that can be formatted.
///
/// The difference to [AsFormat] is that this trait takes ownership of `self`.
pub(crate) trait IntoFormat<Context> {
    type Format: biome_formatter::Format<Context>;

    fn into_format(self) -> Self::Format;
}

impl<T, Context> IntoFormat<Context> for biome_rowan::SyntaxResult<T>
where
    T: IntoFormat<Context>,
{
    type Format = biome_rowan::SyntaxResult<T::Format>;

    fn into_format(self) -> Self::Format {
        self.map(IntoFormat::into_format)
    }
}

/// Implement [IntoFormat] for [Option] when `T` implements [IntoFormat]
///
/// Allows calling format on optional AST fields without having to unwrap the field first.
impl<T, Context> IntoFormat<Context> for Option<T>
where
    T: IntoFormat<Context>,
{
    type Format = Option<T::Format>;

    fn into_format(self) -> Self::Format {
        self.map(IntoFormat::into_format)
    }
}

/// Formatting specific [Iterator] extensions
pub(crate) trait FormattedIterExt {
    /// Converts every item to an object that knows how to format it.
    fn formatted<Context>(self) -> FormattedIter<Self, Self::Item, Context>
    where
        Self: Iterator + Sized,
        Self::Item: IntoFormat<Context>,
    {
        FormattedIter {
            inner: self,
            options: std::marker::PhantomData,
        }
    }
}

impl<I> FormattedIterExt for I where I: std::iter::Iterator {}

pub(crate) struct FormattedIter<Iter, Item, Context>
where
    Iter: Iterator<Item = Item>,
{
    inner: Iter,
    options: std::marker::PhantomData<Context>,
}

impl<Iter, Item, Context> std::iter::Iterator for FormattedIter<Iter, Item, Context>
where
    Iter: Iterator<Item = Item>,
    Item: IntoFormat<Context>,
{
    type Item = Item::Format;

    fn next(&mut self) -> Option<Self::Item> {
        Some(self.inner.next()?.into_format())
    }
}

impl<Iter, Item, Context> std::iter::FusedIterator for FormattedIter<Iter, Item, Context>
where
    Iter: std::iter::FusedIterator<Item = Item>,
    Item: IntoFormat<Context>,
{
}

impl<Iter, Item, Context> std::iter::ExactSizeIterator for FormattedIter<Iter, Item, Context>
where
    Iter: Iterator<Item = Item> + std::iter::ExactSizeIterator,
    Item: IntoFormat<Context>,
{
}

pub(crate) type JsFormatter<'buf> = Formatter<'buf, JsFormatContext>;

/// Formats a suppressed node as it is in the source, with the parentheses that `rule` decides.
pub(crate) struct FormatSuppressedWithRule<'a, R: ?Sized, N> {
    rule: &'a R,
    node: &'a N,
}

impl<'a, R: ?Sized, N> FormatSuppressedWithRule<'a, R, N> {
    pub(crate) fn new(rule: &'a R, node: &'a N) -> Self {
        Self { rule, node }
    }
}

impl<R, N> Format<JsFormatContext> for FormatSuppressedWithRule<'_, R, N>
where
    R: FormatNodeRule<N> + ?Sized,
    N: AstNode<Language = JsLanguage> + std::fmt::Debug,
{
    fn fmt(&self, f: &mut JsFormatter) -> FormatResult<()> {
        let node = self.node.syntax();
        // Default values don't break after the `=`, so the node keeps the comments that were in
        // its source parentheses in parentheses.
        if is_default_value(node)
            && f.comments().has_leading_own_line_comment(node)
            && has_leading_comments_in_parentheses(node, f)
        {
            write!(
                f,
                [
                    token("("),
                    block_indent(
                        &format_suppressed_node(node)
                            .with_parentheses(SuppressedParentheses::Parent)
                    ),
                    token(")")
                ]
            )
        } else {
            let parentheses = self.rule.suppressed_parentheses(self.node, f);
            write!(
                f,
                [format_suppressed_node(node).with_parentheses(parentheses)]
            )
        }
    }
}

/// Returns `true` if `node` is the default value of a parameter or a destructuring pattern.
fn is_default_value(node: &JsSyntaxNode) -> bool {
    node.parent()
        .filter(|parent| parent.kind() == JsSyntaxKind::JS_INITIALIZER_CLAUSE)
        .and_then(|initializer| initializer.parent())
        .is_some_and(|owner| {
            !AnyJsAssignmentLike::can_cast(owner.kind())
                || owner.kind() == JsSyntaxKind::JS_OBJECT_ASSIGNMENT_PATTERN_PROPERTY
        })
}

/// Returns `true` if the leading comments of `node` are in the parentheses around it in the source.
fn has_leading_comments_in_parentheses(node: &JsSyntaxNode, f: &JsFormatter) -> bool {
    let Some(source_map) = f.context().source_map() else {
        return false;
    };
    let parentheses_start = source_map.trimmed_source_range(node).start();
    f.comments().leading_comments(node).iter().all(|comment| {
        source_map
            .source_range(comment.piece().text_range())
            .start()
            > parentheses_start
    })
}

/// Rule for formatting a JavaScript [AstNode].
pub(crate) trait FormatNodeRule<N>
where
    N: AstNode<Language = JsLanguage> + std::fmt::Debug,
{
    fn fmt(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        if self.is_suppressed(node, f) || self.is_global_suppressed(node, f) {
            return self.fmt_suppressed(node, f);
        }

        self.fmt_leading_comments(node, f)?;
        self.fmt_node(node, f)?;
        self.fmt_dangling_comments(node, f)?;
        self.fmt_trailing_comments(node, f)
    }

    /// Formats a node with a suppression comment as it is in the source, with the parentheses
    /// that the node needs.
    fn fmt_suppressed(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        write!(f, [FormatSuppressedWithRule::new(self, node)])
    }

    /// Returns the parentheses that the node prints in place of its source parentheses when it's
    /// suppressed.
    fn suppressed_parentheses(&self, node: &N, f: &JsFormatter) -> SuppressedParentheses {
        if FormatJsUnaryExpression::can_omit_argument_parentheses(node.syntax(), f)
            || FormatJsUnaryExpression::wraps_argument(node.syntax(), f)
                && !self.needs_parentheses(node)
        {
            SuppressedParentheses::Parent
        } else {
            SuppressedParentheses::new(
                self.needs_parentheses(node) || self.needs_source_parentheses(node, f),
            )
        }
    }

    /// Returns `true` if the node is printed in its own parentheses.
    fn prints_parentheses(&self, node: &N, f: &JsFormatter) -> bool {
        // The unary rule wraps commented arguments, including their leading comments.
        // That wrapper also satisfies the argument's precedence requirements.
        (self.needs_parentheses(node) || self.needs_source_parentheses(node, f))
            && !FormatJsUnaryExpression::can_omit_argument_parentheses(node.syntax(), f)
    }

    /// Formats the node without comments. Ignores any suppression comments.
    fn fmt_node(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        let needs_parentheses = self.prints_parentheses(node, f);

        let should_insert_space = needs_parentheses && f.options().delimiter_spacing().value();

        if needs_parentheses {
            write!(f, [token("(")])?;
            if should_insert_space {
                write!(f, [space()])?;
            }
        }

        if let Some(range) = self.embedded_node_range(node, f) {
            let content = format_with(|f| self.fmt_fields(node, f));
            let embedded = FormatEmbedded::new(range, &content, f)?;
            embedded.fmt(f)?;
        } else {
            self.fmt_fields(node, f)?;
        }

        if needs_parentheses {
            if should_insert_space {
                write!(f, [space()])?;
            }
            write!(f, [token(")")])?;
        }

        Ok(())
    }

    /// Formats the node's fields.
    fn fmt_fields(&self, item: &N, f: &mut JsFormatter) -> FormatResult<()>;

    /// Returns whether the node requires parens.
    fn needs_parentheses(&self, item: &N) -> bool {
        let _ = item;
        false
    }

    /// Returns whether the node requires parens that [Self::needs_parentheses] can't detect
    /// because the syntax rewriter removed them from the tree, leaving the same tree as source
    /// without them.
    fn needs_source_parentheses(&self, item: &N, f: &JsFormatter) -> bool {
        let _ = (item, f);
        false
    }

    /// Returns `true` if the node has a suppression comment and should use the same formatting as in the source document.
    fn is_suppressed(&self, node: &N, f: &JsFormatter) -> bool {
        f.context().comments().is_suppressed(node.syntax())
    }

    /// Returns `true` if the node has a global suppression comment and should use the same formatting as in the source document.
    fn is_global_suppressed(&self, node: &N, f: &JsFormatter) -> bool {
        f.context().comments().is_global_suppressed(node.syntax())
    }

    /// Formats the [leading comments](biome_formatter::comments#leading-comments) of the node.
    ///
    /// You may want to override this method if you want to manually handle the formatting of comments
    /// inside of the `fmt_fields` method or customize the formatting of the leading comments.
    fn fmt_leading_comments(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        format_leading_comments(node.syntax()).fmt(f)
    }

    /// Formats the [dangling comments](biome_formatter::comments#dangling-comments) of the node.
    ///
    /// You should override this method if the node handled by this rule can have dangling comments because the
    /// default implementation formats the dangling comments at the end of the node, which isn't ideal but ensures that
    /// no comments are dropped.
    ///
    /// A node can have dangling comments if all its children are tokens or if all node childrens are optional.
    fn fmt_dangling_comments(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        format_dangling_comments(node.syntax())
            .with_soft_block_indent()
            .fmt(f)
    }

    /// Formats the [trailing comments](biome_formatter::comments#trailing-comments) of the node.
    ///
    /// You may want to override this method if you want to manually handle the formatting of comments
    /// inside of the `fmt_fields` method or customize the formatting of the trailing comments.
    fn fmt_trailing_comments(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        format_trailing_comments(node.syntax()).fmt(f)
    }

    /// Whether this node contains content that needs to be formatted by an external formatter.
    /// If so, the function must return the range of the nodes that will be formatted in the second phase.
    fn embedded_node_range(&self, _node: &N, _f: &mut JsFormatter) -> Option<TextRange> {
        None
    }
}

/// Rule for formatting an bogus node.
pub(crate) trait FormatBogusNodeRule<N>
where
    N: AstNode<Language = JsLanguage>,
{
    fn fmt(&self, node: &N, f: &mut JsFormatter) -> FormatResult<()> {
        format_bogus_node(node.syntax()).fmt(f)
    }
}

/// Format implementation specific to JavaScript tokens.
#[derive(Debug, Default)]
pub(crate) struct FormatJsSyntaxToken;

impl FormatRule<JsSyntaxToken> for FormatJsSyntaxToken {
    type Context = JsFormatContext;

    fn fmt(&self, token: &JsSyntaxToken, f: &mut Formatter<Self::Context>) -> FormatResult<()> {
        f.state_mut().track_token(token);

        self.format_skipped_token_trivia(token, f)?;
        self.format_trimmed_token_trivia(token, f)?;

        Ok(())
    }
}

impl FormatToken<JsLanguage, JsFormatContext> for FormatJsSyntaxToken {
    fn format_skipped_token_trivia(
        &self,
        token: &JsSyntaxToken,
        f: &mut Formatter<JsFormatContext>,
    ) -> FormatResult<()> {
        format_skipped_token_trivia(token).fmt(f)
    }
}

impl AsFormat<JsFormatContext> for JsSyntaxToken {
    type Format<'a> = FormatRefWithRule<'a, Self, FormatJsSyntaxToken>;

    fn format(&self) -> Self::Format<'_> {
        FormatRefWithRule::new(self, FormatJsSyntaxToken)
    }
}

impl IntoFormat<JsFormatContext> for JsSyntaxToken {
    type Format = FormatOwnedWithRule<Self, FormatJsSyntaxToken>;

    fn into_format(self) -> Self::Format {
        FormatOwnedWithRule::new(self, FormatJsSyntaxToken)
    }
}

#[derive(Debug, Clone)]
pub struct JsFormatLanguage {
    options: JsFormatOptions,
    /// Ranges of template chunks whose content was parsed as an embedded
    /// language. Formatting them is delegated to the corresponding language
    /// formatter, see [crate::format_node].
    embedded_node_ranges: Vec<TextRange>,
}
impl JsFormatLanguage {
    pub fn new(options: JsFormatOptions) -> Self {
        Self {
            options,
            embedded_node_ranges: Vec::new(),
        }
    }

    pub fn with_embedded_node_ranges(mut self, embedded_node_ranges: Vec<TextRange>) -> Self {
        self.embedded_node_ranges = embedded_node_ranges;
        self
    }
}

impl FormatLanguage for JsFormatLanguage {
    type SyntaxLanguage = JsLanguage;
    type Context = JsFormatContext;
    type FormatRule = FormatJsSyntaxNode;

    fn transform(
        &self,
        root: &SyntaxNode<Self::SyntaxLanguage>,
    ) -> Option<(SyntaxNode<Self::SyntaxLanguage>, TransformSourceMap)> {
        transform(root)
    }

    fn is_range_formatting_node(&self, node: &JsSyntaxNode) -> bool {
        let kind = node.kind();

        // Do not format variable declaration nodes, format the whole statement instead
        if matches!(kind, JsSyntaxKind::JS_VARIABLE_DECLARATION) {
            return false;
        }

        AnyJsStatement::can_cast(kind)
            || AnyJsDeclaration::can_cast(kind)
            || matches!(
                kind,
                JsSyntaxKind::JS_DIRECTIVE | JsSyntaxKind::JS_EXPORT | JsSyntaxKind::JS_IMPORT
            )
    }

    fn options(&self) -> &JsFormatOptions {
        &self.options
    }

    fn create_context(
        self,
        root: &JsSyntaxNode,
        source_map: Option<TransformSourceMap>,
        delegate_fmt_embedded_nodes: bool,
    ) -> Self::Context {
        let comments = Comments::from_node(
            root,
            &JsCommentStyle::new(self.options.source_type()),
            source_map.as_ref(),
        );
        let mut ctx = JsFormatContext::new(self.options, comments).with_source_map(source_map);
        if delegate_fmt_embedded_nodes {
            ctx = ctx.with_embedded_node_ranges(self.embedded_node_ranges);
        }
        ctx
    }
}

/// Formats a range within a file, supported by Biome
///
/// This runs a simple heuristic to determine the initial indentation
/// level of the node based on the provided [JsFormatContext], which
/// must match currently the current initial of the file. Additionally,
/// because the reformatting happens only locally the resulting code
/// will be indented with the same level as the original selection,
/// even if it's a mismatch from the rest of the block the selection is in
///
/// It returns a [Formatted] result with a range corresponding to the
/// range of the input that was effectively overwritten by the formatter
pub fn format_range(
    options: JsFormatOptions,
    root: &JsSyntaxNode,
    range: TextRange,
) -> FormatResult<Printed> {
    biome_formatter::format_range(root, range, JsFormatLanguage::new(options))
}

/// Formats a JavaScript (and its super languages) file based on its features.
///
/// It returns a [Formatted] result, which the user can use to override a file.
///
/// `embedded_node_ranges` contains the ranges of template chunks that were
/// parsed as embedded languages. The formatter writes these templates as
/// embedded elements, whose content the caller can replace with the output of
/// the embedded language's formatter via [Formatted::format_embedded]. Pass an
/// empty [Vec] when embedded snippets aren't formatted separately.
pub fn format_node(
    options: JsFormatOptions,
    root: &JsSyntaxNode,
    embedded_node_ranges: Vec<TextRange>,
) -> FormatResult<Formatted<JsFormatContext>> {
    let delegate_fmt_embedded_nodes = !embedded_node_ranges.is_empty();
    biome_formatter::format_node(
        root,
        JsFormatLanguage::new(options).with_embedded_node_ranges(embedded_node_ranges),
        delegate_fmt_embedded_nodes,
    )
}

/// Formats a JavaScript (and its super languages) file based on its features.
///
/// It returns a [Formatted] result, which the user can use to override a file.
pub fn format_node_with_offset(
    options: JsFormatOptions,
    root: &JsSyntaxNodeWithOffset,
) -> FormatResult<Formatted<JsFormatContext>> {
    biome_formatter::format_node_with_offset(root, JsFormatLanguage::new(options), false)
}

/// Formats a single node within a file, supported by Biome.
///
/// This runs a simple heuristic to determine the initial indentation
/// level of the node based on the provided [JsFormatContext], which
/// must match currently the current initial of the file. Additionally,
/// because the reformatting happens only locally the resulting code
/// will be indented with the same level as the original selection,
/// even if it's a mismatch from the rest of the block the selection is in
///
/// It returns a [Formatted] result
pub fn format_sub_tree(options: JsFormatOptions, root: &JsSyntaxNode) -> FormatResult<Printed> {
    biome_formatter::format_sub_tree(root, JsFormatLanguage::new(options))
}

#[derive(Copy, Clone, Debug)]
pub(crate) enum JsLabels {
    MemberChain,
}

impl Label for JsLabels {
    fn id(&self) -> u64 {
        *self as u64
    }

    fn debug_name(&self) -> &'static str {
        match self {
            Self::MemberChain => "MemberChain",
        }
    }
}

#[cfg(test)]
mod tests {

    use super::format_range;

    use crate::context::JsFormatOptions;
    use biome_formatter::IndentStyle;
    use biome_js_parser::{JsParserOptions, parse, parse_script};
    use biome_languages::JsFileSource;
    use biome_rowan::{TextRange, TextSize};

    #[test]
    fn test_range_formatting() {
        let input = "
while(
    true
) {
    function func() {
    func(     /* comment */
    );

    let array =
        [ 1
    , 2];

    }

    function func2()
    {

    const no_format    =    () => {};

    }
}
";

        // Start the formatting range two characters before the "let" keywords,
        // in the middle of the indentation whitespace for the line
        let range_start = TextSize::try_from(input.find("let").unwrap() - 2).unwrap();
        let range_end = TextSize::try_from(input.find("const").unwrap()).unwrap();

        let tree = parse_script(input, JsParserOptions::default());
        let result = format_range(
            JsFormatOptions::new(JsFileSource::js_script())
                .with_indent_style(IndentStyle::Space)
                .with_indent_width(4.try_into().unwrap()),
            &tree.syntax(),
            TextRange::new(range_start, range_end),
        );

        let result = result.expect("range formatting failed");
        assert_eq!(
            result.as_code(),
            "function func() {\n        func(/* comment */);\n\n        let array = [1, 2];\n    }\n\n    function func2() {\n        const no_format = () => {};\n    }"
        );
        assert_eq!(
            result.range(),
            Some(TextRange::new(
                range_start - TextSize::from(56),
                range_end + TextSize::from(40)
            ))
        );
    }

    #[test]
    fn test_range_formatting_indentation() {
        let input = "
function() {
         const veryLongIdentifierToCauseALineBreak = { veryLongKeyToCauseALineBreak: 'veryLongValueToCauseALineBreak' }
}
";

        let range_start = TextSize::try_from(input.find("const").unwrap()).unwrap();
        let range_end = TextSize::try_from(input.find('}').unwrap()).unwrap();

        let tree = parse_script(input, JsParserOptions::default());
        let result = format_range(
            JsFormatOptions::new(JsFileSource::js_script())
                .with_indent_style(IndentStyle::Space)
                .with_indent_width(4.try_into().unwrap()),
            &tree.syntax(),
            TextRange::new(range_start, range_end),
        );

        let result = result.expect("range formatting failed");
        // As a result of the indentation normalization, the number of spaces within
        // the object expression is currently rounded down from an odd indentation level
        assert_eq!(
            result.as_code(),
            "const veryLongIdentifierToCauseALineBreak = {\n            veryLongKeyToCauseALineBreak: \"veryLongValueToCauseALineBreak\",\n        };"
        );
        assert_eq!(
            result.range(),
            Some(TextRange::new(range_start, range_end + TextSize::from(1)))
        );
    }

    #[test]
    fn test_range_formatting_whitespace() {
        let input = "               ";

        let range_start = TextSize::from(5);
        let range_end = TextSize::from(5);

        let tree = parse_script(input, JsParserOptions::default());
        let result = format_range(
            JsFormatOptions::new(JsFileSource::js_script())
                .with_indent_style(IndentStyle::Space)
                .with_indent_width(4.try_into().unwrap()),
            &tree.syntax(),
            TextRange::new(range_start, range_end),
        );

        let result = result.expect("range formatting failed");
        assert_eq!(result.as_code(), "");
        assert_eq!(result.range(), Some(TextRange::new(range_start, range_end)));
    }

    #[test]
    fn test_range_formatting_middle_of_token() {
        let input = r#"/* */ function Foo(){
/**/
}
"#;

        let range = TextRange::new(TextSize::from(16), TextSize::from(28));

        debug_assert_eq!(
            &input[range],
            r#"oo(){
/**/
}"#
        );

        let tree = parse_script(input, JsParserOptions::default());
        let result = format_range(
            JsFormatOptions::new(JsFileSource::js_script())
                .with_indent_style(IndentStyle::Space)
                .with_indent_width(4.try_into().unwrap()),
            &tree.syntax(),
            range,
        )
        .expect("Range formatting failed");

        assert_eq!(
            result.as_code(),
            r#"/* */ function Foo() {
    /**/
}"#
        );
        assert_eq!(
            result.range(),
            Some(TextRange::new(TextSize::from(0), TextSize::from(28)))
        )
    }

    #[test]
    fn range_formatting_trailing_comments() {
        let input = r#"let fn =a((x ) => {
          quux (); //
        });
"#;

        let range = TextRange::new(TextSize::from(28), TextSize::from(41));

        debug_assert_eq!(&input[range], r#"  quux (); //"#);

        let tree = parse_script(input, JsParserOptions::default());
        let result = format_range(
            JsFormatOptions::new(JsFileSource::js_script())
                .with_indent_style(IndentStyle::Space)
                .with_indent_width(4.try_into().unwrap()),
            &tree.syntax(),
            range,
        )
        .expect("Range formatting failed");

        assert_eq!(result.as_code(), r#"quux(); //"#);
        assert_eq!(
            result.range(),
            Some(TextRange::new(TextSize::from(30), TextSize::from(41)))
        )
    }

    fn assert_range_formatting_preserves_leading_comments(input: &str, closing_paren: &str) {
        let tree = parse_script(input, JsParserOptions::default());
        let root = tree.syntax();
        let offset =
            TextSize::try_from(input.find(closing_paren).unwrap() + closing_paren.len()).unwrap();
        let token = root.token_at_offset(offset).left_biased().unwrap();
        let parent = token.parent().unwrap();
        let printed = format_range(
            JsFormatOptions::new(JsFileSource::js_script()).with_indent_style(IndentStyle::Tab),
            &root,
            parent.text_trimmed_range(),
        )
        .expect("range formatting failed");

        let range = printed.range().unwrap();
        let mut output = input.to_string();
        output.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            printed.as_code(),
        );
        assert_eq!(output, input);
    }

    #[test]
    fn range_formatting_preserves_if_statement_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"function test() {
	const num = Math.random();

	// Add a new check
	// TODO: try removing and re-adding closing paren
	if (num < 0.5 && num < 0.4) {
		console.log("Less than 0.5");
	}
}
"#,
            "num < 0.4)",
        );
    }

    #[test]
    fn range_formatting_preserves_while_statement_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"function test() {
	const num = Math.random();

	// A loop
	while (num < 0.5) {
		console.log("Less than 0.5");
	}
}
"#,
            "num < 0.5)",
        );
    }

    #[test]
    fn range_formatting_preserves_for_statement_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"function test() {
	const num = Math.random();

	// A loop
	for (let index = 0; index < num; index++) {
		console.log(index);
	}
}
"#,
            "index++)",
        );
    }

    /// A leading comment of `continue` must not become a trailing comment.
    #[test]
    fn range_formatting_preserves_continue_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"while (true) {
	// continue to the next iteration
	continue;
}
"#,
            "continue;",
        );
    }

    #[test]
    fn range_formatting_preserves_break_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"while (true) {
	// stop the loop
	break;
}
"#,
            "break;",
        );
    }

    /// A trailing comment whose placement rule resolves the loop around the
    /// formatted statement must not be dropped.
    #[test]
    fn range_formatting_preserves_continue_trailing_comments_in_braceless_body() {
        assert_range_formatting_preserves_leading_comments(
            r#"for (;;) continue; /* comment */
"#,
            "continue;",
        );
    }

    /// The comment must not be dropped when the loop body has no braces.
    #[test]
    fn range_formatting_preserves_continue_leading_comments_in_braceless_body() {
        assert_range_formatting_preserves_leading_comments(
            r#"for (;;)
	// note
	continue;
"#,
            "continue;",
        );
    }

    /// An inline block comment before the `if` keyword must stay in place.
    #[test]
    fn range_formatting_preserves_if_statement_inline_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"function test() {
	const num = Math.random();

	/* check */ if (num < 0.5) {
		console.log("Less than 0.5");
	}
}
"#,
            "num < 0.5)",
        );
    }

    /// Simulates on-type formatting after typing `]`.
    #[test]
    fn range_formatting_preserves_variable_statement_leading_comments() {
        assert_range_formatting_preserves_leading_comments(
            r#"function test() {
	const num = Math.random();

	// the list
	const x = [1, 2];
}
"#,
            "[1, 2]",
        );
    }

    /// Simulates on-type formatting after typing `}` of an import specifier.
    #[test]
    fn range_formatting_preserves_import_leading_comments() {
        let input = r#"// external dependencies
import { a } from "b";
console.log(a);
"#;
        let source = JsFileSource::js_module();
        let tree = parse(input, source, JsParserOptions::default());
        let root = tree.syntax();
        let offset = TextSize::try_from(input.find("{ a }").unwrap() + "{ a }".len()).unwrap();
        let token = root.token_at_offset(offset).left_biased().unwrap();
        let parent = token.parent().unwrap();
        let printed = format_range(
            JsFormatOptions::new(source).with_indent_style(IndentStyle::Tab),
            &root,
            parent.text_trimmed_range(),
        )
        .expect("range formatting failed");

        let range = printed.range().unwrap();
        let mut output = input.to_string();
        output.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            printed.as_code(),
        );
        assert_eq!(output, input);
    }

    /// Simulates formatting a selection that covers only the `if` header,
    /// which makes the if statement itself the formatting root.
    #[test]
    fn range_formatting_preserves_leading_comments_of_selected_if_header() {
        let input = r#"function test() {
	const num = Math.random();

	// Add a new check
	if (num < 0.5 && num < 0.4) {
		console.log("Less than 0.5");
	}
}
"#;
        let tree = parse_script(input, JsParserOptions::default());
        let start = TextSize::try_from(input.find("if (").unwrap()).unwrap();
        let end =
            TextSize::try_from(input.find("num < 0.4)").unwrap() + "num < 0.4)".len()).unwrap();
        let printed = format_range(
            JsFormatOptions::new(JsFileSource::js_script()).with_indent_style(IndentStyle::Tab),
            &tree.syntax(),
            TextRange::new(start, end),
        )
        .expect("range formatting failed");

        let range = printed.range().unwrap();
        let mut output = input.to_string();
        output.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            printed.as_code(),
        );
        assert_eq!(output, input);
    }

    /// Selecting two sibling statements must preserve the leading comment of
    /// the first one and the own-line and inline comments between them.
    #[test]
    fn range_formatting_preserves_comments_between_selected_statements() {
        let input = r#"function test() {
	// leading comment
	first(); /* inline */
	// own line
	second();
}
"#;
        let tree = parse_script(input, JsParserOptions::default());
        let start = TextSize::try_from(input.find("first").unwrap()).unwrap();
        let end = TextSize::try_from(input.find("second();").unwrap() + "second();".len()).unwrap();
        let printed = format_range(
            JsFormatOptions::new(JsFileSource::js_script()).with_indent_style(IndentStyle::Tab),
            &tree.syntax(),
            TextRange::new(start, end),
        )
        .expect("range formatting failed");

        let range = printed.range().unwrap();
        let mut output = input.to_string();
        output.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            printed.as_code(),
        );
        assert_eq!(output, input);
    }

    #[test]
    fn format_range_out_of_bounds() {
        let src = "statement();";

        let syntax = JsFileSource::js_module();
        let tree = parse(src, syntax, JsParserOptions::default());

        let result = format_range(
            JsFormatOptions::new(syntax),
            &tree.syntax(),
            TextRange::new(TextSize::from(0), TextSize::of(src) + TextSize::from(5)),
        );

        assert!(result.is_err());
    }

    fn format_astro_template(src: &str) -> String {
        let syntax = JsFileSource::tsx().with_embedding_kind(
            biome_languages::javascript::JsEmbeddingKind::Astro {
                frontmatter: false,
                is_class_attribute: false,
            },
        );
        let tree = parse(src, syntax, JsParserOptions::default());
        assert!(!tree.has_errors(), "{:?}", tree.diagnostics());
        crate::format_node(
            JsFormatOptions::new(syntax).with_indent_style(IndentStyle::Space),
            &tree.syntax(),
            Vec::new(),
        )
        .unwrap()
        .print()
        .unwrap()
        .as_code()
        .to_string()
    }

    #[test]
    fn format_keeps_unquoted_astro_attribute_values_whole() {
        // A single-character value must not panic on a `1..0` slice.
        for (src, expected) in [
            ("cond && <div class=foo />", "class=\"foo\""),
            ("cond && <div a=b />", "a=\"b\""),
            ("cond && <img src=/x.png />", "src=\"/x.png\""),
        ] {
            let output = format_astro_template(src);
            assert!(
                output.contains(expected),
                "expected {expected:?} in {output:?}"
            );
        }
    }

    #[test]
    fn format_still_quotes_normal_astro_attribute_values() {
        let output = format_astro_template("cond && <div class='a' />");

        assert!(output.contains("class=\"a\""), "{output:?}");
    }

    #[test]
    fn format_picks_a_quote_for_an_unquoted_astro_value_holding_one_quote_kind() {
        for (src, expected) in [
            ("cond && <div a=don't />", "a=\"don't\""),
            ("cond && <div a=don\"t />", "a='don\"t'"),
        ] {
            let output = format_astro_template(src);
            assert!(
                output.contains(expected),
                "expected {expected:?} in {output:?}"
            );
        }
    }

    #[test]
    fn format_leaves_an_unquoted_astro_value_holding_both_quotes_alone() {
        let output = format_astro_template("cond && <div a=don't\"x />");

        assert!(output.contains("a=don't\"x"), "{output:?}");
        assert!(!output.contains('\\'), "value was escaped: {output:?}");
    }

    #[test]
    fn format_keeps_comment_between_implicit_fragment_siblings() {
        let output = format_astro_template("<p>a</p>\n/* c */ <div />");

        assert!(
            output.contains("/* c */"),
            "comment was dropped: {output:?}"
        );
        assert!(
            output.find("/* c */").unwrap() > output.find("<p>").unwrap(),
            "comment was hoisted above the first sibling: {output:?}"
        );
        assert!(
            output.find("/* c */").unwrap() < output.find("<div />").unwrap(),
            "comment sank below the following sibling: {output:?}"
        );
    }

    #[test]
    fn format_keeps_comment_before_an_implicit_fragment_element() {
        let output = format_astro_template("<div />\n/* c */ <p>a</p>");

        assert!(
            output.contains("/* c */"),
            "comment was dropped: {output:?}"
        );
        assert!(
            output.find("/* c */").unwrap() > output.find("<div />").unwrap(),
            "comment was hoisted above the first sibling: {output:?}"
        );
        assert!(
            output.find("/* c */").unwrap() < output.find("<p>a</p>").unwrap(),
            "comment sank below the following sibling: {output:?}"
        );
    }

    #[test]
    fn format_does_not_add_delimiters_to_an_implicit_fragment() {
        let output = format_astro_template("<p>a</p>\n<div />");

        assert!(!output.contains("<>"), "delimiters were added: {output:?}");
    }

    #[test]
    fn format_keeps_comment_before_a_nested_explicit_fragment() {
        let output = format_astro_template("cond && <div />\n/* keep */ <></>");

        assert!(
            output.contains("/* keep */"),
            "comment was dropped: {output:?}"
        );
    }

    #[test]
    fn format_keeps_explicit_fragment_delimiters() {
        let syntax = JsFileSource::tsx();
        let src = "<><p>a</p><div /></>";
        let tree = parse(src, syntax, JsParserOptions::default());
        let output = crate::format_node(
            JsFormatOptions::new(syntax).with_indent_style(IndentStyle::Space),
            &tree.syntax(),
            Vec::new(),
        )
        .unwrap()
        .print()
        .unwrap()
        .as_code()
        .to_string();

        assert!(output.contains("<>"), "delimiters were lost: {output:?}");
        assert!(output.contains("</>"), "delimiters were lost: {output:?}");
    }
}
