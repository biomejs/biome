//! The component layer: finds the Vue components in one JavaScript tree and
//! records their declarations in one shape per kind.
//!
//! Vue lets the same declaration be written many ways. A prop can be an entry
//! of an array, a member of an object, or a member of a type, and its default
//! can sit next to it, in `withDefaults()`, or in a destructuring pattern.
//! This pass reads each of those forms once, so that consumers of the model
//! never have to.

use super::builder::{ModelBuilder, NewSymbol, OptionName, Role, to_host};
use super::model::*;
use biome_js_semantic::SemanticModel as JsSemanticModel;
use biome_js_syntax::{
    AnyFunctionLike, AnyJsArrayElement, AnyJsArrowFunctionParameters, AnyJsBinding,
    AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression, AnyJsFunction, AnyJsFunctionBody,
    AnyJsLiteralExpression, AnyJsMemberExpression, AnyJsModuleItem, AnyJsNamedImportSpecifier,
    AnyJsObjectBindingPatternMember, AnyJsObjectMember, AnyJsParameter, AnyJsRoot, AnyJsStatement,
    AnyTsType, AnyTsTypeMember, JsCallExpression, JsExportDefaultExpressionClause,
    JsGetterClassMember, JsGetterObjectMember, JsIdentifierBinding, JsImport, JsLanguage, JsModule,
    JsObjectBindingPattern, JsObjectExpression, JsParameters, JsReferenceIdentifier,
    JsReturnStatement, JsSetterClassMember, JsSetterObjectMember, JsStaticMemberExpression,
    JsSyntaxKind, JsSyntaxNode, TsFunctionType, TsIdentifierBinding, TsInterfaceDeclaration,
    TsTypeAliasDeclaration, TsTypeMemberList, binding_ext::AnyJsBindingDeclaration,
    static_value::StaticValue,
};
use biome_languages::JsFileSource;
use biome_rowan::{
    AstNode, AstNodeList, AstSeparatedList, SyntaxKindSet, Text, TextRange, TextSize, TokenText,
    WalkEvent,
};

/// One JavaScript tree to look for components in.
pub(crate) struct ScriptInput<'a> {
    pub(crate) root: &'a AnyJsRoot,
    pub(crate) js: &'a JsSemanticModel,
    pub(crate) source: JsFileSource,
    /// The host offset of position zero of the tree.
    pub(crate) offset: TextSize,
    pub(crate) snippet: Option<SnippetId>,
    /// The script block the tree is the content of, in a single-file
    /// component.
    pub(crate) block: Option<BlockId>,
    /// The `<script setup>` component of the same file, when this tree is
    /// the plain `<script>` block next to it. Vue merges the default export
    /// of this tree into that component, so its `name` and `inheritAttrs`
    /// are recorded on that component too.
    pub(crate) setup_component: Option<ComponentId>,
}

/// What the component layer found in one tree.
#[derive(Default)]
pub(crate) struct ScriptOutput {
    pub(crate) components: Vec<ComponentId>,
    pub(crate) module_scope: Option<ScopeId>,
    /// The component the tree exports as its default export.
    pub(crate) default_export: Option<ComponentId>,
}

/// Options that register a lifecycle hook. `beforeDestroy` and `destroyed`
/// are the names Vue 2 used for `beforeUnmount` and `unmounted`. Sorted, so
/// it can be searched with a binary search.
const LIFECYCLE_OPTIONS: &[&str] = &[
    "activated",
    "beforeCreate",
    "beforeDestroy",
    "beforeMount",
    "beforeUnmount",
    "beforeUpdate",
    "created",
    "deactivated",
    "destroyed",
    "errorCaptured",
    "mounted",
    "renderTracked",
    "renderTriggered",
    "serverPrefetch",
    "unmounted",
    "updated",
];

/// Composition API functions that register a lifecycle hook, and the name of
/// the hook each registers.
const LIFECYCLE_FUNCTIONS: &[(&str, &str)] = &[
    ("onActivated", "activated"),
    ("onBeforeMount", "beforeMount"),
    ("onBeforeUnmount", "beforeUnmount"),
    ("onBeforeUpdate", "beforeUpdate"),
    ("onDeactivated", "deactivated"),
    ("onErrorCaptured", "errorCaptured"),
    ("onMounted", "mounted"),
    ("onRenderTracked", "renderTracked"),
    ("onRenderTriggered", "renderTriggered"),
    ("onServerPrefetch", "serverPrefetch"),
    ("onUnmounted", "unmounted"),
    ("onUpdated", "updated"),
];

/// How many type aliases are followed to find the members of a type.
const MAX_TYPE_ALIAS_DEPTH: u8 = 16;

/// How many variables are followed to their initializers to find what a
/// value may be.
const MAX_VALUE_DEPTH: u8 = 8;

const WATCH_FUNCTIONS: &[&str] = &["watch", "watchEffect", "watchPostEffect", "watchSyncEffect"];

/// Finds the components in `input` and records them in `builder`.
pub(crate) fn collect_components(builder: &mut ModelBuilder, input: &ScriptInput) -> ScriptOutput {
    let mut collector = Collector {
        builder,
        input,
        output: ScriptOutput::default(),
        default_call: None,
    };
    collector.run();
    collector.output
}

struct Collector<'a, 'b> {
    builder: &'a mut ModelBuilder,
    input: &'a ScriptInput<'b>,
    output: ScriptOutput,
    /// The range of a `defineComponent()` call that is the default export.
    default_call: Option<TextRange>,
}

impl Collector<'_, '_> {
    fn run(&mut self) {
        let embedding = self.input.source.as_embedding_kind();
        let is_setup = embedding.is_vue_setup();
        let is_vue = embedding.is_vue();

        // The top-level bindings of a script block of a single-file component
        // are visible to the template, so they get a scope of their own.
        if is_vue {
            let scope = self
                .builder
                .add_scope(ScopeKind::Module(self.input.block), None);
            self.output.module_scope = Some(scope);
        }

        let module = match self.input.root {
            AnyJsRoot::JsModule(module) => Some(module),
            _ => None,
        };

        if is_setup {
            let Some(module) = module else {
                return;
            };
            let component = self.builder.add_component(
                ComponentKind::Setup,
                module.syntax(),
                self.input.snippet,
                self.input.offset,
            );
            self.builder.component_mut(component).is_defined_in_place = true;
            self.output.components.push(component);
            self.collect_module_bindings(Some(component));
            self.collect_setup_statements(module.items().iter(), component);
        } else {
            self.collect_module_bindings(None);
        }

        // A default export is a component only in the plain block of a
        // single-file component. A call into Vue is one in any tree, so a
        // tree that never mentions Vue is not walked for calls.
        let has_default_export = is_vue && !is_setup;
        let has_calls = self.mentions_vue(module);
        if !has_default_export && !has_calls {
            return;
        }
        for node in self.input.root.syntax().descendants() {
            if let Some(clause) = JsExportDefaultExpressionClause::cast_ref(&node) {
                if has_default_export {
                    self.collect_default_export(&clause);
                }
            } else if has_calls && let Some(call) = JsCallExpression::cast_ref(&node) {
                self.collect_component_call(&call);
            }
        }
    }

    fn host(&self, range: TextRange) -> TextRange {
        to_host(range, self.input.offset)
    }

    /// Returns `true` when the tree imports from `vue` or uses the `Vue`
    /// global.
    fn mentions_vue(&self, module: Option<&JsModule>) -> bool {
        let imports_vue = module.is_some_and(|module| {
            module.items().iter().any(|item| match item {
                AnyJsModuleItem::JsImport(import) => import
                    .source_text()
                    .is_ok_and(|source| source.text() == "vue"),
                _ => false,
            })
        });
        imports_vue
            || self
                .input
                .js
                .all_unresolved_references()
                .any(|reference| reference.syntax().text_trimmed() == "Vue")
            || self
                .input
                .js
                .all_global_references()
                .any(|reference| reference.syntax().text_trimmed() == "Vue")
    }

    fn collect_default_export(&mut self, clause: &JsExportDefaultExpressionClause) {
        let Ok(expression) = clause.expression() else {
            return;
        };
        let define_component_call = match expression.inner_expression() {
            Some(AnyJsExpression::JsCallExpression(call))
                if call
                    .callee()
                    .is_ok_and(|callee| self.is_vue_api(&callee, "defineComponent")) =>
            {
                Some(call)
            }
            _ => None,
        };
        if let Some(target) = self.input.setup_component {
            let options = match &define_component_call {
                Some(call) => call
                    .arguments()
                    .ok()
                    .and_then(|arguments| arguments.args().iter().next_back()?.ok())
                    .and_then(|argument| argument.as_any_js_expression().cloned()),
                None => Some(expression.clone()),
            };
            if let Some(AnyJsExpression::JsObjectExpression(object)) =
                options.and_then(|options| options.inner_expression())
            {
                self.record_merged_options(&object, target);
            }
        }
        if let Some(call) = define_component_call {
            // The call is recorded when the walk reaches it.
            self.default_call = Some(call.syntax().text_trimmed_range());
            return;
        }
        let component = self.builder.add_component(
            ComponentKind::OptionsObject,
            expression.syntax(),
            self.input.snippet,
            self.input.offset,
        );
        self.builder.component_mut(component).is_defined_in_place = matches!(
            expression.inner_expression(),
            Some(AnyJsExpression::JsObjectExpression(_))
        );
        self.output.components.push(component);
        self.output.default_export = Some(component);
        self.builder.component_mut(component).is_default_export = true;
        self.collect_options_expression(&expression, component);
    }

    /// Records on the `<script setup>` component what the default export of
    /// the plain `<script>` block next to it says about the component as a
    /// whole.
    fn record_merged_options(&mut self, object: &JsObjectExpression, target: ComponentId) {
        for member in object.members().iter().flatten() {
            let Some(name) = member.name() else {
                continue;
            };
            match name.text() {
                "props" => {
                    self.builder.component_mut(target).macro_options |= MacroOption::Props;
                }
                "emits" => {
                    self.builder.component_mut(target).macro_options |= MacroOption::Emits;
                }
                // `defineOptions()` in the setup block wins over the plain
                // block, so only fill in what it left unset.
                "name" | "inheritAttrs" => match scalar_option(&member) {
                    Some(ScalarOption::Name(name, range)) => {
                        let range = self.host(range);
                        let target = self.builder.component_mut(target);
                        if target.name.is_none() {
                            target.name = Some((name, range));
                        }
                    }
                    Some(ScalarOption::InheritAttrs(value)) => {
                        let target = self.builder.component_mut(target);
                        if target.inherit_attrs == Tri::Unknown {
                            target.inherit_attrs = value;
                        }
                    }
                    None => {}
                },
                _ => {}
            }
        }
    }

