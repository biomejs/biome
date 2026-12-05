use crate::services::typed::Typed;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_syntax::JsCallExpression;
use biome_rowan::{AstNode, AstSeparatedList};
use biome_rule_options::use_regexp_exec::UseRegexpExecOptions;

declare_lint_rule! {
    /// Enforce `RegExp#exec` over `String#match` if no global flag is provided.
    ///
    /// String#match is defined to work the same as RegExp#exec when the regular expression does not include the g flag.
    /// Keeping to consistently using one of the two can help improve code readability.
    ///
    /// RegExp#exec may also be slightly faster than String#match; this is the reason to choose it as the preferred usage.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,file=invalid.ts,expect_diagnostic
    /// 'something'.match(/thing/);
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// /thing/.exec('something');
    /// ```
    ///
    pub UseRegexpExec {
        version: "2.3.9",
        name: "useRegexpExec",
        language: "js",
        recommended: false,
        sources: &[RuleSource::EslintTypeScript("prefer-regexp-exec").same(), RuleSource::EslintRegexp("prefer-regexp-exec").same()],
        domains: &[RuleDomain::Types],
    }
}

impl Rule for UseRegexpExec {
    type Query = Typed<JsCallExpression>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = UseRegexpExecOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        let binding = node.callee().ok()?.omit_parentheses();
        let callee = binding.as_js_static_member_expression()?;

        if callee
            .member()
            .ok()?
            .as_js_name()?
            .value_token()
            .ok()?
            .text_trimmed()
            != "match"
        {
            return None;
        }

        let call_object = callee.object().ok()?;
        // In an optional chain, a `null` or `undefined` receiver skips the call,
        // so only the remaining variants need to be strings.
        let is_optional_chain = callee.is_optional_chain();
        if !ctx.type_of_expression(&call_object).is_some_and(|ty| {
            if is_optional_chain {
                ty.is_all_string_like_or_nullish()
            } else {
                ty.is_string_or_string_literal()
            }
        }) {
            return None;
        }

        let args = node.arguments().ok()?.args();
        let first_arg = args.first()?.ok()?;
        let express = first_arg.as_any_js_expression()?;

        if ctx
            .type_of_expression(express)
            .is_some_and(|ty| ty.is_regexp_literal_without_global_flag())
        {
            return Some(());
        }

        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "This call uses "<Emphasis>"String#match()"</Emphasis>" with a regular expression."
                },
            )
            .note(markup! {
                <Emphasis>"RegExp#exec()"</Emphasis>" communicates the regex operation more directly and keeps this pattern consistent."
            })
            .note(markup! {
                "Use "<Emphasis>"RegExp#exec()"</Emphasis>" instead."
            }),
        )
    }
}
