use crate::tailwind::{AnyTailwindClassString, host_range};
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_tailwind_unknown_classes::NoTailwindUnknownClassesOptions;
use biome_tailwind_logic::no_tailwind_restricted_classes::ClassStringText;
use biome_tailwind_logic::no_tailwind_unknown_classes::unknown_classes;
use biome_tailwind_logic::syntax_service::TailwindSyntax;
use biome_tailwind_logic::tailwind_v4::TailwindDesignSystem;
use std::sync::Arc;

declare_lint_rule! {
    /// Disallow classes that Tailwind CSS doesn't know.
    ///
    /// Tailwind CSS generates styles only for the classes it knows. A misspelled class,
    /// such as `flex-cols` instead of `flex-col`, or a variant that doesn't exist,
    /// such as `hovr:` instead of `hover:`, doesn't cause an error. The class
    /// has no effect, so the element isn't styled the way you expect.
    ///
    /// This rule reports every class that Tailwind CSS doesn't generate styles for.
    /// These classes are never reported:
    ///
    /// - `group` and `peer`, including named ones such as `group/item`, because
    ///   they mark an element for the `group-*` and `peer-*` variants.
    /// - Classes that a CSS rule in your Tailwind CSS stylesheet defines, such as
    ///   `card` for `.card { ... }`, when they're written without variants.
    ///   Tailwind CSS doesn't apply variants such as `hover:` to these classes,
    ///   so `hover:card` is reported. To use variants with a class, define it
    ///   with `@utility` instead.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="flex-cols" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="hovr:underline" />;
    /// ```
    ///
    /// ```jsx,expect_diagnostic
    /// <div className="my-class" />;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```jsx
    /// <div className="flex flex-col hover:underline group" />;
    /// ```
    ///
    /// ## Your Tailwind CSS configuration
    ///
    /// Without any configuration, Biome only knows the classes that Tailwind CSS
    /// provides by default. When the
    /// [`tailwind.stylesheet`](https://biomejs.dev/reference/configuration/#tailwindstylesheet)
    /// option points at the CSS file that holds your Tailwind CSS configuration,
    /// Biome also knows:
    ///
    /// - The theme values defined with `@theme`. For example, `--color-brand: #00f`
    ///   makes `bg-brand` and `text-brand` known.
    /// - The utilities defined with `@utility`.
    /// - The variants defined with `@custom-variant`.
    /// - The classes defined by CSS rules, such as `.card { ... }`, without variants.
    ///
    /// Biome reads the stylesheet and the CSS files it imports.
    ///
    /// Biome doesn't run Tailwind CSS plugins, so the classes they add are reported.
    /// For example, `prose` from `@plugin "@tailwindcss/typography"` is reported.
    /// Classes defined in a stylesheet that isn't part of your Tailwind CSS
    /// configuration are reported too. Use the `allowedClasses` option to allow them.
    ///
    /// ## Recognized class strings
    ///
    /// This rule checks the attributes and functions recognized by the top-level
    /// [`tailwind` configuration](https://biomejs.dev/reference/configuration/#tailwind).
    ///
    /// When a class continues outside of a string, as `bg-` does in
    /// `` `bg-${color}` `` or `"bg-" + color`, Biome can't know the whole class,
    /// so the rule doesn't check it. The rule also doesn't report a class that
    /// Biome can't read, such as `bg-` with its value missing, because Biome
    /// already reports it as an error.
    ///
    /// ## Options
    ///
    /// ### `allowedClasses`
    ///
    /// Default: `[]`
    ///
    /// Classes to allow, such as classes from a Tailwind CSS plugin.
    /// Write each class without variants or `!`. An allowed class is also allowed
    /// with variants and `!`, so allowing `prose` also allows `md:prose` and `prose!`.
    /// Allowing `prose` doesn't allow `prose-lg`, so list every class that you use.
    ///
    /// ```json,options
    /// {
    ///     "options": {
    ///         "allowedClasses": ["prose", "editor-root"]
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```jsx,expect_diagnostic,use_options
    /// <div className="prose-lg" />;
    /// ```
    ///
    /// #### Valid
    ///
    /// ```jsx,use_options
    /// <div className="prose md:prose prose! editor-root" />;
    /// ```
    ///
    /// ## See Also
    ///
    /// - If you want to check plain CSS classes against the stylesheets that a file
    ///   imports, see [`noUndeclaredClasses`](https://biomejs.dev/linter/rules/no-undeclared-classes/).
    ///
    pub NoTailwindUnknownClasses {
        version: "next",
        name: "noTailwindUnknownClasses",
        language: "jsx",
        sources: &[
            RuleSource::EslintBetterTailwindcss("no-unknown-classes").inspired(),
            RuleSource::EslintShadcn("no-unknown-classes").inspired(),
            RuleSource::EslintTailwindcss("no-custom-classname").inspired(),
        ],
        domains: &[RuleDomain::Tailwind],
        recommended: false,
    }
}

impl Rule for NoTailwindUnknownClasses {
    type Query = TailwindSyntax<AnyTailwindClassString>;
    /// The range of the unknown class within the class string.
    type State = TextRange;
    type Signals = Box<[Self::State]>;
    type Options = NoTailwindUnknownClassesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let query = ctx.query();
        let design = match ctx.get_service::<Arc<TailwindDesignSystem>>() {
            Some(design) => design.as_ref(),
            None => TailwindDesignSystem::default_ref(),
        };
        unknown_classes(&query.tailwind_root(), design, ctx.options(), |range| {
            query.touches_partial_class(range) || query.touches_parse_error(range)
        })
    }

    fn diagnostic(ctx: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        let class = ctx
            .query()
            .tailwind_root()
            .syntax()
            .text_with_trivia()
            .slice(*range);
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                host_range(ctx.query().node(), *range)?,
                markup! {
                    "Tailwind CSS doesn't know the class "<Emphasis>{ClassStringText(class)}</Emphasis>"."
                },
            )
            .note(markup! {
                "Tailwind CSS doesn't generate styles for this class, so it has no effect. The class may be misspelled, or use a variant or value that doesn't exist."
            })
            .note(markup! {
                "Fix or remove the class. If it's defined somewhere that Biome doesn't read, such as a Tailwind CSS plugin, add it to the "<Emphasis>"allowedClasses"</Emphasis>" option."
            }),
        )
    }
}
