use crate::services::semantic::Semantic;
use biome_analyze::{
    Prerequisite, Prerequisites, Rule, RuleDiagnostic, RuleSource, context::RuleContext,
    declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_semantic::JsDeclarationKind;
use biome_js_syntax::{
    JsClassDeclaration, JsLanguage, TsInterfaceDeclaration, binding_ext::AnyJsBindingDeclaration,
};
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_unsafe_declaration_merging::NoUnsafeDeclarationMergingOptions;

declare_lint_rule! {
    /// Disallow unsafe declaration merging between interfaces and classes.
    ///
    /// _TypeScript_'s [declaration merging](https://www.typescriptlang.org/docs/handbook/declaration-merging.html) supports merging separate declarations with the same name.
    ///
    /// _Declaration merging_ between classes and interfaces is unsafe.
    /// The _TypeScript Compiler_ doesn't check whether properties defined in the interface are initialized in the class.
    /// This can cause lead to _TypeScript_ not detecting code that will cause runtime errors.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```ts,expect_diagnostic
    /// interface Foo {
    ///     f(): void
    /// }
    ///
    /// class Foo {}
    ///
    /// const foo = new Foo();
    /// foo.f(); // Runtime Error: Cannot read properties of undefined.
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts
    /// interface Foo {}
    /// class Bar implements Foo {}
    /// ```
    ///
    /// ```ts
    /// namespace Baz {}
    /// namespace Baz {}
    /// enum Baz {}
    /// ```
    pub NoUnsafeDeclarationMerging {
        version: "1.0.0",
        name: "noUnsafeDeclarationMerging",
        language: "ts",
        sources: &[RuleSource::EslintTypeScript("no-unsafe-declaration-merging").same()],
        recommended: true,
        severity: Severity::Error,
    }
}

impl Rule for NoUnsafeDeclarationMerging {
    type Query = Semantic<TsInterfaceDeclaration>;
    type State = TextRange;
    type Signals = Option<Self::State>;
    type Options = NoUnsafeDeclarationMergingOptions;

    const PREREQUISITES: Prerequisites<JsLanguage> =
        Prerequisites::AnyOf(&[Prerequisite::Node(JsClassDeclaration::KIND_SET)]);

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let ts_interface = ctx.query();
        let model = ctx.model();
        let interface_binding = ts_interface.id().ok()?;
        let interface_name = interface_binding
            .as_ts_identifier_binding()?
            .name_token()
            .ok()?;
        let scope = model.scope(ts_interface.syntax()).parent()?;
        for binding in scope.bindings() {
            // Only a class declaration can be reported. The model records the
            // binding of every class declaration as a class, except one
            // without a name token, which the check below rejects anyway.
            // Other bindings are skipped without locating their node.
            if binding.declaration_kind() != JsDeclarationKind::Class {
                continue;
            }
            if let Some(AnyJsBindingDeclaration::JsClassDeclaration(class)) =
                binding.tree_near(ts_interface.syntax()).declaration()
            {
                // This is not unsafe of merging an interface and an ambient class.
                if !class.is_ambient()
                    && let Ok(id) = class.id()
                    && let Some(id) = id.as_js_identifier_binding()
                    && let Ok(name) = id.name_token()
                    && name.text() == interface_name.text()
                {
                    return Some(name.text_trimmed_range());
                }
            }
        }
        None
    }

    fn diagnostic(ctx: &RuleContext<Self>, class_range: &Self::State) -> Option<RuleDiagnostic> {
        let ts_interface = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                class_range,
                markup! {
                    "This "<Emphasis>"class"</Emphasis>" is unsafely merged with an "<Emphasis>"interface"</Emphasis>"."
                },
            )
            .detail(ts_interface.id().ok()?.range(), markup! {
                "The "<Emphasis>"interface"</Emphasis>" is declared here."
            })
            .note(markup! {
                "The TypeScript compiler doesn't check whether properties defined in the interface are initialized in the class."
            })
            .note(markup! {
                "Rename the "<Emphasis>"class"</Emphasis>" or the "<Emphasis>"interface"</Emphasis>" so that they do not merge, or declare the properties directly in the class and remove the interface."
            }),
        )
    }
}
