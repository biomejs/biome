//! Top level functions for parsing a script or module, also includes module specific items.

use super::module::parse_module_body;
use super::stmt::{
    VariableDeclarationParent, parse_statements, parse_svelte_legacy_const_declarator,
    parse_variable_declaration,
};
use crate::JsParser;
use crate::JsSyntaxFeature::TypeScript;
use crate::prelude::*;
use crate::state::{ChangeParserState, EnableStrictMode, SignatureFlags};
use crate::syntax::binding::{parse_binding, parse_binding_pattern};
use crate::syntax::expr::{ExpressionContext, parse_expression};
use crate::syntax::function::{
    ParameterContext, parse_parameter_list, parse_vue_slot_parameters_list,
};
use crate::syntax::js_parse_error;
use crate::syntax::jsx::{parse_jsx_single_tag, skip_astro_html_comments};
use crate::syntax::stmt::parse_directives;
use crate::syntax::typescript::{
    TypeContext, parse_generic_type_parameters, parse_ts_type_annotation, parse_ts_type_parameters,
};
use biome_js_syntax::JsSyntaxKind::*;
use biome_js_syntax::{JsSyntaxKind, T};
use biome_languages::javascript::ModuleKind;
use biome_parser::diagnostic::expected_node;

const VUE_EXPRESSION_HANDLER_SET: TokenSet<JsSyntaxKind> = token_set![
    JS_IDENTIFIER_EXPRESSION,
    JS_STATIC_MEMBER_EXPRESSION,
    JS_COMPUTED_MEMBER_EXPRESSION,
    JS_ARROW_FUNCTION_EXPRESSION,
    JS_FUNCTION_EXPRESSION
];

const VUE_FUNCTION_EXPRESSION_HANDLER_SET: TokenSet<JsSyntaxKind> =
    token_set![JS_ARROW_FUNCTION_EXPRESSION, JS_FUNCTION_EXPRESSION];

pub(crate) fn parse(p: &mut JsParser) -> CompletedMarker {
    let m = p.start();
    p.eat(UNICODE_BOM);
    p.eat(JS_SHEBANG);

    // Vue event handlers use Vue's own heuristic: member/function expressions
    // are handlers, and all other expressions are inline statements.
    if p.source_type().is_vue_event_handler() {
        return parse_vue_event_handler(p, m);
    }

    if p.source_type().is_svelte_each_binding() {
        return parse_svelte_each_binding(p, m);
    }

    if p.source_type().is_svelte_await_binding() {
        return parse_svelte_await_binding(p, m);
    }

    if p.source_type().is_svelte_const_block() {
        return parse_svelte_legacy_const(p, m);
    }

    if p.source_type().is_svelte_declaration() {
        return parse_svelte_declaration(p, m);
    }

    if p.source_type().is_vue_slot_props() {
        return parse_vue_slot_props(p, m);
    }

    if p.source_type().is_generics_list() {
        return parse_generic(p, m);
    }

    if p.source_type().as_embedding_kind().is_mdx_tag() {
        return parse_mdx_tag(p, m);
    }

    // Handle template expressions (Vue {{ }}, Svelte { }, Astro { })
    // These should be parsed as expressions, not as modules with statements
    if p.source_type().is_template_expression() {
        return parse_template_expression(p, m);
    }

    // An MDX ESM block holds only imports and exports, so a leading string is
    // a statement that the module item list reports, not a directive.
    let (statement_list, strict_snapshot) = if p.source_type().as_embedding_kind().is_mdx_esm() {
        p.start().complete(p, JS_DIRECTIVE_LIST);
        (p.start(), None)
    } else {
        parse_directives(p)
    };

    let result = match p.source_type().module_kind() {
        ModuleKind::Script => {
            parse_statements(p, false, statement_list);
            m.complete(p, JS_SCRIPT)
        }
        ModuleKind::Module => {
            parse_module_body(p, statement_list);
            m.complete(
                p,
                if p.source_type().language().is_definition_file() {
                    TS_DECLARATION_MODULE
                } else {
                    JS_MODULE
                },
            )
        }
    };

    if let Some(strict_snapshot) = strict_snapshot {
        EnableStrictMode::restore(p.state_mut(), strict_snapshot);
    }

    result
}