    fn collect_component_call(&mut self, call: &JsCallExpression) {
        let Ok(callee) = call.callee() else {
            return;
        };
        let kind = if self.is_vue_api(&callee, "defineComponent") {
            ComponentKind::DefineComponent
        } else if self.is_vue_api(&callee, "createApp") {
            ComponentKind::CreateApp
        } else {
            return;
        };
        let local_range = call.syntax().text_trimmed_range();
        let is_default_export = self.default_call == Some(local_range);
        let component =
            self.builder
                .add_component(kind, call.syntax(), self.input.snippet, self.input.offset);
        self.output.components.push(component);
        if is_default_export {
            self.output.default_export = Some(component);
            self.builder.component_mut(component).is_default_export = true;
        }

        let arguments: Vec<AnyJsExpression> = call
            .arguments()
            .ok()
            .into_iter()
            .flat_map(|arguments| arguments.args().iter().flatten())
            .filter_map(|argument| argument.as_any_js_expression().cloned())
            .collect();

        let is_object = |expression: &AnyJsExpression| {
            matches!(
                expression.inner_expression(),
                Some(AnyJsExpression::JsObjectExpression(_))
            )
        };
        self.builder.component_mut(component).is_defined_in_place = match kind {
            // createApp({ ... }), but not createApp(App, rootProps)
            ComponentKind::CreateApp => arguments.first().is_some_and(is_object),
            // defineComponent({ ... }) or defineComponent((props) => { ... }, options)
            _ => {
                arguments.last().is_some_and(is_object)
                    || arguments
                        .first()
                        .is_some_and(|setup| expression_function(setup).is_some())
            }
        };

        match kind {
            // createApp({ props: [...] })
            ComponentKind::CreateApp => {
                if let Some(options) = arguments.first() {
                    self.collect_options_expression(options, component);
                }
            }
            // defineComponent({ props: [...] })
            // defineComponent(setup, { props: [...] })
            _ => {
                if arguments.len() == 2
                    && let Some(setup) = arguments.first()
                {
                    self.collect_setup_function(expression_function(setup), component);
                }
                if let Some(options) = arguments.last() {
                    self.collect_options_expression(options, component);
                }
                // Vue replaces the `setup` option with the first argument,
                // so that option never runs.
                if arguments.len() == 2
                    && let Some(setup) = arguments.first()
                {
                    let setup_function =
                        expression_function(setup).map(|function| self.node_ref(function.syntax()));
                    self.builder.component_mut(component).setup_function = setup_function;
                }
            }
        }
    }

    /// Returns `true` when `expression` refers to the function `api_name`
    /// exported by Vue, either imported from `vue` or reached through the
    /// `Vue` global.
    fn is_vue_api(&self, expression: &AnyJsExpression, api_name: &str) -> bool {
        let Some(expression) = expression.inner_expression() else {
            return false;
        };
        let js = self.input.js;
        if let Some(member) = AnyJsMemberExpression::cast_ref(expression.syntax()) {
            let Some(object) = member.object().ok() else {
                return false;
            };
            let object = object.omit_parentheses();
            let Some(reference) = object.as_js_reference_identifier() else {
                return false;
            };
            if member
                .member_name()
                .is_none_or(|name| name.text() != api_name)
            {
                return false;
            }
            return match js.binding(&reference) {
                Some(binding) => is_imported_from_vue(&binding.syntax()),
                None => reference.has_name("Vue"),
            };
        }
        let Some(reference) = expression.as_js_reference_identifier() else {
            return false;
        };
        let Some(binding) = js.binding(&reference) else {
            return false;
        };
        let syntax = binding.syntax();
        let Some(identifier) = JsIdentifierBinding::cast_ref(&syntax) else {
            return false;
        };
        let Some(specifier) = identifier.parent::<AnyJsNamedImportSpecifier>() else {
            return false;
        };
        let imported_name = match &specifier {
            AnyJsNamedImportSpecifier::JsNamedImportSpecifier(named) => named
                .name()
                .ok()
                .and_then(|name| name.value().ok())
                .map(|token| token.token_text_trimmed()),
            AnyJsNamedImportSpecifier::JsShorthandNamedImportSpecifier(_) => identifier
                .name_token()
                .ok()
                .map(|token| token.token_text_trimmed()),
            AnyJsNamedImportSpecifier::JsBogusNamedImportSpecifier(_) => None,
        };
        imported_name.is_some_and(|name| name.text() == api_name) && is_imported_from_vue(&syntax)
    }

    /// Returns `true` when `call` calls the compiler macro `name`, which is a
    /// global that nothing in the file declares.
    fn is_macro_call(&self, call: &JsCallExpression, name: &str) -> bool {
        self.callee_reference(call).is_some_and(|reference| {
            reference.has_name(name) && self.input.js.binding(&reference).is_none()
        })
    }

    /// Returns `true` when `call` calls a function named `name` that is
    /// either imported or not declared at all.
    ///
    /// Composition functions such as `ref` are imported from Vue, but
    /// projects with auto-imports use them without an import.
    fn is_composition_call(&self, call: &JsCallExpression, name: &str) -> bool {
        self.callee_reference(call).is_some_and(|reference| {
            reference.has_name(name)
                && self
                    .input
                    .js
                    .binding(&reference)
                    .is_none_or(|binding| binding.is_imported())
        })
    }

    fn callee_reference(&self, call: &JsCallExpression) -> Option<JsReferenceIdentifier> {
        call.callee()
            .ok()?
            .inner_expression()?
            .as_js_reference_identifier()
    }

    /// Records the top-level bindings of a script block of a single-file
    /// component, which the template can refer to.
    fn collect_module_bindings(&mut self, component: Option<ComponentId>) {
        let Some(scope) = self.output.module_scope else {
            return;
        };
        // A block that holds only comments has an empty range, which has no
        // scope, and declares nothing.
        if self.input.root.syntax().text_trimmed_range().is_empty() {
            return;
        }
        let module_scope = self.input.js.scope(self.input.root.syntax());
        // The semantic model stores the bindings of a module in a child of
        // the global scope when the root is a module.
        let scopes = std::iter::once(module_scope.clone()).chain(
            module_scope
                .children()
                .filter(|child| child.syntax() == *self.input.root.syntax()),
        );
        let mut seen = Vec::new();
        for js_scope in scopes {
            for binding in js_scope.bindings() {
                let syntax = binding.syntax();
                let Some(name_token) = syntax.first_token() else {
                    continue;
                };
                let local_range = name_token.text_trimmed_range();
                if seen.contains(&local_range) {
                    continue;
                }
                seen.push(local_range);
                let is_import = binding.is_imported();
                let type_only = is_type_only_binding(&syntax);
                let range = self.host(local_range);
                let declaration = syntax
                    .ancestors()
                    .find(|ancestor| {
                        AnyJsStatement::can_cast(ancestor.kind())
                            || JsImport::can_cast(ancestor.kind())
                    })
                    .unwrap_or_else(|| syntax.clone());
                let node = self.builder.add_js_node(self.input.snippet, &declaration);
                let name_node = self.builder.add_js_node(self.input.snippet, &syntax);
                let id = self.builder.add_symbol(NewSymbol {
                    name: name_token.token_text_trimmed().into(),
                    range,
                    declaration: self.host(declaration.text_trimmed_range()),
                    snippet: self.input.snippet,
                    scope,
                    namespace: Namespace::Binding,
                    kind: if is_import {
                        SymbolKind::Import
                    } else {
                        SymbolKind::Local
                    },
                    component,
                    node: Some(node),
                    name_node: Some(name_node),
                });
                self.builder.symbol_mut(id).type_only = type_only;
            }
        }
    }

    fn module_symbol_at(&self, range: TextRange) -> Option<SymbolId> {
        let scope = self.output.module_scope?;
        self.builder.data.scopes[scope.index()]
            .symbols
            .iter()
            .copied()
            .find(|id| self.builder.data.symbols[id.index()].range == range)
    }

    fn collect_options_expression(&mut self, expression: &AnyJsExpression, component: ComponentId) {
        let Some(AnyJsExpression::JsObjectExpression(object)) = expression.inner_expression()
        else {
            self.builder.open_all(component, OpenReason::NonLiteral);
            return;
        };
        let options_object = self.node_ref(object.syntax());
        self.builder.component_mut(component).options_object = Some(options_object);
        self.collect_options_object(&object, component);
    }

