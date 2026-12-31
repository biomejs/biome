mod case_sets;
mod pattern;

use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_semantic::{Binding, SemanticModel};
use biome_js_syntax::{
    AnyJsAssignment, AnyJsAssignmentPattern, AnyJsBinding, AnyJsBindingPattern, AnyJsCallArgument,
    AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsTemplateElement,
    JsAssignmentExpression, JsCallArgumentList, JsConditionalExpression, JsIdentifierExpression,
    JsInitializerClause, JsLogicalExpression, JsNewOrCallExpression, JsRegexLiteralExpression,
    JsSyntaxToken, JsVariableDeclarator, T, global_identifier, inner_string_text,
};
use biome_rowan::{
    AstNode, AstNodeExt, AstNodeList, AstSeparatedList, BatchMutationExt, TextRange, TextSize,
    TokenText, declare_node_union,
};
use biome_rule_options::use_regex_ignore_case::UseRegexIgnoreCaseOptions;
use smallvec::SmallVec;

use crate::{
    JsRuleAction, services::semantic::Semantic, utils::builtin_collection::is_global_reference,
};
use pattern::{PatternMode, find_redundant_ranges};

declare_lint_rule! {
    /// Require the `i` flag when it makes a regular expression simpler.
    ///
    /// The `i` (ignore case) flag makes a regular expression treat uppercase and lowercase letters as equal.
    /// With this flag, a character class (a list of characters between square brackets) doesn't need to list both cases.
    /// For example, `/[a-zA-Z]/` matches the same text as `/[a-z]/i`.
    ///
    /// This rule only reports a regular expression when adding the flag doesn't change the text it matches.
    /// It checks literals, such as `/pattern/`, and strings passed to `RegExp()` or `new RegExp()`.
    /// It ignores regular expressions whose `source` property is read, because the flag isn't part of that text.
    /// This includes reading it through a variable, but not through a property,
    /// a function parameter, a default value, or another file.
    ///
    /// The fix is unsafe because it changes the `source` and `flags` properties of the regular expression.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const letters = /[a-zA-Z]/;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const hex = /\b0[xX][a-fA-F0-9]+\b/;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const letters = new RegExp("[a-zA-Z]", "g");
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const letters = /[a-z]/i;
    /// const word = /\w\d+a/;
    /// const hex = /\b0x[a-fA-F0-9]+\b/;
    /// const source = /[a-zA-Z]/.source;
    /// ```
    ///
    pub UseRegexIgnoreCase {
        version: "2.6.11",
        name: "useRegexIgnoreCase",
        language: "js",
        recommended: true,
        severity: Severity::Information,
        fix_kind: FixKind::Unsafe,
        sources: &[RuleSource::EslintRegexp("use-ignore-case").same()],
    }
}

declare_node_union! {
    pub AnyRegexConstruction = JsRegexLiteralExpression | JsNewOrCallExpression
}

