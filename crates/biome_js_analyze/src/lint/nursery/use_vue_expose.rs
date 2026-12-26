use crate::frameworks::vue::vue_setup::{
    ExposeFunction, vue_setup_function, vue_setup_function_parameters,
};
use crate::services::control_flow::AnyJsControlFlowRoot;
use crate::services::vue::VueComponent;
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyFunctionLike, AnyJsExpression, AnyJsFunctionBody, JsCallExpression, JsComputedMemberName,
    JsLanguage, JsObjectExpression, JsReturnStatement, binding_ext::AnyJsBindingDeclaration,
};
use biome_languages::JsFileSource;
use biome_rowan::{AstNode, AstSeparatedList, SyntaxKindSet, TextRange, WalkEvent};
use biome_rule_options::use_vue_expose::UseVueExposeOptions;
use biome_vue_semantic::BlockKind;
use rustc_hash::FxHashSet;

declare_lint_rule! {
    /// Require Vue components to declare which properties parent components can access.
    ///
    /// A parent component can use a template ref to access a child's data and methods.
    /// Without an explicit list, the parent can come to depend on details the child
    /// needs to change. Use the `expose` option or call `expose()` in `setup()` to
    /// share only the properties the parent needs. Use `expose: []` to share none.
    ///
    /// The rule skips files with `<script setup>` and components whose `setup()`
    /// returns a render function.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```vue,expect_diagnostic
    /// <script>
    /// export default {
    ///   methods: {
    ///     reset() {},
    ///     clearCache() {},
    ///   },
    /// };
    /// </script>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```vue
    /// <script>
    /// export default {
    ///   expose: ["reset"],
    ///   methods: {
    ///     reset() {},
    ///     clearCache() {},
    ///   },
    /// };
    /// </script>
    /// ```
    ///
    /// ```js
    /// import { defineComponent } from "vue";
    ///
    /// defineComponent({
    ///   setup(props, { expose }) {
    ///     function reset() {}
    ///     expose({ reset });
    ///   },
    /// });
    /// ```
    ///
    /// ## See Also
    ///
    /// - [`noVueExposeAfterAwait`](https://biomejs.dev/linter/rules/no-vue-expose-after-await/) checks that `expose()` runs before the first `await`.
    pub UseVueExpose {
        version: "2.6.12",
        name: "useVueExpose",
        language: "js",
        recommended: false,
        domains: &[RuleDomain::Vue],
        sources: &[RuleSource::EslintVueJs("require-expose").same()],
    }
}

impl Rule for UseVueExpose {
    type Query = VueComponent;
    type State = TextRange;
    type Signals = Option<Self::State>;
    type Options = UseVueExposeOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let component = ctx.query();
        let vue = ctx.vue_model();
        let options = JsObjectExpression::cast(vue.node(&component.options_object_node()?)?)?;
        if ctx
            .source_type::<JsFileSource>()
            .as_embedding_kind()
            .is_vue_setup()
            || vue
                .blocks()
                .any(|block| block.kind() == BlockKind::Script && block.is_setup())
        {
            return None;
        }

        if options.members().iter().flatten().any(|member| {
            member.name().is_some_and(|name| name.text() == "expose")
                && !member
                    .syntax()
                    .children()
                    .any(|child| JsComputedMemberName::can_cast(child.kind()))
        }) {
            return None;
        }

        if let Some(setup) = vue_setup_function(component, vue)
            && setup_controls_exposure(&setup, ctx.model())
        {
            return None;
        }

        Some(options.l_curly_token().ok()?.text_trimmed_range())
    }

    fn diagnostic(_ctx: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                *range,
                markup! {
                    "This Vue component doesn't declare which properties are public."
                },
            )
            .note(markup! {
                "Parent components can access internal data and methods through a template ref."
            })
            .note(markup! {
                "List the public properties in the "<Emphasis>"expose"</Emphasis>" option or call "<Emphasis>"expose()"</Emphasis>" in "<Emphasis>"setup()"</Emphasis>". Use "<Emphasis>"expose: []"</Emphasis>" to share none."
            }),
        )
    }
}

const SETUP_KINDS: SyntaxKindSet<JsLanguage> = AnyJsControlFlowRoot::KIND_SET
    .union(JsCallExpression::KIND_SET)
    .union(JsReturnStatement::KIND_SET);

fn setup_controls_exposure(setup: &AnyFunctionLike, model: &SemanticModel) -> bool {
    let Ok(body) = setup.body() else {
        return false;
    };
    if let AnyJsFunctionBody::AnyJsExpression(expression) = &body
        && is_render_function(expression, model)
    {
        return true;
    }

    let expose = vue_setup_function_parameters(setup)
        .as_ref()
        .and_then(ExposeFunction::from_setup_parameters);
    // Nested functions can call the setup context's expose(), but their return
    // values don't determine what setup() returns.
    let mut depth = 0;
    for event in body.syntax().preorder_of_kinds(SETUP_KINDS) {
        match event {
            WalkEvent::Enter(node) if AnyJsControlFlowRoot::can_cast(node.kind()) => depth += 1,
            WalkEvent::Leave(node) if AnyJsControlFlowRoot::can_cast(node.kind()) => depth -= 1,
            WalkEvent::Enter(node) => {
                if let Some(expose) = &expose
                    && let Some(call) = JsCallExpression::cast_ref(&node)
                    && expose.is_called_by(&call, model)
                {
                    return true;
                }
                if depth == 0
                    && let Some(value) =
                        JsReturnStatement::cast(node).and_then(|stmt| stmt.argument())
                    && is_render_function(&value, model)
                {
                    return true;
                }
            }
            WalkEvent::Leave(_) => {}
        }
    }
    false
}

fn is_render_function(value: &AnyJsExpression, model: &SemanticModel) -> bool {
    let mut value = value.inner_expression();
    let mut seen = FxHashSet::default();
    while let Some(expression) = value {
        let Some(reference) = expression.as_js_reference_identifier() else {
            return matches!(
                expression,
                AnyJsExpression::JsArrowFunctionExpression(_)
                    | AnyJsExpression::JsFunctionExpression(_)
            );
        };
        let Some(binding) = model.binding(&reference) else {
            return false;
        };
        match binding.tree().declaration() {
            Some(
                AnyJsBindingDeclaration::JsFunctionDeclaration(_)
                | AnyJsBindingDeclaration::JsFunctionExpression(_)
                | AnyJsBindingDeclaration::JsFunctionExportDefaultDeclaration(_),
            ) => return true,
            Some(AnyJsBindingDeclaration::JsVariableDeclarator(declarator))
                if seen.insert(binding.range()) =>
            {
                value = declarator
                    .initializer()
                    .and_then(|init| init.expression().ok())
                    .and_then(|expr| expr.inner_expression());
            }
            _ => return false,
        }
    }
    false
}