    fn collect_options_object(&mut self, object: &JsObjectExpression, component: ComponentId) {
        if self
            .builder
            .component_mut(component)
            .options_literal
            .is_none()
        {
            let options_literal = self.node_ref(object.syntax());
            self.builder.component_mut(component).options_literal = Some(options_literal);
        }
        for member in object.members().iter().flatten() {
            if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                self.builder.open_all(component, OpenReason::Spread);
                continue;
            }
            let Some(name) = member.name() else {
                continue;
            };
            match name.text() {
                "props" => self.collect_props_option(&member, component),
                "emits" => self.collect_emits_option(&member, component),
                "data" => {
                    if let Some(function) = member_function(&member) {
                        let data_function = self.node_ref(function.syntax());
                        self.builder.component_mut(component).data_function = Some(data_function);
                    }
                    self.collect_data_option(&member, component, SymbolKind::Data);
                }
                "asyncData" => self.collect_data_option(&member, component, SymbolKind::AsyncData),
                "computed" => self.collect_computed_option(&member, component),
                "methods" => self.collect_methods_option(&member, component),
                "watch" => self.collect_watch_option(&member, component),
                "expose" => self.collect_expose_option(&member, component),
                "inject" => self.collect_inject_option(&member, component),
                "slots" => self.collect_slots_option(&member, component),
                "components" => self.collect_registrations(
                    &member,
                    component,
                    Namespace::Component,
                    SymbolKind::ComponentRegistration,
                ),
                "directives" => self.collect_registrations(
                    &member,
                    component,
                    Namespace::Directive,
                    SymbolKind::DirectiveRegistration,
                ),
                "setup" => self.collect_setup_function(member_function(&member), component),
                "name" | "inheritAttrs" => self.collect_scalar_option(&member, component),
                "render" => {
                    let render = self.node_ref(member.syntax());
                    self.builder.component_mut(component).render = Some(render);
                }
                "model" => self.collect_model_option(&member, component),
                "extends" => self.builder.open_all(component, OpenReason::Extends),
                "mixins" => {
                    let range = self.host(member.syntax().text_trimmed_range());
                    self.builder.component_mut(component).mixins = Some(range);
                    self.builder.open_all(component, OpenReason::Extends);
                }
                // The template is a string the model does not read, and it
                // may use any declaration.
                "template" => self.builder.open_all_uses(component),
                other => {
                    if LIFECYCLE_OPTIONS.binary_search(&other).is_ok() {
                        self.add_instance_symbol(
                            component,
                            name.clone(),
                            member_name_range(&member),
                            member.syntax(),
                            Namespace::Option,
                            SymbolKind::LifecycleHook,
                        );
                    }
                }
            }
        }
    }

    /// Reads the `name` or `inheritAttrs` option.
    fn collect_scalar_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        match scalar_option(member) {
            Some(ScalarOption::Name(name, range)) => {
                let range = self.host(range);
                self.builder.component_mut(component).name = Some((name, range));
            }
            Some(ScalarOption::InheritAttrs(value)) => {
                self.builder.component_mut(component).inherit_attrs = value;
            }
            None => {}
        }
    }

    /// Records the first `model` option whose value is an object.
    fn collect_model_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        if self.builder.component_mut(component).model_option.is_some()
            || !member_value(member)
                .and_then(|value| value.inner_expression())
                .is_some_and(|value| value.as_js_object_expression().is_some())
        {
            return;
        }
        let range = self.host(member.syntax().text_trimmed_range());
        self.builder.component_mut(component).model_option = Some(range);
    }

    /// Adds a declaration to the instance scope of `component`. `range` is in
    /// the coordinates of the tree.
    fn add_instance_symbol(
        &mut self,
        component: ComponentId,
        name: impl Into<Text>,
        range: Option<TextRange>,
        declaration: &JsSyntaxNode,
        namespace: Namespace,
        kind: SymbolKind,
    ) -> SymbolId {
        let scope = self.builder.data.components[component.index()].instance;
        let node = self.builder.add_js_node(self.input.snippet, declaration);
        let declaration = self.host(declaration.text_trimmed_range());
        self.builder.add_symbol(NewSymbol {
            name: name.into(),
            range: range.map_or(declaration, |range| self.host(range)),
            declaration,
            snippet: self.input.snippet,
            scope,
            namespace,
            kind,
            component: Some(component),
            node: Some(node),
            name_node: None,
        })
    }

    fn collect_props_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        match member_value(member) {
            Some(expression) => {
                self.collect_runtime_props(&expression, component);
            }
            None => self
                .builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral),
        }
    }

    /// Reads props written as a runtime value: `['a']` or `{ a: String }`.
    fn collect_runtime_props(
        &mut self,
        expression: &AnyJsExpression,
        component: ComponentId,
    ) -> Vec<SymbolId> {
        let mut props = Vec::new();
        match expression.inner_expression() {
            Some(AnyJsExpression::JsArrayExpression(array)) => {
                for element in array.elements().iter().flatten() {
                    let AnyJsArrayElement::AnyJsExpression(
                        AnyJsExpression::AnyJsLiteralExpression(
                            AnyJsLiteralExpression::JsStringLiteralExpression(literal),
                        ),
                    ) = element
                    else {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::NonLiteral);
                        continue;
                    };
                    let Ok(name) = literal.inner_string_text() else {
                        continue;
                    };
                    let range = literal.syntax().text_trimmed_range();
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        Some(range),
                        literal.syntax(),
                        Namespace::Binding,
                        SymbolKind::Prop,
                    );
                    self.builder.symbol_mut(id).detail = Detail::Prop(PropDetail {
                        types: TypeSet::empty(),
                        required: Tri::No,
                        defaults: Box::default(),
                        external_default_sources: DefaultSources::empty(),
                        defaults_complete: true,
                        validator: None,
                        runtime_type: None,
                        form: PropForm::ArrayString,
                    });
                    props.push(id);
                }
            }
            Some(AnyJsExpression::JsObjectExpression(object)) => {
                for member in object.members().iter().flatten() {
                    if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::Spread);
                        continue;
                    }
                    // `{ size }` declares the prop `size` with options held by
                    // a variable, and `{ size() {} }` declares it with an
                    // inline function, which names no type. Any other member
                    // that is not `name: value` is not a declaration the model
                    // can read.
                    let detail = match &member {
                        AnyJsObjectMember::JsPropertyObjectMember(property) => property
                            .value()
                            .ok()
                            .map(|value| self.runtime_prop_detail(Some(value))),
                        AnyJsObjectMember::JsShorthandPropertyObjectMember(_) => None,
                        AnyJsObjectMember::JsMethodObjectMember(_) => {
                            Some(self.runtime_prop_detail(None))
                        }
                        _ => {
                            self.builder.open(
                                component,
                                Namespace::Binding,
                                OpenReason::NonLiteral,
                            );
                            continue;
                        }
                    };
                    let Some(name) = member.name() else {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::NonLiteral);
                        continue;
                    };
                    let detail = detail.unwrap_or(PropDetail {
                        types: TypeSet::from(PropType::Unknown),
                        required: Tri::Unknown,
                        defaults: Box::default(),
                        external_default_sources: DefaultSources::empty(),
                        defaults_complete: true,
                        validator: None,
                        runtime_type: None,
                        form: PropForm::Constructor,
                    });
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        member_name_range(&member),
                        member.syntax(),
                        Namespace::Binding,
                        SymbolKind::Prop,
                    );
                    self.builder.symbol_mut(id).detail = Detail::Prop(detail);
                    props.push(id);
                }
            }
            _ => self
                .builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral),
        }
        props
    }

    fn runtime_prop_detail(&mut self, value: Option<AnyJsExpression>) -> PropDetail {
        let inner = value.as_ref().and_then(|value| value.inner_expression());
        let Some(AnyJsExpression::JsObjectExpression(options)) = &inner else {
            // The value itself is the prop's runtime type.
            let runtime_type = value.as_ref().map(|value| self.node_ref(value.syntax()));
            return PropDetail {
                types: match &inner {
                    // `size: () => {}` passes an inline function, which names
                    // no type.
                    Some(value) if !is_function_expression(value) => self.constructor_types(value),
                    _ => TypeSet::empty(),
                },
                required: Tri::No,
                defaults: Box::default(),
                external_default_sources: DefaultSources::empty(),
                defaults_complete: true,
                validator: None,
                runtime_type,
                form: PropForm::Constructor,
            };
        };
        let mut detail = PropDetail {
            types: TypeSet::empty(),
            required: Tri::No,
            defaults: Box::default(),
            external_default_sources: DefaultSources::empty(),
            defaults_complete: true,
            validator: None,
            runtime_type: None,
            form: PropForm::Options,
        };
        for member in options.members().iter().flatten() {
            // A spread or a computed key may hold a default the model cannot
            // read.
            let Some(name) = member.name() else {
                detail.defaults_complete = false;
                continue;
            };
            match name.text() {
                "type" => {
                    match member_value(&member) {
                        Some(value) => {
                            detail.types = self.constructor_types(&value);
                            detail.runtime_type = Some(self.node_ref(value.syntax()));
                        }
                        // `{ type }` holds the type in a variable.
                        None => detail.types = TypeSet::from(PropType::Unknown),
                    }
                }
                "required" => {
                    detail.required =
                        match member_value(&member).and_then(|value| value.inner_expression()) {
                            Some(AnyJsExpression::AnyJsLiteralExpression(
                                AnyJsLiteralExpression::JsBooleanLiteralExpression(literal),
                            )) => literal.value_token().map_or(Tri::Unknown, |token| {
                                (token.text_trimmed() == "true").into()
                            }),
                            _ => Tri::Unknown,
                        };
                }
                "default" => {
                    let value = match &member {
                        AnyJsObjectMember::JsPropertyObjectMember(property) => {
                            property.value().ok().map(AstNode::into_syntax)
                        }
                        AnyJsObjectMember::JsMethodObjectMember(_)
                        | AnyJsObjectMember::JsShorthandPropertyObjectMember(_) => {
                            Some(member.syntax().clone())
                        }
                        _ => None,
                    };
                    if let Some(value) = value {
                        detail.defaults =
                            Box::new([self.prop_default(&value, DefaultSource::Inline)]);
                    }
                }
                "validator" => {
                    detail.validator = Some(self.host(member.syntax().text_trimmed_range()));
                }
                _ => {}
            }
        }
        detail
    }

    /// Reads the type of a prop written as a constructor (`Boolean`) or an
    /// array of constructors (`[Boolean, String]`).
    fn constructor_types(&self, expression: &AnyJsExpression) -> TypeSet {
        let mut types = TypeSet::empty();
        match expression.inner_expression() {
            Some(AnyJsExpression::JsArrayExpression(array)) => {
                for element in array.elements().iter().flatten() {
                    match element {
                        AnyJsArrayElement::AnyJsExpression(expression) => {
                            types |= self.constructor_types(&expression);
                        }
                        _ => types.insert(PropType::Unknown),
                    }
                }
            }
            Some(AnyJsExpression::JsIdentifierExpression(identifier)) => {
                let ty = identifier
                    .name()
                    .ok()
                    .filter(|reference| self.input.js.binding(reference).is_none())
                    .and_then(|reference| reference.value_token().ok())
                    .map_or(PropType::Unknown, |token| match token.text_trimmed() {
                        "Boolean" => PropType::Boolean,
                        "String" => PropType::String,
                        "Number" => PropType::Number,
                        "Array" => PropType::Array,
                        "Object" => PropType::Object,
                        "Function" => PropType::Function,
                        "Symbol" => PropType::Symbol,
                        "Date" => PropType::Date,
                        "BigInt" => PropType::BigInt,
                        _ => PropType::Unknown,
                    });
                types.insert(ty);
            }
            _ => types.insert(PropType::Unknown),
        }
        types
    }

    /// Reads props written as a type: `defineProps<{ a: string }>()`.
    fn collect_type_props(&mut self, ty: &AnyTsType, component: ComponentId) -> Vec<SymbolId> {
        let mut props = Vec::new();
        let Some(members) = self.type_members(ty, component, Namespace::Binding) else {
            return props;
        };
        for member in members.iter() {
            // `{ title: string }` and `{ onClick(): void }` each declare a
            // prop. Other members, such as index signatures, declare props
            // whose names the model cannot list.
            let (name, types, is_optional) = match &member {
                AnyTsTypeMember::TsPropertySignatureTypeMember(property) => (
                    property.name().ok(),
                    property
                        .type_annotation()
                        .and_then(|annotation| annotation.ty().ok())
                        .map_or_else(TypeSet::empty, |ty| type_set_of(&ty)),
                    property.optional_token().is_some(),
                ),
                AnyTsTypeMember::TsMethodSignatureTypeMember(method) => (
                    method.name().ok(),
                    TypeSet::from(PropType::Function),
                    method.optional_token().is_some(),
                ),
                _ => {
                    self.builder
                        .open(component, Namespace::Binding, OpenReason::UnresolvedType);
                    continue;
                }
            };
            let Some((name, name_range)) =
                name.and_then(|node| Some((node.name()?, node.syntax().text_trimmed_range())))
            else {
                self.builder
                    .open(component, Namespace::Binding, OpenReason::UnresolvedType);
                continue;
            };
            let id = self.add_instance_symbol(
                component,
                name,
                Some(name_range),
                member.syntax(),
                Namespace::Binding,
                SymbolKind::Prop,
            );
            self.builder.symbol_mut(id).detail = Detail::Prop(PropDetail {
                types,
                required: (!is_optional).into(),
                defaults: Box::default(),
                external_default_sources: DefaultSources::empty(),
                defaults_complete: true,
                validator: None,
                runtime_type: None,
                form: PropForm::TypeMember,
            });
            props.push(id);
        }
        props
    }

    /// Returns the members of an object type, following references to type
    /// aliases and interfaces declared in the same tree.
    ///
    /// When the members the type declares are not all listed, `namespace` of
    /// `component` is marked as possibly incomplete. Returns `None` for a type
    /// whose members cannot be listed at all: an imported type, or anything
    /// that is not an object type. An interface that extends another lists
    /// its own members only.
    fn type_members(
        &mut self,
        ty: &AnyTsType,
        component: ComponentId,
        namespace: Namespace,
    ) -> Option<TsTypeMemberList> {
        let resolved = self.resolve_type_members_within(ty, MAX_TYPE_ALIAS_DEPTH);
        if resolved
            .as_ref()
            .is_none_or(|(_, is_complete)| !is_complete)
        {
            self.builder
                .open(component, namespace, OpenReason::UnresolvedType);
        }
        resolved.map(|(members, _)| members)
    }

    /// Returns the members of `ty`, and whether they are all the members the
    /// type declares.
    fn resolve_type_members_within(
        &self,
        ty: &AnyTsType,
        depth: u8,
    ) -> Option<(TsTypeMemberList, bool)> {
        // Aliases can refer to each other in a cycle, which no object type
        // ends.
        let depth = depth.checked_sub(1)?;
        match ty {
            AnyTsType::TsObjectType(object) => Some((object.members(), true)),
            AnyTsType::TsParenthesizedType(parenthesized) => {
                self.resolve_type_members_within(&parenthesized.ty().ok()?, depth)
            }
            AnyTsType::TsReferenceType(reference) => {
                let name = reference.name().ok()?;
                let binding = self.input.js.binding(name.as_js_reference_identifier()?)?;
                let identifier = TsIdentifierBinding::cast(binding.syntax())?;
                if let Some(alias) = identifier.parent::<TsTypeAliasDeclaration>() {
                    self.resolve_type_members_within(&alias.ty().ok()?, depth)
                } else {
                    identifier
                        .parent::<TsInterfaceDeclaration>()
                        .map(|interface| {
                            (interface.members(), interface.extends_clause().is_none())
                        })
                }
            }
            _ => None,
        }
    }

    fn collect_emits_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        match member_value(member) {
            Some(expression) => self.collect_runtime_emits(&expression, component),
            None => self
                .builder
                .open(component, Namespace::Emit, OpenReason::NonLiteral),
        }
    }

    fn collect_runtime_emits(&mut self, expression: &AnyJsExpression, component: ComponentId) {
        match expression.inner_expression() {
            Some(AnyJsExpression::JsArrayExpression(array)) => {
                for element in array.elements().iter().flatten() {
                    let AnyJsArrayElement::AnyJsExpression(element) = element else {
                        self.builder
                            .open(component, Namespace::Emit, OpenReason::NonLiteral);
                        continue;
                    };
                    let Some(name) = static_string_text(&element) else {
                        self.builder
                            .open(component, Namespace::Emit, OpenReason::NonLiteral);
                        continue;
                    };
                    let range = element.syntax().text_trimmed_range();
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        Some(range),
                        element.syntax(),
                        Namespace::Emit,
                        SymbolKind::Emit,
                    );
                    self.builder.symbol_mut(id).detail = Detail::Emit {
                        payload_params: None,
                        validator: None,
                        form: EmitForm::ArrayString,
                    };
                }
            }
            Some(AnyJsExpression::JsObjectExpression(object)) => {
                for member in object.members().iter().flatten() {
                    if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                        self.builder
                            .open(component, Namespace::Emit, OpenReason::Spread);
                        continue;
                    }
                    let Some(name) = member.name() else {
                        self.builder
                            .open(component, Namespace::Emit, OpenReason::NonLiteral);
                        continue;
                    };
                    let function = member_function(&member);
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        member_name_range(&member),
                        member.syntax(),
                        Namespace::Emit,
                        SymbolKind::Emit,
                    );
                    let validator = function
                        .as_ref()
                        .map(|function| self.node_ref(function.syntax()));
                    self.builder.symbol_mut(id).detail = Detail::Emit {
                        payload_params: function
                            .as_ref()
                            .and_then(function_parameters)
                            .map(|(count, _)| count),
                        validator,
                        form: EmitForm::Object,
                    };
                }
            }
            _ => self
                .builder
                .open(component, Namespace::Emit, OpenReason::NonLiteral),
        }
    }

    /// Reads emits written as a type: `defineEmits<{ change: [id: number] }>()`,
    /// `defineEmits<{ change(id: number): void }>()`,
    /// `defineEmits<{ (e: 'change', id: number): void }>()` or
    /// `defineEmits<(e: 'change', id: number) => void>()`.
    fn collect_type_emits(&mut self, ty: &AnyTsType, component: ComponentId) {
        if let Some(function) = self.resolve_function_type_within(ty, MAX_TYPE_ALIAS_DEPTH) {
            match function.parameters() {
                Ok(parameters) => self.collect_signature_emits(
                    &parameters,
                    function.syntax(),
                    EmitForm::FunctionType,
                    component,
                ),
                Err(_) => {
                    self.builder
                        .open(component, Namespace::Emit, OpenReason::UnresolvedType);
                }
            }
            return;
        }
        let Some(members) = self.type_members(ty, component, Namespace::Emit) else {
            return;
        };
        for member in members.iter() {
            match &member {
                AnyTsTypeMember::TsPropertySignatureTypeMember(property) => {
                    let Some(name) = property.name().ok().and_then(|name| name.name()) else {
                        continue;
                    };
                    let payload_params = property
                        .type_annotation()
                        .and_then(|annotation| annotation.ty().ok())
                        .and_then(|ty| match ty {
                            AnyTsType::TsTupleType(tuple) => Some(tuple.elements().len() as u8),
                            _ => None,
                        });
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        property
                            .name()
                            .ok()
                            .map(|name| name.syntax().text_trimmed_range()),
                        property.syntax(),
                        Namespace::Emit,
                        SymbolKind::Emit,
                    );
                    self.builder.symbol_mut(id).detail = Detail::Emit {
                        payload_params,
                        validator: None,
                        form: EmitForm::TypeMember,
                    };
                }
                AnyTsTypeMember::TsCallSignatureTypeMember(signature) => {
                    let Ok(parameters) = signature.parameters() else {
                        continue;
                    };
                    self.collect_signature_emits(
                        &parameters,
                        signature.syntax(),
                        EmitForm::CallSignature,
                        component,
                    );
                }
                AnyTsTypeMember::TsMethodSignatureTypeMember(method) => {
                    let Some(name) = method.name().ok().and_then(|name| name.name()) else {
                        continue;
                    };
                    let payload_params = method
                        .parameters()
                        .ok()
                        .map(|parameters| parameters.items().len() as u8);
                    let id = self.add_instance_symbol(
                        component,
                        name,
                        method
                            .name()
                            .ok()
                            .map(|name| name.syntax().text_trimmed_range()),
                        method.syntax(),
                        Namespace::Emit,
                        SymbolKind::Emit,
                    );
                    self.builder.symbol_mut(id).detail = Detail::Emit {
                        payload_params,
                        validator: None,
                        form: EmitForm::TypeMember,
                    };
                }
                _ => {}
            }
        }
    }

    /// Reads the events a signature declares with the type of its first
    /// parameter, as in `(e: 'change' | 'update', id: number)`. `node` is the
    /// signature, which each event points to.
    fn collect_signature_emits(
        &mut self,
        parameters: &JsParameters,
        node: &JsSyntaxNode,
        form: EmitForm,
        component: ComponentId,
    ) {
        let count = parameters.items().len();
        let Some(Ok(AnyJsParameter::AnyJsFormalParameter(first))) =
            parameters.items().iter().next()
        else {
            return;
        };
        let Some(event_type) = first
            .as_js_formal_parameter()
            .and_then(|parameter| parameter.type_annotation())
            .and_then(|annotation| annotation.ty().ok())
        else {
            self.builder
                .open(component, Namespace::Emit, OpenReason::UnresolvedType);
            return;
        };
        let mut names = Vec::new();
        if !string_literal_types(&event_type, &mut names) {
            self.builder
                .open(component, Namespace::Emit, OpenReason::UnresolvedType);
        }
        for (name, range) in names {
            let id = self.add_instance_symbol(
                component,
                name,
                Some(range),
                node,
                Namespace::Emit,
                SymbolKind::Emit,
            );
            self.builder.symbol_mut(id).detail = Detail::Emit {
                payload_params: Some(count.saturating_sub(1) as u8),
                validator: None,
                form,
            };
        }
    }

    /// Returns the function type `ty` is, following parentheses and local
    /// type aliases.
    fn resolve_function_type_within(&self, ty: &AnyTsType, depth: u8) -> Option<TsFunctionType> {
        // Aliases can refer to each other in a cycle.
        let depth = depth.checked_sub(1)?;
        match ty {
            AnyTsType::TsFunctionType(function) => Some(function.clone()),
            AnyTsType::TsParenthesizedType(parenthesized) => {
                self.resolve_function_type_within(&parenthesized.ty().ok()?, depth)
            }
            AnyTsType::TsReferenceType(reference) => {
                let name = reference.name().ok()?;
                let binding = self.input.js.binding(name.as_js_reference_identifier()?)?;
                let alias = TsIdentifierBinding::cast(binding.syntax())?
                    .parent::<TsTypeAliasDeclaration>()?;
                self.resolve_function_type_within(&alias.ty().ok()?, depth)
            }
            _ => None,
        }
    }

    /// Reads the `slots` option written as `Object as SlotsType<{ ... }>`.
    ///
    /// Vue ignores the runtime value of the option, so its type argument is
    /// the only place slot names are written. Any other form leaves the
    /// slots of the component open.
    fn collect_slots_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        let ty = member_value(member)
            .and_then(|value| match value.omit_parentheses() {
                AnyJsExpression::TsAsExpression(expression) => expression.ty().ok(),
                _ => None,
            })
            .and_then(|ty| match ty {
                AnyTsType::TsReferenceType(reference)
                    if reference.name().is_ok_and(|name| {
                        name.as_js_reference_identifier()
                            .is_some_and(|name| name.has_name("SlotsType"))
                    }) =>
                {
                    reference
                        .type_arguments()?
                        .ts_type_argument_list()
                        .iter()
                        .next()?
                        .ok()
                }
                _ => None,
            });
        self.collect_type_slots(ty.as_ref(), component);
    }

    /// Reads slots written as a type: `defineSlots<{ default(): any }>()`.
    ///
    /// When `ty` is `None` or its members cannot be listed, the slots of the
    /// component are left open.
    fn collect_type_slots(&mut self, ty: Option<&AnyTsType>, component: ComponentId) {
        let Some(ty) = ty else {
            self.builder
                .open(component, Namespace::Slot, OpenReason::UnresolvedType);
            return;
        };
        let Some(members) = self.type_members(ty, component, Namespace::Slot) else {
            return;
        };
        for member in members.iter() {
            // Other members, such as index signatures, declare slots whose
            // names the model cannot list.
            let name = match &member {
                AnyTsTypeMember::TsPropertySignatureTypeMember(property) => property.name().ok(),
                AnyTsTypeMember::TsMethodSignatureTypeMember(method) => method.name().ok(),
                _ => None,
            };
            let Some((name, name_range)) =
                name.and_then(|node| Some((node.name()?, node.syntax().text_trimmed_range())))
            else {
                self.builder
                    .open(component, Namespace::Slot, OpenReason::UnresolvedType);
                continue;
            };
            self.add_instance_symbol(
                component,
                name,
                Some(name_range),
                member.syntax(),
                Namespace::Slot,
                SymbolKind::Slot,
            );
        }
    }

    fn collect_data_option(
        &mut self,
        member: &AnyJsObjectMember,
        component: ComponentId,
        kind: SymbolKind,
    ) {
        // `data: { ... }`, or a function whose every return is an object
        // literal. Anything else holds members the model cannot list.
        let (objects, is_readable) =
            match member_value(member).and_then(|value| value.inner_expression()) {
                Some(AnyJsExpression::JsObjectExpression(object)) => (vec![object], true),
                _ => member_function(member)
                    .map_or((Vec::new(), false), |function| returned_objects(&function)),
            };
        if !is_readable {
            self.builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral);
        }
        let has_several_objects = objects.len() > 1;
        for object in objects {
            self.collect_object_members(&object, component, kind, None);
        }
        // The function returns one of the objects, so a property that more
        // than one of them declares may have the members of any of them.
        if has_several_objects {
            let data = &self.builder.data;
            let declared: Vec<_> = data.components[component.index()]
                .symbols
                .iter()
                .copied()
                .filter(|id| {
                    let symbol = &data.symbols[id.index()];
                    symbol.kind == kind && symbol.parent.is_none()
                })
                .collect();
            let repeated: Vec<_> = declared
                .iter()
                .copied()
                .filter(|id| {
                    let name = data.symbols[id.index()].name.text();
                    declared
                        .iter()
                        .any(|other| other != id && data.symbols[other.index()].name.text() == name)
                })
                .collect();
            for id in repeated {
                self.open_members(id);
            }
        }
    }

    /// Records each member of `object` as a declaration of `kind`. Members
    /// whose value is an object literal get their own members recorded as
    /// children, so nested data such as `user.name` can be resolved.
    fn collect_object_members(
        &mut self,
        object: &JsObjectExpression,
        component: ComponentId,
        kind: SymbolKind,
        parent: Option<SymbolId>,
    ) {
        for member in object.members().iter().flatten() {
            if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                match parent {
                    Some(parent) => self.open_members(parent),
                    None => self
                        .builder
                        .open(component, Namespace::Binding, OpenReason::Spread),
                }
                continue;
            }
            let Some(name) = member.name() else {
                match parent {
                    Some(parent) => self.open_members(parent),
                    None => {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::NonLiteral);
                    }
                }
                continue;
            };
            let id = self.add_instance_symbol(
                component,
                name,
                member_name_range(&member),
                member.syntax(),
                Namespace::Binding,
                kind,
            );
            if let Some(parent) = parent {
                // Nested members are reached through their parent, not by a
                // bare name, so they do not belong in the instance scope.
                let scope = self.builder.data.symbols[id.index()].scope;
                self.builder.data.scopes[scope.index()]
                    .symbols
                    .retain(|symbol| *symbol != id);
                self.builder.symbol_mut(id).parent = Some(parent);
            }
            // `this` in a data function is the component instance, but the
            // members it can read there are props only, so `this.name` is not
            // followed.
            let mut value = Vec::new();
            match &member {
                AnyJsObjectMember::JsMethodObjectMember(_) => value.push(ValueSource::Function),
                AnyJsObjectMember::JsShorthandPropertyObjectMember(shorthand) => {
                    match shorthand.name() {
                        Ok(name) => self.reference_sources(&name, MAX_VALUE_DEPTH, &mut value),
                        Err(_) => value.push(ValueSource::Unknown),
                    }
                }
                _ => match member_value(&member) {
                    Some(expression) => {
                        self.value_sources(&expression, false, MAX_VALUE_DEPTH, &mut value);
                    }
                    None => value.push(ValueSource::Unknown),
                },
            }
            self.builder.symbol_mut(id).detail = Detail::Data {
                value: value.into_boxed_slice(),
            };
            // Only an object written as is has a known shape: `{} as Form`
            // stands for an object whose members the type describes.
            if kind == SymbolKind::Data
                && let Some(AnyJsExpression::JsObjectExpression(nested)) =
                    member_value(&member).map(AnyJsExpression::omit_parentheses)
            {
                self.builder.symbol_mut(id).detail = Detail::Object { open: false };
                self.collect_object_members(&nested, component, kind, Some(id));
            }
        }
    }

    /// Records that the object literal value of `symbol` has members the
    /// model cannot name.
    fn open_members(&mut self, symbol: SymbolId) {
        if let Detail::Object { open } = &mut self.builder.symbol_mut(symbol).detail {
            *open = true;
        }
    }

    fn collect_computed_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        let Some(AnyJsExpression::JsObjectExpression(object)) =
            member_value(member).and_then(|value| value.inner_expression())
        else {
            self.builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral);
            return;
        };
        for member in object.members().iter().flatten() {
            if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                self.builder
                    .open(component, Namespace::Binding, OpenReason::Spread);
                continue;
            }
            let Some(name) = member.name() else {
                self.builder
                    .open(component, Namespace::Binding, OpenReason::NonLiteral);
                continue;
            };
            let mut getter = None;
            let mut setter = None;
            let mut getter_function = None;
            match &member {
                AnyJsObjectMember::JsMethodObjectMember(method) => {
                    getter = Some(method.syntax().clone());
                    getter_function = member_function(&member);
                }
                _ => match member_value(&member).and_then(|value| value.inner_expression()) {
                    Some(AnyJsExpression::JsObjectExpression(accessors)) => {
                        for accessor in accessors.members().iter().flatten() {
                            match accessor.name().as_ref().map(TokenText::text) {
                                Some("get") => {
                                    getter = Some(accessor.syntax().clone());
                                    getter_function = member_function(&accessor);
                                }
                                Some("set") => {
                                    setter = Some(accessor.syntax().text_trimmed_range());
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(value) if is_function_expression(&value) => {
                        getter = Some(value.syntax().clone());
                        getter_function = expression_function(&value);
                    }
                    _ => {}
                },
            }
            let returns = getter_function
                .as_ref()
                .and_then(|function| self.return_sources(function, binds_instance_this(function)));
            let id = self.add_instance_symbol(
                component,
                name,
                member_name_range(&member),
                member.syntax(),
                Namespace::Binding,
                SymbolKind::Computed,
            );
            self.builder.symbol_mut(id).detail = Detail::Computed {
                getter: getter.map(|getter| self.node_ref(&getter)),
                setter: setter.map(|range| self.host(range)),
                returns,
            };
        }
    }

    fn collect_methods_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        let Some(AnyJsExpression::JsObjectExpression(object)) =
            member_value(member).and_then(|value| value.inner_expression())
        else {
            self.builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral);
            return;
        };
        for member in object.members().iter().flatten() {
            if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                self.builder
                    .open(component, Namespace::Binding, OpenReason::Spread);
                continue;
            }
            let Some(name) = member.name() else {
                self.builder
                    .open(component, Namespace::Binding, OpenReason::NonLiteral);
                continue;
            };
            let function = member_function(&member);
            let id = self.add_instance_symbol(
                component,
                name,
                member_name_range(&member),
                member.syntax(),
                Namespace::Binding,
                SymbolKind::Method,
            );
            if let Some(function) = &function
                && let Some((params, rest)) = function_parameters(function)
            {
                let returns = self
                    .return_sources(function, binds_instance_this(function))
                    .unwrap_or_else(|| Box::new([ValueSource::Unknown]));
                self.builder.symbol_mut(id).detail = Detail::Method {
                    params,
                    rest,
                    returns,
                };
            }
        }
    }

    fn collect_watch_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        let Some(AnyJsExpression::JsObjectExpression(object)) =
            member_value(member).and_then(|value| value.inner_expression())
        else {
            return;
        };
        for member in object.members().iter().flatten() {
            let Some(name) = member.name() else {
                continue;
            };
            let name_node = member_name_node(&member);
            if let Some(name_node) = &name_node {
                // `'user.name'` watches the member `name` of `user`.
                let mut segments = name.split('.');
                if let Some(first) = segments.next() {
                    self.add_option_name(
                        component,
                        name_node,
                        first,
                        segments.collect(),
                        Access::Read,
                    );
                }
            }
            if let Some(value) = member_value(&member) {
                self.collect_watch_handlers(&value, component);
            }
            self.add_instance_symbol(
                component,
                name,
                name_node.map(|name| name.text_trimmed_range()),
                member.syntax(),
                Namespace::Option,
                SymbolKind::Watcher,
            );
        }
    }

    /// Reads the methods a watcher names as its handlers: `'onChange'`,
    /// `{ handler: 'onChange' }`, or an array of those.
    fn collect_watch_handlers(&mut self, value: &AnyJsExpression, component: ComponentId) {
        match value.clone().omit_parentheses() {
            AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsStringLiteralExpression(handler),
            ) => {
                if let Ok(name) = handler.inner_string_text() {
                    self.add_option_name(
                        component,
                        handler.syntax(),
                        name,
                        Box::default(),
                        Access::Call,
                    );
                }
            }
            AnyJsExpression::JsArrayExpression(array) => {
                for element in array.elements().iter().flatten() {
                    if let AnyJsArrayElement::AnyJsExpression(element) = element {
                        self.collect_watch_handlers(&element, component);
                    }
                }
            }
            AnyJsExpression::JsObjectExpression(object) => {
                for member in object.members().iter().flatten() {
                    if member.name().is_some_and(|name| name.text() == "handler")
                        && let Some(handler) = member_value(&member)
                        && !matches!(
                            handler.clone().omit_parentheses(),
                            AnyJsExpression::JsArrayExpression(_)
                                | AnyJsExpression::JsObjectExpression(_)
                        )
                    {
                        self.collect_watch_handlers(&handler, component);
                    }
                }
            }
            _ => {}
        }
    }

    /// Reads the names listed in the `expose` option.
    fn collect_expose_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        let Some(AnyJsExpression::JsArrayExpression(array)) =
            member_value(member).and_then(|value| value.inner_expression())
        else {
            return;
        };
        for element in array.elements().iter().flatten() {
            if let AnyJsArrayElement::AnyJsExpression(AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsStringLiteralExpression(literal),
            )) = element
                && let Ok(name) = literal.inner_string_text()
            {
                self.add_option_name(
                    component,
                    literal.syntax(),
                    name,
                    Box::default(),
                    Access::Read,
                );
            }
        }
    }

    /// Records a name of the component instance written as a string, for the
    /// reference pass to resolve. `node` is the node that holds the name: a
    /// string, or the key of a `watch` entry.
    fn add_option_name(
        &mut self,
        component: ComponentId,
        node: &JsSyntaxNode,
        name: TokenText,
        path: Box<[TokenText]>,
        access: Access,
    ) {
        let range = self.host(node.text_trimmed_range());
        let node = self.builder.add_js_node(self.input.snippet, node);
        self.builder.option_names.push(OptionName {
            component,
            range,
            node,
            name,
            path,
            access,
        });
    }

    fn collect_inject_option(&mut self, member: &AnyJsObjectMember, component: ComponentId) {
        match member_value(member).and_then(|value| value.inner_expression()) {
            Some(AnyJsExpression::JsArrayExpression(array)) => {
                for element in array.elements().iter().flatten() {
                    let AnyJsArrayElement::AnyJsExpression(
                        AnyJsExpression::AnyJsLiteralExpression(
                            AnyJsLiteralExpression::JsStringLiteralExpression(literal),
                        ),
                    ) = element
                    else {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::NonLiteral);
                        continue;
                    };
                    let Ok(name) = literal.inner_string_text() else {
                        continue;
                    };
                    let range = literal.syntax().text_trimmed_range();
                    self.add_instance_symbol(
                        component,
                        name,
                        Some(range),
                        literal.syntax(),
                        Namespace::Binding,
                        SymbolKind::Inject,
                    );
                }
            }
            Some(AnyJsExpression::JsObjectExpression(object)) => {
                for member in object.members().iter().flatten() {
                    let Some(name) = member.name() else {
                        self.builder
                            .open(component, Namespace::Binding, OpenReason::NonLiteral);
                        continue;
                    };
                    self.add_instance_symbol(
                        component,
                        name,
                        member_name_range(&member),
                        member.syntax(),
                        Namespace::Binding,
                        SymbolKind::Inject,
                    );
                }
            }
            _ => self
                .builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral),
        }
    }

    fn collect_registrations(
        &mut self,
        member: &AnyJsObjectMember,
        component: ComponentId,
        namespace: Namespace,
        kind: SymbolKind,
    ) {
        let Some(AnyJsExpression::JsObjectExpression(object)) =
            member_value(member).and_then(|value| value.inner_expression())
        else {
            self.builder
                .open(component, namespace, OpenReason::NonLiteral);
            return;
        };
        for member in object.members().iter().flatten() {
            if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                self.builder.open(component, namespace, OpenReason::Spread);
                continue;
            }
            let Some(name) = member.name() else {
                self.builder
                    .open(component, namespace, OpenReason::NonLiteral);
                continue;
            };
            self.add_instance_symbol(
                component,
                name,
                member_name_range(&member),
                member.syntax(),
                namespace,
                kind,
            );
        }
    }

    /// Reads a `setup()` function: its parameters, the hooks and watchers it
    /// registers, and the members of the object it returns.
    fn collect_setup_function(
        &mut self,
        function: Option<AnyFunctionLike>,
        component: ComponentId,
    ) {
        // `setup: sharedSetup` exposes bindings the model cannot list, and
        // uses declarations in code the model does not read.
        let Some(function) = function else {
            self.builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral);
            self.builder.open_all_uses(component);
            return;
        };
        let setup_function = self.node_ref(function.syntax());
        self.builder.component_mut(component).setup_function = Some(setup_function);

        if let Some(parameters) = parameter_patterns(&function) {
            if let Some(props) = parameters.first() {
                self.assign_props_role(props, component, &[]);
            }
            match parameters.get(1) {
                Some(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                    context,
                ))) => {
                    self.set_role(context, Origin::SetupContext, component, None);
                }
                Some(AnyJsBindingPattern::JsObjectBindingPattern(pattern)) => {
                    for (name, binding, _) in object_pattern_bindings(pattern) {
                        if name.text() == "emit" {
                            self.set_role(&binding, Origin::SetupEmit, component, None);
                        }
                    }
                }
                _ => {}
            }
        }

        for statement in function.statements().into_iter().flatten() {
            if let AnyJsStatement::JsExpressionStatement(statement) = &statement
                && let Ok(expression) = statement.expression()
            {
                self.collect_setup_call(&expression, component);
            }
        }

        // `return toRefs(state)` exposes bindings the model cannot list.
        let (objects, is_readable) = returned_objects(&function);
        if !is_readable {
            self.builder
                .open(component, Namespace::Binding, OpenReason::NonLiteral);
        }
        for object in objects {
            for member in object.members().iter().flatten() {
                if matches!(member, AnyJsObjectMember::JsSpread(_)) {
                    self.builder
                        .open(component, Namespace::Binding, OpenReason::Spread);
                    continue;
                }
                let Some(name) = member.name() else {
                    self.builder
                        .open(component, Namespace::Binding, OpenReason::NonLiteral);
                    continue;
                };
                self.add_instance_symbol(
                    component,
                    name,
                    member_name_range(&member),
                    member.syntax(),
                    Namespace::Binding,
                    SymbolKind::SetupReturn,
                );
            }
        }
    }

    /// Reads the top-level statements of a `<script setup>` block.
    fn collect_setup_statements(
        &mut self,
        items: impl Iterator<Item = AnyJsModuleItem>,
        component: ComponentId,
    ) {
        for item in items {
            let AnyJsModuleItem::AnyJsStatement(statement) = item else {
                continue;
            };
            match statement {
                AnyJsStatement::JsExpressionStatement(statement) => {
                    if let Ok(expression) = statement.expression() {
                        self.collect_macro(&expression, None, component);
                        self.collect_setup_call(&expression, component);
                    }
                }
                AnyJsStatement::JsVariableStatement(statement) => {
                    let Ok(declaration) = statement.declaration() else {
                        continue;
                    };
                    for declarator in declaration.declarators().iter().flatten() {
                        let Some(expression) = declarator
                            .initializer()
                            .and_then(|initializer| initializer.expression().ok())
                        else {
                            continue;
                        };
                        let pattern = declarator.id().ok();
                        self.collect_macro(&expression, pattern.as_ref(), component);
                        self.assign_origin(&expression, pattern.as_ref(), component);
                    }
                }
                _ => {}
            }
        }
    }

    /// Records the origin of a top-level `<script setup>` variable from the
    /// call that initializes it, as in `const count = ref(0)`.
    fn assign_origin(
        &mut self,
        expression: &AnyJsExpression,
        pattern: Option<&AnyJsBindingPattern>,
        component: ComponentId,
    ) {
        let Some(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(binding))) =
            pattern
        else {
            return;
        };
        let Some(AnyJsExpression::JsCallExpression(call)) = expression.inner_expression() else {
            return;
        };
        let origin = if self.is_composition_call(&call, "ref") {
            Origin::Ref
        } else if self.is_composition_call(&call, "shallowRef") {
            Origin::ShallowRef
        } else if self.is_composition_call(&call, "computed") {
            Origin::Computed
        } else if self.is_composition_call(&call, "useTemplateRef") {
            Origin::UseTemplateRef
        } else if self.is_composition_call(&call, "useSlots") {
            Origin::UseSlots
        } else if self.is_composition_call(&call, "useAttrs") {
            Origin::UseAttrs
        } else {
            return;
        };
        self.set_role(binding, origin, component, None);
        if origin == Origin::Computed
            && let Some(symbol) = self.binding_symbol(binding)
        {
            let getter = call
                .arguments()
                .ok()
                .and_then(|arguments| arguments.args().iter().next()?.ok())
                .map(|argument| self.node_ref(argument.syntax()));
            // `computed(() => value)`, or `computed({ get, set })`.
            let getter_function =
                first_argument(&call).and_then(|argument| match argument.inner_expression() {
                    Some(AnyJsExpression::JsObjectExpression(accessors)) => accessors
                        .members()
                        .iter()
                        .flatten()
                        .find(|accessor| accessor.name().is_some_and(|name| name.text() == "get"))
                        .and_then(|accessor| member_function(&accessor)),
                    _ => expression_function(&argument),
                });
            // `this` is not the component instance in `<script setup>`.
            let returns = getter_function
                .as_ref()
                .and_then(|function| self.return_sources(function, false));
            self.builder.symbol_mut(symbol).detail = Detail::Computed {
                getter,
                setter: None,
                returns,
            };
        }
    }

    /// Records a lifecycle hook or watcher registered by a call at the top
    /// level of a setup function, such as `onMounted(() => {})`.
    fn collect_setup_call(&mut self, expression: &AnyJsExpression, component: ComponentId) {
        let Some(AnyJsExpression::JsCallExpression(call)) = expression.inner_expression() else {
            return;
        };
        let Some(reference) = self.callee_reference(&call) else {
            return;
        };
        let Ok(callee_token) = reference.value_token() else {
            return;
        };
        if self
            .input
            .js
            .binding(&reference)
            .is_some_and(|binding| !binding.is_imported())
        {
            return;
        }
        let callee = callee_token.text_trimmed();
        if let Some((_, hook)) = LIFECYCLE_FUNCTIONS.iter().find(|(name, _)| *name == callee) {
            self.add_instance_symbol(
                component,
                Text::new_static(hook),
                Some(callee_token.text_trimmed_range()),
                call.syntax(),
                Namespace::Option,
                SymbolKind::LifecycleHook,
            );
        } else if WATCH_FUNCTIONS.contains(&callee) {
            self.add_instance_symbol(
                component,
                callee_token.token_text_trimmed(),
                Some(callee_token.text_trimmed_range()),
                call.syntax(),
                Namespace::Option,
                SymbolKind::Watcher,
            );
        }
    }

    /// Reads a compiler macro call, alone or as the initializer of a variable
    /// declared with `pattern`.
    fn collect_macro(
        &mut self,
        expression: &AnyJsExpression,
        pattern: Option<&AnyJsBindingPattern>,
        component: ComponentId,
    ) {
        let Some(AnyJsExpression::JsCallExpression(call)) = expression.inner_expression() else {
            return;
        };

        // withDefaults(defineProps<Props>(), { ... })
        let (props_call, with_defaults) = if self.is_macro_call(&call, "withDefaults") {
            let inner = first_argument(&call)
                .and_then(|argument| argument.inner_expression())
                .and_then(|argument| argument.as_js_call_expression().cloned());
            match inner {
                Some(inner) if self.is_macro_call(&inner, "defineProps") => (inner, Some(&call)),
                _ => return,
            }
        } else {
            (call.clone(), None)
        };

        if self.is_macro_call(&props_call, "defineProps") {
            self.collect_define_props(&props_call, with_defaults, pattern, component);
        } else if self.is_macro_call(&call, "defineEmits") {
            if let Some(argument) = first_argument(&call) {
                self.collect_runtime_emits(&argument, component);
            }
            if let Some(ty) = first_type_argument(&call) {
                self.collect_type_emits(&ty, component);
            }
            if let Some(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                binding,
            ))) = pattern
            {
                self.set_role(binding, Origin::DefineEmits, component, None);
            }
        } else if self.is_macro_call(&call, "defineModel") {
            // defineModel('name', options) or defineModel(options)
            let mut arguments = call
                .arguments()
                .ok()
                .into_iter()
                .flat_map(|arguments| arguments.args().iter().flatten())
                .filter_map(|argument| argument.as_any_js_expression().cloned());
            let mut options = arguments.next();
            let name = match options
                .as_ref()
                .and_then(|argument| argument.inner_expression())
            {
                Some(AnyJsExpression::AnyJsLiteralExpression(
                    AnyJsLiteralExpression::JsStringLiteralExpression(literal),
                )) => {
                    options = arguments.next();
                    literal.inner_string_text().ok().map(|name| {
                        (
                            Text::from(name),
                            Some(literal.syntax().text_trimmed_range()),
                        )
                    })
                }
                _ => None,
            };
            let (name, range) = name.unwrap_or_else(|| (Text::new_static("modelValue"), None));
            let ty = first_type_argument(&call);
            let id = self.add_instance_symbol(
                component,
                name,
                range,
                call.syntax(),
                Namespace::Binding,
                SymbolKind::Model,
            );
            // A model declares a prop, whose options are written like those
            // of `props: { name: options }`. A bare `defineModel()` says
            // nothing about it.
            if options.is_some() || ty.is_some() {
                let mut detail = self.runtime_prop_detail(options);
                // A runtime `type` option takes precedence over the type
                // argument.
                if detail.types.is_empty()
                    && let Some(ty) = ty
                {
                    detail.types = type_set_of(&ty);
                    detail.form = PropForm::TypeMember;
                }
                self.builder.symbol_mut(id).detail = Detail::Prop(detail);
            }
            if let Some(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                binding,
            ))) = pattern
            {
                self.set_role(binding, Origin::DefineModel, component, None);
            }
        } else if self.is_macro_call(&call, "defineSlots") {
            self.collect_type_slots(first_type_argument(&call).as_ref(), component);
            if let Some(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                binding,
            ))) = pattern
            {
                self.set_role(binding, Origin::DefineSlots, component, None);
            }
        } else if self.is_macro_call(&call, "defineOptions")
            && let Some(AnyJsExpression::JsObjectExpression(object)) =
                first_argument(&call).and_then(|argument| argument.inner_expression())
        {
            self.collect_options_object(&object, component);
        }
    }

    /// Reads a `defineProps()` call. `with_defaults` is the `withDefaults()`
    /// call that `call` is passed to, if any.
    fn collect_define_props(
        &mut self,
        call: &JsCallExpression,
        with_defaults: Option<&JsCallExpression>,
        pattern: Option<&AnyJsBindingPattern>,
        component: ComponentId,
    ) {
        let mut props = Vec::new();
        if let Some(argument) = first_argument(call) {
            props.extend(self.collect_runtime_props(&argument, component));
        }
        if let Some(ty) = first_type_argument(call) {
            props.extend(self.collect_type_props(&ty, component));
        }

        let mut external_default_sources = DefaultSources::empty();
        let mut defaults_complete = true;
        if let Some(with_defaults) = with_defaults {
            external_default_sources |= DefaultSource::WithDefaults;
            let defaults = with_defaults
                .arguments()
                .ok()
                .and_then(|arguments| arguments.args().iter().nth(1));
            match defaults {
                None => {}
                Some(Ok(AnyJsCallArgument::AnyJsExpression(defaults))) => {
                    match defaults.inner_expression() {
                        Some(AnyJsExpression::JsObjectExpression(defaults)) => {
                            defaults_complete = self.collect_with_defaults(&defaults, &props);
                        }
                        _ => defaults_complete = false,
                    }
                }
                Some(_) => defaults_complete = false,
            }
        }
        if matches!(
            pattern,
            Some(AnyJsBindingPattern::JsObjectBindingPattern(_))
        ) {
            external_default_sources |= DefaultSource::Destructure;
        }
        for &id in &props {
            if let Detail::Prop(detail) = &mut self.builder.symbol_mut(id).detail {
                detail.external_default_sources = external_default_sources;
                detail.defaults_complete &= defaults_complete;
            }
        }

        if let Some(pattern) = pattern {
            self.assign_props_role(pattern, component, &props);
        }
    }

    /// Records the members of the object passed to `withDefaults()` as
    /// defaults of `props`. Returns `false` when a member does not have a
    /// static name, such as a spread, so that it may give a default to any
    /// prop.
    fn collect_with_defaults(&mut self, defaults: &JsObjectExpression, props: &[SymbolId]) -> bool {
        let mut complete = true;
        for member in defaults.members().iter().flatten() {
            let Some(name) = member.name() else {
                complete = false;
                continue;
            };
            let value = match &member {
                AnyJsObjectMember::JsPropertyObjectMember(property) => {
                    property.value().ok().map(AstNode::into_syntax)
                }
                other => Some(other.syntax().clone()),
            };
            if let Some(value) = value {
                self.add_prop_default(props, name.text(), &value, DefaultSource::WithDefaults);
            }
        }
        complete
    }

    /// Records what the binding pattern that receives the props object
    /// stands for: the object itself, or individual props when destructured.
    fn assign_props_role(
        &mut self,
        pattern: &AnyJsBindingPattern,
        component: ComponentId,
        props: &[SymbolId],
    ) {
        match pattern {
            AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(binding)) => {
                let origin = if props.is_empty()
                    && self.builder.data.components[component.index()].kind != ComponentKind::Setup
                {
                    Origin::SetupProps
                } else {
                    Origin::DefineProps
                };
                self.set_role(binding, origin, component, None);
            }
            AnyJsBindingPattern::JsObjectBindingPattern(pattern) => {
                for (name, binding, default) in object_pattern_bindings(pattern) {
                    let prop = props
                        .iter()
                        .copied()
                        .chain(
                            self.builder.data.components[component.index()]
                                .symbols
                                .clone(),
                        )
                        .find(|id| {
                            let symbol = &self.builder.data.symbols[id.index()];
                            symbol.kind == SymbolKind::Prop && symbol.name.text() == name.text()
                        });
                    self.set_role(&binding, Origin::PropsDestructure, component, prop);
                    if let Some(default) = default {
                        self.add_prop_default(
                            props,
                            name.text(),
                            default.syntax(),
                            DefaultSource::Destructure,
                        );
                    }
                }
            }
            _ => {}
        }
    }

    /// Describes `node`, a node of the tree, for a row of the model.
    fn node_ref(&mut self, node: &JsSyntaxNode) -> JsNodeRef {
        JsNodeRef {
            range: self.host(node.text_trimmed_range()),
            node: self.builder.add_js_node(self.input.snippet, node),
        }
    }

    /// Describes the default value of a prop written as `value`: an
    /// expression, or the object member that holds it.
    fn prop_default(&mut self, value: &JsSyntaxNode, source: DefaultSource) -> PropDefaultData {
        PropDefaultData {
            range: self.host(value.text_trimmed_range()),
            node: self.builder.add_js_node(self.input.snippet, value),
            source,
        }
    }

    fn add_prop_default(
        &mut self,
        props: &[SymbolId],
        name: &str,
        value: &JsSyntaxNode,
        source: DefaultSource,
    ) {
        let default = self.prop_default(value, source);
        let Some(id) = props
            .iter()
            .copied()
            .find(|id| self.builder.data.symbols[id.index()].name.text() == name)
        else {
            return;
        };
        if let Detail::Prop(detail) = &mut self.builder.symbol_mut(id).detail {
            let mut defaults = std::mem::take(&mut detail.defaults).into_vec();
            defaults.push(default);
            detail.defaults = defaults.into_boxed_slice();
        }
    }

    fn binding_symbol(&self, binding: &JsIdentifierBinding) -> Option<SymbolId> {
        let range = self.host(binding.name_token().ok()?.text_trimmed_range());
        self.module_symbol_at(range)
    }

    fn set_role(
        &mut self,
        binding: &JsIdentifierBinding,
        origin: Origin,
        component: ComponentId,
        prop: Option<SymbolId>,
    ) {
        let Ok(token) = binding.name_token() else {
            return;
        };
        let range = self.host(token.text_trimmed_range());
        self.builder.roles.insert(
            range,
            Role {
                origin,
                component,
                prop,
            },
        );
        if let Some(symbol) = self.module_symbol_at(range) {
            self.builder.symbol_mut(symbol).origin = origin;
        }
    }

    /// Classifies what each `return` statement of `function` returns. A
    /// `return` without a value returns `undefined`.
    ///
    /// `has_instance_this` says whether `this` in the function is the
    /// component instance, as in a method of an options object.
    ///
    /// Returns `None` when the body of the function cannot be read.
    fn return_sources(
        &self,
        function: &AnyFunctionLike,
        has_instance_this: bool,
    ) -> Option<Box<[ValueSource]>> {
        let mut sources = Vec::new();
        for value in function_returns(function)? {
            match value {
                Some(expression) => self.value_sources(
                    &expression,
                    has_instance_this,
                    MAX_VALUE_DEPTH,
                    &mut sources,
                ),
                None => sources.push(ValueSource::NotFunction),
            }
        }
        Some(sources.into_boxed_slice())
    }

    /// Adds to `sources` what `expression` may evaluate to. A conditional or
    /// logical expression adds one source per branch.
    ///
    /// `this.name` and `this.name()` are recorded as members of the instance
    /// only with `has_instance_this`. `depth` limits how many variables are
    /// followed to their initializers.
    fn value_sources(
        &self,
        expression: &AnyJsExpression,
        has_instance_this: bool,
        depth: u8,
        sources: &mut Vec<ValueSource>,
    ) {
        let Some(expression) = expression.inner_expression() else {
            sources.push(ValueSource::Unknown);
            return;
        };
        let source = match expression {
            AnyJsExpression::AnyJsLiteralExpression(_)
            | AnyJsExpression::JsArrayExpression(_)
            | AnyJsExpression::JsObjectExpression(_)
            | AnyJsExpression::JsBinaryExpression(_)
            | AnyJsExpression::JsInExpression(_)
            | AnyJsExpression::JsInstanceofExpression(_)
            | AnyJsExpression::JsUnaryExpression(_)
            | AnyJsExpression::JsPreUpdateExpression(_)
            | AnyJsExpression::JsPostUpdateExpression(_) => ValueSource::NotFunction,
            // A tag function can return anything.
            AnyJsExpression::JsTemplateExpression(template) => {
                if template.tag().is_some() {
                    ValueSource::Unknown
                } else {
                    ValueSource::NotFunction
                }
            }
            AnyJsExpression::JsArrowFunctionExpression(_)
            | AnyJsExpression::JsFunctionExpression(_)
            | AnyJsExpression::JsClassExpression(_) => ValueSource::Function,
            AnyJsExpression::JsConditionalExpression(conditional) => {
                for branch in [conditional.consequent(), conditional.alternate()] {
                    match branch {
                        Ok(branch) => {
                            self.value_sources(&branch, has_instance_this, depth, sources);
                        }
                        Err(_) => sources.push(ValueSource::Unknown),
                    }
                }
                return;
            }
            AnyJsExpression::JsLogicalExpression(logical) => {
                for operand in [logical.left(), logical.right()] {
                    match operand {
                        Ok(operand) => {
                            self.value_sources(&operand, has_instance_this, depth, sources);
                        }
                        Err(_) => sources.push(ValueSource::Unknown),
                    }
                }
                return;
            }
            AnyJsExpression::JsSequenceExpression(sequence) => {
                match sequence.right() {
                    Ok(right) => self.value_sources(&right, has_instance_this, depth, sources),
                    Err(_) => sources.push(ValueSource::Unknown),
                }
                return;
            }
            AnyJsExpression::JsStaticMemberExpression(member) if has_instance_this => {
                this_member_name(&member).map_or(ValueSource::Unknown, ValueSource::Member)
            }
            AnyJsExpression::JsCallExpression(call) if has_instance_this => call
                .callee()
                .ok()
                .and_then(|callee| match callee.omit_parentheses() {
                    AnyJsExpression::JsStaticMemberExpression(member) => this_member_name(&member),
                    _ => None,
                })
                .map_or(ValueSource::Unknown, ValueSource::MemberCall),
            AnyJsExpression::JsIdentifierExpression(identifier) => {
                match identifier.name() {
                    Ok(name) => self.reference_sources(&name, depth, sources),
                    Err(_) => sources.push(ValueSource::Unknown),
                }
                return;
            }
            _ => ValueSource::Unknown,
        };
        sources.push(source);
    }

    /// Adds to `sources` what the variable `reference` names may hold.
    ///
    /// A variable that is never reassigned is followed to its initializer.
    /// Functions and classes declared by name are functions.
    fn reference_sources(
        &self,
        reference: &JsReferenceIdentifier,
        depth: u8,
        sources: &mut Vec<ValueSource>,
    ) {
        let Some(binding) = self.input.js.binding(reference) else {
            sources.push(if reference.has_name("undefined") {
                ValueSource::NotFunction
            } else {
                ValueSource::Unknown
            });
            return;
        };
        let source = match binding.tree().declaration() {
            Some(
                AnyJsBindingDeclaration::JsFunctionDeclaration(_)
                | AnyJsBindingDeclaration::JsClassDeclaration(_),
            ) => ValueSource::Function,
            Some(AnyJsBindingDeclaration::JsVariableDeclarator(declarator))
                if depth > 0 && binding.all_writes().next().is_none() =>
            {
                match declarator
                    .initializer()
                    .and_then(|initializer| initializer.expression().ok())
                {
                    // The initializer may be outside the function the
                    // reference is in, where `this` is something else.
                    Some(initializer) => {
                        self.value_sources(&initializer, false, depth - 1, sources);
                        return;
                    }
                    None => ValueSource::Unknown,
                }
            }
            _ => ValueSource::Unknown,
        };
        sources.push(source);
    }
}

