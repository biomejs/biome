use crate::JsRuleAction;
use biome_analyze::{
    Ast, FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::{Applicability, Severity};
use biome_js_syntax::{
    AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsName,
    JsIdentifierExpression, JsLanguage, JsLogicalExpression, JsLogicalOperator, JsSyntaxKind,
    JsSyntaxToken, JsThisExpression,
    numbers::{canonicalize_js_bigint_literal, parse_js_number_with_single_rounding},
    static_value::StaticValue,
};
use biome_rowan::{AstNode, BatchMutationExt, Direction, SyntaxKindSet};
use biome_rule_options::no_duplicate_logical_operands::NoDuplicateLogicalOperandsOptions;
use std::borrow::Cow;

declare_lint_rule! {
    /// Disallow using the same operand on both sides of `&&` or `||`.
    ///
    /// `foo && foo` gives the same result as `foo`, so the repeated operand is
    /// usually a copy-paste mistake or leftover code.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// if (isReady && isReady) {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const result = value || value;
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// if (object.isReady && object.isReady) {}
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// const enabled = isAdmin || isOwner || isOwner;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// if (isReady) {}
    /// const result = value || fallback;
    /// const enabled = isAdmin || isOwner || isAdmin;
    /// const next = getValue() && getValue();
    /// ```
    ///
    pub NoDuplicateLogicalOperands {
        version: "2.6.12",
        name: "noDuplicateLogicalOperands",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-duplicate-logical-operands").same()],
        recommended: true,
        severity: Severity::Error,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NoDuplicateLogicalOperands {
    type Query = Ast<JsLogicalExpression>;
    /// The operand directly before the right operand. In `a && b && c`, this is `b`.
    type State = AnyJsExpression;
    type Signals = Option<Self::State>;
    type Options = NoDuplicateLogicalOperandsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let operator = node.operator().ok()?;
        if operator == JsLogicalOperator::NullishCoalescing {
            return None;
        }

        let left = node.left().ok()?;
        // `a && b && c` parses as `(a && b) && c`, so the operand next to `c` is `b`.
        let adjacent_left = match left.clone().omit_parentheses() {
            AnyJsExpression::JsLogicalExpression(inner) if inner.operator().ok()? == operator => {
                inner.right().ok()?
            }
            _ => left,
        };

        if !is_same_reference(&adjacent_left, &node.right().ok()?) {
            return None;
        }

        // Inside `with`, reading a plain name can read a property of the `with` object,
        // which can run a getter.
        if node
            .syntax()
            .ancestors()
            .skip(1)
            .any(|ancestor| ancestor.kind() == JsSyntaxKind::JS_WITH_STATEMENT)
        {
            return None;
        }

        Some(adjacent_left)
    }

    fn diagnostic(ctx: &RuleContext<Self>, _: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let operator = node.operator_token().ok()?;

        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.right().ok()?.range(),
                markup! {
                    "This operand is the same as the operand before it."
                },
            )
            .note(markup! {
                "Using the same value on both sides of "<Emphasis>{operator.text_trimmed()}</Emphasis>" gives the same result as using it once. This is usually a copy-paste mistake."
            })
            .note(markup! {
                "Remove the repeated operand, or replace it with the value you meant to check."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, adjacent_left: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let left = node.left().ok()?;
        let operator = node.operator_token().ok()?;
        let right = node.right().ok()?;

        // The fix keeps only the left operand, so comments attached to the operator or the
        // right operand would be lost. The trailing trivia of the whole expression is kept.
        let right_last_token = right.syntax().last_token();
        let would_drop_comments = left
            .syntax()
            .last_token()
            .is_some_and(|token| token.has_trailing_comments())
            || operator.has_leading_comments()
            || operator.has_trailing_comments()
            || right
                .syntax()
                .descendants_tokens(Direction::Next)
                .any(|token| {
                    token.has_leading_comments()
                        || (Some(&token) != right_last_token.as_ref()
                            && token.has_trailing_comments())
                });
        if would_drop_comments {
            return None;
        }

        // Reading a property can run a getter, which the fix would skip.
        let applicability = if is_name_or_this(adjacent_left) && is_name_or_this(&right) {
            ctx.metadata().applicability()
        } else {
            Applicability::MaybeIncorrect
        };

        let mut mutation = ctx.root().begin();
        mutation.replace_node(AnyJsExpression::from(node.clone()), left);

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            applicability,
            markup! { "Remove the repeated operand." }.to_owned(),
            mutation,
        ))
    }
}

/// The key of a property read, normalized so that `foo.bar` and `foo["bar"]` have the same key.
enum MemberKey {
    /// A key whose text is the property name: `.bar`, `["bar"]`, `[true]`, or `[null]`.
    Name(StaticValue),
    /// A number literal key, such as `[0]`.
    Number(f64),
    /// A bigint literal key, such as `[0n]`.
    BigInt(JsSyntaxToken),
    /// A private class member, such as `.#bar`.
    Private(JsSyntaxToken),
    /// A key computed from a variable or `this`, such as `[key]`.
    Reference(AnyJsExpression),
}

/// Returns `true` if both expressions read the same variable or property, and reading
/// either one has no side effects other than running getters.
///
/// Parentheses and TypeScript-only wrappers such as `as`, `!`, and `<T>` are ignored.
fn is_same_reference(left: &AnyJsExpression, right: &AnyJsExpression) -> bool {
    let (Some(left), Some(right)) = (
        left.clone().omit_type_wrappers(),
        right.clone().omit_type_wrappers(),
    ) else {
        return false;
    };

    match (&left, &right) {
        (
            AnyJsExpression::JsIdentifierExpression(left),
            AnyJsExpression::JsIdentifierExpression(right),
        ) => is_same_identifier(left, right),
        (AnyJsExpression::JsThisExpression(_), AnyJsExpression::JsThisExpression(_))
        | (AnyJsExpression::JsSuperExpression(_), AnyJsExpression::JsSuperExpression(_)) => true,
        _ => {
            let (Some(left), Some(right)) = (non_optional_member(left), non_optional_member(right))
            else {
                return false;
            };
            let (Ok(left_object), Ok(right_object)) = (left.object(), right.object()) else {
                return false;
            };

            is_same_reference(&left_object, &right_object) && is_same_member_key(&left, &right)
        }
    }
}

fn is_same_identifier(left: &JsIdentifierExpression, right: &JsIdentifierExpression) -> bool {
    let (Ok(left), Ok(right)) = (left.name(), right.name()) else {
        return false;
    };
    let (Ok(left), Ok(right)) = (left.value_token(), right.value_token()) else {
        return false;
    };
    left.text_trimmed() == right.text_trimmed()
}

/// Returns the member expression if `expression` is a property read that doesn't use `?.`.
fn non_optional_member(expression: AnyJsExpression) -> Option<AnyJsMemberExpression> {
    match AnyJsMemberExpression::cast(expression.into_syntax())? {
        AnyJsMemberExpression::JsStaticMemberExpression(member) if member.is_optional() => None,
        AnyJsMemberExpression::JsComputedMemberExpression(member) if member.is_optional() => None,
        member => Some(member),
    }
}

fn is_same_member_key(left: &AnyJsMemberExpression, right: &AnyJsMemberExpression) -> bool {
    let (Some(left), Some(right)) = (member_key(left), member_key(right)) else {
        return false;
    };

    match (left, right) {
        (MemberKey::Name(left), MemberKey::Name(right)) => left.text() == right.text(),
        (MemberKey::Number(left), MemberKey::Number(right)) => left == right,
        (MemberKey::Number(number), MemberKey::Name(name))
        | (MemberKey::Name(name), MemberKey::Number(number)) => is_number_key(number, name.text()),
        (MemberKey::BigInt(left), MemberKey::BigInt(right)) => {
            let left = bigint_key(&left);
            left.is_some() && left == bigint_key(&right)
        }
        (MemberKey::BigInt(bigint), MemberKey::Name(name))
        | (MemberKey::Name(name), MemberKey::BigInt(bigint)) => {
            bigint_key(&bigint).is_some_and(|key| key.strip_suffix('n') == Some(name.text()))
        }
        (MemberKey::BigInt(bigint), MemberKey::Number(number))
        | (MemberKey::Number(number), MemberKey::BigInt(bigint)) => bigint_key(&bigint)
            .is_some_and(|key| {
                key.strip_suffix('n')
                    .is_some_and(|key| is_number_key(number, key))
            }),
        (MemberKey::Private(left), MemberKey::Private(right)) => {
            left.text_trimmed() == right.text_trimmed()
        }
        (MemberKey::Reference(left), MemberKey::Reference(right)) => {
            is_same_reference(&left, &right)
        }
        _ => false,
    }
}

/// Returns the bigint in decimal notation with an `n` suffix, such as `16n` for `0x10n`.
fn bigint_key(bigint: &JsSyntaxToken) -> Option<Cow<'_, str>> {
    canonicalize_js_bigint_literal(bigint.text_trimmed())
}

