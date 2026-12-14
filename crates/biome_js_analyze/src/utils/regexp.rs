//! Helpers for rules that check the flags of a regular expression, written as
//! a literal or created with the global `RegExp`.

use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsBindingPattern, AnyJsCallArgument, AnyJsExpression, JsIdentifierExpression,
    JsNewOrCallExpression, binding_ext::AnyJsBindingDeclaration, global_identifier,
};
use biome_rowan::{AstNode, AstSeparatedList};

pub mod unicode_mode;

/// Describes whether a regular expression has the `g` flag.
#[derive(Clone, Debug)]
pub(crate) enum GlobalFlag {
    Present,
    Absent,
    /// The expression is the pattern of a `RegExp` call without a flags argument.
    ///
    /// The call copies the flags of the pattern when the pattern is a regular
    /// expression. Any other pattern gives a regular expression without flags.
    FromPattern(AnyJsExpression),
}

impl GlobalFlag {
    /// Reads the flag from `expression`, a regular expression literal or a call to the
    /// global `RegExp` with or without `new`.
    ///
    /// `expression` must not have parentheses or TypeScript type wrappers around it.
    ///
    /// Returns `None` if `expression` doesn't create a regular expression, or if its
    /// flags can't be known without running the code.
    pub(crate) fn from_expression(
        expression: &AnyJsExpression,
        model: &SemanticModel,
    ) -> Option<Self> {
        let mut expression = expression.clone();
        loop {
            if let AnyJsExpression::AnyJsLiteralExpression(literal) = &expression {
                let (_, flags) = literal.as_js_regex_literal_expression()?.decompose().ok()?;
                return Some(Self::from_flags(flags.text()));
            }

            let constructor = JsNewOrCallExpression::cast_ref(expression.syntax())?;
            if !is_regexp_object(&constructor.callee().ok()?, model) {
                return None;
            }
            let Some(arguments) = constructor.arguments() else {
                // `new RegExp` without parentheses creates a regular expression without flags.
                return Some(Self::Absent);
            };
            let mut arguments = arguments.args().iter();
            let Some(pattern) = arguments.next() else {
                return Some(Self::Absent);
            };
            // A spread pattern hides the position of the flags argument.
            let AnyJsCallArgument::AnyJsExpression(pattern) = pattern.ok()? else {
                return None;
            };
            if let Some(flags) = arguments.next() {
                let flags = flags.ok()?;
                let flags = flags.as_any_js_expression()?.inner_expression()?;
                if is_tagged_template(&flags) {
                    return None;
                }
                let flags = flags.as_static_value()?;
                return Some(Self::from_flags(flags.as_string_constant()?));
            }

            let pattern = pattern.inner_expression()?;
            if let Some(template) = pattern.as_js_template_expression() {
                return template.tag().is_none().then_some(Self::Absent);
            }
            if pattern.as_static_value().is_some() {
                return Some(Self::Absent);
            }
            let creates_regexp = match &pattern {
                AnyJsExpression::AnyJsLiteralExpression(_) => true,
                AnyJsExpression::JsNewExpression(new) => {
                    is_regexp_object(&new.callee().ok()?, model)
                }
                AnyJsExpression::JsCallExpression(call) => {
                    is_regexp_object(&call.callee().ok()?, model)
                }
                _ => false,
            };
            if !creates_regexp {
                return Some(Self::FromPattern(pattern));
            }
            expression = pattern;
        }
    }

    fn from_flags(flags: &str) -> Self {
        if flags.contains('g') {
            Self::Present
        } else {
            Self::Absent
        }
    }
}

/// Returns the value assigned to the variable that `identifier` reads,
/// if that variable is declared with `const`.
pub(crate) fn const_value(
    identifier: &JsIdentifierExpression,
    model: &SemanticModel,
) -> Option<AnyJsExpression> {
    let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) = model
        .binding(&identifier.name().ok()?)?
        .tree()
        .declaration()?
    else {
        return None;
    };
    // A variable from a destructuring pattern, such as `source` in `const { source } = /a/`,
    // holds part of the value, not the value itself.
    if !declarator.declaration()?.is_const()
        || !matches!(declarator.id(), Ok(AnyJsBindingPattern::AnyJsBinding(_)))
    {
        return None;
    }
    declarator.initializer()?.expression().ok()
}

/// Returns whether `expression` is a tagged template, such as ``tag`g` ``.
/// The tag function decides the value, so the text of the template can't be trusted.
fn is_tagged_template(expression: &AnyJsExpression) -> bool {
    expression
        .as_js_template_expression()
        .is_some_and(|template| template.tag().is_some())
}

/// Returns whether `expression` refers to the global `RegExp`, and not to a local
/// variable with the same name.
fn is_regexp_object(expression: &AnyJsExpression, model: &SemanticModel) -> bool {
    match expression
        .clone()
        .omit_parentheses()
        .as_any_global_identifier_expression()
        .and_then(|expression| global_identifier(&expression))
    {
        Some((reference, name)) => match model.binding(&reference) {
            Some(_) if !reference.is_global_this() && !reference.has_name("window") => false,
            _ => name.text() == "RegExp",
        },
        None => false,
    }
}