fn is_imported_from_vue(binding: &JsSyntaxNode) -> bool {
    binding
        .ancestors()
        .skip(1)
        .find_map(|ancestor| JsImport::cast(ancestor)?.source_text().ok())
        .is_some_and(|source| source.text() == "vue")
}

/// Returns `true` for a binding that only exists in the type system: a type
/// alias, an interface, or a type-only import.
fn is_type_only_binding(binding: &JsSyntaxNode) -> bool {
    if TsIdentifierBinding::can_cast(binding.kind()) {
        return binding.parent().is_some_and(|parent| {
            matches!(
                parent.kind(),
                JsSyntaxKind::TS_TYPE_ALIAS_DECLARATION | JsSyntaxKind::TS_INTERFACE_DECLARATION
            )
        });
    }
    binding.ancestors().skip(1).any(|ancestor| {
        match ancestor.kind() {
            // import { type Foo } from "./foo"
            JsSyntaxKind::JS_NAMED_IMPORT_SPECIFIER
            | JsSyntaxKind::JS_SHORTHAND_NAMED_IMPORT_SPECIFIER
            // import type Foo from "./foo"
            | JsSyntaxKind::JS_IMPORT_DEFAULT_CLAUSE
            | JsSyntaxKind::JS_IMPORT_NAMED_CLAUSE
            | JsSyntaxKind::JS_IMPORT_NAMESPACE_CLAUSE => ancestor
                .children_with_tokens()
                .filter_map(|element| element.into_token())
                .any(|token| token.kind() == JsSyntaxKind::TYPE_KW),
            _ => false,
        }
    })
}