impl Rule for UseRegexIgnoreCase {
    type Query = Semantic<AnyRegexConstruction>;
    /// The parts of the pattern that aren't needed when the `i` flag is set, in source order.
    type State = SmallVec<[TextRange; 4]>;
    type Signals = Option<Self::State>;
    type Options = UseRegexIgnoreCaseOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let parts = RegexParts::new(node)?;
        let model = ctx.model();
        if let AnyRegexConstruction::JsNewOrCallExpression(call) = node
            && !is_regexp_constructor(&call.callee().ok()?, model)
        {
            return None;
        }
        let mode = PatternMode::from_flags(parts.flags())?;
        let redundant =
            find_redundant_ranges(parts.pattern.text.text(), parts.pattern.is_string, mode)?;
        if is_source_reused(node, model) {
            return None;
        }
        let offset = parts.pattern.range().start();
        Some(redundant.into_iter().map(|range| range + offset).collect())
    }

    fn diagnostic(ctx: &RuleContext<Self>, redundant: &Self::State) -> Option<RuleDiagnostic> {
        let (first, others) = redundant.split_first()?;
        let mut diagnostic = RuleDiagnostic::new(
            rule_category!(),
            ctx.query().range(),
            markup! {
                "This regular expression can be simplified with the "<Emphasis>"i"</Emphasis>" flag."
            },
        )
        .detail(
            first,
            markup! { "This part isn't needed with the "<Emphasis>"i"</Emphasis>" flag." },
        );
        for range in others {
            diagnostic = diagnostic.detail(range, markup! { "This part isn't needed either." });
        }
        Some(diagnostic.note(markup! {
            "The "<Emphasis>"i"</Emphasis>" flag makes uppercase and lowercase letters equal, so each letter only has to be listed once. A shorter pattern is easier to read."
        }))
    }

    fn action(ctx: &RuleContext<Self>, redundant: &Self::State) -> Option<JsRuleAction> {
        let parts = RegexParts::new(ctx.query())?;
        let mut mutation = ctx.root().begin();
        let pattern = &parts.pattern;
        let mut pattern_text = pattern.text_without(redundant);
        match &parts.flags {
            FlagsPart::Literal(flags) => {
                let flags = flags.text();
                let index = pattern_text.len() - flags.len() + ignore_case_index(flags);
                pattern_text.insert(index, 'i');
                mutation.replace_token(pattern.token.clone(), pattern.new_token(&pattern_text));
            }
            FlagsPart::Argument(flags) => {
                let mut flags_text = flags.text_without(&[]);
                let start = flags.range().start() - flags.token.text_trimmed_range().start();
                let index = usize::from(start) + ignore_case_index(flags.text.text());
                flags_text.insert(index, 'i');
                mutation.replace_token(pattern.token.clone(), pattern.new_token(&pattern_text));
                mutation.replace_token(flags.token.clone(), flags.new_token(&flags_text));
            }
            FlagsPart::Missing(arguments) => {
                let flags_token = if ctx.preferred_quote().is_double() {
                    make::js_string_literal("i")
                } else {
                    make::js_string_literal_single_quotes("i")
                };
                let flags = AnyJsExpression::AnyJsLiteralExpression(
                    make::js_string_literal_expression(flags_token).into(),
                );
                let argument = arguments.first()?.ok()?;
                // A comment after the pattern stays at the end of the line. Otherwise, a `//`
                // comment would hide the flags.
                let trailing_trivia = argument.syntax().last_trailing_trivia()?;
                let pattern_argument = argument
                    .replace_token(pattern.token.clone(), pattern.new_token(&pattern_text))?
                    .with_trailing_trivia_pieces([])?;
                let flags = flags.with_trailing_trivia_pieces(trailing_trivia.pieces())?;
                let trailing_comma = arguments.separators().flatten();
                let separators = std::iter::once(make::token_with_trailing_space(T![,]))
                    .chain(trailing_comma)
                    .collect::<Vec<_>>();
                mutation.replace_node_discard_trivia(
                    arguments.clone(),
                    make::js_call_argument_list(
                        [pattern_argument, AnyJsCallArgument::AnyJsExpression(flags)],
                        separators,
                    ),
                );
            }
        }
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Add the "<Emphasis>"i"</Emphasis>" flag and remove the parts that aren't needed." }
                .to_owned(),
            mutation,
        ))
    }
}

/// The pattern and the flags of a regular expression, as written in the source code.
struct RegexParts {
    pattern: TextPart,
    flags: FlagsPart,
}

enum FlagsPart {
    /// The flags at the end of a regular expression literal, as in `/a/g`.
    Literal(TokenText),
    /// The second argument of `RegExp`, as in `RegExp("a", "g")`.
    Argument(TextPart),
    /// The list that holds the only argument of `RegExp`, as in `RegExp("a")`.
    Missing(JsCallArgumentList),
}

