use crate::{JsRuleAction, services::typed::Typed};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_syntax::{
    AnyTsType, JsCallExpression, JsExtendsClause, JsNewExpression, JsSyntaxKind,
    JsTemplateExpression, T, TsReferenceType, TsTypeArguments, jsx_ext::AnyJsxElement,
};
use biome_parser::token_set;
use biome_rowan::{
    AstNode, BatchMutationExt, Direction, TextRange, TriviaPieceKind, declare_node_union,
};
use biome_rule_options::no_useless_type_arguments::NoUselessTypeArgumentsOptions;

declare_lint_rule! {
    /// Disallow a trailing type argument that repeats its type parameter's default.
    ///
    /// Repeating a default makes it harder to see which types you chose to override.
    /// The rule checks the last type argument because TypeScript requires earlier
    /// arguments to stay in place when you specify a later one.
    ///
    /// The fix removes all trailing arguments that repeat their defaults and
    /// any empty angle brackets. Review the fix on calls because TypeScript may infer a
    /// different type from the values you pass.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// function create<T = number>() {}
    /// create<number>();
    /// ```
    ///
    /// ```ts,expect_diagnostic
    /// interface Pair<T, U = string> {}
    /// type Entry = Pair<number, string>;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// function create<T = number>() {}
    /// create();
    /// create<string>();
    ///
    /// interface Pair<T, U = string> {}
    /// type Entry = Pair<number>;
    /// type Flags = Pair<number, boolean>;
    /// ```
    pub NoUselessTypeArguments {
        version: "next",
        name: "noUselessTypeArguments",
        language: "ts",
        recommended: false,
        sources: &[RuleSource::EslintTypeScript("no-unnecessary-type-arguments").same()],
        domains: &[RuleDomain::Types],
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoUselessTypeArguments {
    type Query = Typed<TsTypeArguments>;
    type State = (TextRange, AnyTsType);
    type Signals = Option<Self::State>;
    type Options = NoUselessTypeArgumentsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let arguments = ctx.query().ts_type_argument_list();
        // A trailing comma can leave a missing slot at the end of the separated list.
        // Each argument before the last occupies two slots with its comma.
        let argument = AnyTsType::cast(arguments.syntax().last_child()?)?;
        let owner = ctx.query().parent::<AnyTypeArgumentOwner>()?;
        let target = match &owner {
            AnyTypeArgumentOwner::JsCallExpression(call) => {
                ctx.type_of_expression(&call.callee().ok()?)?
            }
            AnyTypeArgumentOwner::JsTemplateExpression(template) => {
                ctx.type_of_expression(&template.tag()?)?
            }
            AnyTypeArgumentOwner::JsNewExpression(new) => {
                ctx.type_of_expression(&new.callee().ok()?)?
            }
            AnyTypeArgumentOwner::JsExtendsClause(extends) => {
                ctx.type_of_expression(&extends.super_class().ok()?)?
            }
            AnyTypeArgumentOwner::TsReferenceType(reference) => {
                ctx.type_of_ts_name(&reference.name().ok()?)?
            }
            AnyTypeArgumentOwner::AnyJsxElement(element) => {
                ctx.type_of_jsx_reference(element.name().ok()?.as_jsx_reference_identifier()?)?
            }
        };

        // JSX resolves a callable component before considering its constructor.
        // All defaults in the edit must come from the same signature.
        let jsx_call =
            matches!(owner, AnyTypeArgumentOwner::AnyJsxElement(_)) && target.is_callable()?;
        let mut first = None;
        for sibling in argument.syntax().siblings(Direction::Prev) {
            let candidate = AnyTsType::cast(sibling)?;
            let index = candidate.syntax().index() / 2;
            let default = match owner {
                AnyTypeArgumentOwner::JsCallExpression(_)
                | AnyTypeArgumentOwner::JsTemplateExpression(_) => {
                    target.call_type_parameter_default(index)
                }
                AnyTypeArgumentOwner::JsNewExpression(_)
                | AnyTypeArgumentOwner::JsExtendsClause(_) => {
                    target.constructor_type_parameter_default(index)
                }
                AnyTypeArgumentOwner::TsReferenceType(_) => target.type_parameter_default(index),
                AnyTypeArgumentOwner::AnyJsxElement(_) if jsx_call => {
                    target.call_type_parameter_default(index)
                }
                AnyTypeArgumentOwner::AnyJsxElement(_) => {
                    target.constructor_type_parameter_default(index)
                }
            };
            if !default.is_some_and(|ty| {
                ty.matches_type_argument(&candidate, |name| ctx.type_of_ts_name(name))
            }) {
                break;
            }
            first = Some(candidate);
        }
        Some((argument.range(), first?))
    }

    fn diagnostic(_ctx: &RuleContext<Self>, (range, _): &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                *range,
                markup! { "This type argument repeats the default for its type parameter." },
            )
            .note(markup! { "Omitting the default makes the types you override easier to see." }),
        )
    }

    fn action(ctx: &RuleContext<Self>, (range, first): &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query();
        let mut mutation = ctx.root().begin();
        if first.syntax().index() == 0 {
            if node.syntax().has_inner_comments() {
                return None;
            }
            // The brackets can be the only separator in `Box<number>extends`.
            if let Some(next) = node.r_angle_token().ok()?.next_token()
                && (next.kind().is_keyword()
                    || token_set![T![ident], JsSyntaxKind::JSX_IDENT].contains(next.kind()))
                && node.range().end() == next.text_trimmed_range().start()
                && let Some(previous) = node.l_angle_token().ok()?.prev_token()
                && node.range().start() == previous.text_trimmed_range().end()
            {
                mutation.replace_token_discard_trivia(
                    next.clone(),
                    next.with_leading_trivia([(TriviaPieceKind::Whitespace, " ")]),
                );
                mutation.remove_node(node.clone());
            } else {
                mutation.remove_node_keep_trivia(node.clone());
            }
        } else {
            let before = first.syntax().prev_sibling_or_token()?;
            for element in
                std::iter::once(before).chain(first.syntax().siblings_with_tokens(Direction::Next))
            {
                if let Some(token) = element.as_token() {
                    if token.kind() != T![,]
                        || token.has_leading_comments()
                        || token.has_trailing_comments()
                    {
                        return None;
                    }
                } else if element.as_node()?.has_comments_descendants() {
                    return None;
                }
                mutation.remove_element(element);
            }
        }
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            if first.range() == *range {
                markup! { "Remove the redundant type argument." }
            } else {
                markup! { "Remove the redundant type arguments." }
            },
            mutation,
        ))
    }
}

// Standalone instantiation expressions such as `const g = f<number>`
// specialize the function even when the argument matches the default.
declare_node_union! {
    AnyTypeArgumentOwner = JsCallExpression | JsNewExpression | JsTemplateExpression
        | JsExtendsClause | TsReferenceType | AnyJsxElement
}