/// A component option whose value is a single literal.
enum ScalarOption {
    /// The component name and the range of the literal in the tree.
    Name(TokenText, TextRange),
    InheritAttrs(Tri),
}

/// Reads the `name` or `inheritAttrs` member of an options object.
fn scalar_option(member: &AnyJsObjectMember) -> Option<ScalarOption> {
    let value = member_value(member).and_then(|value| value.inner_expression());
    match member.name()?.text() {
        "name" => match value {
            Some(AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsStringLiteralExpression(literal),
            )) => Some(ScalarOption::Name(
                literal.inner_string_text().ok()?,
                literal.syntax().text_trimmed_range(),
            )),
            _ => None,
        },
        "inheritAttrs" => Some(ScalarOption::InheritAttrs(match value {
            Some(AnyJsExpression::AnyJsLiteralExpression(
                AnyJsLiteralExpression::JsBooleanLiteralExpression(literal),
            )) => literal.value_token().map_or(Tri::Unknown, |token| {
                (token.text_trimmed() == "true").into()
            }),
            _ => Tri::Unknown,
        })),
        _ => None,
    }
}

/// Returns the value of an object member written as `name: value`.
fn member_value(member: &AnyJsObjectMember) -> Option<AnyJsExpression> {
    match member {
        AnyJsObjectMember::JsPropertyObjectMember(property) => property.value().ok(),
        _ => None,
    }
}

