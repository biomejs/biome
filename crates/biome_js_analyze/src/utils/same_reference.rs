use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsName,
    AnyJsOptionalChainExpression, AnyJsTemplateElement, JsNumberLiteralExpression,
    numbers::{canonicalize_js_bigint_literal, parse_js_number_with_single_rounding},
    unescape_js_string,
};
use biome_rowan::{AstNode, Text, TokenText};

/// Returns whether `left` and `right` read the same value: the same variable, property,
/// `this`, `super`, or literal.
///
/// Parentheses and the TypeScript syntax removed by [`AnyJsExpression::omit_type_wrappers`]
/// are ignored, so `f<T>` matches `f`. Properties are compared by name,
/// so `a.b`, `a["b"]`, and ``a[`b`]`` match, and so do `a[0]` and `a["0"]`. Optional
/// chaining (`?.`) must appear at the same places on both sides, and so must parentheses that
/// end an optional chain: `(a?.b).c` doesn't match `a?.b.c`, since it throws when `a` is
/// nullish.
///
/// Calls never match, since each call can return a different value. Regular expression
/// literals never match, since each one creates a new object.
///
/// Returns `None` if the syntax tree is incomplete.
pub(crate) fn is_same_reference(left: AnyJsExpression, right: AnyJsExpression) -> Option<bool> {
    are_same_references(vec![(left, right, OptionalChaining::MustMatch)])
}

/// Returns whether `left` and `right` read the same value, like [`is_same_reference`], but
/// optional chaining may appear at different places, so `a?.b.c`, `a.b?.c`, `(a?.b).c`, and
/// `a.b.c` all match. Computed properties are still compared like [`is_same_reference`], so
/// `a[b?.c]` doesn't match `a[b.c]`.
///
/// Returns `None` if the syntax tree is incomplete.
pub(crate) fn is_equivalent_reference(
    left: AnyJsExpression,
    right: AnyJsExpression,
) -> Option<bool> {
    are_same_references(vec![(left, right, OptionalChaining::Ignored)])
}

