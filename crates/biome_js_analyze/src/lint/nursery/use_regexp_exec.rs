use crate::services::typed::Typed;
use crate::utils::regexp::{GlobalFlag, const_value};
use biome_analyze::{
    Rule, RuleDiagnostic, RuleDomain, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, AnyTsType, JsCallExpression, JsIdentifierExpression,
    binding_ext::AnyJsBindingDeclaration,
};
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
    /// ```ts,file=invalid-constructor.ts,expect_diagnostic
    /// 'something'.match(new RegExp('thing'));
    /// ```
    ///
    /// ### Valid
    ///
    /// ```ts,file=valid.ts
    /// /thing/.exec('something');
    /// 'something'.match(new RegExp('thing', 'g'));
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
        let expression = first_arg.as_any_js_expression()?;

        (is_regexp_literal_without_global_flag(ctx, expression)
            || is_regexp_call_without_global_flag(ctx, expression))
        .then_some(())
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

/// Returns whether the type of `expression` is a regular expression literal without the `g` flag.
fn is_regexp_literal_without_global_flag(
    ctx: &RuleContext<UseRegexpExec>,
    expression: &AnyJsExpression,
) -> bool {
    ctx.type_of_expression(expression)
        .is_some_and(|ty| ty.is_regexp_literal_without_global_flag())
}

/// Returns whether `expression` creates a regular expression that can't have the `g` flag,
/// or is a variable that holds one.
///
/// The `RegExp` type doesn't tell which flags a regular expression has, so the flags come
/// from the syntax. Type annotations only tell that the pattern is a string, which carries
/// no flags.
///
/// Returns `false` after [`MAX_STEPS`] variables and nested patterns.
fn is_regexp_call_without_global_flag(
    ctx: &RuleContext<UseRegexpExec>,
    expression: &AnyJsExpression,
) -> bool {
    let Some(model) = ctx.model() else {
        return false;
    };
    let Some(mut expression) = expression.inner_expression() else {
        return false;
    };
    let mut is_pattern = false;
    // When a chain of `const` variables leads to a regular expression, its flags take
    // precedence over the annotations, because `as any` lets the two disagree.
    let mut is_annotated_as_string = false;
    for _ in 0..MAX_STEPS {
        if let Some(identifier) = expression.as_js_identifier_expression() {
            is_annotated_as_string |= is_pattern && has_string_annotation(identifier, model);
            match const_value(identifier, model).and_then(|value| value.inner_expression()) {
                Some(value) => {
                    expression = value;
                    continue;
                }
                None => return is_annotated_as_string,
            }
        }
        if is_pattern && is_string(&expression) {
            return true;
        }
        match GlobalFlag::from_expression(&expression, model) {
            Some(GlobalFlag::Absent) => return true,
            Some(GlobalFlag::Present) => return false,
            Some(GlobalFlag::FromPattern(pattern)) => {
                expression = pattern;
                is_pattern = true;
                is_annotated_as_string = false;
            }
            None => return is_annotated_as_string,
        }
    }
    false
}

/// Returns whether `expression` is a string literal or a template without a tag.
fn is_string(expression: &AnyJsExpression) -> bool {
    match expression {
        AnyJsExpression::AnyJsLiteralExpression(literal) => {
            literal.as_js_string_literal_expression().is_some()
        }
        AnyJsExpression::JsTemplateExpression(template) => template.tag().is_none(),
        _ => false,
    }
}

/// Returns whether `identifier` reads a variable or parameter with a type annotation that
/// is written as a string type, such as `string` or `"a" | "b"`.
///
/// Inferred types don't account for every later write, such as a write to a property or in
/// a JavaScript file, and can select the wrong function overload. An annotation that names
/// another type can stand for an inferred type too, as `typeof value` does.
fn has_string_annotation(identifier: &JsIdentifierExpression, model: &SemanticModel) -> bool {
    identifier
        .name()
        .ok()
        .and_then(|reference| model.binding(&reference)?.tree().declaration())
        .and_then(|declaration| match declaration {
            AnyJsBindingDeclaration::JsVariableDeclarator(declarator) => {
                declarator.variable_annotation()?.type_annotation().ok()?
            }
            AnyJsBindingDeclaration::JsFormalParameter(parameter) => parameter.type_annotation(),
            _ => None,
        })
        .and_then(|annotation| annotation.ty().ok())
        .is_some_and(is_string_type)
}

/// Returns whether `ty` is written as a string type or a union of string types.
fn is_string_type(ty: AnyTsType) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty.omit_parentheses() {
            AnyTsType::TsStringType(_)
            | AnyTsType::TsStringLiteralType(_)
            | AnyTsType::TsTemplateLiteralType(_) => {}
            AnyTsType::TsUnionType(union) => {
                for variant in union.types() {
                    let Ok(variant) = variant else {
                        return false;
                    };
                    pending.push(variant);
                }
            }
            _ => return false,
        }
    }
    true
}

/// The maximum number of variables and nested patterns followed to find the flags, as in
/// `const a = /x/; const b = new RegExp(a); text.match(b);`. It also stops on variables
/// whose values refer to each other.
const MAX_STEPS: usize = 16;