fn member_name_range(member: &AnyJsObjectMember) -> Option<TextRange> {
    member_name_node(member).map(|name| name.text_trimmed_range())
}

fn member_name_node(member: &AnyJsObjectMember) -> Option<JsSyntaxNode> {
    match member {
        AnyJsObjectMember::JsPropertyObjectMember(property) => {
            property.name().ok().map(|name| name.into_syntax())
        }
        AnyJsObjectMember::JsMethodObjectMember(method) => {
            method.name().ok().map(|name| name.into_syntax())
        }
        AnyJsObjectMember::JsShorthandPropertyObjectMember(shorthand) => {
            shorthand.name().ok().map(|name| name.into_syntax())
        }
        AnyJsObjectMember::JsGetterObjectMember(getter) => {
            getter.name().ok().map(|name| name.into_syntax())
        }
        AnyJsObjectMember::JsSetterObjectMember(setter) => {
            setter.name().ok().map(|name| name.into_syntax())
        }
        _ => None,
    }
}

/// Returns the text of `expression` when it is a string written in place: a
/// string literal, as in `'change'`, or a template literal without a tag or
/// substitutions, as in `` `change` ``.
///
/// Parentheses around `expression` must already be removed.
pub(crate) fn static_string_text(expression: &AnyJsExpression) -> Option<Text> {
    match expression {
        AnyJsExpression::AnyJsLiteralExpression(
            AnyJsLiteralExpression::JsStringLiteralExpression(literal),
        ) => literal.inner_string_text().ok().map(Text::from),
        // A tagged template calls its tag, so its value is unknown.
        AnyJsExpression::JsTemplateExpression(template) if template.tag().is_none() => {
            match expression.as_static_value()? {
                StaticValue::String(token) => Some(token.token_text_trimmed().into()),
                StaticValue::EmptyString(_) => Some(Text::new_static("")),
                _ => None,
            }
        }
        _ => None,
    }
}

