use crate::services::typed::Typed;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_syntax::{
    AnyJsExpression, AnyJsLiteralExpression, JsComputedMemberAssignment,
    JsComputedMemberExpression, JsLanguage, JsPostUpdateExpression, JsPreUpdateExpression,
    JsStaticMemberAssignment, JsStaticMemberExpression,
};
use biome_js_type_info::AnyTypeKind;
use biome_rowan::{AstNode, SyntaxKindSet, TextRange, declare_node_union};
use biome_rule_options::no_unsafe_member_access::NoUnsafeMemberAccessOptions;

declare_lint_rule! {
    /// Disallow accessing members of a value typed as `any`.
    ///
    /// TypeScript doesn't check how values typed as `any` are used. Reading or
    /// writing a property of such a value is never checked, so a typo in the
    /// property name, or a value that is actually `null` or `undefined`, is only
    /// discovered when the code runs.
    ///
    /// This rule reports property accesses such as `value.name` and
    /// `value["name"]` when `value` is typed as `any`. In a chain such as
    /// `value.a.b.c`, only the first unsafe access is reported. The rule also
    /// reports computed accesses such as `object[key]` when `key` is typed as
    /// `any`, because TypeScript can't check which property is accessed.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic,file=invalid-static.ts
    /// declare const value: any;
    /// value.name;
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-computed.ts
    /// declare const value: any;
    /// value["name"];
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-nested.ts
    /// declare const config: { options: any };
    /// config.options.verbose;
    /// ```
    ///
    /// ```ts,expect_diagnostic,file=invalid-computed-key.ts
    /// declare const key: any;
    /// const scores = { alice: 1, bob: 2 };
    /// scores[key];
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// declare const user: { name: string };
    /// user.name;
    /// user["name"];
    ///
    /// declare const key: "alice" | "bob";
    /// const scores = { alice: 1, bob: 2 };
    /// scores[key];
    ///
    /// declare const items: string[];
    /// items[0];
    /// ```
    ///
    /// ## See Also
    ///
    /// - If you want to disallow writing the `any` type, see [`noExplicitAny`](https://biomejs.dev/linter/rules/no-explicit-any/).
    /// - If you want to disallow returning values typed as `any`, see [`noUnsafeReturn`](https://biomejs.dev/linter/rules/no-unsafe-return/).
    pub NoUnsafeMemberAccess {
        version: "2.6.11",
        name: "noUnsafeMemberAccess",
        language: "ts",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::EslintTypeScript("no-unsafe-member-access").same()],
        domains: &[RuleDomain::Types],
    }
}

declare_node_union! {
    /// A member access that reads or assigns a property: `a.b`, `a[b]`, or
    /// either of them as an assignment target.
    pub AnyJsMemberAccess =
        JsStaticMemberExpression
        | JsComputedMemberExpression
        | JsStaticMemberAssignment
        | JsComputedMemberAssignment
}

/// What makes a member access unsafe.
#[derive(Clone, Copy)]
pub enum UnsafeMemberAccess {
    /// The accessed object is typed as `any`.
    Object,
    /// The key of a computed access is typed as `any`.
    ComputedKey,
}

impl Rule for NoUnsafeMemberAccess {
    type Query = Typed<AnyJsMemberAccess>;
    type State = UnsafeMemberAccess;
    type Signals = Box<[Self::State]>;
    type Options = NoUnsafeMemberAccessOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let access = ctx.query();
        let is_object_unsafe = access.object().is_some_and(|object| {
            let object = object.omit_parentheses();
            // In `value.a.b` with `value` typed as `any`, only `.a` is
            // reported, because `.b` is unsafe for the same reason.
            is_any(ctx, &object)
                && !AnyJsMemberAccess::cast_ref(object.syntax()).is_some_and(|inner| {
                    inner.object().is_some_and(|inner| is_any(ctx, &inner))
                })
        });

        let is_key_unsafe = access.computed_key().is_some_and(|key| {
            let key = key.omit_parentheses();
            // Literals are never `any`, and update expressions such as `i++`
            // always produce a number.
            !SKIPPED_KEY_KINDS.matches(key.syntax().kind()) && is_any(ctx, &key)
        });

        [
            is_object_unsafe.then_some(UnsafeMemberAccess::Object),
            is_key_unsafe.then_some(UnsafeMemberAccess::ComputedKey),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn diagnostic(ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let range = ctx.query().member_range()?;
        Some(match state {
            UnsafeMemberAccess::Object => RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This property is accessed on a value of type "<Emphasis>"any"</Emphasis>"."
                },
            )
            .note(markup! {
                "TypeScript doesn't check values of type "<Emphasis>"any"</Emphasis>", so a misspelled property or a value that is "<Emphasis>"null"</Emphasis>" or "<Emphasis>"undefined"</Emphasis>" is only found when the code runs."
            })
            .note(markup! {
                "Give the value a specific type. If the type isn't known in advance, use "<Emphasis>"unknown"</Emphasis>" and check the value before accessing its properties."
            }),
            UnsafeMemberAccess::ComputedKey => RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                    "This property name is a value of type "<Emphasis>"any"</Emphasis>"."
                },
            )
            .note(markup! {
                "TypeScript doesn't check values of type "<Emphasis>"any"</Emphasis>", so it can't check which property is accessed."
            })
            .note(markup! {
                "Give the property name a specific type, such as "<Emphasis>"string"</Emphasis>", "<Emphasis>"number"</Emphasis>", or a union of the object's property names."
            }),
        })
    }
}

impl AnyJsMemberAccess {
    fn object(&self) -> Option<AnyJsExpression> {
        match self {
            Self::JsStaticMemberExpression(member) => member.object(),
            Self::JsComputedMemberExpression(member) => member.object(),
            Self::JsStaticMemberAssignment(member) => member.object(),
            Self::JsComputedMemberAssignment(member) => member.object(),
        }
        .ok()
    }

    fn computed_key(&self) -> Option<AnyJsExpression> {
        match self {
            Self::JsComputedMemberExpression(member) => member.member().ok(),
            Self::JsComputedMemberAssignment(member) => member.member().ok(),
            Self::JsStaticMemberExpression(_) | Self::JsStaticMemberAssignment(_) => None,
        }
    }

    /// Returns the range of the accessed property: the name after `.`, or the
    /// key between the brackets.
    fn member_range(&self) -> Option<TextRange> {
        Some(match self {
            Self::JsStaticMemberExpression(member) => member.member().ok()?.range(),
            Self::JsComputedMemberExpression(member) => member.member().ok()?.range(),
            Self::JsStaticMemberAssignment(member) => member.member().ok()?.range(),
            Self::JsComputedMemberAssignment(member) => member.member().ok()?.range(),
        })
    }
}

/// Keys of computed accesses whose type is never `any`.
const SKIPPED_KEY_KINDS: SyntaxKindSet<JsLanguage> = AnyJsLiteralExpression::KIND_SET
    .union(JsPreUpdateExpression::KIND_SET)
    .union(JsPostUpdateExpression::KIND_SET);

fn is_any(ctx: &RuleContext<NoUnsafeMemberAccess>, expression: &AnyJsExpression) -> bool {
    ctx.type_of_expression(expression)
        .is_some_and(|ty| ty.any_type_kind() == Some(AnyTypeKind::Any))
}