fn parse_svelte_declaration(p: &mut JsParser, m: Marker) -> CompletedMarker {
    let declaration_recovery = p.start();
    if !p.at(T![let]) && !p.at(T![const]) {
        p.error(p.err_builder("Expected a `let` or `const` declaration", p.cur_range()));
    }
    let declaration = parse_variable_declaration(p, VariableDeclarationParent::VariableStatement)
        .or_add_diagnostic(p, |p, range| {
            p.err_builder("Expected a `let` or `const` declaration", range)
        });
    p.eat(T![;]);

    if !p.at(EOF) {
        let recovery = if let Some(declaration) = declaration {
            declaration_recovery.abandon(p);
            declaration.undo_completion(p)
        } else {
            declaration_recovery
        };
        p.error(js_parse_error::template_expression_trailing_code(
            p,
            p.cur_range(),
        ));
        while !p.at(EOF) {
            p.bump_any();
        }
        recovery.complete(p, JS_BOGUS_VARIABLE_DECLARATION);
    } else {
        declaration_recovery.abandon(p);
    }

    m.complete(p, JS_SVELTE_DECLARATION_ROOT)
}

fn parse_svelte_legacy_const(p: &mut JsParser, m: Marker) -> CompletedMarker {
    let declarator_recovery = p.start();
    let declarator = parse_svelte_legacy_const_declarator(p)
        .or_add_diagnostic(p, js_parse_error::expected_binding);

    if !p.at(EOF) {
        let recovery = if let Some(declarator) = declarator {
            declarator_recovery.abandon(p);
            declarator.undo_completion(p)
        } else {
            declarator_recovery
        };
        p.error(js_parse_error::template_expression_trailing_code(
            p,
            p.cur_range(),
        ));
        while !p.at(EOF) {
            p.bump_any();
        }
        recovery.complete(p, JS_BOGUS);
    } else {
        declarator_recovery.abandon(p);
    }

    m.complete(p, JS_SVELTE_LEGACY_CONST_ROOT)
}

fn parse_svelte_each_binding(p: &mut JsParser, m: Marker) -> CompletedMarker {
    parse_svelte_block_binding(p, m, JS_SVELTE_EACH_BINDING_ROOT, |p| {
        parse_svelte_each_index(p).ok();
        parse_svelte_each_key(p).ok();
    })
}

fn parse_svelte_await_binding(p: &mut JsParser, m: Marker) -> CompletedMarker {
    parse_svelte_block_binding(p, m, JS_SVELTE_AWAIT_BINDING_ROOT, |_| {})
}

/// Parses a binding pattern with an optional type annotation, then whatever
/// `parse_rest` accepts after it, and completes `m` as `kind`.
///
/// Any other trailing code makes the binding and everything after it bogus, so
/// that an unreadable clause declares nothing.
fn parse_svelte_block_binding(
    p: &mut JsParser,
    m: Marker,
    kind: JsSyntaxKind,
    parse_rest: impl FnOnce(&mut JsParser),
) -> CompletedMarker {
    let binding_recovery = p.start();
    let binding = parse_binding_pattern(p, ExpressionContext::default())
        .or_add_diagnostic(p, js_parse_error::expected_binding);

    if let ParsedSyntax::Present(annotation) = parse_ts_type_annotation(p, TypeContext::default())
        && TypeScript.is_unsupported(p)
    {
        p.error(p.err_builder(
            "type annotations can only be used in TypeScript files",
            annotation.range(p),
        ));
    }

    parse_rest(p);

    if !p.at(EOF) {
        let recovery = if let Some(binding) = binding {
            binding_recovery.abandon(p);
            binding.undo_completion(p)
        } else {
            binding_recovery
        };
        p.error(js_parse_error::svelte_block_binding_trailing_code(
            p,
            p.cur_range(),
        ));
        while !p.at(EOF) {
            p.bump_any();
        }
        recovery.complete(p, JS_BOGUS_BINDING);
    } else {
        binding_recovery.abandon(p);
    }

    m.complete(p, kind)
}