/// Returns whether `expression` reads the variable or property that `target` assigns,
/// comparing them like [`is_equivalent_reference`].
///
/// Parentheses and TypeScript syntax around `target` are ignored, so `(a.b as T) = c` assigns
/// the property that `a?.b` reads. Targets other than a variable or a property, such as
/// destructuring patterns, never match.
///
/// Returns `None` if the syntax tree is incomplete.
pub(crate) fn is_equivalent_assignment(
    target: AnyJsAssignment,
    expression: AnyJsExpression,
) -> Option<bool> {
    let expression = expression.omit_type_wrappers()?;

    let (target_object, target_key, member) = match (
        target.omit_type_wrappers()?,
        &expression,
        AnyJsMemberExpression::cast_ref(expression.syntax()),
    ) {
        (
            AnyJsAssignment::JsIdentifierAssignment(target),
            AnyJsExpression::JsIdentifierExpression(expression),
            _,
        ) => {
            return Some(
                target.name_token().ok()?.text_trimmed()
                    == expression.name().ok()?.value_token().ok()?.text_trimmed(),
            );
        }
        (AnyJsAssignment::JsStaticMemberAssignment(target), _, Some(member)) => (
            target.object().ok()?,
            name_key(target.member().ok()?)?,
            member,
        ),
        (AnyJsAssignment::JsComputedMemberAssignment(target), _, Some(member)) => (
            target.object().ok()?,
            computed_key(target.member().ok()?)?,
            member,
        ),
        _ => return Some(false),
    };

    let mut expressions = vec![(
        target_object,
        member.object().ok()?,
        OptionalChaining::Ignored,
    )];
    if !push_same_key(target_key, member_key(&member)?, &mut expressions) {
        return Some(false);
    }
    are_same_references(expressions)
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum OptionalChaining {
    /// `?.` must appear at the same places on both sides.
    MustMatch,
    /// `?.` may appear anywhere on either side.
    Ignored,
}

/// Returns whether every pair in `expressions` reads the same value, comparing optional
/// chaining as the pair specifies, or `None` if the syntax tree is incomplete.
fn are_same_references(
    mut expressions: Vec<(AnyJsExpression, AnyJsExpression, OptionalChaining)>,
) -> Option<bool> {
    while let Some((left, right, optional_chaining)) = expressions.pop() {
        let left = left.omit_type_wrappers()?;
        let right = right.omit_type_wrappers()?;

        match (&left, &right) {
            (
                AnyJsExpression::JsIdentifierExpression(left),
                AnyJsExpression::JsIdentifierExpression(right),
            ) => {
                if left.name().ok()?.value_token().ok()?.text_trimmed()
                    != right.name().ok()?.value_token().ok()?.text_trimmed()
                {
                    return Some(false);
                }
            }
            (AnyJsExpression::JsThisExpression(_), AnyJsExpression::JsThisExpression(_))
            | (AnyJsExpression::JsSuperExpression(_), AnyJsExpression::JsSuperExpression(_)) => {}
            (
                AnyJsExpression::AnyJsLiteralExpression(left),
                AnyJsExpression::AnyJsLiteralExpression(right),
            ) => {
                if !is_same_literal(left, right)? {
                    return Some(false);
                }
            }
            _ => {
                let (Some(left), Some(right)) = (
                    AnyJsMemberExpression::cast(left.into_syntax()),
                    AnyJsMemberExpression::cast(right.into_syntax()),
                ) else {
                    return Some(false);
                };
                let (left_object, right_object) = (left.object().ok()?, right.object().ok()?);
                if optional_chaining == OptionalChaining::MustMatch
                    && (is_optional_member(&left) != is_optional_member(&right)
                        || ends_optional_chain(&left_object)?
                            != ends_optional_chain(&right_object)?)
                {
                    return Some(false);
                }
                if !push_same_key(member_key(&left)?, member_key(&right)?, &mut expressions) {
                    return Some(false);
                }
                expressions.push((left_object, right_object, optional_chaining));
            }
        }
    }

    Some(true)
}

/// Returns whether assigning to `target` writes the variable or property that `reference`
/// reads, so `a.b = 1` matches the reference `a["b"]`.
///
/// `reference` is compared as in [`is_same_reference`]. Parentheses and TypeScript syntax
/// around `target`, such as `(a as T)` or `a!`, are ignored. A reference that uses optional
/// chaining (`?.`) at its last step never matches, since an assignment target can't use it.
///
/// Returns `None` if the syntax tree is incomplete.
pub(crate) fn is_same_assignment_target(
    target: AnyJsAssignment,
    reference: AnyJsExpression,
) -> Option<bool> {
    let target = target.omit_type_wrappers()?;
    let reference = reference.omit_type_wrappers()?;

    let (target_object, target_key) = match target {
        AnyJsAssignment::JsIdentifierAssignment(target) => {
            let Some(reference) = reference.as_js_identifier_expression() else {
                return Some(false);
            };
            return Some(
                target.name_token().ok()?.text_trimmed()
                    == reference.name().ok()?.value_token().ok()?.text_trimmed(),
            );
        }
        AnyJsAssignment::JsStaticMemberAssignment(target) => {
            (target.object().ok()?, name_key(target.member().ok()?)?)
        }
        AnyJsAssignment::JsComputedMemberAssignment(target) => {
            (target.object().ok()?, computed_key(target.member().ok()?)?)
        }
        _ => return None,
    };

    let Some(reference) = AnyJsMemberExpression::cast(reference.into_syntax()) else {
        return Some(false);
    };
    let reference_object = reference.object().ok()?;
    if is_optional_member(&reference)
        || ends_optional_chain(&target_object)? != ends_optional_chain(&reference_object)?
    {
        return Some(false);
    }
    let mut expressions = vec![(target_object, reference_object, OptionalChaining::MustMatch)];
    if !push_same_key(target_key, member_key(&reference)?, &mut expressions) {
        return Some(false);
    }
    are_same_references(expressions)
}

/// Returns `false` if `left` and `right` are different properties. Otherwise returns `true`,
/// and if both are computed, pushes them to `expressions` to be compared next.
///
/// Computed properties are compared with [`OptionalChaining::MustMatch`]: a property name is
/// evaluated every time the member is read, so `a[b.c]` throws when `b` is nullish even after
/// `a[b?.c]` was checked.
fn push_same_key(
    left: MemberKey,
    right: MemberKey,
    expressions: &mut Vec<(AnyJsExpression, AnyJsExpression, OptionalChaining)>,
) -> bool {
    match (left, right) {
        (MemberKey::Static(left), MemberKey::Static(right))
        | (MemberKey::Private(left), MemberKey::Private(right)) => left == right,
        (MemberKey::Computed(left), MemberKey::Computed(right)) => {
            expressions.push((left, right, OptionalChaining::MustMatch));
            true
        }
        _ => false,
    }
}

/// Returns whether `object`, the object of a member access, is parenthesized and contains
/// optional chaining (`?.`), as in `(a?.b).c`. The parentheses end the chain, so reading `.c`
/// throws when `a` is nullish, while `a?.b.c` returns `undefined`. A non-null assertion
/// doesn't end the chain, so `a?.b!.c` continues it.
///
/// Returns `None` if the syntax tree is incomplete.
fn ends_optional_chain(object: &AnyJsExpression) -> Option<bool> {
    let chain = omit_non_null_assertions(object.clone())?;
    let inner = chain.clone().omit_type_wrappers()?;
    if chain == inner {
        return Some(false);
    }
    let mut link = inner;
    loop {
        let Some(member) = AnyJsOptionalChainExpression::cast(link.into_syntax()) else {
            return Some(false);
        };
        if member.is_optional() {
            return Some(true);
        }
        link = omit_non_null_assertions(member.object().ok()?)?;
    }
}

/// Returns `expression` without the non-null assertions (`!`) around it.
///
/// Returns `None` if the syntax tree is incomplete.
fn omit_non_null_assertions(mut expression: AnyJsExpression) -> Option<AnyJsExpression> {
    while let AnyJsExpression::TsNonNullAssertionExpression(assertion) = expression {
        expression = assertion.expression().ok()?;
    }
    Some(expression)
}

/// The property that a member expression reads.
enum MemberKey {
    /// A property whose name is known without running the code, such as `b` in `a.b`,
    /// `a["b"]`, and ``a[`b`]``.
    Static(Text),
    /// A private class member, such as `#b` in `a.#b`. It never matches a [`MemberKey::Static`]
    /// property, even `a["#b"]`.
    Private(Text),
    /// Any other computed property, such as `i` in `a[i]`.
    Computed(AnyJsExpression),
}

/// Returns `None` if the syntax tree is incomplete.
fn member_key(member: &AnyJsMemberExpression) -> Option<MemberKey> {
    match member {
        AnyJsMemberExpression::JsStaticMemberExpression(member) => name_key(member.member().ok()?),
        AnyJsMemberExpression::JsComputedMemberExpression(member) => {
            computed_key(member.member().ok()?)
        }
    }
}

/// Returns the key of the property `name` in `a.name`, with escape sequences decoded, so
/// `a.\u0062` reads the `b` property.
///
/// Returns `None` if the syntax tree is incomplete.
fn name_key(name: AnyJsName) -> Option<MemberKey> {
    Some(match name {
        AnyJsName::JsName(name) => {
            MemberKey::Static(string_value(name.value_token().ok()?.token_text_trimmed())?)
        }
        AnyJsName::JsPrivateName(name) => {
            MemberKey::Private(string_value(name.value_token().ok()?.token_text_trimmed())?)
        }
        AnyJsName::JsMetavariable(_) => return None,
    })
}

/// Returns the key of the property `property` in `a[property]`.
///
/// Returns `None` if the syntax tree is incomplete.
fn computed_key(property: AnyJsExpression) -> Option<MemberKey> {
    let property = property.omit_type_wrappers()?;
    Some(match static_property_name(&property) {
        Some(name) => MemberKey::Static(name),
        None => MemberKey::Computed(property),
    })
}

/// Returns the property name that `expression` produces when used as a computed member,
/// or `None` if it can't be determined reliably without running the code.
fn static_property_name(expression: &AnyJsExpression) -> Option<Text> {
    match expression {
        AnyJsExpression::AnyJsLiteralExpression(
            AnyJsLiteralExpression::JsStringLiteralExpression(literal),
        ) => string_value(literal.inner_string_text().ok()?),
        AnyJsExpression::AnyJsLiteralExpression(
            AnyJsLiteralExpression::JsNumberLiteralExpression(literal),
        ) => {
            let value = number_value(literal)?;
            // Rust prints these numbers the same way as JavaScript. JavaScript switches to
            // exponent notation outside this range, so `a[1e21]` reads the `"1e+21"` property.
            (value == 0.0 || (1e-6..1e21).contains(&value)).then(|| value.to_string().into())
        }
        AnyJsExpression::JsTemplateExpression(template) if template.tag().is_none() => {
            let mut elements = template.elements().into_iter();
            match (elements.next(), elements.next()) {
                (None, _) => Some(Text::new_static("")),
                (Some(AnyJsTemplateElement::JsTemplateChunkElement(chunk)), None) => {
                    string_value(chunk.template_chunk_token().ok()?.token_text_trimmed())
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_optional_member(member: &AnyJsMemberExpression) -> bool {
    match member {
        AnyJsMemberExpression::JsStaticMemberExpression(member) => member.is_optional(),
        AnyJsMemberExpression::JsComputedMemberExpression(member) => member.is_optional(),
    }
}

/// Returns `None` if the syntax tree is incomplete.
fn is_same_literal(left: &AnyJsLiteralExpression, right: &AnyJsLiteralExpression) -> Option<bool> {
    Some(match (left, right) {
        (
            AnyJsLiteralExpression::JsBigintLiteralExpression(left),
            AnyJsLiteralExpression::JsBigintLiteralExpression(right),
        ) => {
            canonicalize_js_bigint_literal(left.value_token().ok()?.text_trimmed())?
                == canonicalize_js_bigint_literal(right.value_token().ok()?.text_trimmed())?
        }
        (
            AnyJsLiteralExpression::JsBooleanLiteralExpression(left),
            AnyJsLiteralExpression::JsBooleanLiteralExpression(right),
        ) => left.value_token().ok()?.text_trimmed() == right.value_token().ok()?.text_trimmed(),
        (
            AnyJsLiteralExpression::JsNullLiteralExpression(_),
            AnyJsLiteralExpression::JsNullLiteralExpression(_),
        ) => true,
        (
            AnyJsLiteralExpression::JsNumberLiteralExpression(left),
            AnyJsLiteralExpression::JsNumberLiteralExpression(right),
        ) => number_value(left)? == number_value(right)?,
        (
            AnyJsLiteralExpression::JsStringLiteralExpression(left),
            AnyJsLiteralExpression::JsStringLiteralExpression(right),
        ) => {
            let left = left.inner_string_text().ok()?;
            let right = right.inner_string_text().ok()?;
            match (string_value(left.clone()), string_value(right.clone())) {
                (Some(left), Some(right)) => left == right,
                // The same source text always has the same value.
                _ => left == right,
            }
        }
        _ => false,
    })
}

/// Returns `None` if the syntax tree is incomplete.
fn number_value(literal: &JsNumberLiteralExpression) -> Option<f64> {
    parse_js_number_with_single_rounding(literal.value_token().ok()?.text_trimmed())
}

/// Returns the value of the string whose source text, without quotes, is `text`.
///
/// Returns `None` if `text` contains an escape sequence that [`unescape_js_string`] can't
/// decode correctly: a legacy octal escape such as `\1` or `\01`, or an escape for half of a
/// surrogate pair such as `\uD83D`.
pub(crate) fn string_value(text: TokenText) -> Option<Text> {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        match chars.next() {
            Some('1'..='7') => return None,
            Some('0') if chars.peek().is_some_and(char::is_ascii_digit) => return None,
            Some('u') => {
                let code_point = if chars.next_if_eq(&'{').is_some() {
                    let digits: String = chars.by_ref().take_while(|c| *c != '}').collect();
                    u32::from_str_radix(&digits, 16).ok()
                } else {
                    let digits: String = chars.by_ref().take(4).collect();
                    u32::from_str_radix(&digits, 16).ok()
                };
                if code_point.is_none_or(|code_point| (0xD800..=0xDFFF).contains(&code_point)) {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(unescape_js_string(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_js_parser::{JsParserOptions, parse};
    use biome_js_syntax::JsExpressionStatement;
    use biome_languages::JsFileSource;

    /// Returns the expressions of the first two statements of `source`.
    fn parse_pair(source: &str) -> (AnyJsExpression, AnyJsExpression) {
        let root = parse(source, JsFileSource::ts(), JsParserOptions::default()).tree();
        let mut expressions = root
            .syntax()
            .descendants()
            .filter_map(JsExpressionStatement::cast)
            .map(|statement| statement.expression().unwrap());
        (expressions.next().unwrap(), expressions.next().unwrap())
    }

    #[test]
    fn compare_optional_chaining() {
        // (source, is_same_reference, is_equivalent_reference)
        const CASES: &[(&str, bool, bool)] = &[
            ("a?.b.c; a?.b.c;", true, true),
            ("a.b.c; a?.b.c;", false, true),
            ("(a.b).c; a.b.c;", true, true),
            ("(a?.b).c; (a?.b).c;", true, true),
            ("(a?.b).c; a?.b.c;", false, true),
            ("(a?.b as T).c; a?.b.c;", false, true),
            ("(a?.b)!.c; a?.b.c;", false, true),
            ("a?.b!.c; a?.b.c;", true, true),
            ("(a?.b!.c).d; a?.b.c.d;", false, true),
            ("(a!?.b!).c; a?.b.c;", false, true),
            ("(a?.b); a?.b;", true, true),
            ("a[b?.c]; a[b?.c];", true, true),
            ("a[b?.c]; a[b.c];", false, false),
            ("a?.[b.c]; a[b.c];", false, true),
            ("a[(b?.c).d]; a[b?.c.d];", false, false),
        ];
        for (source, same, equivalent) in CASES {
            let (left, right) = parse_pair(source);
            assert_eq!(
                is_same_reference(left.clone(), right.clone()),
                Some(*same),
                "is_same_reference: {source}"
            );
            assert_eq!(
                is_equivalent_reference(left, right),
                Some(*equivalent),
                "is_equivalent_reference: {source}"
            );
        }
    }

    #[test]
    fn compare_escaped_names() {
        // (source, is_same_reference)
        const CASES: &[(&str, bool)] = &[
            (r"a.\u0062; a.b;", true),
            (r"a.\u{62}; a.b;", true),
            (r#"a.\u0062; a["b"];"#, true),
            (r#"a.\u0062; a["\\u0062"];"#, false),
            (r#"a.b; a["\\u0062"];"#, false),
            (r"class C { #b; m() { this.#\u0062; this.#b; } }", true),
        ];
        for (source, same) in CASES {
            let (left, right) = parse_pair(source);
            assert_eq!(
                is_same_reference(left, right),
                Some(*same),
                "is_same_reference: {source}"
            );
        }
    }

    #[test]
    fn compare_assignment_optional_chaining() {
        // (source, is_same_assignment_target, is_equivalent_assignment)
        const CASES: &[(&str, bool, bool)] = &[
            ("a.b.c = 1; a.b.c;", true, true),
            ("a.b.c = 1; a?.b.c;", false, true),
            ("(a?.b).c = 1; (a?.b).c;", true, true),
            ("(a?.b).c = 1; a?.b.c;", false, true),
            ("(a?.b!.c).d = 1; a?.b.c.d;", false, true),
            ("a[b?.c] = 1; a[b?.c];", true, true),
            ("a[b.c] = 1; a[b?.c];", false, false),
            ("a! = 1; a;", true, true),
            ("(a.b as T) = 1; a.b;", true, true),
            ("(<T>a.b) = 1; a?.b;", false, true),
            ("(a.b! satisfies T) = 1; (a as U).b;", true, true),
        ];
        for (source, same, equivalent) in CASES {
            let (assignment, reference) = parse_pair(source);
            let target = assignment
                .as_js_assignment_expression()
                .unwrap()
                .left()
                .unwrap();
            let target = AnyJsAssignment::cast(target.into_syntax()).unwrap();
            assert_eq!(
                is_same_assignment_target(target.clone(), reference.clone()),
                Some(*same),
                "is_same_assignment_target: {source}"
            );
            assert_eq!(
                is_equivalent_assignment(target, reference),
                Some(*equivalent),
                "is_equivalent_assignment: {source}"
            );
        }
    }
}
