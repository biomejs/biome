use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyJsClassMember, AnyJsComputedMember, AnyJsExpression, AnyJsModuleItem, JsBinaryExpression,
    JsBinaryOperator, JsCallExpression, JsCallExpressionFields, JsComputedMemberExpression,
    JsLanguage, JsStaticMemberExpression, JsSyntaxToken, JsTemplateElement, JsTemplateExpression,
    T, TsNonNullAssertionExpression, TsTypeArguments,
};
use biome_rowan::{AstNode, AstSeparatedList, SyntaxKindSet, TriviaPieceKind, declare_node_union};
use biome_rule_options::no_misleading_line_breaks::NoMisleadingLineBreaksOptions;

declare_lint_rule! {
    /// Disallow line breaks that look like the end of a statement but aren't.
    ///
    /// JavaScript lets you leave out semicolons, because a line break usually ends a statement.
    /// However, when the next line starts with `(`, `[`, `` ` ``, or `/`, JavaScript tries to
    /// read both lines as a single expression. A missing semicolon can then call a value that
    /// isn't a function, read the wrong property, or turn a regular expression into divisions.
    ///
    /// This rule is generally only useful for code that doesn't use semicolons, because semicolons prevent these problems.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const foo = bar
    /// (1 || 2).baz();
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const hello = "world"
    /// [1, 2, 3].forEach(addNumber);
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const tag = function() {}
    /// `hello`
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const result = foo
    /// /regex/g.test(bar)
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const foo = bar;
    /// (1 || 2).baz();
    ///
    /// const hello = "world"
    /// ;[1, 2, 3].forEach(addNumber)
    ///
    /// const tag = function() {};
    /// `hello`;
    ///
    /// const line = text
    ///     .trim()
    ///     .split("\n")
    ///     [position].toLowerCase();
    /// ```
    ///
    pub NoMisleadingLineBreaks {
        version: "2.6.12",
        name: "noMisleadingLineBreaks",
        language: "js",
        sources: &[RuleSource::Eslint("no-unexpected-multiline").same()],
        // Upstream recommends the rule. We don't because our default formatter settings for semicolons is "always".
        // The rule is only useful for code that doesn't use semicolons, and we don't recommend that style.
        recommended: false,
        severity: Severity::Error,
    }
}

declare_node_union! {
    pub AnyNoMisleadingLineBreaksQuery =
        JsCallExpression
        | AnyJsComputedMember
        | JsTemplateExpression
        | JsBinaryExpression
}

impl Rule for NoMisleadingLineBreaks {
    type Query = Ast<AnyNoMisleadingLineBreaksQuery>;
    /// The first token on the line that unexpectedly continues the expression.
    type State = JsSyntaxToken;
    type Signals = Option<Self::State>;
    type Options = NoMisleadingLineBreaksOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        match ctx.query() {
            AnyNoMisleadingLineBreaksQuery::JsCallExpression(call) => {
                let JsCallExpressionFields {
                    callee: _,
                    optional_chain_token,
                    type_arguments,
                    arguments,
                } = call.as_fields();
                let arguments = arguments.ok()?;
                // A statement can't start with `()`.
                if optional_chain_token.is_some() || arguments.args().is_empty() {
                    return None;
                }
                find_continuation(type_arguments, arguments.l_paren_token().ok()?)
            }
            AnyNoMisleadingLineBreaksQuery::AnyJsComputedMember(member) => {
                if member.optional_chain_token().is_some() {
                    return None;
                }
                let bracket = member.l_brack_token().ok()?;
                (follows_line_break(&bracket) && !is_chain_link(member, &bracket))
                    .then_some(bracket)
            }
            AnyNoMisleadingLineBreaksQuery::JsTemplateExpression(template) => {
                template.tag()?;
                find_continuation(template.type_arguments(), template.l_tick_token().ok()?)
            }
            AnyNoMisleadingLineBreaksQuery::JsBinaryExpression(division) => {
                find_regex_like_division(division)
            }
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, token: &Self::State) -> Option<RuleDiagnostic> {
        let text = token.text_trimmed();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                token.text_trimmed_range(),
                markup! {
                    "This "<Emphasis>{text}</Emphasis>" continues the expression that started before the line break."
                },
            )
            .note(match ctx.query() {
                AnyNoMisleadingLineBreaksQuery::JsCallExpression(_) => markup! {
                    "The line break doesn't end the statement, so the value before it is called as a function."
                },
                AnyNoMisleadingLineBreaksQuery::AnyJsComputedMember(_) => markup! {
                    "The line break doesn't end the statement, so the brackets access a property of the value before it."
                },
                AnyNoMisleadingLineBreaksQuery::JsTemplateExpression(_) => markup! {
                    "The line break doesn't end the statement, so the value before it is called as a function with the template literal."
                },
                AnyNoMisleadingLineBreaksQuery::JsBinaryExpression(_) => markup! {
                    "The line break doesn't end the statement, so the slashes divide the value before it instead of creating a regular expression."
                },
            })
            .note(markup! {
                "If these are separate statements, add a semicolon before the "<Emphasis>{text}</Emphasis>". Otherwise, remove the line break."
            }),
        )
    }
}