fn parse_svelte_each_index(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T![,]) {
        return ParsedSyntax::Absent;
    }

    let m = p.start();
    p.bump(T![,]);
    parse_binding(p).or_add_diagnostic(p, js_parse_error::expected_identifier);
    ParsedSyntax::Present(m.complete(p, JS_SVELTE_EACH_INDEX))
}

fn parse_svelte_each_key(p: &mut JsParser) -> ParsedSyntax {
    if !p.at(T!['(']) {
        return ParsedSyntax::Absent;
    }

    let m = p.start();
    p.bump(T!['(']);
    parse_expression(p, ExpressionContext::default())
        .or_add_diagnostic(p, js_parse_error::template_expression_expected_expression);
    p.expect(T![')']);
    ParsedSyntax::Present(m.complete(p, JS_SVELTE_EACH_KEY))
}

/// Parses template expressions like Vue {{ expr }}, Svelte { expr }, or Astro { expr }.
/// These should always parse as expressions, never as statements.
/// This fixes issues where `{ duration }` was incorrectly parsed as a block statement
/// instead of as an object literal expression.
fn parse_template_expression(p: &mut JsParser, m: Marker) -> CompletedMarker {
    if p.source_type()
        .as_embedding_kind()
        .is_svelte_function_signature()
    {
        return parse_snippet_signature(p, m);
    }
    // Parse as a single expression with default context
    // This allows { } to be parsed as object literals, not block statements
    if p.source_type().as_embedding_kind().is_astro_template() {
        skip_astro_html_comments(p);
    }
    let expr_marker = p.start();
    let expr_result = parse_expression(p, ExpressionContext::default());

    let has_expression = !expr_result.is_absent();

    // Astro and MDX render a body that holds only comments as nothing, the way
    // JSX does for `{/* c */}` children.
    let is_empty_body = p.at(EOF)
        && p.source_type()
            .as_embedding_kind()
            .allows_empty_expression();

    if !has_expression && is_empty_body {
        expr_marker.abandon(p);
        return m.complete(p, JS_EXPRESSION_TEMPLATE_ROOT);
    }

    if !has_expression {
        p.error(js_parse_error::template_expression_expected_expression(
            p,
            p.cur_range(),
        ));
    }

    // Template expressions should only contain one expression
    // Any trailing tokens are an error
    if !p.at(EOF) {
        p.error(js_parse_error::template_expression_trailing_code(
            p,
            p.cur_range(),
        ));

        // Consume remaining tokens to ensure we reach EOF
        while !p.at(EOF) {
            p.bump_any();
        }

        // Wrap everything in a bogus expression if we had parse errors
        expr_marker.complete(p, JS_BOGUS_EXPRESSION);
    } else if !has_expression {
        // No expression and at EOF, create an empty bogus expression
        expr_marker.complete(p, JS_BOGUS_EXPRESSION);
    } else {
        // Valid expression, no wrapping needed
        expr_marker.abandon(p);
    }

    // Always complete as JS_EXPRESSION_TEMPLATE_ROOT
    // The expression child might be bogus, but the root should always be this type
    m.complete(p, JS_EXPRESSION_TEMPLATE_ROOT)
}

/// Parses the single JSX tag of an MDX tag snippet: an opening, closing, or
/// self-closing tag, or a fragment tag. The children of an MDX element are
/// Markdown, so they never belong to the snippet.
fn parse_mdx_tag(p: &mut JsParser, m: Marker) -> CompletedMarker {
    let tag =
        parse_jsx_single_tag(p).or_add_diagnostic(p, |p, range| expected_node("JSX tag", range, p));

    if !p.at(EOF) {
        p.error(js_parse_error::mdx_tag_trailing_code(p, p.cur_range()));
        let bogus = match tag {
            Some(tag) => tag.precede(p),
            None => p.start(),
        };
        while !p.at(EOF) {
            p.bump_any();
        }
        bogus.complete(p, JS_BOGUS);
    }

    m.complete(p, JSX_SINGLE_TAG_ROOT)
}