/// Returns `true` if `key` is the property name that JavaScript uses for the number `value`,
/// so that `foo[1]` and `foo["1"]` read the same property.
///
/// Only whole numbers up to `Number.MAX_SAFE_INTEGER` are matched. Other numbers, such as
/// `1.5`, never match a string key.
fn is_number_key(value: f64, key: &str) -> bool {
    const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

    // `u64::from_str` accepts a leading `+` and leading zeros, but property names don't.
    (key == "0" || !key.starts_with(['+', '0']))
        && key
            .parse::<u64>()
            .is_ok_and(|key| key <= MAX_SAFE_INTEGER && key as f64 == value)
}

/// Returns the key of a property read, or `None` if the key is computed from an expression
/// that could have side effects, such as `foo[getKey()]`.
fn member_key(member: &AnyJsMemberExpression) -> Option<MemberKey> {
    match member {
        AnyJsMemberExpression::JsStaticMemberExpression(member) => match member.member().ok()? {
            AnyJsName::JsName(name) => Some(MemberKey::Name(StaticValue::String(
                name.value_token().ok()?,
            ))),
            AnyJsName::JsPrivateName(name) => Some(MemberKey::Private(name.value_token().ok()?)),
            AnyJsName::JsMetavariable(_) => None,
        },
        AnyJsMemberExpression::JsComputedMemberExpression(member) => {
            match member.member().ok()?.omit_type_wrappers()? {
                AnyJsExpression::AnyJsLiteralExpression(
                    AnyJsLiteralExpression::JsNumberLiteralExpression(number),
                ) => {
                    parse_js_number_with_single_rounding(number.value_token().ok()?.text_trimmed())
                        .map(MemberKey::Number)
                }
                AnyJsExpression::AnyJsLiteralExpression(
                    AnyJsLiteralExpression::JsBigintLiteralExpression(bigint),
                ) => Some(MemberKey::BigInt(bigint.value_token().ok()?)),
                AnyJsExpression::AnyJsLiteralExpression(literal) => {
                    literal.as_static_value().map(MemberKey::Name)
                }
                expression @ (AnyJsExpression::JsIdentifierExpression(_)
                | AnyJsExpression::JsThisExpression(_)) => Some(MemberKey::Reference(expression)),
                _ => None,
            }
        }
    }
}

/// Returns `true` if `expression` is a variable or `this`, ignoring parentheses.
fn is_name_or_this(expression: &AnyJsExpression) -> bool {
    NAME_OR_THIS.matches(expression.clone().omit_parentheses().syntax().kind())
}

const NAME_OR_THIS: SyntaxKindSet<JsLanguage> =
    JsIdentifierExpression::KIND_SET.union(JsThisExpression::KIND_SET);