fn is_function_expression(expression: &AnyJsExpression) -> bool {
    matches!(
        expression,
        AnyJsExpression::JsFunctionExpression(_) | AnyJsExpression::JsArrowFunctionExpression(_)
    )
}

fn first_argument(call: &JsCallExpression) -> Option<AnyJsExpression> {
    call.arguments()
        .ok()?
        .args()
        .iter()
        .next()?
        .ok()?
        .as_any_js_expression()
        .cloned()
}

fn first_type_argument(call: &JsCallExpression) -> Option<AnyTsType> {
    call.type_arguments()?
        .ts_type_argument_list()
        .iter()
        .next()?
        .ok()
}

/// Returns the function an object member holds: the member itself when it is
/// a method, or the function written as its value.
fn member_function(member: &AnyJsObjectMember) -> Option<AnyFunctionLike> {
    match member {
        AnyJsObjectMember::JsMethodObjectMember(method) => {
            Some(AnyFunctionLike::JsMethodObjectMember(method.clone()))
        }
        _ => expression_function(&member_value(member)?),
    }
}

/// Returns the function `expression` is, ignoring parentheses and type
/// assertions around it.
fn expression_function(expression: &AnyJsExpression) -> Option<AnyFunctionLike> {
    AnyFunctionLike::cast(expression.inner_expression()?.into_syntax())
}