/// Returns the first token on the line that continues a call or a tagged template, given its
/// type arguments and the token that opens its arguments or its template literal.
///
/// Type arguments are checked too, because `<T>(value)` on its own line looks like a type
/// assertion.
fn find_continuation(
    type_arguments: Option<TsTypeArguments>,
    open_token: JsSyntaxToken,
) -> Option<JsSyntaxToken> {
    type_arguments
        .and_then(|type_arguments| type_arguments.l_angle_token().ok())
        .into_iter()
        .chain([open_token])
        .find(follows_line_break)
}

/// Returns the first slash of two divisions that look like a regular expression on its own line:
///
/// ```js
/// foo
/// /bar/g.test(baz)
/// ```
///
/// `division` is the second of the two divisions.
fn find_regex_like_division(division: &JsBinaryExpression) -> Option<JsSyntaxToken> {
    if division.operator().ok()? != JsBinaryOperator::Divide {
        return None;
    }
    let AnyJsExpression::JsBinaryExpression(first_division) = division.left().ok()? else {
        return None;
    };
    if first_division.operator().ok()? != JsBinaryOperator::Divide {
        return None;
    }
    let flags = division.right().ok()?.syntax().first_token()?;
    if flags.kind() != T![ident]
        || !is_regex_flags(flags.text_trimmed())
        || division.operator_token().ok()?.text_trimmed_range().end()
            != flags.text_trimmed_range().start()
    {
        return None;
    }
    let slash = first_division.operator_token().ok()?;
    follows_line_break(&slash).then_some(slash)
}

/// Returns `true` if `text` only has letters that are valid regular expression flags.
fn is_regex_flags(text: &str) -> bool {
    text.bytes()
        .all(|byte| REGEX_FLAGS.binary_search(&byte).is_ok())
}

/// Returns `true` if there is a line break between `token` and the token before it.
fn follows_line_break(token: &JsSyntaxToken) -> bool {
    let Some(previous) = token.prev_token() else {
        return false;
    };
    previous
        .trailing_trivia()
        .pieces()
        .chain(token.leading_trivia().pieces())
        .any(|piece| {
            piece.is_newline()
                || (piece.kind() == TriviaPieceKind::MultiLineComment
                    && piece.text().contains(['\n', '\r', '\u{2028}', '\u{2029}']))
        })
}

/// Returns `true` if `bracket`, the `[` of `member`, starts one of several lines in a chain.
///
/// The formatter uses this layout for long chains, so reporting it would make the rule conflict
/// with formatted code. The line must be indented as much as another line that continues the
/// chain:
///
/// ```js
/// const line = text
///     .split("\n")
///     [position].toLowerCase();
/// ```
///
/// It must also be indented more than the statement or class member that contains the chain,
/// because a statement that lacks a semicolon before it has the same indentation as the next one.
fn is_chain_link(member: &AnyJsComputedMember, bracket: &JsSyntaxToken) -> bool {
    let Some(indent) = line_indent(bracket) else {
        return false;
    };
    if !has_chain_line_with_indent(member, indent) {
        return false;
    }
    let boundary = member
        .syntax()
        .ancestors()
        .find(|node| BOUNDARY_KINDS.matches(node.kind()));
    // The text of a template literal sets the indentation inside `${}`, and no statement can end
    // there.
    if boundary
        .as_ref()
        .is_some_and(|node| JsTemplateElement::can_cast(node.kind()))
    {
        return true;
    }
    boundary
        .and_then(|statement| {
            std::iter::successors(statement.first_token(), |token| token.prev_token())
                .find_map(|token| line_indent(&token))
        })
        .unwrap_or_default()
        < indent
}

