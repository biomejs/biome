use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsAssignment, AnyJsExpression, JsAssignmentExpression, JsReferenceIdentifier,
    binding_ext::AnyJsBindingDeclaration, global_identifier, static_value::StaticValue,
};
use biome_rowan::AstNode;
use biome_rule_options::no_document_cookie::NoDocumentCookieOptions;

use crate::services::semantic::Semantic;

declare_lint_rule! {
    /// Disallow direct assignments to `document.cookie`.
    ///
    /// It's not recommended to use document.cookie directly as it's easy to get the string wrong.
    /// Instead, you should use the [Cookie Store API](https://developer.mozilla.org/en-US/docs/Web/API/CookieStore).
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// document.cookie = "foo=bar";
    /// ```
    ///
    /// ```js,expect_diagnostic
    /// document.cookie += "; foo=bar";
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// const array = document.cookie.split("; ");
    /// ```
    ///
    /// ```js
    /// await cookieStore
    ///   .set({
    ///     name: "foo",
    ///     value: "bar",
    ///     expires: Date.now() + 24 * 60 * 60,
    ///     domain: "example.com",
    /// })
    /// ```
    ///
    /// ```js
    /// import Cookies from 'js-cookie';
    ///
    /// Cookies.set('foo', 'bar');
    /// ```
    ///
    pub NoDocumentCookie {
        version: "1.9.4",
        name: "noDocumentCookie",
        language: "js",
        sources: &[RuleSource::EslintUnicorn("no-document-cookie").same()],
        recommended: true,
        severity: Severity::Warning,
    }
}

impl Rule for NoDocumentCookie {
    type Query = Semantic<JsAssignmentExpression>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoDocumentCookieOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        let left = node.left().ok()?;

        let any_assignment = left.as_any_js_assignment()?;

        let expr = match any_assignment {
            AnyJsAssignment::JsStaticMemberAssignment(assignment) => assignment.object().ok()?,
            AnyJsAssignment::JsComputedMemberAssignment(assignment) => assignment.object().ok()?,
            _ => {
                return None;
            }
        };

        is_global_document(&expr, ctx.model())?;

        is_cookie(any_assignment)?;

        Some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "Direct assigning to "<Emphasis>"document.cookie"</Emphasis>" is not recommended."
                },
            )
            .note(markup! {
                "Writing to "<Emphasis>"document.cookie"</Emphasis>" directly is error-prone, because the value is a string that must be built and escaped by hand. It is also a synchronous API that can slow the page down."
            })
            .note(markup! {
                "Consider using the "<Hyperlink href = "https://developer.mozilla.org/en-US/docs/Web/API/CookieStore">"Cookie Store API"</Hyperlink>"."
            }),
        )
    }
}
fn identifier_is_global_document(
    reference: &JsReferenceIdentifier,
    name: &StaticValue,
    model: &SemanticModel,
) -> bool {
    //  Check identifier is `document` and global
    name.text() == "document" && model.binding(reference).is_none()
}

/// Check `expr` is `document`, following `const foo = document;` aliases.
fn is_global_document(expr: &AnyJsExpression, model: &SemanticModel) -> Option<()> {
    let mut expr = expr.clone();
    // Aliases can form a cycle (`var a = b, b = a;`), so stop at a binding
    // that was already visited instead of recursing forever.
    let mut visited = Vec::new();
    loop {
        let (reference, name) = global_identifier(&expr.as_any_global_identifier_expression()?)?;

        // `expr` is global document
        if identifier_is_global_document(&reference, &name, model) {
            return Some(());
        }

        // Check binding declaration
        let bind = model.binding(&reference)?;
        let decl = bind.tree().declaration()?;
        let decl = decl.parent_binding_pattern_declaration().unwrap_or(decl);
        match decl {
            // const foo = document;
            AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => {
                let range = declarator.syntax().text_trimmed_range();
                if visited.contains(&range) {
                    return None;
                }
                visited.push(range);
                let initializer = declarator.initializer()?;
                expr = initializer.expression().ok()?;
            }
            _ => return None,
        }
    }
}

/// Check member is `cookie`
fn is_cookie(assignment: &AnyJsAssignment) -> Option<()> {
    const COOKIE: &str = "cookie";
    match assignment {
        // `document.cookie`
        AnyJsAssignment::JsStaticMemberAssignment(static_assignment) => {
            let property = static_assignment.member().ok()?;

            if property.as_js_name()?.value_token().ok()?.text_trimmed() != COOKIE {
                return None;
            };
        }
        // `document["cookie"]`
        AnyJsAssignment::JsComputedMemberAssignment(computed_assignment) => {
            let any_expr = computed_assignment.member().ok()?;
            let string_literal = any_expr
                .as_any_js_literal_expression()?
                .as_js_string_literal_expression()?;
            let inner_string = string_literal.inner_string_text().ok()?;

            if inner_string.text() != COOKIE {
                return None;
            }
        }
        _ => {
            return None;
        }
    }

    Some(())
}