/// Returns the parenthesized parameter list of a function.
fn parameter_list(function: &AnyFunctionLike) -> Option<JsParameters> {
    match function {
        AnyFunctionLike::AnyJsFunction(function) => function.parenthesized_parameters(),
        AnyFunctionLike::JsMethodObjectMember(method) => method.parameters().ok(),
        AnyFunctionLike::JsMethodClassMember(method) => method.parameters().ok(),
        AnyFunctionLike::JsConstructorClassMember(_) => None,
    }
}

/// Returns the parameter of an arrow function written without parentheses,
/// as in `value => value`.
fn bare_parameter(function: &AnyFunctionLike) -> Option<AnyJsBinding> {
    match function {
        AnyFunctionLike::AnyJsFunction(function) => match function.parameters().ok()? {
            AnyJsArrowFunctionParameters::AnyJsBinding(binding) => Some(binding),
            AnyJsArrowFunctionParameters::JsParameters(_) => None,
        },
        _ => None,
    }
}

/// Returns the number of parameters of a function and whether the last one
/// is a rest parameter.
fn function_parameters(function: &AnyFunctionLike) -> Option<(u8, bool)> {
    if let Some(parameters) = parameter_list(function) {
        let items = parameters.items();
        let rest = items
            .iter()
            .flatten()
            .any(|parameter| matches!(parameter, AnyJsParameter::JsRestParameter(_)));
        return Some((items.len() as u8, rest));
    }
    bare_parameter(function).map(|_| (1, false))
}

/// Returns the binding pattern of each parameter of a function.
fn parameter_patterns(function: &AnyFunctionLike) -> Option<Vec<AnyJsBindingPattern>> {
    if let Some(parameters) = parameter_list(function) {
        return Some(
            parameters
                .items()
                .iter()
                .flatten()
                .filter_map(|parameter| match parameter {
                    AnyJsParameter::AnyJsFormalParameter(parameter) => {
                        parameter.as_js_formal_parameter()?.binding().ok()
                    }
                    _ => None,
                })
                .collect(),
        );
    }
    bare_parameter(function).map(|binding| vec![AnyJsBindingPattern::AnyJsBinding(binding)])
}

/// Returns the name, binding and default value of each property of an object
/// destructuring pattern.
fn object_pattern_bindings(
    pattern: &JsObjectBindingPattern,
) -> Vec<(TokenText, JsIdentifierBinding, Option<AnyJsExpression>)> {
    let mut result = Vec::new();
    for member in pattern.properties().iter().flatten() {
        match member {
            AnyJsObjectBindingPatternMember::JsObjectBindingPatternProperty(property) => {
                let Some(name) = property.member().ok().and_then(|member| member.name()) else {
                    continue;
                };
                let Ok(AnyJsBindingPattern::AnyJsBinding(AnyJsBinding::JsIdentifierBinding(
                    binding,
                ))) = property.pattern()
                else {
                    continue;
                };
                let default = property.init().and_then(|init| init.expression().ok());
                result.push((name, binding, default));
            }
            AnyJsObjectBindingPatternMember::JsObjectBindingPatternShorthandProperty(property) => {
                let Ok(AnyJsBinding::JsIdentifierBinding(binding)) = property.identifier() else {
                    continue;
                };
                let Ok(token) = binding.name_token() else {
                    continue;
                };
                let default = property.init().and_then(|init| init.expression().ok());
                result.push((token.token_text_trimmed(), binding, default));
            }
            _ => {}
        }
    }
    result
}

/// The kinds of the nodes that start a new function, whose `return`
/// statements belong to it and not to the function around it.
const FUNCTION_KINDS: SyntaxKindSet<JsLanguage> = AnyFunctionLike::KIND_SET
    .union(JsGetterObjectMember::KIND_SET)
    .union(JsSetterObjectMember::KIND_SET)
    .union(JsGetterClassMember::KIND_SET)
    .union(JsSetterClassMember::KIND_SET);

/// Returns the value of each `return` statement of a function, `None` for a
/// `return` without a value. An arrow function with an expression body
/// returns that expression.
///
/// Nested functions are not entered. Returns `None` when the body cannot be
/// read.
fn function_returns(function: &AnyFunctionLike) -> Option<Vec<Option<AnyJsExpression>>> {
    let mut values = Vec::new();
    match function.body().ok()? {
        AnyJsFunctionBody::AnyJsExpression(expression) => values.push(Some(expression)),
        AnyJsFunctionBody::JsFunctionBody(body) => {
            let mut preorder = body
                .syntax()
                .preorder_of_kinds(FUNCTION_KINDS.union(JsReturnStatement::KIND_SET));
            while let Some(event) = preorder.next() {
                let WalkEvent::Enter(node) = event else {
                    continue;
                };
                if FUNCTION_KINDS.matches(node.kind()) {
                    preorder.skip_subtree();
                    continue;
                }
                if let Some(statement) = JsReturnStatement::cast(node) {
                    values.push(statement.argument());
                }
            }
        }
    }
    Some(values)
}

/// Returns `true` when Vue calls `function`, a member of an options object,
/// with the component instance as `this`. An arrow function does not bind
/// `this`, so `this` in it is something else.
fn binds_instance_this(function: &AnyFunctionLike) -> bool {
    !matches!(
        function,
        AnyFunctionLike::AnyJsFunction(AnyJsFunction::JsArrowFunctionExpression(_))
    )
}

/// Returns the name of the member `this.name` reads.
fn this_member_name(member: &JsStaticMemberExpression) -> Option<TokenText> {
    let object = member.object().ok()?.omit_parentheses();
    if !matches!(object, AnyJsExpression::JsThisExpression(_)) {
        return None;
    }
    Some(
        member
            .member()
            .ok()?
            .value_token()
            .ok()?
            .token_text_trimmed(),
    )
}

/// Returns the object literals a function returns, and whether every value
/// it returns is one.
///
/// Nested functions are not entered.
fn returned_objects(function: &AnyFunctionLike) -> (Vec<JsObjectExpression>, bool) {
    let Some(values) = function_returns(function) else {
        return (Vec::new(), false);
    };
    let expressions = values.into_iter().flatten();
    let mut objects = Vec::new();
    let mut all_objects = true;
    for expression in expressions {
        match expression.inner_expression() {
            Some(AnyJsExpression::JsObjectExpression(object)) => objects.push(object),
            _ => all_objects = false,
        }
    }
    (objects, all_objects)
}

/// Collects the string literal types `ty` is made of. Returns `false` when
/// part of the type is not a string literal.
fn string_literal_types(ty: &AnyTsType, names: &mut Vec<(TokenText, TextRange)>) -> bool {
    match ty {
        AnyTsType::TsStringLiteralType(literal) => {
            let Ok(name) = literal.inner_string_text() else {
                return false;
            };
            names.push((name, literal.syntax().text_trimmed_range()));
            true
        }
        AnyTsType::TsUnionType(union) => union
            .types()
            .iter()
            .all(|ty| ty.is_ok_and(|ty| string_literal_types(&ty, names))),
        AnyTsType::TsParenthesizedType(parenthesized) => parenthesized
            .ty()
            .is_ok_and(|ty| string_literal_types(&ty, names)),
        _ => false,
    }
}

/// Maps a TypeScript type to the runtime types a prop of that type accepts.
fn type_set_of(ty: &AnyTsType) -> TypeSet {
    let mut types = TypeSet::empty();
    match ty {
        AnyTsType::TsBooleanType(_) | AnyTsType::TsBooleanLiteralType(_) => {
            types.insert(PropType::Boolean);
        }
        AnyTsType::TsStringType(_)
        | AnyTsType::TsStringLiteralType(_)
        | AnyTsType::TsTemplateLiteralType(_) => types.insert(PropType::String),
        AnyTsType::TsNumberType(_) | AnyTsType::TsNumberLiteralType(_) => {
            types.insert(PropType::Number);
        }
        AnyTsType::TsBigintType(_) | AnyTsType::TsBigintLiteralType(_) => {
            types.insert(PropType::BigInt);
        }
        AnyTsType::TsSymbolType(_) => types.insert(PropType::Symbol),
        AnyTsType::TsArrayType(_) | AnyTsType::TsTupleType(_) => types.insert(PropType::Array),
        AnyTsType::TsFunctionType(_) => types.insert(PropType::Function),
        // A call or construct signature makes the value callable, as in
        // `{ (): void }`. Any other member describes a plain object.
        AnyTsType::TsObjectType(object) => {
            for member in object.members().iter() {
                types.insert(match member {
                    AnyTsTypeMember::TsCallSignatureTypeMember(_)
                    | AnyTsTypeMember::TsConstructSignatureTypeMember(_) => PropType::Function,
                    _ => PropType::Object,
                });
            }
            if types.is_empty() {
                types.insert(PropType::Object);
            }
        }
        AnyTsType::TsParenthesizedType(parenthesized) => match parenthesized.ty() {
            Ok(ty) => types |= type_set_of(&ty),
            Err(_) => types.insert(PropType::Unknown),
        },
        AnyTsType::TsUnionType(union) => {
            for ty in union.types().iter() {
                match ty {
                    Ok(ty) => types |= type_set_of(&ty),
                    Err(_) => types.insert(PropType::Unknown),
                }
            }
        }
        _ => types.insert(PropType::Unknown),
    }
    types
}

#[cfg(test)]
mod tests {
    use super::LIFECYCLE_OPTIONS;

    #[test]
    fn lifecycle_options_are_sorted() {
        for items in LIFECYCLE_OPTIONS.windows(2) {
            assert!(items[0] < items[1], "{} < {}", items[0], items[1]);
        }
    }
}