/// Returns `true` if a part of the chain around `member`, other than `member` itself, accesses a
/// property at the start of a line that has the given indentation.
fn has_chain_line_with_indent(member: &AnyJsComputedMember, indent: usize) -> bool {
    let mut child = member.syntax().clone();
    for part in member
        .syntax()
        .ancestors()
        .skip(1)
        .map_while(AnyChainPart::cast)
    {
        // The chain ends where it becomes a property name.
        if part.previous().is_none_or(|node| *node.syntax() != child) {
            break;
        }
        if part.line_indent() == Some(indent) {
            return true;
        }
        child = part.into_syntax();
    }

    std::iter::successors(
        member.object().ok().and_then(AnyChainPart::from_expression),
        |part| part.previous().and_then(AnyChainPart::from_expression),
    )
    .any(|part| part.line_indent() == Some(indent))
}

declare_node_union! {
    /// An expression that continues a chain, such as `.b`, `[b]`, or `()` after `a`.
    AnyChainPart =
        JsStaticMemberExpression
        | JsComputedMemberExpression
        | JsCallExpression
        | JsTemplateExpression
        | TsNonNullAssertionExpression
}

impl AnyChainPart {
    fn from_expression(expression: AnyJsExpression) -> Option<Self> {
        Self::cast(expression.into_syntax())
    }

    /// Returns the part of the chain before this one.
    fn previous(&self) -> Option<AnyJsExpression> {
        match self {
            Self::JsStaticMemberExpression(member) => member.object().ok(),
            Self::JsComputedMemberExpression(member) => member.object().ok(),
            Self::JsCallExpression(call) => call.callee().ok(),
            Self::JsTemplateExpression(template) => template.tag(),
            Self::TsNonNullAssertionExpression(assertion) => assertion.expression().ok(),
        }
    }

    /// Returns the indentation of the line that this part starts if it accesses a property.
    /// Returns `None` if it doesn't access a property, or if it isn't at the start of a line.
    fn line_indent(&self) -> Option<usize> {
        let token = match self {
            Self::JsStaticMemberExpression(member) => member.operator_token().ok()?,
            Self::JsComputedMemberExpression(member) => member
                .optional_chain_token()
                .or_else(|| member.l_brack_token().ok())?,
            Self::JsCallExpression(_)
            | Self::JsTemplateExpression(_)
            | Self::TsNonNullAssertionExpression(_) => return None,
        };
        line_indent(&token)
    }
}

/// Returns the length of the whitespace at the start of the line if `token` is the first token
/// on its line. Otherwise, returns `None`.
fn line_indent(token: &JsSyntaxToken) -> Option<usize> {
    let mut indent = 0;
    for piece in token.leading_trivia().pieces().rev() {
        if piece.is_newline() {
            return Some(indent);
        }
        indent = if piece.is_whitespace() {
            piece.text().len()
        } else {
            0
        };
    }
    None
}

/// The statements and class members, whose indentation is the one that a forgotten semicolon would
/// give to the next line, and the template elements, inside which no semicolon can be missing.
const BOUNDARY_KINDS: SyntaxKindSet<JsLanguage> = AnyJsModuleItem::KIND_SET
    .union(AnyJsClassMember::KIND_SET)
    .union(JsTemplateElement::KIND_SET);

const REGEX_FLAGS: &[u8] = b"dgimsuvy";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regex_flags_are_sorted() {
        for items in REGEX_FLAGS.windows(2) {
            assert!(
                items[0].cmp(&items[1]).is_lt(),
                "{} should come after {}",
                items[0] as char,
                items[1] as char
            );
        }
    }
}
