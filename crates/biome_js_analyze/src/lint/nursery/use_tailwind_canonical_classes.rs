use crate::JsRuleAction;
use crate::tailwind::{AnyTailwindClassString, apply_fixed_class_string, host_range};
use biome_analyze::{
    FixKind, Rule, RuleAction, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_rowan::{AstNode, BatchMutationExt};
use biome_rule_options::use_tailwind_canonical_classes::UseTailwindCanonicalClassesOptions;
use biome_tailwind_logic::syntax_service::TailwindSyntax;
use biome_tailwind_logic::tailwind_v4::TailwindDesignSystem;
use biome_tailwind_logic::use_tailwind_canonical_classes::{
    CanonicalClass, CanonicalForm, canonical_classes,
};
use std::sync::Arc;

declare_lint_rule! {
    /// Enforce the shortest form of Tailwind CSS classes that have several equivalent spellings.
    ///
    /// Tailwind CSS accepts some classes in a longer and a shorter form that generate the same CSS.
    /// This rule reports the longer form, so that every class in a project is written the same way.
    /// It checks these cases:
    ///
    /// | Class | Shorter form |
    /// | --- | --- |
    /// | `data-[open]:flex` | `data-open:flex` |
    /// | `aria-[checked="true"]:flex` | `aria-checked:flex` |
    /// | `supports-[gap]:flex` | `supports-gap:flex` |
    /// | `bg-red-500/[50%]`, `bg-red-500/[0.5]` | `bg-red-500/50` |
    /// | `bg-red-500/100`, `bg-red-500/[100%]` | `bg-red-500` |
    /// | `bg-[color:red]` | `bg-[red]` |
    ///
    /// The `data-*`, `aria-*`, and `supports-*` variants are also reported inside
    /// `group-*`, `peer-*`, `not-*`, `has-*`, and `in-*`, as in `group-data-[open]:flex`.
    /// A value keeps its square brackets when it holds anything other than
    /// letters, digits, and `-`, such as `data-[state=open]` or `data-[a_b]`.
    ///
    /// The part after `/` is only reported when it sets the opacity of a color.
    /// Tailwind CSS reads a bare number after `/` as a percentage,
    /// so `/50` means 50%, and an opacity of 100% doesn't change the color.
    /// Other modifiers, such as the line height in `text-lg/[1.5]`, aren't reported.
    /// When your stylesheet defines an opacity value such as `--opacity-50`,
    /// `/50` reads that value instead, so the rule doesn't suggest it.
    ///
    /// A type hint, such as `color:` in `bg-[color:red]`, tells Tailwind CSS how to read a value.
    /// The rule reports the hint when Tailwind CSS reads the value the same way without it.
    /// It keeps hints that change the CSS, such as `length:` in `bg-[length:10px]`,
    /// because `bg-[10px]` sets the background position instead of its size.
    ///
    /// This rule only applies to Tailwind CSS v4.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="data-[open]:flex" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="bg-red-500/[50%]" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="bg-[color:#008cc0]" />;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <div className="data-open:flex data-[state=open]:flex bg-red-500/50 bg-[#008cc0]" />;
    /// <div className="text-lg/[1.5] bg-[length:10px]" />;
    /// ```
    ///
    /// ## Recognized class strings
    ///
    /// This rule checks the attributes and functions recognized by the top-level
    /// [`tailwind` configuration](https://biomejs.dev/reference/configuration/#tailwind).
    ///
    /// ## See Also
    ///
    /// - To use the shorthand for CSS variables, as in `bg-(--brand)`, see [`useTailwindVariablesShorthand`](https://biomejs.dev/linter/rules/use-tailwind-variables-shorthand/).
    /// - To combine classes such as `mt-2 mb-2` into `my-2`, see [`useTailwindShorthandClasses`](https://biomejs.dev/linter/rules/use-tailwind-shorthand-classes/).
    /// - To replace utilities that Tailwind CSS renamed, see [`noTailwindLegacyUtilities`](https://biomejs.dev/linter/rules/no-tailwind-legacy-utilities/).
    ///
    pub UseTailwindCanonicalClasses {
        version: "next",
        name: "useTailwindCanonicalClasses",
        language: "jsx",
        domains: &[RuleDomain::Tailwind, RuleDomain::Project],
        sources: &[RuleSource::EslintBetterTailwindcss("enforce-canonical-classes").inspired()],
        recommended: true,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for UseTailwindCanonicalClasses {
    type Query = TailwindSyntax<AnyTailwindClassString>;
    type State = CanonicalClass;
    type Signals = Box<[Self::State]>;
    type Options = UseTailwindCanonicalClassesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let query = ctx.query();
        if query.tailwind_has_errors() {
            return Box::default();
        }
        let design: &TailwindDesignSystem = match ctx.get_service::<Arc<TailwindDesignSystem>>() {
            Some(design) => design,
            None => TailwindDesignSystem::default_ref(),
        };
        canonical_classes(&query.tailwind_root().candidates(), design)
            .into_iter()
            .filter(|class| !query.touches_partial_class(class.range()))
            .collect()
    }

    fn diagnostic(ctx: &RuleContext<Self>, class: &Self::State) -> Option<RuleDiagnostic> {
        let original = class.candidate.syntax().text_trimmed();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                host_range(ctx.query().node(), class.range())?,
                markup! {
                    "The Tailwind CSS class "<Emphasis>{format_args!("{original}")}</Emphasis>" has a shorter form."
                },
            )
            .note(match class.form {
                CanonicalForm::BareVariantValue(_) => markup! {
                    "Tailwind CSS accepts this variant value without square brackets and generates the same CSS."
                },
                CanonicalForm::BareOpacity(_) => markup! {
                    "Tailwind CSS reads a number after "<Emphasis>"/"</Emphasis>" as a percentage of opacity, so the square brackets aren't needed."
                },
                CanonicalForm::FullOpacity => markup! {
                    "An opacity of 100% doesn't change the color, so Tailwind CSS generates the same CSS without it."
                },
                CanonicalForm::RedundantTypeHint => markup! {
                    "Tailwind CSS already reads this value as this type, so the type hint doesn't change the CSS."
                },
            })
            .note(markup! {
                "Use "<Emphasis>{class.canonical_text()}</Emphasis>" instead."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, class: &Self::State) -> Option<JsRuleAction> {
        let fixed = class.fixed_class_string(&ctx.query().tailwind_root())?;
        let mut mutation = ctx.root().begin();
        apply_fixed_class_string(
            &mut mutation,
            ctx.query().node(),
            &fixed,
            ctx.preferred_quote(),
            ctx.preferred_jsx_quote(),
        );
        Some(RuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Use the shorter form." }.to_owned(),
            mutation,
        ))
    }
}