fn parse_vue_event_handler(p: &mut JsParser, m: Marker) -> CompletedMarker {
    // Not `try_parse`: the result is almost always kept, and it needs error recovery.
    let checkpoint = p.checkpoint();
    let expr_marker = p.start();
    let expr_result = parse_expression(p, ExpressionContext::default());

    // A handler can also start with a statement, such as `if (ok) save()`.
    let ParsedSyntax::Present(expression) = expr_result else {
        expr_marker.abandon(p);
        p.rewind(checkpoint);
        return parse_vue_event_handler_statements(p, m);
    };

    let expression_kind = expression.kind(p);

    if p.at(EOF) && VUE_EXPRESSION_HANDLER_SET.contains(expression_kind) {
        expr_marker.abandon(p);
        return m.complete(p, JS_EXPRESSION_TEMPLATE_ROOT);
    }

    if VUE_FUNCTION_EXPRESSION_HANDLER_SET.contains(expression_kind) {
        p.error(js_parse_error::template_expression_trailing_code(
            p,
            p.cur_range(),
        ));

        while !p.at(EOF) {
            p.bump_any();
        }

        expr_marker.complete(p, JS_BOGUS_EXPRESSION);
        return m.complete(p, JS_EXPRESSION_TEMPLATE_ROOT);
    }

    expr_marker.abandon(p);
    p.rewind(checkpoint);
    parse_vue_event_handler_statements(p, m)
}

fn parse_vue_event_handler_statements(p: &mut JsParser, m: Marker) -> CompletedMarker {
    let (statement_list, strict_snapshot) = parse_directives(p);
    parse_statements(p, false, statement_list);

    if let Some(strict_snapshot) = strict_snapshot {
        EnableStrictMode::restore(p.state_mut(), strict_snapshot);
    }

    m.complete(p, JS_SCRIPT)
}

/// Parses the value of a Vue slot directive: `v-slot="{ item }: { item: Item }"`.
/// Vue compiles the value as the parameters of an arrow function, so the
/// value is a parameter list without the surrounding parentheses.
fn parse_vue_slot_props(p: &mut JsParser, m: Marker) -> CompletedMarker {
    parse_vue_slot_parameters_list(p);
    m.complete(p, JS_VUE_SLOT_PROPS_ROOT)
}

/// Parses component type parameters from a Vue `generic` attribute or a Svelte
/// `generics` attribute. Both frameworks omit the surrounding angle brackets.
fn parse_generic(p: &mut JsParser, m: Marker) -> CompletedMarker {
    parse_generic_type_parameters(p);
    m.complete(p, JS_VUE_GENERIC_ROOT)
}

/// Parses a Svelte snippet declaration: `add<T>(a: T, b: float)`.
/// Produces a JsIdentifierBinding for the name, optional TsTypeParameters,
/// and JsParameters for the parameter list, wrapped in a JsSvelteSnippetRoot.
fn parse_snippet_signature(p: &mut JsParser, m: Marker) -> CompletedMarker {
    parse_binding(p).or_add_diagnostic(p, js_parse_error::expected_binding);

    // Type parameters outside TypeScript and trailing code don't fit the root's
    // slots, so they are wrapped together with the parameters in a bogus node
    // to keep the root a valid `AnyJsRoot`.
    let recovery = p.start();
    let type_parameters = TypeScript.parse_exclusive_syntax(
        p,
        |p| parse_ts_type_parameters(p, TypeContext::default().and_allow_const_modifier(true)),
        |p, marker| {
            p.err_builder(
                "type parameters can only be used in TypeScript files",
                marker.range(p),
            )
        },
    );
    let mut is_bogus = type_parameters.is_present() && TypeScript.is_unsupported(p);

    // These are not mandatory
    parse_parameter_list(
        p,
        ParameterContext::Declaration,
        TypeContext::default(),
        SignatureFlags::empty(),
    )
    .or_add_diagnostic(p, js_parse_error::expected_class_parameters);

    if !p.at(EOF) {
        p.error(js_parse_error::template_expression_trailing_code(
            p,
            p.cur_range(),
        ));
        while !p.at(EOF) {
            p.bump_any();
        }
        is_bogus = true;
    }

    if is_bogus {
        recovery.complete(p, JS_BOGUS);
    } else {
        recovery.abandon(p);
    }

    m.complete(p, JS_SVELTE_SNIPPET_ROOT)
}