impl RegexParts {
    /// Returns `None` if the pattern or the flags of `node` aren't written directly in `node`.
    ///
    /// Doesn't check that a call refers to the global `RegExp`.
    fn new(node: &AnyRegexConstruction) -> Option<Self> {
        match node {
            AnyRegexConstruction::JsRegexLiteralExpression(regex) => {
                let (text, flags) = regex.decompose().ok()?;
                Some(Self {
                    pattern: TextPart {
                        token: regex.value_token().ok()?,
                        text,
                        is_string: false,
                    },
                    flags: FlagsPart::Literal(flags),
                })
            }
            AnyRegexConstruction::JsNewOrCallExpression(call) => {
                let arguments = call.arguments()?.args();
                let mut iter = arguments.iter();
                let pattern = TextPart::from_argument(&iter.next()?.ok()?)?;
                let flags = iter.next();
                if iter.next().is_some() {
                    return None;
                }
                let flags = match flags {
                    Some(flags) => FlagsPart::Argument(TextPart::from_argument(&flags.ok()?)?),
                    None => FlagsPart::Missing(arguments),
                };
                Some(Self { pattern, flags })
            }
        }
    }

    fn flags(&self) -> &str {
        match &self.flags {
            FlagsPart::Literal(flags) => flags.text(),
            FlagsPart::Argument(flags) => flags.text.text(),
            FlagsPart::Missing(_) => "",
        }
    }
}

/// A part of a token that holds a pattern or flags.
struct TextPart {
    token: JsSyntaxToken,
    /// The text of `token` without its delimiters, such as quotes.
    text: TokenText,
    /// Whether the text is inside a string or a template, where backslashes are escaped.
    is_string: bool,
}

impl TextPart {
    /// Accepts string literals, and templates without substitutions or tags.
    fn from_argument(argument: &AnyJsCallArgument) -> Option<Self> {
        let token = match argument.as_any_js_expression()?.clone().omit_parentheses() {
            AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsStringLiteralExpression(string),
            ) => string.value_token().ok()?,
            AnyJsExpression::JsTemplateExpression(template) => {
                if template.tag().is_some() {
                    return None;
                }
                let mut elements = template.elements().iter();
                let AnyJsTemplateElement::JsTemplateChunkElement(chunk) = elements.next()? else {
                    return None;
                };
                if elements.next().is_some() {
                    return None;
                }
                chunk.template_chunk_token().ok()?
            }
            _ => return None,
        };
        Some(Self {
            text: inner_string_text(&token),
            token,
            is_string: true,
        })
    }

    fn range(&self) -> TextRange {
        self.text.source_range(self.token.text_range())
    }

    /// Returns the text of the whole token without `ranges`, which must be sorted and disjoint.
    fn text_without(&self, ranges: &[TextRange]) -> String {
        let text = self.token.text_trimmed();
        let start = self.token.text_trimmed_range().start();
        let mut result = String::with_capacity(text.len() + 1);
        let mut copied = TextSize::from(0);
        for range in ranges {
            result.push_str(&text[TextRange::new(copied, range.start() - start)]);
            copied = range.end() - start;
        }
        result.push_str(&text[usize::from(copied)..]);
        result
    }

    fn new_token(&self, text: &str) -> JsSyntaxToken {
        JsSyntaxToken::new_detached(self.token.kind(), text, [], [])
    }
}

/// Returns where to insert `i` in `flags` so that sorted flags stay sorted.
fn ignore_case_index(flags: &str) -> usize {
    flags.find(|flag| flag > 'i').unwrap_or(flags.len())
}

/// Returns `true` if `callee` refers to the global `RegExp`, either directly or through
/// `globalThis` or `window`.
fn is_regexp_constructor(callee: &AnyJsExpression, model: &SemanticModel) -> bool {
    callee
        .clone()
        .omit_parentheses()
        .as_any_global_identifier_expression()
        .and_then(|expression| global_identifier(&expression))
        .is_some_and(|(reference, name)| {
            name.text() == "RegExp" && is_global_reference(&reference, model)
        })
}

