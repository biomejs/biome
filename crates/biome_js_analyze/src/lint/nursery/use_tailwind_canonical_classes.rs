use crate::JsRuleAction;
use crate::tailwind::{AnyTailwindClassString, apply_fixed_class_string, host_range};
use biome_analyze::{
    FixKind, Rule, RuleAction, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Applicability;
use biome_rowan::{AstNode, BatchMutationExt};
use biome_rule_options::use_tailwind_canonical_classes::UseTailwindCanonicalClassesOptions;
use biome_tailwind_logic::syntax_service::TailwindSyntax;
use biome_tailwind_logic::tailwind_v4::{
    CanonicalContext, TailwindDesignSystem, TailwindVersion, UtilityRewriteKind,
};
use biome_tailwind_logic::use_tailwind_canonical_classes::{
    CanonicalClass, CanonicalForm, auto_fix, canonical_candidate, canonical_classes,
};
use biome_package::PackageJson;
use camino::Utf8PathBuf;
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
    /// | `rounded-(--radius-lg)` | `rounded-lg` |
    /// | `w-[calc(var(--spacing)*4)]` | `w-4` |
    /// | `z-[10]`, `border-[2px]`, `w-[100%]` | `z-10`, `border-2`, `w-full` |
    /// | `[display:flex]`, `[width:10vw]` | `flex`, `w-[10vw]` |
    ///
    /// An arbitrary value is reported when a theme key, a bare value, or a utility
    /// generates the same CSS, as `rounded-lg` does for `rounded-(--radius-lg)`.
    /// An arbitrary property is reported when a utility sets the same property,
    /// as `flex` does for `[display:flex]`.
    /// A value in square brackets that only holds a variable, as in `rounded-[var(--radius-lg)]`,
    /// is left to [`useTailwindVariablesShorthand`](https://biomejs.dev/linter/rules/use-tailwind-variables-shorthand/),
    /// which writes it as `rounded-(--radius-lg)`.
    ///
    /// Some utilities were added after Tailwind CSS v4.0, such as `inset-s-*` in v4.2.
    /// When the `tailwindcss` version range in the closest `package.json` allows a release
    /// that doesn't have the shorter form yet, this rule doesn't suggest it.
    ///
    /// ### Theme values
    ///
    /// An arbitrary value that equals the value of a theme key is reported as well,
    /// as `rounded-[0.5rem]` is for `rounded-lg`, `bg-[#000]` for `bg-black`,
    /// and `w-[1rem]` for `w-4`, a multiple of `--spacing`.
    /// The rule reads the values from your stylesheet when it's configured, and doesn't
    /// suggest a key when several keys hold the value.
    /// A value in `px` matches a theme value in `rem` at the root font size
    /// of the `rootFontSize` option, so `w-[16px]` is reported for `w-4` too.
    ///
    /// The fix of these classes is unsafe: the shorter form reads the theme variable,
    /// such as `var(--radius-lg)`, so the CSS differs where the variable has another value.
    /// For the same reason, the fix of `rounded-(--radius-lg)` is unsafe when your stylesheet
    /// declares `--radius-lg` in `@theme inline` or `@theme reference`,
    /// because `rounded-lg` then doesn't read `var(--radius-lg)` as written.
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
    /// ```jsx,expect_diagnostic
    /// <div className="rounded-(--radius-lg)" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="[display:flex]" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="rounded-[0.5rem]" />;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <div className="data-open:flex data-[state=open]:flex bg-red-500/50 bg-[#008cc0]" />;
    /// <div className="text-lg/[1.5] bg-[length:10px]" />;
    /// <div className="rounded-lg flex w-4 rounded-[0.4rem] text-[1.125rem]" />;
    /// ```
    ///
    /// ## Options
    ///
    /// ### `rootFontSize`
    ///
    /// Type: `number`
    ///
    /// Default: `16`
    ///
    /// The size of `1rem` in pixels. The rule uses it to compare values in `px`
    /// with theme values in `rem`, as Tailwind CSS IntelliSense does.
    /// Use `0` to never compare `px` with `rem`.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "rootFontSize": 10
    ///     }
    /// }
    /// ```
    ///
    /// ```jsx,use_options,expect_diagnostic
    /// <div className="w-[10px]" />;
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
        let candidates = query.tailwind_root().candidates();
        let mut context = CanonicalContext {
            design,
            root_font_size: f64::from(ctx.options().root_font_size()),
            oldest_version: TailwindVersion::NEWEST,
        };
        let mut classes = canonical_classes(&candidates, &context);
        // Some forms are newer than the oldest release the project can
        // install. Looking up the manifest clones it, so skip that when no
        // form depends on the release.
        if classes
            .iter()
            .any(|class| matches!(class.form, CanonicalForm::Utility(..)))
        {
            let manifest =
                ctx.get_service::<Option<(Utf8PathBuf, Arc<PackageJson>)>>()
                    .and_then(|manifest| manifest.as_ref().map(|(_, manifest)| manifest.clone()));
            context.oldest_version = TailwindVersion::oldest_v4_allowed_by(manifest.as_deref());
            if context.oldest_version != TailwindVersion::NEWEST {
                classes = canonical_classes(&candidates, &context);
            }
        }
        classes
            .into_iter()
            .filter(|class| !query.touches_partial_class(class.range()))
            .collect()
    }

    fn diagnostic(ctx: &RuleContext<Self>, class: &Self::State) -> Option<RuleDiagnostic> {
        let original = class.candidate.syntax().text_trimmed();
        let canonical = canonical_candidate(class)?;
        let canonical = canonical.syntax().text_trimmed();
        let diagnostic = RuleDiagnostic::new(
            rule_category!(),
            host_range(ctx.query().node(), class.range())?,
            markup! {
                "The Tailwind CSS class "<Emphasis>{format_args!("{original}")}</Emphasis>" has a shorter form."
            },
        );
        let diagnostic = match &class.form {
            CanonicalForm::BareVariantValue(..) => diagnostic.note(markup! {
                "Tailwind CSS accepts this variant value without square brackets and generates the same CSS."
            }),
            CanonicalForm::BareOpacity(..) => diagnostic.note(markup! {
                "Tailwind CSS reads a number after "<Emphasis>"/"</Emphasis>" as a percentage of opacity, so the square brackets aren't needed."
            }),
            CanonicalForm::FullOpacity(_) => diagnostic.note(markup! {
                "An opacity of 100% doesn't change the color, so Tailwind CSS generates the same CSS without it."
            }),
            CanonicalForm::RedundantTypeHint(_) => diagnostic.note(markup! {
                "Tailwind CSS already reads this value as this type, so the type hint doesn't change the CSS."
            }),
            CanonicalForm::Utility(_, UtilityRewriteKind::SameCss) => diagnostic.note(markup! {
                "Tailwind CSS generates the same CSS for the shorter form."
            }),
            CanonicalForm::Utility(_, UtilityRewriteKind::ThemeValue) => diagnostic.note(markup! {
                "Your theme defines this value, as a theme key or as a multiple of the spacing scale. The shorter form takes it from the theme, so the CSS can differ where a theme variable has another value."
            }),
            CanonicalForm::Utility(_, UtilityRewriteKind::InlineVariable) => diagnostic.note(markup! {
                "Your stylesheet declares this theme variable in "<Emphasis>"@theme inline"</Emphasis>" or "<Emphasis>"@theme reference"</Emphasis>", so the shorter form writes its value in place of the variable, or as a fallback of it, and the CSS can differ where the variable has another value."
            }),
            CanonicalForm::Utility(_, UtilityRewriteKind::RootFontSize) => {
                let root_font_size = ctx.options().root_font_size();
                diagnostic.note(markup! {
                    "Your theme defines this value at a root font size of "{root_font_size}"px, as a theme key or as a multiple of the spacing scale. The shorter form takes it from the theme, so the CSS can differ where a theme variable has another value or the root font size differs."
                })
            }
        };
        Some(diagnostic.note(markup! {
            "Use "<Emphasis>{format_args!("{canonical}")}</Emphasis>" instead."
        }))
    }

    fn action(ctx: &RuleContext<Self>, class: &Self::State) -> Option<JsRuleAction> {
        let fixed = auto_fix(class)?.commit().to_string();
        let mut mutation = ctx.root().begin();
        apply_fixed_class_string(
            &mut mutation,
            ctx.query().node(),
            &fixed,
            ctx.preferred_quote(),
            ctx.preferred_jsx_quote(),
        );
        let applicability = match class.form {
            CanonicalForm::Utility(
                _,
                UtilityRewriteKind::ThemeValue
                | UtilityRewriteKind::RootFontSize
                | UtilityRewriteKind::InlineVariable,
            ) => Applicability::MaybeIncorrect,
            _ => ctx.metadata().applicability(),
        };
        Some(RuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            applicability,
            markup! { "Use the shorter form." }.to_owned(),
            mutation,
        ))
    }
}