/// Returns `true` if the pattern of the regular expression `node` becomes part of another
/// regular expression or of a string, where the flags of `node` are lost.
///
/// Follows `node` to the variables that hold it, but not to properties,
/// parameters, default values or other files.
fn is_source_reused(node: &AnyRegexConstruction, model: &SemanticModel) -> bool {
    let mut expressions: Vec<_> = AnyJsExpression::cast_ref(node.syntax())
        .into_iter()
        .collect();
    let mut visited_bindings = Vec::new();
    while let Some(expression) = expressions.pop() {
        let Some(expression) = expression.outer_expression() else {
            continue;
        };
        if reads_source(&expression, model) {
            return true;
        }
        if let Some(parent) = value_expression(&expression) {
            expressions.push(parent);
            continue;
        }
        let binding = if let Some(assignment) = expression.parent::<JsAssignmentExpression>() {
            let binding = assigned_binding(&assignment, model);
            // The value of an assignment can be used too, as in `a = b = /c/`.
            expressions.push(assignment.into());
            binding
        } else {
            initialized_binding(&expression, model)
        };
        let Some(binding) = binding.filter(|binding| !visited_bindings.contains(binding)) else {
            continue;
        };
        expressions.extend(
            binding
                .all_reads()
                .filter_map(|reference| reference.syntax().parent())
                .filter_map(JsIdentifierExpression::cast)
                .map(AnyJsExpression::from),
        );
        visited_bindings.push(binding);
    }
    false
}

/// Returns the conditional or logical expression that can evaluate to its operand `expression`,
/// as in `condition ? a : b` or `a ?? b`.
fn value_expression(expression: &AnyJsExpression) -> Option<AnyJsExpression> {
    let parent = expression.syntax().parent()?;
    if let Some(conditional) = JsConditionalExpression::cast_ref(&parent) {
        let is_test = conditional
            .test()
            .is_ok_and(|test| test.syntax() == expression.syntax());
        return (!is_test).then(|| conditional.into());
    }
    JsLogicalExpression::cast(parent).map(AnyJsExpression::from)
}

/// Returns the variable that `assignment` gives a value to.
fn assigned_binding(assignment: &JsAssignmentExpression, model: &SemanticModel) -> Option<Binding> {
    let AnyJsAssignmentPattern::AnyJsAssignment(AnyJsAssignment::JsIdentifierAssignment(
        identifier,
    )) = assignment.left().ok()?
    else {
        return None;
    };
    model.binding(&identifier)
}

/// Returns the variable that `expression` is the initial value of.
fn initialized_binding(expression: &AnyJsExpression, model: &SemanticModel) -> Option<Binding> {
    let AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(binding)) =
        initialized_declarator(expression)?.id().ok()?
    else {
        return None;
    };
    Some(model.as_binding(&binding))
}

/// Returns `true` if `expression` is directly used in a way that reads its `source` property:
/// `expression.source`, `const { source } = expression`, `({ source } = expression)` or
/// `new RegExp(expression)`. `expression` must not be wrapped in parentheses.
fn reads_source(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    let Some(parent) = expression.syntax().parent() else {
        return false;
    };
    if let Some(member) = AnyJsMemberExpression::cast_ref(&parent) {
        return member
            .object()
            .is_ok_and(|object| object.syntax() == expression.syntax())
            && member
                .member_name()
                .is_some_and(|name| name.text() == "source");
    }
    if let Some(arguments) = JsCallArgumentList::cast_ref(&parent) {
        return arguments
            .syntax()
            .grand_parent()
            .and_then(JsNewOrCallExpression::cast)
            .and_then(|call| call.callee().ok())
            .is_some_and(|callee| is_regexp_constructor(&callee, model));
    }
    if let Some(assignment) = JsAssignmentExpression::cast_ref(&parent) {
        return matches!(
            assignment.left(),
            Ok(AnyJsAssignmentPattern::JsObjectAssignmentPattern(_))
        );
    }
    initialized_declarator(expression).is_some_and(|declarator| {
        matches!(
            declarator.id(),
            Ok(AnyJsBindingPattern::JsObjectBindingPattern(_))
        )
    })
}

/// Returns the variable declaration that `expression` is the initial value of.
fn initialized_declarator(expression: &AnyJsExpression) -> Option<JsVariableDeclarator> {
    expression.parent::<JsInitializerClause>()?.parent()
}
